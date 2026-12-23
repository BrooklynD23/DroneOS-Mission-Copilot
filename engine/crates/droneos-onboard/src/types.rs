//! Runtime I/O types. Deliberately independent of the simulator (WAVE-14).

use droneos_engine::geo::LatLon;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GnssFix {
    pub pos: LatLon,
    /// Reported 1 sigma.
    pub accuracy_m: f64,
}

/// Horizontal range to a neighbour that reports its own position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeighbourRange {
    pub pos: LatLon,
    pub range_m: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SensorFrame {
    pub t_s: f64,
    pub gnss: Option<GnssFix>,
    /// East, north, up with gravity removed.
    /// ponytail: attitude rotation is the autopilot's job; an attitude-aware EKF is the upgrade.
    pub accel_enu_mps2: [f64; 3],
    pub baro_amsl_m: f64,
    pub mag_heading_deg: Option<f64>,
    /// Altimeter height above ground.
    pub agl_m: Option<f64>,
    /// East, north displacement since the previous frame.
    pub vio_delta_m: Option<[f64; 2]>,
    pub neighbours: Vec<NeighbourRange>,
    /// Seconds since the last ground heartbeat.
    pub link_age_s: f64,
    pub battery_pct: f64,
    pub motors_out: u8,
    /// Available thrust, 1.0 = healthy.
    pub thrust_frac: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Setpoint {
        to: LatLon,
        agl_m: f64,
    },
    /// Hover where you are.
    Hold,
    Rth {
        to: LatLon,
        agl_m: f64,
    },
    /// `None`: descend where you are.
    Land {
        site: Option<LatLon>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Airframe {
    pub battery_wh: f64,
    pub cruise_power_w: f64,
    pub speed_mps: f64,
    pub motors: u8,
}

impl Airframe {
    pub fn pct_per_s(&self) -> f64 {
        self.cruise_power_w / 3600.0 / self.battery_wh * 100.0
    }
    pub fn pct_per_m(&self) -> f64 {
        self.pct_per_s() / self.speed_mps
    }
}
