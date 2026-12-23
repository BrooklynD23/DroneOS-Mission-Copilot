//! `parallel_track`: parallel search tracks over an area.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{heading, ring, search_m, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct ParallelTrack {
        pub area: Vec<LatLon>,
        pub track_spacing_m: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub heading_deg: Option<f64>,
    }
}

impl ParallelTrack {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("area", &self.area)?;
        search_m("track_spacing_m", self.track_spacing_m)?;
        heading(self.heading_deg)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("parallel_track"))
    }
}
