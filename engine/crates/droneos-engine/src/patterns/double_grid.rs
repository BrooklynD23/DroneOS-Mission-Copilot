//! `double_grid`: the area-survey grid plus a second one at +90 degrees.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{not_implemented};
use crate::terrain::Terrain;
use crate::patterns::area_survey::check_area;

pattern_params! {
    pub struct DoubleGrid {
        pub area: Vec<LatLon>,
        pub front_overlap: f64,
        pub side_overlap: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub heading_deg: Option<f64>,
        #[serde(default = "crate::patterns::area_survey::default_terrain_step")]
        pub terrain_step_m: f64,
        #[serde(default)]
        pub turnaround_m: f64,
    }
}

impl DoubleGrid {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        check_area(
            &self.area,
            self.front_overlap,
            self.side_overlap,
            self.heading_deg,
            self.terrain_step_m,
            self.turnaround_m,
        )
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("double_grid"))
    }
}
