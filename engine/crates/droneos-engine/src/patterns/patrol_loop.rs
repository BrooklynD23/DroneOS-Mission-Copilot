//! `patrol_loop`: repeat a closed route with dwell points.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, points, not_implemented};
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dwell {
    /// Index into `route`.
    pub index: usize,
    pub hold_s: f64,
}

pattern_params! {
    pub struct PatrolLoop {
        pub route: Vec<LatLon>,
        pub loops: u32,
        pub dwell: Vec<Dwell>,
    }
}

impl PatrolLoop {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("route", &self.route, 3, 200)?;
        in_range("loops", self.loops, 1, 20)?;
        in_range("dwell length", self.dwell.len(), 0, 200)?;
        self.dwell.iter().try_for_each(|d| {
            in_range("dwell.index", d.index, 0, 199)?;
            in_range("dwell.hold_s", d.hold_s, 0.0, 60.0)
        })
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("patrol_loop"))
    }
}
