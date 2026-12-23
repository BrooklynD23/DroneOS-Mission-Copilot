//! `waypoints`: raw path, the MVP `Mission` contract (strict, at most 50 waypoints).

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, point, text, not_implemented};
use crate::terrain::Terrain;
use crate::mission_v2::Action;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawWaypoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: f64,
    pub action: Action,
    pub hold_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawMission {
    pub mission_id: String,
    pub speed_mps: f64,
    pub waypoints: Vec<RawWaypoint>,
    pub notes: Vec<String>,
}

/// `^wp\d{1,3}$`
fn check_waypoint_id(id: &str) -> Result<(), String> {
    let digits = id.strip_prefix("wp").unwrap_or("");
    if (1..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err("waypoint id must match wp<1..3 digits>".into())
    }
}

pattern_params! {
    pub struct Waypoints {
        pub mission: RawMission,
    }
}

impl Waypoints {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        let m = &self.mission;
        text("mission.mission_id", &m.mission_id, 0, 64)?;
        in_range("mission.speed_mps", m.speed_mps, 1.0, 15.0)?;
        in_range("mission.waypoints length", m.waypoints.len(), 1, 50)?;
        in_range("mission.notes length", m.notes.len(), 0, 10)?;
        m.notes
            .iter()
            .try_for_each(|n| text("mission.notes", n, 0, 200))?;
        m.waypoints.iter().try_for_each(|w| {
            check_waypoint_id(&w.id)?;
            point("waypoint", LatLon::new(w.lat, w.lon))?;
            in_range("hold_s", w.hold_s, 0.0, 60.0)
        })
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("waypoints"))
    }
}
