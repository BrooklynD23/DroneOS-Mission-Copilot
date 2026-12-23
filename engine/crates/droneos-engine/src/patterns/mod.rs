//! MissionSpec: what the LLM (or the operator's form) produces. The LLM picks a
//! pattern and its parameters; it never writes coordinates for a pattern route.
//! Deterministic compilers turn a spec into waypoints (PLAN-11 §2). One module per
//! pattern; names and ranges follow the WAVE-08 table and `src/lib/schema/spec.ts`.

use crate::camera::Camera;
use crate::geo::LatLon;
use crate::mesh::Mesh;
use crate::mission_v2::{CompiledMission, Gimbal};
use crate::obstacles::Building;
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

/// Declares a params struct with the common fields every pattern shares. A macro
/// because `#[serde(flatten)]` cannot be combined with `deny_unknown_fields`.
macro_rules! pattern_params {
    ($(#[$meta:meta])* pub struct $name:ident { $($(#[$fmeta:meta])* pub $field:ident: $ty:ty,)* }) => {
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        $(#[$meta])*
        pub struct $name {
            pub altitude: $crate::patterns::Altitude,
            pub speed_mps: f64,
            /// Hold constant height above ground (needs a terrain grid to matter).
            #[serde(default = "crate::patterns::yes")]
            pub terrain_follow: bool,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub camera: Option<$crate::camera::Camera>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub gimbal: Option<$crate::mission_v2::Gimbal>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub trigger: Option<$crate::patterns::Trigger>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub modifiers: Option<$crate::patterns::Modifiers>,
            $($(#[$fmeta])* pub $field: $ty,)*
        }

        impl $name {
            fn check_common(&self) -> Result<(), String> {
                $crate::patterns::check_common(
                    self.altitude,
                    self.speed_mps,
                    self.camera,
                    self.gimbal,
                    self.trigger,
                    self.modifiers,
                )
            }
        }
    };
}

macro_rules! mission_spec {
    ($($variant:ident($module:ident::$params:ident) = $name:literal,)*) => {
        $(pub mod $module;
        pub use $module::$params;)*

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "pattern")]
        pub enum MissionSpec {
            $(#[serde(rename = $name)] $variant($params),)*
        }

        impl MissionSpec {
            /// The `pattern` tag.
            pub fn pattern(&self) -> &'static str {
                match self { $(Self::$variant(_) => $name,)* }
            }

            pub fn speed_mps(&self) -> f64 {
                match self { $(Self::$variant(s) => s.speed_mps,)* }
            }

            pub fn modifiers(&self) -> Option<Modifiers> {
                match self { $(Self::$variant(s) => s.modifiers,)* }
            }

            /// Range checks serde cannot express.
            pub fn check(&self) -> Result<(), String> {
                match self { $(Self::$variant(s) => s.check(),)* }
            }

            /// The pattern's compiler alone. `api::compile` adds the modifiers and
            /// transit that every pattern shares (`pipeline`).
            pub fn compile(
                &self,
                home: LatLon,
                terrain: &Terrain,
                max_waypoints: usize,
            ) -> Result<CompiledMission, String> {
                in_range("max_waypoints", max_waypoints, 1, MAX_WAYPOINTS)?;
                match self { $(Self::$variant(s) => s.compile(home, terrain, max_waypoints),)* }
            }
        }
    };
}

pub mod decompose;
pub mod line_follow_s2;

mission_spec! {
    AreaSurvey(area_survey::AreaSurvey) = "area_survey",
    DoubleGrid(double_grid::DoubleGrid) = "double_grid",
    Oblique(oblique::Oblique) = "oblique",
    Orbit(orbit::Orbit) = "orbit",
    StructureScan(structure_scan::StructureScan) = "structure_scan",
    FacadeScan(facade_scan::FacadeScan) = "facade_scan",
    Perimeter(perimeter::Perimeter) = "perimeter",
    Panorama(panorama::Panorama) = "panorama",
    Viewpoint3d(viewpoint_3d::Viewpoint3d) = "viewpoint_3d",
    PoiInspection(poi_inspection::PoiInspection) = "poi_inspection",
    CorridorScan(corridor_scan::CorridorScan) = "corridor_scan",
    LineFollow(line_follow::LineFollow) = "line_follow",
    ExpandingSquare(expanding_square::ExpandingSquare) = "expanding_square",
    SectorSearch(sector_search::SectorSearch) = "sector_search",
    ParallelTrack(parallel_track::ParallelTrack) = "parallel_track",
    CreepingLine(creeping_line::CreepingLine) = "creeping_line",
    SpraySwath(spray_swath::SpraySwath) = "spray_swath",
    PatrolLoop(patrol_loop::PatrolLoop) = "patrol_loop",
    Waypoints(waypoints::Waypoints) = "waypoints",
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AltitudeMode {
    Agl,
    Amsl,
    RelHome,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Height {
    pub mode: AltitudeMode,
    pub value_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gsd {
    pub gsd_cm: f64,
}

/// `{mode, value_m}` or `{gsd_cm}` (the latter needs a camera).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Altitude {
    Height(Height),
    Gsd(Gsd),
}

impl Altitude {
    pub const fn gsd(gsd_cm: f64) -> Self {
        Self::Gsd(Gsd { gsd_cm })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerKind {
    Distance,
    Time,
    PerWaypoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub kind: TriggerKind,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Partition {
    pub drones: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifiers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_by_battery: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition: Option<Partition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileInput {
    pub spec: MissionSpec,
    pub home: LatLon,
    #[serde(default)]
    pub terrain: Terrain,
    /// Hard cap so a tiny GSD over a huge area fails fast instead of allocating.
    /// At most `MAX_WAYPOINTS`.
    #[serde(default = "default_max_waypoints")]
    pub max_waypoints: usize,
    /// Site limits for transit altitude and battery splitting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
    /// Site pack `buildings.json`, at most `MAX_BUILDINGS`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<Building>,
    /// Site pack `surface.json`: top surface including canopy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Terrain>,
    /// Clearance to buildings, surface and mesh. Default: 5 m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_clearance_m: Option<f64>,
    /// The structure `viewpoint_3d` photographs; see `mesh` for the frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<Mesh>,
}

impl MissionSpec {
    /// `compile` with the site data some patterns use: buildings (structure and
    /// facade scans, line follow) and the mesh. The buildings must be checked.
    pub(crate) fn compile_in(&self, i: &CompileInput) -> Result<CompiledMission, String> {
        in_range("max_waypoints", i.max_waypoints, 1, MAX_WAYPOINTS)?;
        let (home, terrain, max) = (i.home, &i.terrain, i.max_waypoints);
        match self {
            Self::StructureScan(s) => s.compile_with(home, terrain, max, &i.buildings),
            Self::FacadeScan(s) => s.compile_with(home, terrain, max, &i.buildings),
            Self::LineFollow(s) => {
                let mut route = s.compile(home, terrain, max)?;
                let clearance = i.min_clearance_m.unwrap_or(DEFAULT_MIN_CLEARANCE_M);
                line_follow_s2::raise(&mut route, i, clearance)?;
                Ok(route)
            }
            Self::Viewpoint3d(s) => s.compile_with(i),
            _ => self.compile(home, terrain, max),
        }
    }

    /// The structure the operator drew, as an obstacle: a scan must warn about
    /// a leg through it even without site data.
    pub(crate) fn drawn_structure(
        &self,
        terrain: &Terrain,
        buildings: &[Building],
    ) -> Option<Building> {
        match self {
            Self::StructureScan(s) => s.structure(terrain, buildings).ok(),
            Self::FacadeScan(s) => Some(s.structure(terrain)),
            _ => None,
        }
    }
}

/// The site constraints the pipeline needs; names follow `validate::Constraints`
/// and `validate::AglLimits`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Default: 0.8 x the lowest height above ground of the pattern's waypoints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_agl_m: Option<f64>,
    /// Default: 120 m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_agl_m: Option<f64>,
    /// Altitude above home. Default: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling_m: Option<f64>,
    /// Longest leg allowed. Default: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_leg_m: Option<f64>,
    /// Needed by `modifiers.split_by_battery`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<Battery>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Battery {
    pub battery_wh: f64,
    pub cruise_power_w: f64,
    pub reserve_pct: f64,
}

impl Limits {
    pub fn check(&self) -> Result<(), String> {
        for (name, v) in [
            ("limits.min_agl_m", self.min_agl_m),
            ("limits.max_agl_m", self.max_agl_m),
            ("limits.ceiling_m", self.ceiling_m),
        ] {
            v.map_or(Ok(()), |v| in_range(name, v, 0.0, 9000.0))?;
        }
        self.max_leg_m
            .map_or(Ok(()), |v| positive_up_to("limits.max_leg_m", v, 100_000.0))?;
        if let Some(b) = self.battery {
            positive_up_to("limits.battery.battery_wh", b.battery_wh, 100_000.0)?;
            positive_up_to("limits.battery.cruise_power_w", b.cruise_power_w, 100_000.0)?;
            in_range("limits.battery.reserve_pct", b.reserve_pct, 0.0, 99.0)?;
        }
        Ok(())
    }
}

/// `CompiledMission.waypoints` limit in `src/lib/schema/mission-v2.ts`.
pub const MAX_WAYPOINTS: usize = 999;

/// The site pack writer's cap (`sim/droneos_sim/world/buildings.py`).
pub const MAX_BUILDINGS: usize = 20_000;
pub(crate) const DEFAULT_MIN_CLEARANCE_M: f64 = 5.0;

const fn default_max_waypoints() -> usize {
    MAX_WAYPOINTS
}

pub(crate) const fn yes() -> bool {
    true
}

pub(crate) fn check_common(
    altitude: Altitude,
    speed_mps: f64,
    camera: Option<Camera>,
    gimbal: Option<Gimbal>,
    trigger: Option<Trigger>,
    modifiers: Option<Modifiers>,
) -> Result<(), String> {
    in_range("speed_mps", speed_mps, 1.0, 25.0)?;
    match altitude {
        Altitude::Height(h) => {
            let (lo, hi) = match h.mode {
                AltitudeMode::Agl => (2.0, 500.0),
                AltitudeMode::Amsl => (-500.0, 9000.0),
                AltitudeMode::RelHome => (-500.0, 500.0),
            };
            in_range("altitude.value_m", h.value_m, lo, hi)?;
        }
        Altitude::Gsd(g) => {
            in_range("altitude.gsd_cm", g.gsd_cm, 0.1, 50.0)?;
            if camera.is_none() {
                return Err("altitude.gsd_cm needs a camera".into());
            }
        }
    }
    if let Some(c) = camera {
        c.check()?;
    }
    if let Some(g) = gimbal {
        g.check()?;
    }
    if let Some(t) = trigger {
        positive_up_to("trigger.value", t.value, 1000.0)?;
    }
    if let Some(p) = modifiers.and_then(|m| m.partition) {
        in_range("modifiers.partition.drones", p.drones, 1, 16)?;
    }
    Ok(())
}

pub(crate) fn not_implemented(pattern: &str) -> String {
    format!("pattern {pattern} not implemented yet")
}

pub(crate) fn in_range<T: PartialOrd + std::fmt::Display + Copy>(
    name: &str,
    v: T,
    lo: T,
    hi: T,
) -> Result<(), String> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be within {lo}..{hi}"))
    }
}

/// `0 < v <= hi` (also rejects NaN).
pub(crate) fn positive_up_to(name: &str, v: f64, hi: f64) -> Result<(), String> {
    if v > 0.0 && v <= hi {
        Ok(())
    } else {
        Err(format!("{name} must be above 0 and at most {hi}"))
    }
}

/// String length in characters, as zod counts it (for the BMP).
pub(crate) fn text(name: &str, s: &str, min: usize, max: usize) -> Result<(), String> {
    in_range(name, s.chars().count(), min, max)
}

pub(crate) fn overlap(name: &str, v: f64) -> Result<(), String> {
    in_range(name, v, 0.0, 0.95)
}

pub(crate) fn heading(v: Option<f64>) -> Result<(), String> {
    v.map_or(Ok(()), |h| in_range("heading_deg", h, 0.0, 360.0))
}

pub(crate) fn standoff(v: f64) -> Result<(), String> {
    in_range("standoff_m", v, 2.0, 100.0)
}

/// Search track spacing and search radius.
pub(crate) fn search_m(name: &str, v: f64) -> Result<(), String> {
    in_range(name, v, 5.0, 500.0)
}

pub(crate) fn point(name: &str, p: LatLon) -> Result<(), String> {
    in_range(name, p.lat, -90.0, 90.0)?;
    in_range(name, p.lon, -180.0, 180.0)
}

pub(crate) fn points(name: &str, ps: &[LatLon], min: usize, max: usize) -> Result<(), String> {
    if ps.len() < min || ps.len() > max {
        return Err(format!("{name} needs {min}..{max} points"));
    }
    ps.iter().try_for_each(|p| point(name, *p))
}

/// Implicitly closed polygon, same vertex limits as the zod `Ring`.
pub(crate) fn ring(name: &str, ps: &[LatLon]) -> Result<(), String> {
    points(name, ps, 3, 100)
}
