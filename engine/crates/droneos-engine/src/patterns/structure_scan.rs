//! `structure_scan`: stacked rings around a building footprint.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, ring, standoff, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct StructureScan {
        pub footprint: Vec<LatLon>,
        pub standoff_m: f64,
        pub layer_step_m: f64,
        /// Taken from the site pack when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub top_m: Option<f64>,
    }
}

impl StructureScan {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("footprint", &self.footprint)?;
        standoff(self.standoff_m)?;
        in_range("layer_step_m", self.layer_step_m, 1.0, 50.0)?;
        self.top_m
            .map_or(Ok(()), |t| in_range("top_m", t, 2.0, 500.0))
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("structure_scan"))
    }
}
