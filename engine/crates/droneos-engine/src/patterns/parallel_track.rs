//! `parallel_track`: parallel search tracks over an area.

use crate::geo::LatLon;
use crate::mission_v2::{CompiledMission, Gimbal};
use crate::patterns::area_survey::{area_warnings, frame, grid_passes, grid_points};
use crate::patterns::expanding_square::fly;
use crate::patterns::orbit::route::{self, Route};
use crate::patterns::{heading, ring, search_m};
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

    /// Tracks along `heading_deg` (default: the longest edge).
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let route = Route {
            pattern: "parallel_track",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu: frame(&self.area, None).0,
            meta: &[],
            warnings: route::ignored(self.trigger, self.modifiers),
        };
        let (_, xy, bearing) = frame(&self.area, self.heading_deg);
        fly_tracks(route, &xy, bearing, self.track_spacing_m, self.gimbal)
    }
}

/// Lawnmower over `xy` with tracks on `bearing`; no leg leaves the area. Shared
/// with `creeping_line`. `route.meta` is replaced by the track numbers.
pub(crate) fn fly_tracks(
    mut route: Route,
    xy: &[[f64; 2]],
    bearing: f64,
    spacing_m: f64,
    gimbal: Option<Gimbal>,
) -> Result<CompiledMission, String> {
    // the coverage would fly a zero-area polygon as one track
    if signed_area(xy).abs() < 1.0 {
        return Err("the area is degenerate: under 1 square metre".into());
    }
    let (passes, cells) = grid_passes(xy, bearing, spacing_m, route.max_waypoints)?;
    let path = grid_points(xy, &passes, 0.0)?;
    area_warnings(cells, 0.0, &mut route.warnings);
    let meta = [
        ("track_spacing_m", spacing_m),
        ("heading_deg", bearing),
        ("passes", passes.len() as f64),
        ("cells", cells as f64),
    ];
    fly(
        Route {
            meta: &meta,
            ..route
        },
        &path,
        gimbal,
    )
}

/// Shoelace area; positive for a counterclockwise ring.
pub(crate) fn signed_area(p: &[[f64; 2]]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}
