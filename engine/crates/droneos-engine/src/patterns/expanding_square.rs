//! `expanding_square`: search pattern spiralling out from a datum.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, point, search_m, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct ExpandingSquare {
        pub datum: LatLon,
        pub track_spacing_m: f64,
        pub legs: u32,
    }
}

impl ExpandingSquare {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("datum", self.datum)?;
        search_m("track_spacing_m", self.track_spacing_m)?;
        in_range("legs", self.legs, 4, 60)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("expanding_square"))
    }
}
