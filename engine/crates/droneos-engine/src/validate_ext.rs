//! Validator extension for site packs: `obstacle_clearance` and
//! `surface_clearance`. Separate from `validate`, whose codes mirror the TS
//! validator. The Python oracle (`sim/droneos_sim/obstacles.py`) implements the
//! same rule:
//!
//! * The route is home, the waypoints, home. Every leg is checked, straight in
//!   lat/lon with linear altitude. Home has altitude 0 above the bare-earth
//!   terrain at home; AMSL = that ground + `alt_m`. A mission with no waypoints
//!   flies nothing. Validate each flight of a split route on its own.
//! * `obstacle_clearance`: a building is its footprint, solid from
//!   `base_m + height_m` downwards. A leg whose minimum 3D distance to it is
//!   under `min_clearance_m` is one violation per (leg, building). No take-off
//!   excuse: a home that close to a building is reported.
//! * `surface_clearance` (when there is a surface grid): a leg less than
//!   `min_clearance_m` vertically above the bilinear surface is one violation.
//! * Take-off excuse, surface only, on the leg leaving home: it must climb at
//!   least `CLIMB_OUT_GRADIENT` (altitude above home per metre of leg), and
//!   from home the height above the surface must rise without ever shrinking,
//!   over surface at most `CLIMB_OUT_RISE_M` above home ground, until it
//!   reaches `min_clearance_m`. From there on the minimum applies. So the
//!   excused stretch is at most about
//!   `(min_clearance_m + CLIMB_OUT_RISE_M) / CLIMB_OUT_GRADIENT` long, and the
//!   far waypoint is never excused. The leg returning home is the mirror image.
//!
//! AGL limits and GSD keep using the bare-earth terrain only.

use crate::geo::{Enu, LatLon, haversine_m};
use crate::obstacles::{Building, PrismIndex, TakeOff, surface_breach};
use crate::patterns::point;
use crate::terrain::Terrain;
use crate::validate::{CLIMB_OUT_GRADIENT, CLIMB_OUT_RISE_M, Mission};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObstacleInput {
    pub mission: Mission,
    pub home: LatLon,
    /// Bare earth.
    pub terrain: Terrain,
    #[serde(default)]
    pub buildings: Vec<Building>,
    /// Top surface including canopy (`surface.json`).
    #[serde(default)]
    pub surface: Option<Terrain>,
    pub min_clearance_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObstacleCode {
    ObstacleClearance,
    SurfaceClearance,
}

impl ObstacleCode {
    pub fn name(self) -> &'static str {
        match self {
            Self::ObstacleClearance => "obstacle_clearance",
            Self::SurfaceClearance => "surface_clearance",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObstacleViolation {
    pub code: ObstacleCode,
    /// Leg index as in `validate`: 0 is home to the first waypoint.
    pub leg: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub building_id: Option<String>,
    /// 3D distance to the building, or height above the surface (negative: below).
    pub measured: f64,
    pub limit: f64,
    pub detail: String,
}

/// Violations in leg order, buildings before surface within a leg.
pub fn check_obstacles(input: &ObstacleInput) -> Result<Vec<ObstacleViolation>, String> {
    check_site(
        &input.buildings,
        input.surface.as_ref(),
        input.min_clearance_m,
    )?;
    input.terrain.check()?;
    point("home", input.home)?;
    for w in &input.mission.waypoints {
        point("waypoint", LatLon::new(w.lat, w.lon))?;
    }
    Ok(legs(
        &input.mission,
        input.home,
        &input.terrain,
        &input.buildings,
        input.surface.as_ref(),
        input.min_clearance_m,
    ))
}

/// The checks on the site data, which `pipeline` runs once for all flights.
pub(crate) fn check_site(
    buildings: &[Building],
    surface: Option<&Terrain>,
    min_clearance_m: f64,
) -> Result<(), String> {
    if !(min_clearance_m.is_finite() && min_clearance_m > 0.0) {
        return Err("min_clearance_m must be positive".into());
    }
    surface.map_or(Ok(()), Terrain::check)?;
    for b in buildings {
        b.check()?;
        for p in &b.footprint {
            point("building footprint", *p)?;
        }
    }
    Ok(())
}

/// `check_obstacles` on input already checked.
pub(crate) fn legs(
    mission: &Mission,
    home: LatLon,
    terrain: &Terrain,
    buildings: &[Building],
    surface: Option<&Terrain>,
    min: f64,
) -> Vec<ObstacleViolation> {
    if mission.waypoints.is_empty() {
        return Vec::new();
    }
    let home_ground = terrain.elevation(home);
    let enu = Enu::new(home);
    let index = PrismIndex::new(buildings, &enu);
    let mut stops = vec![("home", home, home_ground)];
    stops.extend(mission.waypoints.iter().map(|w| {
        let ll = LatLon::new(w.lat, w.lon);
        (w.id.as_str(), ll, home_ground + w.alt_m)
    }));
    stops.push(("home", home, home_ground));

    let xyz = |ll: LatLon, z: f64| {
        let [x, y] = enu.to_xy(ll);
        [x, y, z]
    };
    let last = stops.len() - 2;
    let mut out = Vec::new();
    for (leg, pair) in stops.windows(2).enumerate() {
        let ((from, a, za), (to, b, zb)) = (pair[0], pair[1]);
        for (building, d) in index.within(xyz(a, za), xyz(b, zb), min) {
            out.push(ObstacleViolation {
                code: ObstacleCode::ObstacleClearance,
                leg,
                building_id: Some(building.id.clone()),
                measured: d,
                limit: min,
                detail: format!(
                    "leg {leg} ({from}->{to}) passes {d:.1} m from building {} (minimum {min} m)",
                    building.id
                ),
            });
        }
        let Some(surface) = surface else {
            continue;
        };
        // the excuse reads a leg from home, so the landing leg is reversed
        let (near, far) = if leg == last {
            ((b, zb), (a, za))
        } else {
            ((a, za), (b, zb))
        };
        let take_off = (leg == 0 || leg == last).then(|| TakeOff {
            climbs: far.1 - home_ground >= CLIMB_OUT_GRADIENT * haversine_m(near.0, far.0),
            open_below_m: home_ground + CLIMB_OUT_RISE_M,
        });
        if let Some(low) = surface_breach(surface, near, far, min, take_off) {
            out.push(ObstacleViolation {
                code: ObstacleCode::SurfaceClearance,
                leg,
                building_id: None,
                measured: low,
                limit: min,
                detail: format!(
                    "leg {leg} ({from}->{to}) comes {low:.1} m above the surface (minimum {min} m)"
                ),
            });
        }
    }
    out
}
