//! Mission v2: what a compiler returns (PLAN-11 §2–3). Mirrors
//! `src/lib/schema/mission-v2.ts`.

use crate::envelope::Envelope;
use crate::validate::{Mission, Waypoint};
use crate::validate_ext::ObstacleCode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Photo,
    Hover,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GimbalMode {
    Fixed,
    Poi,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gimbal {
    pub pitch_deg: f64,
    pub mode: GimbalMode,
}

impl Gimbal {
    pub fn check(&self) -> Result<(), String> {
        if (-90.0..=30.0).contains(&self.pitch_deg) {
            Ok(())
        } else {
            Err("gimbal.pitch_deg must be within -90..30".into())
        }
    }
}

/// Engine waypoint: carries all three altitude frames so nothing downstream has
/// to guess. `alt_rel_home_m` is what the current TS `Mission` contract and PX4
/// relative missions use; `alt_amsl_m` is canonical (PLAN-11 §3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineWaypoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_amsl_m: f64,
    pub alt_agl_m: f64,
    pub alt_rel_home_m: f64,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gimbal: Option<Gimbal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_s: Option<f64>,
    /// Camera heading, degrees clockwise from north (0..360). `None`: unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw_deg: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Breach {
    pub code: ObstacleCode,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledMission {
    pub pattern: String,
    pub waypoints: Vec<EngineWaypoint>,
    /// Per-pattern numbers (passes, route_m, ...).
    pub meta: BTreeMap<String, f64>,
    pub warnings: Vec<String>,
    /// Clearance breaches only `compile` can see (the drawn structure, the
    /// mesh). The caller's verdict must count each one as a violation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaches: Vec<Breach>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<Envelope>,
    /// Set only when the route is split: `waypoints` then holds the flights one
    /// after another, and each flight starts and ends at home. Compilers leave it
    /// `None`; the pipeline fills it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flights: Option<Vec<Flight>>,
}

/// One battery's worth of `CompiledMission::waypoints`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flight {
    /// Index into `waypoints` of the flight's first waypoint.
    pub first: usize,
    /// Waypoints in the flight, transit included.
    pub count: usize,
    /// Transit waypoints at the start of the flight.
    pub transit_out: usize,
    /// Transit waypoints at the end of the flight.
    pub transit_back: usize,
    /// Where this flight picks up the unsplit, transit-free route (0-based).
    pub resume_index: usize,
}

impl CompiledMission {
    /// The waypoints of each flight, each flown from home and back.
    pub fn flight_slices(&self) -> Vec<&[EngineWaypoint]> {
        match &self.flights {
            Some(f) => f
                .iter()
                .map(|f| &self.waypoints[f.first..f.first + f.count])
                .collect(),
            None => vec![&self.waypoints],
        }
    }

    /// The compiler's own waypoints: everything that is not transit.
    pub fn pattern_waypoints(&self) -> Vec<&EngineWaypoint> {
        let meta = |k: &str| self.meta.get(k).map_or(0, |v| *v as usize);
        let trim: Vec<(usize, usize)> = match &self.flights {
            Some(f) => f.iter().map(|f| (f.transit_out, f.transit_back)).collect(),
            None => vec![(meta("transit_out"), meta("transit_back"))],
        };
        self.flight_slices()
            .into_iter()
            .zip(trim)
            .flat_map(|(w, (out, back))| &w[out..w.len() - back])
            .collect()
    }
}

/// One flight as the validator's `Mission` (altitudes relative to home).
pub fn to_validator_mission(waypoints: &[EngineWaypoint], speed_mps: f64) -> Mission {
    Mission {
        mission_id: "compiled".into(),
        speed_mps,
        waypoints: waypoints
            .iter()
            .map(|w| Waypoint {
                id: w.id.clone(),
                lat: w.lat,
                lon: w.lon,
                alt_m: w.alt_rel_home_m,
                action: match w.action {
                    Action::Photo => "photo",
                    Action::Hover => "hover",
                    Action::None => "none",
                }
                .into(),
                hold_s: w.hold_s.unwrap_or(0.0),
            })
            .collect(),
        notes: vec![],
    }
}
