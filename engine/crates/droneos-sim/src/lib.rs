//! TIER A SIM: seeded, deterministic multirotor simulator (WAVE-14 T14.1,
//! PLAN-12 §2-3). Everything produced here is simulation output; no model
//! constant is measured. Constants are assumptions until WAVE-17 fits them.
//!
//! `step(&State, &Inputs, &mut Rng) -> State` and `sense(&State, &mut Rng)`.
//! Frame: local east-north-up metres about home; up is above home ground.

pub mod comms;
pub mod faults;
pub mod rng;
mod sensors;
mod sky;

pub use sensors::{GnssFix, Imu, Measurements, Noise, sense, uwb_range};

use comms::LinkParams;
use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::terrain::Terrain;
use faults::{FaultEvent, FaultKind};
use rng::Rng;
use std::sync::Arc;

/// Label for anything derived from this crate.
pub const LABEL: &str = "TIER A SIM";
/// Fixed step: 50 Hz.
pub const DT_S: f64 = 0.02;
const G: f64 = 9.80665;

// All assumptions (generic small multirotor), not measured.
const THRUST_TO_WEIGHT: f64 = 1.8;
const MAX_TILT_DEG: f64 = 35.0;
const TAU_ATTITUDE_S: f64 = 0.15;
const TAU_THRUST_S: f64 = 0.10;
const KP_VEL: f64 = 2.0;
const KI_VEL: f64 = 0.8;
const I_LIMIT: f64 = 4.0;
/// Linear drag per unit mass, 1/s.
const DRAG_PER_S: f64 = 0.25;
/// Ground-station antenna height above home ground.
const ANTENNA_M: f64 = 2.0;
/// Shadow, horizon and heartbeat update period (1 Hz).
const SLOW_TICKS: u64 = 50;
const CELLS: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Quad,
    Hex,
}

impl Frame {
    fn motors(self) -> usize {
        match self {
            Frame::Quad => 4,
            Frame::Hex => 6,
        }
    }
}

/// Energy capacity and the hover/cruise power of the validator's battery model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub battery_wh: f64,
    pub cruise_power_w: f64,
}

impl Default for Battery {
    /// The values the repo's demo scenarios use (assumptions there too).
    fn default() -> Self {
        Self {
            battery_wh: 77.0,
            cruise_power_w: 350.0,
        }
    }
}

/// Mean wind plus Dryden-like coloured noise (first-order Gauss-Markov per axis).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wind {
    pub mean_mps: [f64; 3],
    pub gust_sigma_mps: f64,
    /// Correlation time (turbulence length / airspeed).
    pub gust_tau_s: f64,
}

#[derive(Clone, Debug)]
pub struct World {
    pub home: LatLon,
    pub terrain: Terrain,
    /// Optional surface (canopy, roofs) grid, same vertical datum as `terrain`.
    pub surface: Option<Terrain>,
    pub drone_id: String,
    pub frame: Frame,
    pub battery: Battery,
    pub wind: Wind,
    pub noise: Noise,
    pub link: LinkParams,
    pub faults: Vec<FaultEvent>,
}

impl World {
    /// A quad with no noise, wind, loss or faults.
    pub fn quiet(home: LatLon, terrain: Terrain) -> Self {
        Self {
            home,
            terrain,
            surface: None,
            drone_id: "d1".into(),
            frame: Frame::Quad,
            battery: Battery::default(),
            wind: Wind::default(),
            noise: Noise::ZERO,
            link: LinkParams::PERFECT,
            faults: Vec::new(),
        }
    }

    /// Nominal (assumed) noise, wind and link.
    pub fn noisy(home: LatLon, terrain: Terrain) -> Self {
        Self {
            wind: Wind {
                mean_mps: [3.0, 1.0, 0.0],
                gust_sigma_mps: 1.0,
                gust_tau_s: 5.0,
            },
            noise: Noise::NOMINAL,
            link: LinkParams::NOMINAL,
            ..Self::quiet(home, terrain)
        }
    }

    pub fn enu(&self) -> Enu {
        Enu::new(self.home)
    }

