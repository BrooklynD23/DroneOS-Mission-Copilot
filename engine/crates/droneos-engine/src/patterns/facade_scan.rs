//! `facade_scan`: a vertical grid over one face of a structure.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, overlap, points, standoff, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct FacadeScan {
        pub face: [LatLon; 2],
        pub base_m: f64,
        pub top_m: f64,
        pub standoff_m: f64,
        pub vertical_overlap: f64,
        pub horizontal_overlap: f64,
    }
}

impl FacadeScan {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("face", &self.face, 2, 2)?;
        in_range("base_m", self.base_m, 0.0, 500.0)?;
        in_range("top_m", self.top_m, 2.0, 500.0)?;
        standoff(self.standoff_m)?;
        overlap("vertical_overlap", self.vertical_overlap)?;
        overlap("horizontal_overlap", self.horizontal_overlap)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("facade_scan"))
    }
}
