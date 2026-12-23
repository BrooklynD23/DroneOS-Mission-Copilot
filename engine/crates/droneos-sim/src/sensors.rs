//! Sensor models. `sense` only adds white noise; anything with memory (bias
//! walks, VIO drift, stuck values, heartbeat) evolves in `step`.

use crate::faults::{FaultEvent, FaultKind};
use crate::rng::Rng;
use crate::{G, State, sky};
use droneos_engine::geo::LatLon;
use serde::{Deserialize, Serialize};

/// Noise levels. Every value is an assumption (typical order of magnitude for
/// small multirotor sensors), not measured or fitted; WAVE-17 fits them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Noise {
    /// Open-sky horizontal GNSS 1 sigma.
    pub gnss_sigma_m: f64,
    pub gnss_bias_walk_m: f64,
    /// sigma multiplier is `1 + gain * masked sky fraction`.
    pub gnss_mask_gain: f64,
    pub accel_sigma: f64,
    pub accel_bias_walk: f64,
    pub gyro_sigma: f64,
    pub gyro_bias_walk: f64,
    pub baro_sigma_m: f64,
    pub baro_bias_walk_m: f64,
    pub mag_sigma_rad: f64,
    pub altimeter_sigma_m: f64,
    pub altimeter_max_m: f64,
    /// VIO drift per metre flown (PLAN-12 §6 gives 1-3 % as the model range).
    pub vio_drift_frac: f64,
    pub vio_sigma_m: f64,
    pub uwb_sigma_m: f64,
    pub uwb_range_m: f64,
}

impl Noise {
    pub const ZERO: Self = Self {
        gnss_sigma_m: 0.0,
        gnss_bias_walk_m: 0.0,
        gnss_mask_gain: 0.0,
        accel_sigma: 0.0,
        accel_bias_walk: 0.0,
        gyro_sigma: 0.0,
        gyro_bias_walk: 0.0,
        baro_sigma_m: 0.0,
        baro_bias_walk_m: 0.0,
        mag_sigma_rad: 0.0,
        altimeter_sigma_m: 0.0,
        altimeter_max_m: 150.0,
        vio_drift_frac: 0.0,
        vio_sigma_m: 0.0,
        uwb_sigma_m: 0.0,
        uwb_range_m: 300.0,
    };
    pub const NOMINAL: Self = Self {
        gnss_sigma_m: 1.5,
        gnss_bias_walk_m: 0.05,
        gnss_mask_gain: 4.0,
        accel_sigma: 0.1,
        accel_bias_walk: 0.002,
        gyro_sigma: 0.005,
        gyro_bias_walk: 0.0002,
        baro_sigma_m: 0.3,
        baro_bias_walk_m: 0.02,
        mag_sigma_rad: 0.03,
        altimeter_sigma_m: 0.1,
        vio_drift_frac: 0.02,
        vio_sigma_m: 0.05,
        uwb_sigma_m: 0.2,
        ..Self::ZERO
    };
}

/// Reported sigma never reads zero, so estimators can divide by it.
const SIGMA_FLOOR_M: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GnssFix {
    pub pos: LatLon,
    /// Metres above home ground.
    pub alt_m: f64,
    /// Receiver-reported horizontal 1 sigma. Spoofing does not raise it.
    pub sigma_m: f64,
    pub satellites: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imu {
    /// Specific force in the ENU frame (attitude taken as known), m/s^2.
    pub accel: [f64; 3],
    /// Tilt rates (about east, about north), rad/s.
    pub gyro: [f64; 2],
}

/// `None` = sensor has no output. Altitudes are metres above home ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurements {
    pub gnss: Option<GnssFix>,
    pub imu: Option<Imu>,
    pub baro_m: Option<f64>,
    /// Heading; the model holds true heading at 0.
    pub mag_rad: Option<f64>,
    /// Height above terrain or surface.
    pub agl_m: Option<f64>,
    /// Camera-VIO proxy position, local ENU metres.
    pub vio_pos_m: Option<[f64; 3]>,
    pub battery_v: f64,
    pub battery_wh_left: f64,
    /// Time since the last ground heartbeat arrived.
    pub heartbeat_age_s: f64,
}

/// Active sensor fault on one channel, applied to the clean reading.
fn faulted(s: &State, kind: FaultKind, value: f64, stuck: f64, rng: &mut Rng) -> Option<f64> {
    let Some(e) = s.fault(kind) else {
        return Some(value);
    };
    match e.params["mode"].as_str().unwrap_or("off") {
        "stuck" => Some(stuck),
        "drift" => Some(value + e.num("rate", 0.5) * (s.t_s() - e.t_s)),
        "garbage" => Some((rng.uniform() - 0.5) * 2_000.0),
        _ => None,
    }
}

