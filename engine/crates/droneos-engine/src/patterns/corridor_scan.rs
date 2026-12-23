//! `corridor_scan`: parallel passes along a polyline.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, overlap, points, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct CorridorScan {
        pub line: Vec<LatLon>,
        pub width_m: f64,
        pub side_overlap: f64,
        pub front_overlap: f64,
    }
}

impl CorridorScan {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("line", &self.line, 2, 200)?;
        in_range("width_m", self.width_m, 1.0, 1000.0)?;
        overlap("side_overlap", self.side_overlap)?;
        overlap("front_overlap", self.front_overlap)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("corridor_scan"))
    }
}
