//! `poi_inspection`: hold and look at a list of points of interest.

use crate::geo::{Enu, LatLon};
use crate::mission_v2::{Action, CompiledMission};
use crate::patterns::orbit::route::{self, Node, Route, lerp};
use crate::patterns::{in_range, point, standoff, text};
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionPoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub standoff_m: f64,
    pub hold_s: f64,
}

pattern_params! {
    pub struct PoiInspection {
        pub pois: Vec<InspectionPoint>,
    }
}

impl PoiInspection {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        in_range("pois length", self.pois.len(), 1, 50)?;
        self.pois.iter().try_for_each(|p| {
            text("pois.id", &p.id, 1, 64)?;
            point("pois", LatLon::new(p.lat, p.lon))?;
            standoff(p.standoff_m)?;
            in_range("pois.hold_s", p.hold_s, 0.0, 60.0)
        })
    }

    /// POIs are visited in the order given, each from a point `standoff_m` away
    /// on the home side, camera pitched down at the POI.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let enu = Enu::new(home);
        let nodes: Vec<Node> = self
            .pois
            .iter()
            .map(|p| {
                let poi = enu.to_xy(LatLon::new(p.lat, p.lon));
                let d = poi[0].hypot(poi[1]);
                // a POI at home itself is viewed from the south
                let to_home = if d > 0.01 {
                    [-poi[0] / d, -poi[1] / d]
                } else {
                    [0.0, -1.0]
                };
                let at = [
                    poi[0] + to_home[0] * p.standoff_m,
                    poi[1] + to_home[1] * p.standoff_m,
                ];
                Node {
                    hold_s: Some(p.hold_s),
                    gimbal: self.gimbal,
                    aim: Some(poi),
                    ..Node::new(at, Action::Photo)
                }
            })
            .collect();
        route::check_length(&enu, &nodes)?;
        let meta = [("pois", self.pois.len() as f64)];
        Route {
            pattern: "poi_inspection",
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
