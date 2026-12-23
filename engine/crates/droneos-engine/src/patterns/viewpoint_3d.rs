//! `viewpoint_3d`: viewpoints covering a mesh.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, standoff, text, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct Viewpoint3d {
        pub mesh_id: String,
        pub standoff_m: f64,
        pub max_incidence_deg: f64,
        pub target_coverage: f64,
    }
}

impl Viewpoint3d {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        text("mesh_id", &self.mesh_id, 1, 64)?;
        standoff(self.standoff_m)?;
        in_range("max_incidence_deg", self.max_incidence_deg, 1.0, 90.0)?;
        in_range("target_coverage", self.target_coverage, 0.5, 0.99)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("viewpoint_3d"))
    }
}
