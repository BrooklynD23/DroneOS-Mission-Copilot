//! `perimeter`: a loop along a boundary, offset in or out.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, ring, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct Perimeter {
        pub boundary: Vec<LatLon>,
        pub offset_m: f64,
        pub camera_inward: bool,
    }
}

impl Perimeter {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("boundary", &self.boundary)?;
        in_range("offset_m", self.offset_m, -100.0, 100.0)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("perimeter"))
    }
}
