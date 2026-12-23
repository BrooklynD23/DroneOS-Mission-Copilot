//! Fault schedule (`FaultEvent`, INTERFACE-01 §5; names from the PLAN-12 §3 table).
//! For testing detection and recovery inside this simulator only.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultGroup {
    Comms,
    Gnss,
    Actuator,
    Sensor,
    Power,
}

/// `params` keys (all optional unless said otherwise) are listed per kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaultKind {
    /// Ground link off.
    #[serde(rename = "link_loss")]
    LinkLoss,
    /// Gilbert-Elliott override: `p_gb`, `p_bg`, `loss_bad`.
    #[serde(rename = "burst_loss")]
    BurstLoss,
    /// `latency_ms`, `jitter_ms` added to the ground link.
    #[serde(rename = "latency")]
    Latency,
    /// `ber`: bit error rate.
    #[serde(rename = "corruption")]
    Corruption,
    /// Drone-to-drone ranging and messages lost.
    #[serde(rename = "d2d_loss")]
    D2dLoss,
    /// `sigma_scale`, `bias_e_m`, `bias_n_m`, `ramp_s`.
    #[serde(rename = "degraded")]
    GnssDegraded,
    #[serde(rename = "loss")]
    GnssLoss,
    /// `offset_e_m`, `offset_n_m`, `ramp_s` (0 = jump).
    #[serde(rename = "spoofing")]
    GnssSpoof,
    /// `scale` (0..1) on every motor, or on `motor` only; `vibration_mps2`.
    #[serde(rename = "partial_thrust")]
    PartialThrust,
    /// `motor`: index (required).
    #[serde(rename = "motor_out")]
    MotorOut,
    /// `accel_e_mps2`, `accel_n_mps2`: constant disturbance from CoG offset.
    #[serde(rename = "payload_shift")]
    PayloadShift,
    /// Sensor faults: `mode` = "off" (default) | "stuck" | "drift" | "garbage";
    /// `rate` (units per second) for drift.
    #[serde(rename = "compass")]
    Compass,
    #[serde(rename = "baro")]
    Baro,
    #[serde(rename = "imu")]
    Imu,
    #[serde(rename = "camera")]
    Camera,
    /// `power_scale` (>= 1) and `voltage_drop_v`.
    #[serde(rename = "faster_sag")]
    FasterSag,
}

impl FaultKind {
    pub fn group(self) -> FaultGroup {
        use FaultKind::*;
        match self {
            LinkLoss | BurstLoss | Latency | Corruption | D2dLoss => FaultGroup::Comms,
            GnssDegraded | GnssLoss | GnssSpoof => FaultGroup::Gnss,
            PartialThrust | MotorOut | PayloadShift => FaultGroup::Actuator,
            Compass | Baro | Imu | Camera => FaultGroup::Sensor,
            FasterSag => FaultGroup::Power,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultEvent {
    pub t_s: f64,
    pub drone_id: String,
    pub group: FaultGroup,
    pub kind: FaultKind,
    #[serde(default)]
    pub params: Value,
    /// `None` = until the end of the run.
    pub duration_s: Option<f64>,
}

impl FaultEvent {
    pub fn check(&self) -> Result<(), String> {
        if self.kind.group() != self.group {
            return Err(format!("{:?} is not in group {:?}", self.kind, self.group));
        }
        if !(self.t_s >= 0.0 && self.duration_s.is_none_or(|d| d >= 0.0)) {
            return Err("fault times must not be negative".into());
        }
        if self.kind == FaultKind::MotorOut && self.params["motor"].as_u64().is_none() {
            return Err("motor_out needs params.motor".into());
        }
        Ok(())
    }

    pub fn active(&self, t_s: f64) -> bool {
        t_s >= self.t_s && self.duration_s.is_none_or(|d| t_s < self.t_s + d)
    }

    pub(crate) fn num(&self, key: &str, default: f64) -> f64 {
        self.params[key].as_f64().unwrap_or(default)
    }

    /// 0..1 progress of the `ramp_s` parameter.
    pub(crate) fn ramp(&self, t_s: f64) -> f64 {
        let r = self.num("ramp_s", 0.0);
        if r > 0.0 {
            ((t_s - self.t_s) / r).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultSchedule {
    pub id: String,
    pub held_out: bool,
    pub events: Vec<FaultEvent>,
}
