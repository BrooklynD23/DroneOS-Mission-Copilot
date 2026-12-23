//! `panorama`: a yaw/pitch photo sweep from one point.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::{in_range, point, not_implemented};
use crate::terrain::Terrain;

pattern_params! {
    pub struct Panorama {
        pub point: LatLon,
        pub yaw_steps: u32,
        pub pitch_steps: Vec<f64>,
    }
}

impl Panorama {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("point", self.point)?;
        in_range("yaw_steps", self.yaw_steps, 4, 36)?;
        in_range("pitch_steps length", self.pitch_steps.len(), 1, 10)?;
        self.pitch_steps
            .iter()
            .try_for_each(|p| in_range("pitch_steps", *p, -90.0, 30.0))
    }

    pub fn compile(
        &self,
        _home: LatLon,
        _terrain: &Terrain,
        _max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        Err(not_implemented("panorama"))
    }
}
