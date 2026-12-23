//! `oblique`: a nadir area-survey grid plus four grids with a tilted camera.
//!
//! `tilt_deg` is measured from straight down, so the gimbal pitch is
//! `tilt_deg - 90`. All five grids fly at one height, chosen so that a tilted
//! image centre (slant range `agl / cos(tilt)`) meets the requested GSD; the
//! nadir images are then sharper. Each tilted grid flies along its look direction
//! and is moved `agl * tan(tilt)` back from it, so the image centres cover the
//! area. Spacing and trigger are the nadir ones, which overlaps more when tilted.

use crate::geo::LatLon;
use crate::mission_v2::{CompiledMission, Gimbal, GimbalMode};
use crate::patterns::area_survey::{
    Lift, area_warnings, flight_agl, frame, grid_passes, grid_points, mission, pass_length_m,
    route_m, unapplied,
};
use crate::patterns::in_range;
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
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        terrain.check()?;
        let mut warnings = unapplied("oblique", None, self.trigger, self.modifiers);
        let camera = self.camera.ok_or("oblique needs a camera")?;
        let tilt = self.tilt_deg.to_radians();
        let agl = flight_agl("oblique", camera, self.altitude, tilt.cos())?;
        let pitch = self.tilt_deg - 90.0;
        if self
            .gimbal
            .is_some_and(|g| (g.pitch_deg - pitch).abs() > 0.01)
        {
            warnings.push(format!(
                "gimbal is set by oblique: pitch -90 and {pitch} from tilt_deg"
            ));
        }
        let (across, along) = camera.footprint_m(agl);
        let spacing = across * (1.0 - self.side_overlap);
        let trigger = along * (1.0 - self.front_overlap);
        let shift = agl * tilt.tan();

        let (enu, xy, heading) = frame(&self.area, self.heading_deg);
        // (look bearing or none for nadir, gimbal pitch)
        let looks = std::iter::once((None, -90.0)).chain(
            (0..u32::from(self.directions))
                .map(|k| (Some((heading + 90.0 * f64::from(k)) % 360.0), pitch)),
        );
        let mut path = Vec::new();
        let mut meta = Vec::new();
        let (mut passes, mut length, mut cells) = (0, 0.0, 0);
        let mut starts = Vec::new();
        for (look, pitch_deg) in looks {
            let (bearing, back) = look.map_or((heading, 0.0), |b| (b, shift));
            let (sin, cos) = bearing.to_radians().sin_cos();
            let moved: Vec<[f64; 2]> = xy
                .iter()
                .map(|p| [p[0] - back * sin, p[1] - back * cos])
                .collect();
            let (grid, n) = grid_passes(&moved, bearing, spacing, max_waypoints)?;
            let gimbal = Gimbal {
                pitch_deg,
                mode: GimbalMode::Fixed,
            };
            if look.is_some() {
                starts.push((bearing, path.len()));
            }
            path.extend(
                grid_points(&moved, &grid, self.turnaround_m)?
                    .into_iter()
                    .map(|p| (p, Some(gimbal))),
            );
            passes += grid.len();
            length += pass_length_m(&grid);
            cells = cells.max(n);
            if path.len() > max_waypoints {
                break; // the lift reports it
            }
        }
        area_warnings(cells, self.turnaround_m, &mut warnings);
        warnings.push(format!(
            "oblique camera positions reach up to {shift:.0} m beyond the area"
        ));
        warnings.push(
            "waypoints carry no camera yaw: point the camera along each grid's look_*_yaw_deg"
                .into(),
        );
        let lift = Lift {
            home,
            terrain,
            enu,
            agl,
            terrain_follow: self.terrain_follow,
            terrain_step_m: self.terrain_step_m,
            max_waypoints,
        };
        let waypoints = lift.waypoints(&path, &mut warnings)?;

        const YAW: [&str; 4] = [
            "look_1_yaw_deg",
            "look_2_yaw_deg",
            "look_3_yaw_deg",
            "look_4_yaw_deg",
        ];
        const FIRST: [&str; 4] = [
            "look_1_first_wp",
            "look_2_first_wp",
            "look_3_first_wp",
            "look_4_first_wp",
        ];
        for (k, (yaw, start)) in starts.into_iter().enumerate() {
            // waypoint number of the grid's first point, terrain samples included
            let target = enu.to_ll(path[start].0);
            let first = waypoints
                .iter()
                .position(|w| {
                    w.lat == target.lat
                        && w.lon == target.lon
                        && w.gimbal.is_some_and(|g| g.pitch_deg == pitch)
                })
                .map_or(0, |i| i + 1);
            meta.extend([(YAW[k], yaw), (FIRST[k], first as f64)]);
        }
        meta.extend([
            ("agl_m", agl),
            ("gsd_cm", camera.gsd_cm_at(agl / tilt.cos())),
            ("nadir_gsd_cm", camera.gsd_cm_at(agl)),
            ("line_spacing_m", spacing),
            ("trigger_distance_m", trigger),
            ("heading_deg", heading),
            ("shift_m", shift),
            ("passes", passes as f64),
            ("route_m", route_m(home, &waypoints)),
            (
                "photo_estimate",
                ((length / trigger).ceil() as usize + passes) as f64,
            ),
        ]);
        Ok(mission("oblique", waypoints, meta, warnings))
    }
}
