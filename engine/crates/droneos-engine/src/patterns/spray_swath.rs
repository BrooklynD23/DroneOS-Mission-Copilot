//! `spray_swath`: swaths over a field with headlands.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::area_survey::frame;
use crate::patterns::decompose::{Interior, boustrophedon, join_passes};
use crate::patterns::expanding_square::fly;
use crate::patterns::orbit::route::{self, Route};
use crate::patterns::parallel_track::signed_area;
use crate::patterns::{heading, in_range, ring};
use crate::terrain::Terrain;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};

pattern_params! {
    pub struct SpraySwath {
        pub field: Vec<LatLon>,
        pub swath_m: f64,
        pub headland_m: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub heading_deg: Option<f64>,
    }
}

impl SpraySwath {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("field", &self.field)?;
        in_range("swath_m", self.swath_m, 1.0, 50.0)?;
        in_range("headland_m", self.headland_m, 0.0, 50.0)?;
        heading(self.heading_deg)
    }

    /// Loops round the headland (as many as it takes to cover its width), then
    /// swaths over the rest. No leg leaves the field. Flight geometry only: nothing
    /// switches a sprayer.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let (enu, mut field, bearing) = frame(&self.field, self.heading_deg);
        if signed_area(&field).abs() < 1.0 {
            return Err("the field is degenerate: under 1 square metre".into());
        }
        if signed_area(&field) < 0.0 {
            field.reverse();
        }
        let inside = Interior::new(&field);
        let mut warnings = route::ignored(self.trigger, self.modifiers);
        let no_route = "cannot stay inside the field: it has a neck under 0.2 m or crosses itself";

        let loops = (self.headland_m / self.swath_m).ceil() as u32;
        let width = self.headland_m / f64::from(loops.max(1));
        let mut path: Vec<[f64; 2]> = Vec::new();
        for k in 0..loops {
            for mut lap in inset(&field, (f64::from(k) + 0.5) * width) {
                // start at the corner nearest where we are, and close the loop
                let at = path.last().copied().unwrap_or_else(|| enu.to_xy(home));
                let dist = |p: &[f64; 2]| (p[0] - at[0]).hypot(p[1] - at[1]);
                let first = (0..lap.len())
                    .min_by(|a, b| dist(&lap[*a]).total_cmp(&dist(&lap[*b])))
                    .unwrap_or(0);
                lap.rotate_left(first);
                lap.push(lap[0]);
                if let Some(&end) = path.last() {
                    path.extend(inside.path(end, lap[0]).ok_or(no_route)?);
                }
                path.extend(lap);
            }
        }

        let areas = if self.headland_m > 0.0 {
            // 1 mm extra: offset rounding must not add a swath on an exact multiple
            inset(&field, self.headland_m + 0.001)
        } else {
            vec![field.clone()]
        };
        let mut passes = Vec::new();
        for area in &areas {
            passes.extend(boustrophedon(area, bearing, self.swath_m, max_waypoints)?.concat());
        }
        if passes.is_empty() {
            if path.is_empty() {
                return Err("the field produced no waypoints; it is degenerate".into());
            }
            warnings.push(format!(
                "headland_m {} leaves no room for swaths; only the headland is flown",
                self.headland_m
            ));
        } else {
            let swaths = join_passes(&inside, &passes, 0.0)?;
            if let (Some(&end), Some(&next)) = (path.last(), swaths.first()) {
                path.extend(inside.path(end, next).ok_or(no_route)?);
            }
            path.extend(swaths);
        }

        let meta = [
            ("swath_m", self.swath_m),
            ("headland_m", self.headland_m),
            ("headland_loops", f64::from(loops)),
            ("heading_deg", bearing),
            ("passes", passes.len() as f64),
        ];
        let route = Route {
            pattern: "spray_swath",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu,
            meta: &meta,
            warnings,
        };
        fly(route, &path, self.gimbal)
    }
}

/// The outer contours of a counterclockwise ring shrunk by `by_m`; none if it
/// vanishes, several if a narrow part pinches off.
fn inset(ring: &[[f64; 2]], by_m: f64) -> Vec<Vec<[f64; 2]>> {
    let style = OutlineStyle::new(-by_m).line_join(LineJoin::Round(0.14));
    ring.to_vec()
        .outline(&style)
        .into_iter()
        .filter_map(|shape| shape.into_iter().next())
        .collect()
}