pub fn sense(s: &State, rng: &mut Rng) -> Measurements {
    let w = &s.world;
    let n = &w.noise;
    let gnss = gnss(s, rng);

    let accel: [f64; 3] = std::array::from_fn(|k| {
        let vib = s
            .fault(FaultKind::PartialThrust)
            .map_or(0.0, |e| e.num("vibration_mps2", 0.0));
        s.accel[k]
            + if k == 2 { G } else { 0.0 }
            + s.accel_bias[k]
            + (n.accel_sigma + vib) * rng.normal()
    });
    let gyro: [f64; 2] =
        std::array::from_fn(|k| s.tilt_rate[k] + s.gyro_bias[k] + n.gyro_sigma * rng.normal());
    // One fault on the IMU acts on all accelerometer axes.
    let stuck = s.stuck_imu;
    let imu = faulted(s, FaultKind::Imu, accel[0], stuck[0], rng).map(|x| {
        let y = faulted(s, FaultKind::Imu, accel[1], stuck[1], rng).unwrap_or(accel[1]);
        let z = faulted(s, FaultKind::Imu, accel[2], stuck[2], rng).unwrap_or(accel[2]);
        Imu {
            accel: [x, y, z],
            gyro,
        }
    });

    let baro = s.pos[2] + s.baro_bias + n.baro_sigma_m * rng.normal();
    let baro_m = faulted(s, FaultKind::Baro, baro, s.stuck_baro, rng);
    let mag = n.mag_sigma_rad * rng.normal();
    let mag_rad = faulted(s, FaultKind::Compass, mag, s.stuck_mag, rng);
    let agl = s.pos[2] - w.ground_m(s.pos[0], s.pos[1]) + n.altimeter_sigma_m * rng.normal();
    let agl_m = (agl <= n.altimeter_max_m).then_some(agl);
    let vio_pos_m = s
        .fault(FaultKind::Camera)
        .is_none()
        .then(|| std::array::from_fn(|k| s.pos[k] + s.vio_err[k] + n.vio_sigma_m * rng.normal()));

    Measurements {
        gnss,
        imu,
        baro_m,
        mag_rad,
        agl_m,
        vio_pos_m,
        battery_v: s.battery_v(),
        battery_wh_left: (w.battery.battery_wh - s.energy_used_wh()).max(0.0),
        heartbeat_age_s: s.t_s() - s.last_heartbeat_s,
    }
}

fn gnss(s: &State, rng: &mut Rng) -> Option<GnssFix> {
    let n = &s.world.noise;
    let (satellites, masked) = sky::sky_view(&s.horizon);
    if satellites < 4 || s.fault(FaultKind::GnssLoss).is_some() {
        return None;
    }
    let mut sigma = n.gnss_sigma_m * (1.0 + n.gnss_mask_gain * masked);
    let mut offset = [s.gnss_bias[0], s.gnss_bias[1]];
    let t = s.t_s();
    let mut add = |e: &FaultEvent, east: &str, north: &str| {
        offset[0] += e.num(east, 0.0) * e.ramp(t);
        offset[1] += e.num(north, 0.0) * e.ramp(t);
    };
    if let Some(e) = s.fault(FaultKind::GnssDegraded) {
        add(e, "bias_e_m", "bias_n_m");
        sigma *= 1.0 + (e.num("sigma_scale", 3.0) - 1.0) * e.ramp(t);
    }
    if let Some(e) = s.fault(FaultKind::GnssSpoof) {
        add(e, "offset_e_m", "offset_n_m");
    }
    let east = s.pos[0] + offset[0] + sigma * rng.normal();
    let north = s.pos[1] + offset[1] + sigma * rng.normal();
    Some(GnssFix {
        pos: s.world.enu().to_ll([east, north]),
        // Assumption: vertical error is 1.5x horizontal.
        alt_m: s.pos[2] + 1.5 * sigma * rng.normal(),
        sigma_m: sigma.max(SIGMA_FLOOR_M),
        satellites,
    })
}

/// UWB range between two drones: `None` if out of range, blocked, or lost.
pub fn uwb_range(a: &State, b: &State, rng: &mut Rng) -> Option<f64> {
    let n = &a.world.noise;
    let d = (0..3)
        .map(|k| (a.pos[k] - b.pos[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    let lost = a.fault(FaultKind::D2dLoss).is_some() || b.fault(FaultKind::D2dLoss).is_some();
    if lost || d > n.uwb_range_m || sky::blocked(&a.world, a.pos, b.pos) {
        return None;
    }
    Some(d + n.uwb_sigma_m * rng.normal())
}
