//! `spray_swath`: swaths over a field with headlands.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{heading, in_range, ring, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct SpraySwath {
        pub field: Vec<LatLon>,
        pub swath_m: f64,
        pub headland_m: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub heading_deg: Option<f64>,
    }
}

impl SpraySwath {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("field", &self.field)?;
        in_range("swath_m", self.swath_m, 1.0, 50.0)?;
        in_range("headland_m", self.headland_m, 0.0, 50.0)?;
        heading(self.heading_deg)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("spray_swath"))
    }
}
