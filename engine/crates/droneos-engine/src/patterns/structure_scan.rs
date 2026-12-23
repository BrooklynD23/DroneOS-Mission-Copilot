//! `structure_scan`: level loops at `standoff_m` around a building footprint,
//! every `layer_step_m` up to the top, camera level and facing the wall.
//!
//! Heights are above the ground at the footprint's centre, raised locally where
//! the ground comes closer than the lowest loop; `altitude` and
//! `terrain_follow` are not used. The lowest loop is `layer_step_m` up (at least
//! `MIN_HEIGHT_M`).

use crate::geo::{Enu, LatLon, centroid, point_in_ring};
use crate::mission_v2::{Action, CompiledMission, EngineWaypoint, Gimbal, GimbalMode};
use crate::obstacles::Building;
use crate::patterns::orbit::route;
use crate::patterns::{in_range, ring, standoff};
use crate::terrain::Terrain;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};

/// Lowest height flown beside a structure.
pub(crate) const MIN_HEIGHT_M: f64 = 2.0;

pattern_params! {
    pub struct StructureScan {
        pub footprint: Vec<LatLon>,
        pub standoff_m: f64,
        pub layer_step_m: f64,
        /// Taken from the site pack when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub top_m: Option<f64>,
    }
}

impl StructureScan {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("footprint", &self.footprint)?;
        standoff(self.standoff_m)?;
        in_range("layer_step_m", self.layer_step_m, 1.0, 50.0)?;
        self.top_m
            .map_or(Ok(()), |t| in_range("top_m", t, 2.0, 500.0))
    }

    /// The footprint as a prism on the ground at its centre. Without `top_m`,
    /// the top of the highest site building that holds that centre (or whose
    /// centre the footprint holds).
    pub(crate) fn structure(
        &self,
        terrain: &Terrain,
        buildings: &[Building],
    ) -> Result<Building, String> {
        let centre = centroid(&self.footprint);
        let ground = terrain.elevation(centre);
        let height = match self.top_m {
            Some(t) => t,
            None => {
                let drawn: Vec<[f64; 2]> = self.footprint.iter().map(|p| p.xy()).collect();
                let top = buildings
                    .iter()
                    .filter(|b| {
                        let other: Vec<[f64; 2]> = b.footprint.iter().map(|p| p.xy()).collect();
                        point_in_ring(centre.xy(), &other)
                            || point_in_ring(centroid(&b.footprint).xy(), &drawn)
                    })
                    .map(|b| b.base_m + b.height_m - ground)
                    .fold(f64::MIN, f64::max);
                if top == f64::MIN {
                    return Err("top_m is needed: no site building matches the footprint".into());
                }
                in_range("top_m of the site building", top, 2.0, 500.0)?;
                top
            }
        };
        Ok(Building {
            id: "scanned-structure".into(),
            footprint: self.footprint.clone(),
            base_m: ground,
            height_m: height,
        })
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
        let structure = self.structure(terrain, buildings)?;
        let (base, top) = (structure.base_m, structure.height_m);
        let enu = Enu::new(centroid(&self.footprint));
        let mut xy: Vec<[f64; 2]> = self.footprint.iter().map(|p| enu.to_xy(*p)).collect();
        let area: f64 = (0..xy.len())
            .map(|i| {
                let (a, b) = (xy[i], xy[(i + 1) % xy.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        if area.abs() < 2.0 {
            return Err("footprint is degenerate".into());
        }
        if area < 0.0 {
            xy.reverse();
        }

        // round joins keep corners at the standoff too; the angle step keeps
        // each chord within about 0.3 m of the arc
        let step = (2.4 / self.standoff_m).sqrt().min(0.6);
        let style = OutlineStyle::new(self.standoff_m).line_join(LineJoin::Round(step));
        let corners = xy
            .outline(&style)
            .into_iter()
            .filter_map(|shape| shape.into_iter().next())
            .max_by_key(Vec::len)
            .ok_or("footprint is degenerate")?;
        // ponytail: photo spacing is the standoff (about 1/3 overlap on a 1-inch
        // camera); take overlaps from the spec if the contract gains them
        let mut lap: Vec<[f64; 2]> = Vec::new();
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / self.standoff_m)
                .ceil()
                .max(1.0) as usize;
            lap.extend((0..steps).map(|s| route::lerp(*a, b, s as f64 / steps as f64)));
            if lap.len() > max_waypoints {
                break;
            }
        }
        let h = enu.to_xy(home);
        let from_home = |p: &[f64; 2]| (p[0] - h[0]).hypot(p[1] - h[1]);
        let first = (0..lap.len())
            .min_by(|a, b| from_home(&lap[*a]).total_cmp(&from_home(&lap[*b])))
            .ok_or("footprint is degenerate")?;
        lap.rotate_left(first);
        lap.push(lap[0]);

        let lowest = self.layer_step_m.clamp(MIN_HEIGHT_M, top);
        let mut heights: Vec<f64> = (0..500)
            .map(|k| lowest + f64::from(k) * self.layer_step_m)
            .take_while(|z| *z < top - 1e-6)
            .collect();
        heights.push(top);
        if lap.len() * heights.len() > max_waypoints {
            return Err(format!(
                "structure_scan needs {} waypoints, over max_waypoints {max_waypoints}; raise layer_step_m or standoff_m",
                lap.len() * heights.len()
            ));
        }

        let facing: Vec<f64> = lap.iter().map(|p| route::compass(toward(*p, &xy))).collect();
        let gimbal = self.gimbal.unwrap_or(Gimbal {
            pitch_deg: 0.0,
            mode: GimbalMode::Fixed,
        });
        let home_ground = terrain.elevation(home);
        let mut waypoints = Vec::with_capacity(lap.len() * heights.len());
        let mut raised = false;
        for z in &heights {
            for (p, yaw) in lap.iter().zip(&facing) {
                let ll = enu.to_ll(*p);
                // never closer to the ground than the lowest loop is meant to be
                let amsl = (base + z).max(terrain.elevation(ll) + lowest);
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
                    yaw_deg: Some(*yaw),
                });
            }
        }

        let mut warnings = route::ignored(self.trigger, self.modifiers);
        warnings.push(format!(
            "route runs {} m outside the footprint; altitude is not used, layers run to {top:.1} m above ground",
            self.standoff_m
        ));
        if raised {
            warnings.push(format!(
                "rising terrain: parts of the low loops are raised to stay {lowest:.1} m above ground"
            ));
        }
        let meta = [
            ("layers", heights.len() as f64),
            ("top_m", top),
            ("standoff_m", self.standoff_m),
            ("point_spacing_m", self.standoff_m),
        ];
        Ok(crate::patterns::area_survey::mission(
            "structure_scan",
            waypoints,
            meta,
            warnings,
        ))
    }
}

/// From `p` to the nearest point of the footprint.
fn toward(p: [f64; 2], ring: &[[f64; 2]]) -> [f64; 2] {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            let u = if len2 > 0.0 {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            [a[0] + u * dx - p[0], a[1] + u * dy - p[1]]
        })
        .min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])))
        .unwrap_or([0.0, 0.0])
}
