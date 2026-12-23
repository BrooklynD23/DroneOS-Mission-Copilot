//! `orbit`: circles around a centre point.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, point, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct Orbit {
        pub center: LatLon,
        pub radius_m: f64,
        pub laps: u32,
        pub points_per_lap: u32,
        pub clockwise: bool,
    }
}

impl Orbit {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("center", self.center)?;
        in_range("radius_m", self.radius_m, 5.0, 500.0)?;
        in_range("laps", self.laps, 1, 5)?;
        in_range("points_per_lap", self.points_per_lap, 8, 72)
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("orbit"))
    }
}
