//! `expanding_square`: search pattern spiralling out from a datum.

use crate::geo::{Enu, LatLon};
use crate::mission_v2::{Action, CompiledMission, Gimbal};
use crate::patterns::orbit::route::{self, Node, Route, lerp};
use crate::patterns::{in_range, point, search_m};
use crate::terrain::Terrain;

pattern_params! {
    pub struct ExpandingSquare {
        pub datum: LatLon,
        pub track_spacing_m: f64,
        pub legs: u32,
    }
}

impl ExpandingSquare {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("datum", self.datum)?;
        search_m("track_spacing_m", self.track_spacing_m)?;
        in_range("legs", self.legs, 4, 60)
    }

    /// IAMSAR expanding square from the datum: the first leg north, every turn to
    /// starboard, `legs` legs of 1, 1, 2, 2, 3, 3, ... track spacings.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        const DIRECTIONS: [[f64; 2]; 4] = [[0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]];
        let mut at = [0.0, 0.0];
        let mut path = vec![at];
        for leg in 0..self.legs {
            let len = f64::from(leg / 2 + 1) * self.track_spacing_m;
            let d = DIRECTIONS[leg as usize % 4];
            at = [at[0] + d[0] * len, at[1] + d[1] * len];
            path.push(at);
        }
        let meta = [
            ("track_spacing_m", self.track_spacing_m),
            ("legs", f64::from(self.legs)),
        ];
        let route = Route {
            pattern: "expanding_square",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu: Enu::new(self.datum),
            meta: &meta,
            warnings: route::ignored(self.trigger, self.modifiers),
        };
        fly(route, &path, self.gimbal)
    }
}

/// Fly straight legs through `path`; every leg is sampled against the terrain.
pub(crate) fn fly(
    route: Route,
    path: &[[f64; 2]],
    gimbal: Option<Gimbal>,
) -> Result<CompiledMission, String> {
    let nodes: Vec<Node> = path
        .iter()
        .map(|p| Node {
            gimbal,
            ..Node::new(*p, Action::None)
        })
        .collect();
    route.build(&nodes, |leg, t| lerp(path[leg], path[leg + 1], t))
}
