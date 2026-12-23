//! `line_follow`: follow a polyline (cable, pipe) at an offset and height.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, points, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct LineFollow {
        pub line: Vec<LatLon>,
        pub offset_m: f64,
        pub height_above_line_m: f64,
    }
}

impl LineFollow {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("line", &self.line, 2, 200)?;
        in_range("offset_m", self.offset_m, -100.0, 100.0)?;
        in_range("height_above_line_m", self.height_above_line_m, 2.0, 500.0)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("line_follow"))
    }
}
