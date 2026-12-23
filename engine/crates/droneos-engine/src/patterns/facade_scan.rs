//! `facade_scan`: a vertical lawnmower in a plane `standoff_m` from one face.
//! The image width is horizontal; rows and columns are spaced from the camera
//! footprint at the standoff. Heights are above the ground at the middle of the
//! face, raised locally where the ground comes closer than the lowest row;
//! `altitude` and `terrain_follow` are not used.
//!
//! The face is two points, so it does not say which side is outside: the side
//! home is on, unless a site building covers that side and not the other.

use crate::geo::{Enu, LatLon, centroid};
use crate::mission_v2::{Action, CompiledMission, EngineWaypoint, Gimbal, GimbalMode};
use crate::obstacles::{Building, footprint_distance};
use crate::patterns::orbit::route;
use crate::patterns::structure_scan::MIN_HEIGHT_M;
use crate::patterns::{in_range, overlap, points, standoff};
use crate::terrain::Terrain;

pattern_params! {
    pub struct FacadeScan {
        pub face: [LatLon; 2],
        pub base_m: f64,
        pub top_m: f64,
        pub standoff_m: f64,
        pub vertical_overlap: f64,
        pub horizontal_overlap: f64,
    }
}

/// Camera centres covering `from..to` with images `size` long overlapping by at
/// least `lap`; one in the middle if a single image is enough.
fn centres(from: f64, to: f64, size: f64, lap: f64, max: usize) -> Result<Vec<f64>, String> {
    let span = to - from - size;
    if span <= 0.0 {
        return Ok(vec![(from + to) / 2.0]);
    }
    let gaps = (span / (size * (1.0 - lap))).ceil();
    if gaps >= max as f64 {
        return Err(format!(
            "facade_scan needs more than max_waypoints {max}; lower the overlaps or raise standoff_m"
        ));
    }
    Ok((0..=gaps as usize)
        .map(|k| from + size / 2.0 + span * k as f64 / gaps)
        .collect())
}

impl FacadeScan {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("face", &self.face, 2, 2)?;
        in_range("base_m", self.base_m, 0.0, 500.0)?;
        in_range("top_m", self.top_m, 2.0, 500.0)?;
        standoff(self.standoff_m)?;
        overlap("vertical_overlap", self.vertical_overlap)?;
        overlap("horizontal_overlap", self.horizontal_overlap)
    }

    /// The face as a wall of no thickness, for the obstacle check.
    pub(crate) fn structure(&self, terrain: &Terrain) -> Building {
        let [a, b] = self.face;
        Building {
            id: "scanned-face".into(),
            footprint: vec![a, b, b],
            base_m: terrain.elevation(centroid(&self.face)),
            height_m: self.top_m,
        }
    }

    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.compile_with(home, terrain, max_waypoints, &[])
    }

    pub(crate) fn compile_with(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
        buildings: &[Building],
    ) -> Result<CompiledMission, String> {
        self.check()?;
        terrain.check()?;
        if self.top_m <= self.base_m {
            return Err("top_m must be above base_m".into());
        }
        let camera = self.camera.ok_or("facade_scan needs a camera")?;
        let (width, height) = camera.footprint_m(self.standoff_m);

        let enu = Enu::new(centroid(&self.face));
        let [a, b] = self.face.map(|p| enu.to_xy(p));
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if !(1.0..=5000.0).contains(&len) {
            return Err("face must be 1..5000 m long".into());
        }
        let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let right = [dir[1], -dir[0]];
        let h = enu.to_xy(home);
        let home_side = if (h[0] - a[0]) * right[0] + (h[1] - a[1]) * right[1] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let rings: Vec<Vec<[f64; 2]>> = buildings
            .iter()
            .map(|b| b.footprint.iter().map(|p| enu.to_xy(*p)).collect())
            .collect();
        // is the flight plane on this side inside a building?
        let covered = |side: f64| {
            [0.1, 0.5, 0.9].iter().any(|t| {
                let p = route::lerp(a, b, *t);
                let q = [
                    p[0] + side * self.standoff_m * right[0],
                    p[1] + side * self.standoff_m * right[1],
                ];
                rings.iter().any(|r| footprint_distance(q, r) == 0.0)
            })
        };
        let side = if covered(home_side) && !covered(-home_side) {
            -home_side
        } else {
            home_side
        };
        let out = [
            side * right[0] * self.standoff_m,
            side * right[1] * self.standoff_m,
        ];

        let cols = centres(0.0, len, width, self.horizontal_overlap, max_waypoints)?;
        let mut rows = centres(
            self.base_m,
            self.top_m,
            height,
            self.vertical_overlap,
            max_waypoints,
        )?;
        let mut warnings = route::ignored(self.trigger, self.modifiers);
        if rows[0] < MIN_HEIGHT_M {
            if MIN_HEIGHT_M - height / 2.0 > self.base_m {
                warnings.push(format!(
                    "rows are kept {MIN_HEIGHT_M} m up; the face below {:.1} m is not covered",
                    MIN_HEIGHT_M - height / 2.0
                ));
            }
            rows.iter_mut().for_each(|z| *z = z.max(MIN_HEIGHT_M));
            rows.dedup();
        }
        if rows.len() * cols.len() > max_waypoints {
            return Err(format!(
                "facade_scan needs {} waypoints, over max_waypoints {max_waypoints}; lower the overlaps or raise standoff_m",
                rows.len() * cols.len()
            ));
        }
        // start at the end of the face nearer home
        let near_b = (h[0] - b[0]).hypot(h[1] - b[1]) < (h[0] - a[0]).hypot(h[1] - a[1]);
        let yaw = route::compass([-out[0], -out[1]]);
        let gimbal = self.gimbal.unwrap_or(Gimbal {
            pitch_deg: 0.0,
            mode: GimbalMode::Fixed,
        });
        let base = terrain.elevation(centroid(&self.face));
        let home_ground = terrain.elevation(home);
        let mut waypoints = Vec::with_capacity(rows.len() * cols.len());
        let mut raised = false;
        for (row, z) in rows.iter().enumerate() {
            for k in 0..cols.len() {
                let reverse = (row % 2 == 1) != near_b;
                let s = cols[if reverse { cols.len() - 1 - k } else { k }];
                let ll = enu.to_ll([a[0] + dir[0] * s + out[0], a[1] + dir[1] * s + out[1]]);
                let amsl = (base + z).max(terrain.elevation(ll) + rows[0]);
                raised |= amsl > base + z + 1e-6;
                waypoints.push(EngineWaypoint {
                    id: format!("wp{}", waypoints.len() + 1),
                    lat: ll.lat,
                    lon: ll.lon,
                    alt_amsl_m: amsl,
                    alt_agl_m: amsl - terrain.elevation(ll),
                    alt_rel_home_m: amsl - home_ground,
                    action: Action::Photo,
                    gimbal: Some(gimbal),
                    hold_s: None,
                    yaw_deg: Some(yaw),
                });
            }
        }

        warnings.push(format!(
            "route runs {} m outside the face, on the side looking {:.0} deg; altitude is not used",
            self.standoff_m, yaw
        ));
        if raised {
            warnings.push(format!(
                "rising terrain: parts of the low rows are raised to stay {:.1} m above ground",
                rows[0]
            ));
        }
        let meta = [
            ("rows", rows.len() as f64),
            ("columns", cols.len() as f64),
            ("standoff_m", self.standoff_m),
            ("gsd_cm", camera.gsd_cm_at(self.standoff_m)),
        ];
        Ok(crate::patterns::area_survey::mission(
            "facade_scan",
            waypoints,
            meta,
            warnings,
        ))
    }
}
