//! `perimeter`: a loop along a boundary, offset in or out.

use crate::geo::{Enu, LatLon, centroid};
use crate::mission_v2::{Action, CompiledMission, Gimbal, GimbalMode};
use crate::patterns::orbit::route::{self, Node, Route, lerp};
use crate::patterns::{in_range, ring};
use crate::terrain::Terrain;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};

pattern_params! {
    pub struct Perimeter {
        pub boundary: Vec<LatLon>,
        pub offset_m: f64,
        pub camera_inward: bool,
    }
}

impl Perimeter {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        ring("boundary", &self.boundary)?;
        in_range("offset_m", self.offset_m, -100.0, 100.0)
    }

    /// The loop flies counterclockwise; positive `offset_m` is outward, negative
    /// inward. Corners are rounded so every point keeps the offset distance.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let enu = Enu::new(centroid(&self.boundary));
        let mut xy: Vec<[f64; 2]> = self.boundary.iter().map(|p| enu.to_xy(*p)).collect();
        if signed_area(&xy) < 0.0 {
            xy.reverse();
        }
        let mut warnings = route::ignored(self.trigger, self.modifiers);
        let mut path = if self.offset_m == 0.0 {
            xy
        } else {
            let style = OutlineStyle::new(self.offset_m).line_join(LineJoin::Round(0.14));
            let mut loops: Vec<Vec<[f64; 2]>> = xy
                .outline(&style)
                .into_iter()
                .filter_map(|shape| shape.into_iter().next())
                .collect();
            if loops.len() > 1 {
                warnings.push(format!(
                    "offset gives {} separate loops; only the largest is flown",
                    loops.len()
                ));
            }
            loops.sort_by(|a, b| signed_area(b).abs().total_cmp(&signed_area(a).abs()));
            loops.into_iter().next().ok_or_else(|| {
                format!("offset_m {} leaves no loop inside the boundary", self.offset_m)
            })?
        };
        // start at the corner nearest home and close the loop
        let h = enu.to_xy(home);
        let dist = |p: &[f64; 2]| (p[0] - h[0]).hypot(p[1] - h[1]);
        let first = (0..path.len())
            .min_by(|a, b| dist(&path[*a]).total_cmp(&dist(&path[*b])))
            .ok_or("boundary is degenerate")?;
        path.rotate_left(first);
        path.push(path[0]);

        if self.offset_m > 0.0 {
            warnings.push(format!(
                "route runs {} m outside the boundary",
                self.offset_m
            ));
        }
        // The loop is counterclockwise, so inward is left of travel.
        let side = if self.camera_inward { -1.0 } else { 1.0 };
        // unit normal to the right of leg `i`; `None` for a zero-length leg
        let normal = |i: usize| {
            let d = [path[i + 1][0] - path[i][0], path[i + 1][1] - path[i][1]];
            let len = d[0].hypot(d[1]);
            (len > 1e-9).then(|| [d[1] / len, -d[0] / len])
        };
        let facing = |n: [f64; 2]| {
            (n[0].hypot(n[1]) > 1e-9).then(|| route::compass([side * n[0], side * n[1]]))
        };
        // at a point, between the legs that meet there
        let legs = path.len() - 1;
        let at = |i: usize| {
            let before = (0..legs).map(|k| (i + legs - 1 - k) % legs).find_map(normal);
            let after = (0..legs).map(|k| (i + k) % legs).find_map(normal);
            let (a, b) = (before?, after?);
            facing([a[0] + b[0], a[1] + b[1]])
        };
        let gimbal = self.gimbal.unwrap_or(Gimbal {
            pitch_deg: -45.0,
            mode: GimbalMode::Fixed,
        });
        let nodes: Vec<Node> = path
            .iter()
            .enumerate()
            .map(|(i, p)| Node {
                yaw: at(i),
                gimbal: Some(gimbal),
                ..Node::new(*p, Action::Photo)
            })
            .collect();
        let meta = [
            ("offset_m", self.offset_m),
            ("camera_inward", f64::from(u8::from(self.camera_inward))),
        ];
        Route {
            pattern: "perimeter",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu,
            meta: &meta,
            warnings,
        }
        .build_with_yaw(
            &nodes,
            |leg, t| lerp(path[leg], path[leg + 1], t),
            |leg, _| normal(leg).and_then(facing),
        )
    }
}

/// Shoelace area; positive for a counterclockwise ring.
fn signed_area(p: &[[f64; 2]]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}
