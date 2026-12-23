//! Mission v2: what a compiler returns (PLAN-11 §2–3). Mirrors
//! `src/lib/schema/mission-v2.ts`.

use crate::envelope::Envelope;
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledMission {
    pub pattern: String,
    pub waypoints: Vec<EngineWaypoint>,
    /// Per-pattern numbers (passes, route_m, ...).
    pub meta: BTreeMap<String, f64>,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<Envelope>,
}
