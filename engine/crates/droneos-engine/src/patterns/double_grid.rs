//! `double_grid`: the area-survey grid plus a second one at +90 degrees.

use crate::geo::LatLon;
use crate::mission_v2::CompiledMission;
use crate::patterns::area_survey::{
    Lift, area_warnings, flight_agl, frame, grid_passes, grid_points, mission, pass_length_m,
    route_m, unapplied,
};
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
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        terrain.check()?;
        let mut warnings = unapplied("double_grid", self.gimbal, self.trigger, self.modifiers);
        let camera = self.camera.ok_or("double_grid needs a camera")?;
        let agl = flight_agl("double_grid", camera, self.altitude, 1.0)?;
        let (across, along) = camera.footprint_m(agl);
        let spacing = across * (1.0 - self.side_overlap);
        let trigger = along * (1.0 - self.front_overlap);

        let (enu, xy, heading) = frame(&self.area, self.heading_deg);
        let (mut passes, cells) = grid_passes(&xy, heading, spacing, max_waypoints)?;
        let (mut second, cells2) =
            grid_passes(&xy, (heading + 90.0) % 360.0, spacing, max_waypoints)?;
        // fly the second grid from whichever of its ends is nearer
        if let (Some(end), Some(a), Some(b)) = (passes.last(), second.first(), second.last()) {
            let d = |p: [f64; 2]| (p[0] - end.to[0]).hypot(p[1] - end.to[1]);
            if d(b.to) < d(a.from) {
                second.reverse();
                for p in &mut second {
                    std::mem::swap(&mut p.from, &mut p.to);
                }
            }
        }
        passes.extend(second);
        let path: Vec<_> = grid_points(&xy, &passes, self.turnaround_m)?
            .into_iter()
            .map(|p| (p, None, None))
            .collect();
        area_warnings(cells.max(cells2), self.turnaround_m, &mut warnings);
        let waypoints = Lift {
            home,
            terrain,
            enu,
            agl,
            terrain_follow: self.terrain_follow,
            terrain_step_m: self.terrain_step_m,
            max_waypoints,
        }
        .waypoints(&path, &mut warnings)?;

        let meta = [
            ("agl_m", agl),
            ("gsd_cm", camera.gsd_cm_at(agl)),
            ("line_spacing_m", spacing),
            ("trigger_distance_m", trigger),
            ("heading_deg", heading),
            ("passes", passes.len() as f64),
            ("route_m", route_m(home, &waypoints)),
            (
                "photo_estimate",
                ((pass_length_m(&passes) / trigger).ceil() as usize + passes.len()) as f64,
            ),
        ];
        Ok(mission("double_grid", waypoints, meta, warnings))
    }
}
