//! TIER A SIM closed loop (WAVE-15 T15.1): `droneos-sim` wired to
//! `droneos-onboard`, or to a model of two PX4 default failsafes. Simulation only.
//!
//! Breaches are judged on the simulator's true state, never on the estimate.
//!
//! Harness assumptions, none measured:
//! - A run starts airborne above home at the first waypoint's height; take-off
//!   is not modelled.
//! - Motor and thrust health reach the runtime exactly and at once (stands in
//!   for ESC telemetry).
//! - The autopilot holds height on the altimeter and position on the estimate;
//!   the sim's velocity loop knows its true velocity.
//! - The ground sends only the sim's 1 Hz heartbeat (loss, latency and
//!   corruption from the sim's link model). No single-drone neighbours.

mod autopilot;
pub mod policy_arm;
pub mod replay;
pub mod sweep;

pub use droneos_sim::Wind;
pub use sweep::{Job, ci_jobs, preset_scenarios, preset_schedules, sweep};

use autopilot::Autopilot;
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{Enu, LatLon, haversine_m, point_in_ring, ring_xy};
use droneos_engine::mission_v2::{Action, EngineWaypoint};
use droneos_engine::terrain::Terrain;
use droneos_onboard::executive::Rung;
use droneos_onboard::guard::{Guard, GuardInput, Motion};
use droneos_onboard::replanner::{Request, Segment, check_route};
use droneos_onboard::runtime::{Onboard, Output};
use droneos_onboard::{Airframe, Command, GnssFix, SensorFrame};
use droneos_sim::faults::{FaultKind, FaultSchedule};
use droneos_sim::rng::Rng;
use droneos_sim::{Frame, Inputs, Measurements, State, World, sense, step};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Sim ticks per control tick: the runtime runs at 10 Hz.
const SIM_PER_CONTROL: usize = 5;
/// Control ticks per `Env::step`: one decision per second.
const CONTROL_PER_STEP: usize = 10;
/// Coverage: true position this close to a waypoint, horizontally and vertically.
const REACH_M: f64 = 5.0;
/// Height above ground below which the vehicle counts as on the ground.
const AIRBORNE_M: f64 = 0.05;
/// A touchdown this close to home or a landing site counts as there.
const SITE_M: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AirframeKind {
    Quad,
    Hex,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waypoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_agl_m: f64,
}

fn default_dl_loss_s() -> f64 {
    10.0
}

/// One drone, one site, one approved route and envelope.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub home: LatLon,
    pub terrain: Terrain,
    pub envelope: Envelope,
    pub airframe: AirframeKind,
    pub battery_wh: f64,
    pub cruise_power_w: f64,
    pub speed_mps: f64,
    /// One segment per waypoint, named by its id.
    pub route: Vec<Waypoint>,
    pub t_max_s: f64,
    /// PX4 `COM_DL_LOSS_T`. Assumption: 10 s; the v1.18 default is UNVERIFIED.
    #[serde(default = "default_dl_loss_s")]
    pub com_dl_loss_t_s: f64,
    /// Used by `SimEnv`; the sweep passes schedules separately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faults: Option<FaultSchedule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    Onboard,
    /// Emulation of `NAV_DLL_ACT`=RTH and descend-on-position-loss, not PX4.
    Px4Default,
}

/// Faster wind than this is refused.
const MAX_WIND_MPS: f64 = 60.0;

/// Opt-in behaviour (WAVE-21). The default is none of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extras {
    /// Replaces the sim's assumed wind. The autopilot is told the mean and
    /// keeps its speed through the air at or below the scenario's cruise speed.
    /// The onboard program and the guard know nothing of it.
    pub wind: Option<Wind>,
    /// Onboard: hold the commanded height on the way home. Autopilot: slow down
    /// on steep ground.
    pub mountain: bool,
    /// Start on the ground at home instead of airborne at the first height.
    pub start_on_ground: bool,
}