    pub(crate) fn featureless(&self) -> bool {
        self.terrain.is_flat() && self.surface.is_none()
    }

    /// Height of terrain (or surface, if higher) above home ground.
    pub fn ground_m(&self, east: f64, north: f64) -> f64 {
        let p = self.enu().to_ll([east, north]);
        let mut z = self.terrain.elevation(p);
        if let Some(s) = &self.surface {
            z = z.max(s.elevation(p));
        }
        z - self.terrain.elevation(self.home)
    }
}

/// Velocity setpoint (ENU m/s), as an autopilot would receive it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inputs {
    pub vel_sp: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct State {
    world: Arc<World>,
    tick: u64,
    pos: [f64; 3],
    vel: [f64; 3],
    accel: [f64; 3],
    /// Actual thrust per unit mass, m/s^2.
    thrust: [f64; 3],
    integral: [f64; 3],
    tilt_rate: [f64; 2],
    gust: [f64; 3],
    energy_wh: f64,
    power_w: f64,
    gnss_bias: [f64; 2],
    accel_bias: [f64; 3],
    gyro_bias: [f64; 2],
    baro_bias: f64,
    /// Fixed direction of VIO drift for this run.
    vio_dir: [f64; 2],
    vio_err: [f64; 3],
    stuck_baro: f64,
    stuck_mag: f64,
    stuck_imu: [f64; 3],
    horizon: sky::Horizon,
    shadowed: bool,
    link_bad: bool,
    last_heartbeat_s: f64,
}

impl State {
    /// At rest at `pos` (ENU metres, up above home ground), rotors holding.
    pub fn new(world: Arc<World>, pos: [f64; 3], rng: &mut Rng) -> Self {
        let (s, c) = (std::f64::consts::TAU * rng.uniform()).sin_cos();
        let mut state = Self {
            tick: 0,
            pos,
            vel: [0.0; 3],
            accel: [0.0; 3],
            thrust: [0.0, 0.0, G],
            integral: [0.0; 3],
            tilt_rate: [0.0; 2],
            gust: [0.0; 3],
            energy_wh: 0.0,
            power_w: 0.0,
            gnss_bias: [0.0; 2],
            accel_bias: [0.0; 3],
            gyro_bias: [0.0; 2],
            baro_bias: 0.0,
            vio_dir: [s, c],
            vio_err: [0.0; 3],
            stuck_baro: pos[2],
            stuck_mag: 0.0,
            stuck_imu: [0.0, 0.0, G],
            horizon: sky::horizon(&world, pos),
            shadowed: false,
            link_bad: false,
            last_heartbeat_s: 0.0,
            world,
        };
        state.shadowed = state.ray_blocked();
        state
    }

    pub fn t_s(&self) -> f64 {
        self.tick as f64 * DT_S
    }

    /// True position (not observable by the onboard runtime).
    pub fn pos_m(&self) -> [f64; 3] {
        self.pos
    }

    pub fn vel_mps(&self) -> [f64; 3] {
        self.vel
    }

    pub fn energy_used_wh(&self) -> f64 {
        self.energy_wh
    }

    /// Assumed 4S pack: linear open-circuit curve 4.2 -> 3.5 V per cell, with sag
    /// proportional to power.
    pub fn battery_v(&self) -> f64 {
        let soc = (1.0 - self.energy_wh / self.world.battery.battery_wh).clamp(0.0, 1.0);
        let extra = self
            .fault(FaultKind::FasterSag)
            .map_or(0.0, |e| e.num("voltage_drop_v", 0.0));
        CELLS * (3.5 + 0.7 * soc) - 0.6 * self.power_w / self.world.battery.cruise_power_w - extra
    }

    pub(crate) fn faults(&self) -> impl Iterator<Item = &FaultEvent> {
        let t = self.t_s();
        self.world
            .faults
            .iter()
            .filter(move |e| e.drone_id == self.world.drone_id && e.active(t))
    }

    pub(crate) fn fault(&self, kind: FaultKind) -> Option<&FaultEvent> {
        self.faults().find(|e| e.kind == kind)
    }

