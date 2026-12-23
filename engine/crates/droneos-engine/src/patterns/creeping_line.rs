//! `creeping_line`: search tracks advancing along one axis of an area.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{ring, search_m, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct CreepingLine {
        pub area: Vec<LatLon>,
        pub track_spacing_m: f64,
        pub along_major_axis: bool,
    }
}

impl CreepingLine {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("area", &self.area)?;
        search_m("track_spacing_m", self.track_spacing_m)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("creeping_line"))
    }
}