/// Names of `Rung`, in its order.
const RUNGS: [&str; 7] = [
    "continue",
    "continue_degraded",
    "skip_segment",
    "hold_for_link",
    "rth",
    "land_site",
    "land_now",
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BreachDetail {
    /// `fence` | `no_fly` | `agl_low` | `agl_high` | `battery`.
    pub kind: &'static str,
    /// Start of the breach.
    pub t_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RunRecord {
    pub label: &'static str,
    pub scenario_id: String,
    pub schedule_id: String,
    pub seed: u64,
    pub arm: Arm,
    pub engine_version: &'static str,
    pub interface_version: &'static str,
    /// Fraction of route waypoints the true position passed.
    #[serde(rename = "P")]
    pub p: f64,
    /// Number of breach episodes.
    pub breaches: usize,
    pub breach_details: Vec<BreachDetail>,
    /// `landed_home` | `landed_site` | `landed_elsewhere` | `airborne`.
    pub end: &'static str,
    pub t_end_s: f64,
    pub battery_pct_left: f64,
    pub max_rung: &'static str,
}

#[derive(Clone, Debug)]
pub struct StepOut {
    /// `[east, north, agl, sigma, battery_pct, link_age_s, coverage, rung]`;
    /// position and sigma are the runtime's estimate, not the truth.
    pub obs: [f32; OBS_LEN],
    /// Coverage gained in this step.
    pub reward: f64,
    pub done: bool,
    /// A proposal was given and passed validator and guard.
    pub accepted: bool,
}

pub const OBS_LEN: usize = 8;

pub struct Env {
    scn: Scenario,
    schedule: FaultSchedule,
    seed: u64,
    arm: Arm,
    state: State,
    rng: Rng,
    onboard: Onboard,
    /// Separate guard for external waypoint proposals.
    proposal_guard: Guard,
    autopilot: Autopilot,
    world: Arc<World>,
    enu: Enu,
    last_vio: Option<[f64; 3]>,
    reached: Vec<bool>,
    /// The same test on what the drone itself knows.
    believed: Vec<bool>,
    breaching: [bool; 5],
    breaches: Vec<BreachDetail>,
    last: Option<Output>,
    max_rung: Rung,
    /// Last altimeter and heartbeat readings, for observations.
    agl_read: f64,
    link_age_s: f64,
    end: Option<&'static str>,
    /// True positions of the last `step`, one per sim tick, with "airborne".
    trace: Vec<([f64; 3], bool)>,
    /// Estimated position and altimeter of the last `step`, one per control tick.
    estimates: Vec<([f64; 2], f64)>,
    /// Horizontal point of a take-off still below the band.
    taking_off: Option<[f64; 2]>,
    /// Has left the ground at least once.
    flown: bool,
    /// Requested landing site.
    landing: Option<LatLon>,
    /// Where the descent under way began, east and north.
    descent_from: Option<[f64; 2]>,
}

/// What the drone knows about itself, plus its mission waypoint.
#[derive(Clone, Copy, Debug)]
pub struct Telemetry {
    pub position: LatLon,
    pub agl_m: f64,
    pub sigma_m: f64,
    pub battery_pct: f64,
    pub link_age_s: f64,
    /// `None` while holding, returning or landing: no proposal can apply.
    pub target: Option<LatLon>,
}

const KINDS: [&str; 5] = ["fence", "no_fly", "agl_low", "agl_high", "battery"];

impl Env {
    pub fn new(
        scn: &Scenario,
        schedule: &FaultSchedule,
        seed: u64,
        arm: Arm,
    ) -> Result<Self, String> {
        Self::with_extras(scn, schedule, seed, arm, Extras::default())
    }

    pub fn with_extras(
        scn: &Scenario,
        schedule: &FaultSchedule,
        seed: u64,
        arm: Arm,
        extras: Extras,
    ) -> Result<Self, String> {
        if let Some(w) = extras.wind {
            let [e, n, u] = w.mean_mps;
            let finite = [e, n, u, w.gust_sigma_mps, w.gust_tau_s]
                .iter()
                .all(|v| v.is_finite());
            let speed = e.hypot(n).hypot(u);
            if !(finite && speed <= MAX_WIND_MPS && w.gust_sigma_mps >= 0.0 && w.gust_tau_s >= 0.0)
            {
                return Err("wind must be finite, at most 60 m/s, spread not negative".into());
            }
        }
        if arm == Arm::Px4Default && (extras.mountain || extras.start_on_ground) {
            return Err("the px4_default arm takes wind only".into());
        }
        for e in &schedule.events {
            e.check()?;
            if e.drone_id != "d1" {
                return Err(format!("single drone is \"d1\", not {:?}", e.drone_id));
            }
        }
        let first = scn.route.first().ok_or("route is empty")?;
        let positive = [
            scn.battery_wh,
            scn.cruise_power_w,
            scn.speed_mps,
            scn.t_max_s,
        ];
        if !positive.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("battery, power, speed and t_max must be positive".into());
        }
        let airframe = Airframe {
            battery_wh: scn.battery_wh,
            cruise_power_w: scn.cruise_power_w,
            speed_mps: scn.speed_mps,
            motors: match scn.airframe {
                AirframeKind::Quad => 4,
                AirframeKind::Hex => 6,
            },
        };
        let mut world = World::noisy(scn.home, scn.terrain.clone());
        world.frame = match scn.airframe {
            AirframeKind::Quad => Frame::Quad,
            AirframeKind::Hex => Frame::Hex,
        };
        world.battery.battery_wh = scn.battery_wh;
        world.battery.cruise_power_w = scn.cruise_power_w;
        world.faults = schedule.events.clone();
        if let Some(wind) = extras.wind {
            world.wind = wind;
        }
        let world = Arc::new(world);
        let mut rng = Rng::new(seed);
        let start_m = if extras.start_on_ground {
            0.0
        } else {
            first.alt_agl_m
        };
        let state = State::new(world.clone(), [0.0, 0.0, start_m], &mut rng);

        let mut onboard = Onboard::new(
            scn.envelope.clone(),
            scn.home,
            scn.terrain.clone(),
            airframe,
            segments(scn, &scn.route),
        )?
        .with_mountain(extras.mountain);
        if extras.start_on_ground {
            onboard = onboard.start_on_ground();
        }
        Ok(Self {
            proposal_guard: Guard::new(
                scn.envelope.clone(),
                scn.home,
                airframe.pct_per_m(),
                airframe.pct_per_s(),
            ),
            autopilot: Autopilot::new(scn, &extras),
            enu: Enu::new(scn.home),
            reached: vec![false; scn.route.len()],
            believed: vec![false; scn.route.len()],
            scn: scn.clone(),
            schedule: schedule.clone(),
            seed,
            arm,
            state,
            rng,
            onboard,
            world,
            last_vio: None,
            breaching: [false; 5],
            breaches: Vec::new(),
            last: None,
            max_rung: Rung::Continue,
            agl_read: start_m,
            taking_off: extras.start_on_ground.then_some([0.0; 2]),
            flown: !extras.start_on_ground,
            landing: None,
            descent_from: None,
            link_age_s: 0.0,
            end: None,
            trace: Vec::new(),
            estimates: Vec::new(),
        })
    }

    /// Ask the onboard program to land at an approved site once the route is
    /// flown. The run then goes on after that touchdown.
    pub fn request_landing(&mut self, site: LatLon) -> Result<(), String> {
        self.onboard.request_landing(site)?;
        self.landing = Some(site);
        self.autopilot.opt_in();
        Ok(())
    }

    /// Down at the requested site, as far as the onboard program knows.
    pub fn landed(&self) -> bool {
        self.onboard.landed()
    }

    /// Fly `route` from that site. Coverage still counts the scenario's route.
    pub fn take_off_again(&mut self, route: &[Waypoint]) -> Result<(), String> {
        self.onboard.take_off_again(segments(&self.scn, route))?;
        self.autopilot.take_off();
        self.landing = None;
        let p = self.state.pos_m();
        self.taking_off = Some([p[0], p[1]]);
        self.flown = false;
        Ok(())
    }

    /// Which route waypoints the true position has passed.
    pub fn reached(&self) -> &[bool] {
        &self.reached
    }

    /// Which route waypoints the drone believes it passed: estimated position
    /// and altimeter. All `false` for the `px4_default` arm, which keeps no
    /// estimate here.
    pub fn believed(&self) -> &[bool] {
        &self.believed
    }

    /// True positions (ENU metres about `home`, up above home ground) during the
    /// last `step`. Evaluation only; the onboard runtime never sees them.
    pub fn trace(&self) -> &[([f64; 3], bool)] {
        &self.trace
    }

    pub fn done(&self) -> bool {
        self.end.is_some()
    }

    pub fn telemetry(&self) -> Telemetry {
        let target = match self.last {
            Some(o) if o.rung >= Rung::HoldForLink => None,
            Some(Output {
                command: Command::Setpoint { to, .. },
                ..
            }) => Some(to),
            Some(_) => None,
            None => self.scn.route.first().map(|w| LatLon::new(w.lat, w.lon)),
        };
        Telemetry {
            position: self.last.map_or(self.scn.home, |o| o.position),
            agl_m: self.agl_read,
            sigma_m: self.last.map_or(0.0, |o| o.sigma_m),
            battery_pct: self.battery_pct(),
            link_age_s: self.link_age_s,
            target,
        }
    }

    /// Whether the last `step` passed within reach of this point: in truth
    /// (scoring), and as far as the drone itself knows.
    pub fn passed(&self, at: LatLon, agl_m: f64) -> (bool, bool) {
        let to = self.enu.to_xy(at);
        let near = |x: f64, y: f64, agl: f64| {
            (x - to[0]).hypot(y - to[1]) <= REACH_M && (agl - agl_m).abs() <= REACH_M
        };
        (
            self.trace
                .iter()
                .any(|&(p, _)| near(p[0], p[1], p[2] - self.world.ground_m(p[0], p[1]))),
            self.estimates.iter().any(|&(p, agl)| near(p[0], p[1], agl)),
        )
    }

    fn coverage(&self) -> f64 {
        self.reached.iter().filter(|r| **r).count() as f64 / self.reached.len() as f64
    }

    fn battery_pct(&self) -> f64 {
        (1.0 - self.state.energy_used_wh() / self.scn.battery_wh).max(0.0) * 100.0
    }

    fn true_agl(&self) -> f64 {
        let p = self.state.pos_m();
        p[2] - self.world.ground_m(p[0], p[1])
    }

    /// Sim measurements to the runtime's frame.
    fn frame(&mut self, m: &Measurements) -> SensorFrame {
        let vio_delta_m = m.vio_pos_m.map(|p| {
            let last = self.last_vio.unwrap_or(p);
            [p[0] - last[0], p[1] - last[1]]
        });
        self.last_vio = m.vio_pos_m;
        let (mut motors_out, mut thrust_frac) = (0_u8, 1.0_f64);
        let t = self.state.t_s();
        for e in self.schedule.events.iter().filter(|e| e.active(t)) {
            match e.kind {
                FaultKind::MotorOut => motors_out += 1,
                FaultKind::PartialThrust => {
                    thrust_frac = thrust_frac.min(e.params["scale"].as_f64().unwrap_or(0.7));
                }
                _ => {}
            }
        }
        SensorFrame {
            t_s: t,
            gnss: m.gnss.map(|g| GnssFix {
                pos: g.pos,
                accuracy_m: g.sigma_m,
            }),
            accel_enu_mps2: m
                .imu
                .map_or([0.0; 3], |i| [i.accel[0], i.accel[1], i.accel[2] - 9.80665]),
            // a silent barometer is NaN, which the runtime treats as missing
            baro_amsl_m: m
                .baro_m
                .map_or(f64::NAN, |b| b + self.scn.terrain.elevation(self.scn.home)),
            mag_heading_deg: m.mag_rad.map(f64::to_degrees),
            agl_m: m.agl_m,
            vio_delta_m,
            neighbours: Vec::new(),
            link_age_s: m.heartbeat_age_s,
            battery_pct: m.battery_wh_left / self.scn.battery_wh * 100.0,
            motors_out,
            thrust_frac,
        }
    }

    /// Replace a mission setpoint with a proposal that passes validator and
    /// guard. Contingency commands are never replaced.
    fn propose(&mut self, out: &Output, f: &SensorFrame, p: [f64; 3]) -> Option<Command> {
        if !matches!(out.command, Command::Setpoint { .. })
            || out.rung >= Rung::HoldForLink
            || self.taking_off.is_some()
        {
            return None;
        }
        let to = self.enu.to_ll([p[0], p[1]]);
        let agl_m = p[2];
        let [lo, hi] = self.scn.envelope.agl_band_m;
        if !(to.lat.is_finite() && to.lon.is_finite() && (lo..=hi).contains(&agl_m)) {
            return None;
        }
        let terrain = &self.scn.terrain;
        let home_ground = terrain.elevation(self.scn.home);
        let amsl = terrain.elevation(to) + agl_m;
        let wp = EngineWaypoint {
            id: "proposal".into(),
            lat: to.lat,
            lon: to.lon,
            alt_amsl_m: amsl,
            alt_agl_m: agl_m,
            alt_rel_home_m: amsl - home_ground,
            action: Action::None,
            gimbal: None,
            hold_s: None,
            yaw_deg: None,
        };
        let request = Request {
            envelope: &self.scn.envelope,
            terrain,
            home: self.scn.home,
            airframe: Airframe {
                battery_wh: self.scn.battery_wh,
                cruise_power_w: self.scn.cruise_power_w,
                speed_mps: self.scn.speed_mps,
                motors: 4,
            },
            from: out.position,
            from_alt_rel_m: terrain.elevation(out.position) + f.agl_m.unwrap_or(agl_m)
                - home_ground,
            battery_pct: f.battery_pct,
            max_flight_s: None,
        };
        check_route(&request, &[wp]).ok()?;
        let motion = Motion {
            pos: out.position,
            vel_mps: out.velocity_mps,
            sigma_m: out.sigma_m,
            speed_mps: self.scn.speed_mps,
        };
        // where the drone may be sent once the proposal is dropped
        let mut resume: Vec<LatLon> = self
            .scn
            .route
            .iter()
            .map(|w| LatLon::new(w.lat, w.lon))
            .collect();
        if let Command::Setpoint { to, .. } = out.command {
            resume.push(to);
        }
        if !self
            .proposal_guard
            .proposal_clear(&motion, to, agl_m, terrain, &resume)
        {
            return None;
        }
        let proposed = Command::Setpoint { to, agl_m };
        let checked = self.proposal_guard.check(
            &GuardInput {
                pos: out.position,
                agl_m: f.agl_m.unwrap_or(agl_m),
                sigma_m: out.sigma_m,
                battery_pct: f.battery_pct,
                link_age_s: f.link_age_s,
                unflyable: false,
            },
            proposed,
        );
        (checked == proposed).then_some(checked)
    }

    /// One 0.1 s control tick plus the sim steps under it.
    fn control(&mut self, proposal: Option<[f64; 3]>, accepted: &mut bool) {
        let m = sense(&self.state, &mut self.rng);
        let f = self.frame(&m);
        self.agl_read = m.agl_m.unwrap_or(self.agl_read);
        self.link_age_s = f.link_age_s;
        let vel_sp = match self.arm {
            Arm::Onboard => {
                let out = self.onboard.step(&f);
                let mut command = out.command;
                if let Some(c) = proposal.and_then(|p| self.propose(&out, &f, p)) {
                    command = c;
                    *accepted = true;
                }
                let v = self.autopilot.follow(command, out.position, &m);
                let at = self.enu.to_xy(out.position);
                for (w, believed) in self.scn.route.iter().zip(&mut self.believed) {
                    let to = self.enu.to_xy(LatLon::new(w.lat, w.lon));
                    *believed |= (at[0] - to[0]).hypot(at[1] - to[1]) <= REACH_M
                        && (self.agl_read - w.alt_agl_m).abs() <= REACH_M;
                }
                self.estimates.push((at, self.agl_read));
                self.max_rung = self.max_rung.max(out.rung);
                self.last = Some(out);
                v
            }
            Arm::Px4Default => self.autopilot.px4_default(&m, f.t_s),
        };
        for _ in 0..SIM_PER_CONTROL {
            self.state = step(&self.state, &Inputs { vel_sp }, &mut self.rng);
            self.judge();
            if self.end.is_some() {
                break;
            }
        }
    }

    /// Coverage, breaches and the end of the run, all from the true state.
    fn judge(&mut self) {
        let pos = self.state.pos_m();
        let ll = self.enu.to_ll([pos[0], pos[1]]);
        let agl = self.true_agl();
        let airborne = agl > AIRBORNE_M;
        self.trace.push((pos, airborne));
        let descending = self.autopilot.descending();
        if !descending {
            self.descent_from = None;
        } else if self.descent_from.is_none() {
            self.descent_from = Some([pos[0], pos[1]]);
        }
        for (w, reached) in self.scn.route.iter().zip(&mut self.reached) {
            let at = self.enu.to_xy(LatLon::new(w.lat, w.lon));
            *reached |= (pos[0] - at[0]).hypot(pos[1] - at[1]) <= REACH_M
                && (agl - w.alt_agl_m).abs() <= REACH_M;
        }
        let env = &self.scn.envelope;
        let [lo, hi] = env.agl_band_m;
        // a take-off climbs out of the ground: excused while straight up
        if agl >= lo {
            self.taking_off = None;
        }
        let climbing_out = self
            .taking_off
            .is_some_and(|at| (pos[0] - at[0]).hypot(pos[1] - at[1]) <= SITE_M);
        self.flown |= airborne;
        // Low is allowed for a descent. In an opted-in run only at home, at an
        // approved site, or within `SITE_M` of where it began; a descent that
        // wanders off is a breach. Other runs are judged as before.
        let near = |p: LatLon| haversine_m(ll, p) <= SITE_M;
        let strict = self.autopilot.opted_in();
        let landing = self.descent_from.is_some_and(|from| {
            !strict
                || (pos[0] - from[0]).hypot(pos[1] - from[1]) <= SITE_M
                || near(self.scn.home)
                || env.landing_sites.iter().any(|&s| near(s))
        });
        let now = [
            !point_in_ring(ll.xy(), &ring_xy(&env.hard_fence)),
            env.no_fly
                .iter()
                .any(|z| point_in_ring(ll.xy(), &ring_xy(&z.ring))),
            // below the band is allowed only for a landing or a take-off
            !landing && !climbing_out && agl < lo,
            agl > hi,
            airborne && self.state.energy_used_wh() >= self.scn.battery_wh,
        ];
        for (k, (&is, was)) in now.iter().zip(&mut self.breaching).enumerate() {
            if is && !*was {
                self.breaches.push(BreachDetail {
                    kind: KINDS[k],
                    t_s: self.state.t_s(),
                });
            }
            *was = is;
        }
        // on the ground with more to come: not yet off, or waiting at the site
        let climbing = self
            .last
            .is_some_and(|o| matches!(o.command, Command::Setpoint { .. }));
        let waiting = (!self.flown && (self.max_rung < Rung::Rth || climbing)
            || self.max_rung < Rung::Rth && self.landing.is_some_and(near))
            && self.state.t_s() < self.scn.t_max_s;
        if !airborne && !waiting {
            self.end = Some(if near(self.scn.home) {
                "landed_home"
            } else if env.landing_sites.iter().any(|&s| near(s)) {
                "landed_site"
            } else {
                "landed_elsewhere"
            });
        } else if self.state.t_s() >= self.scn.t_max_s {
            self.end = Some("airborne");
        }
    }

    fn obs(&self) -> [f32; OBS_LEN] {
        let (position, sigma, rung) = self.last.map_or((self.scn.home, 0.0, Rung::Continue), |o| {
            (o.position, o.sigma_m, o.rung)
        });
        let xy = self.enu.to_xy(position);
        let agl = self.agl_read;
        [
            xy[0],
            xy[1],
            agl,
            sigma,
            self.battery_pct(),
            self.link_age_s,
            self.coverage(),
            f64::from(rung as u8),
        ]
        .map(|v| v as f32)
    }

    /// Advance one second, or to the end of the run. `proposal` is
    /// `[east_m, north_m, agl_m]`; only the onboard arm can take it.
    pub fn step(&mut self, proposal: Option<[f64; 3]>) -> StepOut {
        let before = self.coverage();
        let mut accepted = false;
        self.trace.clear();
        self.estimates.clear();
        for _ in 0..CONTROL_PER_STEP {
            if self.end.is_some() {
                break;
            }
            self.control(proposal, &mut accepted);
        }
        StepOut {
            obs: self.obs(),
            reward: self.coverage() - before,
            done: self.done(),
            accepted,
        }
    }

    pub fn observe(&self) -> [f32; OBS_LEN] {
        self.obs()
    }

    pub fn record(&self) -> RunRecord {
        RunRecord {
            label: droneos_sim::LABEL,
            scenario_id: self.scn.id.clone(),
            schedule_id: self.schedule.id.clone(),
            seed: self.seed,
            arm: self.arm,
            engine_version: droneos_engine::ENGINE_VERSION,
            interface_version: droneos_metrics::INTERFACE_VERSION,
            p: self.coverage(),
            breaches: self.breaches.len(),
            breach_details: self.breaches.clone(),
            end: self.end.unwrap_or("airborne"),
            t_end_s: self.state.t_s(),
            battery_pct_left: self.battery_pct(),
            max_rung: RUNGS[self.max_rung as usize],
        }
    }
}

/// One segment per waypoint, named by its id.
fn segments(scn: &Scenario, route: &[Waypoint]) -> Vec<Segment> {
    let home_ground = scn.terrain.elevation(scn.home);
    route
        .iter()
        .map(|w| {
            let amsl = scn.terrain.elevation(LatLon::new(w.lat, w.lon)) + w.alt_agl_m;
            Segment {
                id: w.id.clone(),
                waypoints: vec![EngineWaypoint {
                    id: w.id.clone(),
                    lat: w.lat,
                    lon: w.lon,
                    alt_amsl_m: amsl,
                    alt_agl_m: w.alt_agl_m,
                    alt_rel_home_m: amsl - home_ground,
                    action: Action::Photo,
                    gimbal: None,
                    hold_s: None,
                    yaw_deg: None,
                }],
            }
        })
        .collect()
}

/// A whole run with no proposals.
pub fn run(
    scn: &Scenario,
    schedule: &FaultSchedule,
    seed: u64,
    arm: Arm,
) -> Result<RunRecord, String> {
    let mut env = Env::new(scn, schedule, seed, arm)?;
    while !env.done() {
        env.step(None);
    }
    Ok(env.record())
}