    fn ray_blocked(&self) -> bool {
        let range = self.pos[0].hypot(self.pos[1]);
        range > self.world.link.range_m
            || sky::blocked(&self.world, [0.0, 0.0, ANTENNA_M], self.pos)
    }

    /// Fraction of nominal collective thrust still usable without tumbling.
    /// ponytail: each motor is limited to its opposite's health (roll/pitch
    /// balance, yaw ignored). Right for one failed motor; conservative for more.
    /// Upgrade path: a real control-allocation solve.
    fn thrust_fraction(&self) -> f64 {
        let n = self.world.frame.motors();
        let mut health = vec![1.0_f64; n];
        for e in self.faults() {
            let motor = e.params["motor"].as_u64().map(|m| m as usize);
            let scale = match e.kind {
                FaultKind::MotorOut => 0.0,
                FaultKind::PartialThrust => e.num("scale", 0.7).clamp(0.0, 1.0),
                _ => continue,
            };
            for (i, h) in health.iter_mut().enumerate() {
                if motor.is_none_or(|m| m == i) {
                    *h = h.min(scale);
                }
            }
        }
        (0..n)
            .map(|i| health[i].min(health[(i + n / 2) % n]))
            .sum::<f64>()
            / n as f64
    }
}

/// Advance one `DT_S`.
pub fn step(s: &State, inputs: &Inputs, rng: &mut Rng) -> State {
    let mut x = s.clone();
    let w = &s.world;
    let dt = DT_S;

    if w.wind.gust_sigma_mps > 0.0 {
        let a = (-dt / w.wind.gust_tau_s.max(dt)).exp();
        for g in &mut x.gust {
            *g = a * *g + w.wind.gust_sigma_mps * (1.0 - a * a).sqrt() * rng.normal();
        }
    }

    // Velocity PI controller with drag feed-forward -> thrust command.
    let on_ground = s.pos[2] <= w.ground_m(s.pos[0], s.pos[1]) + 1e-6;
    let idle = on_ground && inputs.vel_sp[2] <= 0.0;
    let empty = s.energy_wh >= w.battery.battery_wh;
    let mut cmd: [f64; 3] = std::array::from_fn(|k| {
        let err = inputs.vel_sp[k] - s.vel[k];
        x.integral[k] = if idle {
            0.0
        } else {
            (s.integral[k] + KI_VEL * err * dt).clamp(-I_LIMIT, I_LIMIT)
        };
        KP_VEL * err + x.integral[k] + DRAG_PER_S * inputs.vel_sp[k]
    });
    // Vertical has priority; the horizontal part gets the tilt and thrust left.
    let t_max = if idle || empty {
        0.0
    } else {
        G * THRUST_TO_WEIGHT * s.thrust_fraction()
    };
    cmd[2] = (cmd[2] + G).clamp(0.0, t_max);
    let h = cmd[0].hypot(cmd[1]);
    let h_max =
        (cmd[2] * MAX_TILT_DEG.to_radians().tan()).min((t_max.powi(2) - cmd[2].powi(2)).sqrt());
    if h > h_max {
        cmd[0] *= h_max / h;
        cmd[1] *= h_max / h;
    }

    // First-order attitude (horizontal) and thrust (vertical) response.
    let alpha = [TAU_ATTITUDE_S, TAU_ATTITUDE_S, TAU_THRUST_S].map(|tau| 1.0 - (-dt / tau).exp());
    for ((t, c), a) in x.thrust.iter_mut().zip(cmd).zip(alpha) {
        *t += (c - *t) * a;
    }
    if t_max == 0.0 {
        x.thrust = [0.0; 3];
    }
    let tilt = |t: [f64; 3], k: usize| t[k].atan2(t[2].max(1.0));
    x.tilt_rate = std::array::from_fn(|k| (tilt(x.thrust, k) - tilt(s.thrust, k)) / dt);

    let shift = s.fault(FaultKind::PayloadShift).map_or([0.0; 2], |e| {
        [e.num("accel_e_mps2", 0.0), e.num("accel_n_mps2", 0.0)]
    });
    let wind: [f64; 3] = std::array::from_fn(|k| w.wind.mean_mps[k] + x.gust[k]);
    for k in 0..3 {
        let extra = if k == 2 { -G } else { shift[k] };
        x.accel[k] = x.thrust[k] + extra - DRAG_PER_S * (s.vel[k] - wind[k]);
        x.vel[k] += x.accel[k] * dt;
        x.pos[k] += x.vel[k] * dt;
    }
    let ground = w.ground_m(x.pos[0], x.pos[1]);
    if x.pos[2] <= ground {
        // ponytail: no crash or bounce model; touching ground stops the vehicle.
        x.pos[2] = ground;
        x.vel = [0.0; 3];
        x.accel = [0.0; 3];
    }

    // Momentum theory: power scales with thrust^1.5; hover = the model's cruise power.
    let scale = s
        .fault(FaultKind::FasterSag)
        .map_or(1.0, |e| e.num("power_scale", 1.3));
    let thrust = x.thrust.iter().map(|t| t * t).sum::<f64>().sqrt();
    x.power_w = w.battery.cruise_power_w * (thrust / G).powf(1.5) * scale;
    x.energy_wh += x.power_w * dt / 3600.0;

    // Sensor memory.
    let n = &w.noise;
    let walk = |b: &mut f64, rate: f64, rng: &mut Rng| {
        if rate > 0.0 {
            *b += rate * dt.sqrt() * rng.normal();
        }
    };
    for b in &mut x.gnss_bias {
        walk(b, n.gnss_bias_walk_m, rng);
    }
    for b in &mut x.accel_bias {
        walk(b, n.accel_bias_walk, rng);
    }
    for b in &mut x.gyro_bias {
        walk(b, n.gyro_bias_walk, rng);
    }
    walk(&mut x.baro_bias, n.baro_bias_walk_m, rng);
    let flown = (0..3)
        .map(|k| (x.pos[k] - s.pos[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    for k in 0..2 {
        x.vio_err[k] += n.vio_drift_frac * flown * x.vio_dir[k];
    }

    x.tick += 1;
    // Stuck sensors hold the last value before the fault began.
    if x.fault(FaultKind::Baro).is_none() {
        x.stuck_baro = x.pos[2] + x.baro_bias;
    }
    if x.fault(FaultKind::Imu).is_none() {
        x.stuck_imu = [x.accel[0], x.accel[1], x.accel[2] + G];
    }
    if x.fault(FaultKind::Compass).is_none() {
        x.stuck_mag = 0.0;
    }

    if x.tick.is_multiple_of(SLOW_TICKS) {
        // ponytail: skyline recomputed at 1 Hz from the current position instead
        // of a precomputed map; upgrade path: cache profiles on a site grid.
        x.horizon = sky::horizon(w, x.pos);
        x.shadowed = x.ray_blocked();
        heartbeat(&mut x, rng);
    }
    x
}

/// One 1 Hz ground-station heartbeat through the link model.
/// ponytail: latency only ages the heartbeat; frames, jitter and CRC live in
/// `comms::Channel`, which the harness (WAVE-15) uses for messages.
fn heartbeat(x: &mut State, rng: &mut Rng) {
    let mut p = x.world.link;
    let mut off = false;
    let mut delay_ms = p.latency_ms;
    for e in x.faults() {
        match e.kind {
            FaultKind::LinkLoss => off = true,
            FaultKind::BurstLoss => {
                p.p_gb = e.num("p_gb", 0.2);
                p.p_bg = e.num("p_bg", 0.2);
                p.loss_bad = e.num("loss_bad", 1.0);
            }
            FaultKind::Latency => delay_ms += e.num("latency_ms", 500.0),
            FaultKind::Corruption => p.ber = e.num("ber", 1e-3),
            _ => {}
        }
    }
    let mut bad = x.link_bad;
    let lost = p.lose(&mut bad, x.shadowed, rng);
    x.link_bad = bad;
    // Assumption: a 32-byte heartbeat frame; any bit error fails its CRC.
    let corrupted = rng.chance(1.0 - (1.0 - p.ber).powi(256));
    if !(off || lost || corrupted) {
        x.last_heartbeat_s = x.last_heartbeat_s.max(x.t_s() - delay_ms / 1000.0);
    }
}
