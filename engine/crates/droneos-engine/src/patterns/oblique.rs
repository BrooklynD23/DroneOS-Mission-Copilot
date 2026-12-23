//! `oblique`: area-survey grids with a tilted camera in four directions.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, not_implemented};
use crate::terrain::Terrain;
use crate::patterns::area_survey::check_area;

const fn four() -> u8 {
    4
}

pattern_params! {
    pub struct Oblique {
        pub area: Vec<LatLon>,
        pub front_overlap: f64,
        pub side_overlap: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub heading_deg: Option<f64>,
        #[serde(default = "crate::patterns::area_survey::default_terrain_step")]
        pub terrain_step_m: f64,
        #[serde(default)]
        pub turnaround_m: f64,
        pub tilt_deg: f64,
        #[serde(default = "four")]
        pub directions: u8,
    }
}

impl Oblique {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        in_range("tilt_deg", self.tilt_deg, 20.0, 60.0)?;
        in_range("directions", self.directions, 4, 4)?;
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
        Err(not_implemented("oblique"))
    }
}
