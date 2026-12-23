//! `patrol_loop`: repeat a closed route with dwell points.

use crate::geo::{Enu, LatLon, centroid};
use crate::mission_v2::{Action, CompiledMission};
use crate::patterns::orbit::route::{self, Node, Route, lerp};
use crate::patterns::{in_range, points};
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dwell {
    /// Index into `route`.
    pub index: usize,
    pub hold_s: f64,
}

pattern_params! {
    pub struct PatrolLoop {
        pub route: Vec<LatLon>,
        pub loops: u32,
        pub dwell: Vec<Dwell>,
    }
}

impl PatrolLoop {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("route", &self.route, 3, 200)?;
        in_range("loops", self.loops, 1, 20)?;
        in_range("dwell length", self.dwell.len(), 0, 200)?;
        self.dwell.iter().try_for_each(|d| {
            in_range("dwell.index", d.index, 0, 199)?;
            in_range("dwell.hold_s", d.hold_s, 0.0, 60.0)
        })
    }

    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let enu = Enu::new(centroid(&self.route));
        let mut lap: Vec<Node> = self
            .route
            .iter()
            .map(|p| Node {
                gimbal: self.gimbal,
                ..Node::new(enu.to_xy(*p), Action::None)
            })
            .collect();
        for d in &self.dwell {
            let n = lap
                .get_mut(d.index)
                .ok_or_else(|| format!("dwell.index {} is past the route", d.index))?;
            if n.hold_s.replace(d.hold_s).is_some() {
                return Err(format!("dwell.index {} is listed twice", d.index));
            }
            n.action = Action::Hover;
        }
        // every loop, then back to the start to close the last one
        let close = Node {
            gimbal: self.gimbal,
            ..Node::new(lap[0].xy, Action::None)
        };
        let nodes: Vec<Node> = std::iter::repeat_n(&lap, self.loops as usize)
            .flatten()
            .copied()
            .chain([close])
            .collect();
        route::check_length(&enu, &nodes)?;
        let meta = [("loops", f64::from(self.loops))];
        Route {
            pattern: "patrol_loop",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu,
            meta: &meta,
            warnings: route::ignored(self.trigger, self.modifiers),
        }
        .build(&nodes, |leg, t| lerp(nodes[leg].xy, nodes[leg + 1].xy, t))
    }
}
