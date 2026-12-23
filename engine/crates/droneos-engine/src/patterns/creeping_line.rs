//! `creeping_line`: search tracks advancing along one axis of an area.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::area_survey::frame;
use crate::patterns::orbit::route::{self, Route};
use crate::patterns::parallel_track::fly_tracks;
use crate::patterns::{ring, search_m};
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

    /// The major axis is the longest edge. `along_major_axis` is the direction the
    /// pattern creeps in, so its tracks cross that axis; otherwise they follow it.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let (enu, xy, axis) = frame(&self.area, None);
        let bearing = if self.along_major_axis {
            axis + 90.0
        } else {
            axis
        };
        let route = Route {
            pattern: "creeping_line",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu,
            meta: &[],
            warnings: route::ignored(self.trigger, self.modifiers),
        };
        fly_tracks(route, &xy, bearing, self.track_spacing_m, self.gimbal)
    }
}
