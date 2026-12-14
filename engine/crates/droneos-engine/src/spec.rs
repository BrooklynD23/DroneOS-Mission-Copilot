//! MissionSpec: what the LLM (or the operator's form) produces. The LLM picks a
//! pattern and its parameters; it never writes coordinates for a pattern route.
//! Deterministic compilers turn a spec into waypoints (PLAN-11 §2).
//!
//! The spike implements `area_survey`. The other patterns in PLAN-10 §4 are new
//! variants of this enum with their own compiler module.

use crate::camera::Camera;
use crate::geo::LatLon;
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "pattern", rename_all = "snake_case")]
pub enum MissionSpec {
    AreaSurvey(AreaSurvey),
}

/// Back-and-forth (boustrophedon) grid over a polygon for orthomosaic mapping.
/// Equivalent ideas: DJI Area route, QGroundControl Survey, UgCS Area scan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaSurvey {
    /// Survey polygon (implicitly closed).
    pub area: Vec<LatLon>,
    pub camera: Camera,
    /// Target ground sampling distance. Exactly one of `gsd_cm` / `agl_m`.
    #[serde(default)]
    pub gsd_cm: Option<f64>,
    #[serde(default)]
    pub agl_m: Option<f64>,
    /// Image overlap along the pass (0..0.95).
    pub front_overlap: f64,
    /// Overlap between neighbouring passes (0..0.95).
    pub side_overlap: f64,
    /// Compass bearing of the passes in degrees; `None` = along the longest edge.
    #[serde(default)]
    pub heading_deg: Option<f64>,
    pub speed_mps: f64,
    /// Hold constant height above ground (needs a terrain grid to matter).
    #[serde(default = "yes")]
    pub terrain_follow: bool,
    /// Spacing of extra altitude waypoints along a pass when terrain-following.
    #[serde(default = "default_terrain_step")]
    pub terrain_step_m: f64,
    /// Overshoot beyond the polygon at each pass end, so the aircraft is straight
    /// and level before the first photo. Leaves the area; the geofence must allow it.
    #[serde(default)]
    pub turnaround_m: f64,
}

const fn yes() -> bool {
    true
}
const fn default_terrain_step() -> f64 {
    25.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileInput {
    pub spec: MissionSpec,
    pub home: LatLon,
    #[serde(default)]
    pub terrain: Terrain,
    /// Hard cap so a tiny GSD over a huge area fails fast instead of allocating.
    #[serde(default = "default_max_waypoints")]
    pub max_waypoints: usize,
}

const fn default_max_waypoints() -> usize {
    999
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Photo,
    Hover,
    None,
}

/// Engine waypoint: carries all three altitude frames so nothing downstream has
/// to guess. `alt_rel_home_m` is what the current TS `Mission` contract and PX4
/// relative missions use; `alt_amsl_m` is canonical (PLAN-11 §3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineWaypoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_amsl_m: f64,
    pub alt_agl_m: f64,
    pub alt_rel_home_m: f64,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurveyMeta {
    pub agl_m: f64,
    pub gsd_cm: f64,
    pub line_spacing_m: f64,
    /// Distance-based camera trigger (MAV_CMD_DO_SET_CAM_TRIGG_DIST / DJI distance interval).
    pub trigger_distance_m: f64,
    pub heading_deg: f64,
    pub passes: usize,
    pub route_m: f64,
    pub photo_estimate: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompiledMission {
    pub pattern: String,
    pub waypoints: Vec<EngineWaypoint>,
    pub meta: SurveyMeta,
    pub warnings: Vec<String>,
}
