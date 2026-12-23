//! `panorama`: a yaw/pitch photo sweep from one point.

use crate::geo::{Enu, LatLon};
use crate::mission_v2::{Action, CompiledMission, Gimbal, GimbalMode};
use crate::patterns::orbit::route::{self, Node, Route};
use crate::patterns::{in_range, point};
use crate::terrain::Terrain;

pattern_params! {
    pub struct Panorama {
        pub point: LatLon,
        pub yaw_steps: u32,
        pub pitch_steps: Vec<f64>,
    }
}

impl Panorama {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("point", self.point)?;
        in_range("yaw_steps", self.yaw_steps, 4, 36)?;
        in_range("pitch_steps length", self.pitch_steps.len(), 1, 10)?;
        self.pitch_steps
            .iter()
            .try_for_each(|p| in_range("pitch_steps", *p, -90.0, 30.0))
    }

    /// The contract has no yaw field, so each shot is its own waypoint at the
    /// same position: pitch step by pitch step, yaw `k * meta.yaw_step_deg`.
    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let step = 360.0 / f64::from(self.yaw_steps);
        let mut warnings = route::ignored(self.trigger, self.modifiers);
        if self.gimbal.is_some() {
            warnings.push("gimbal is ignored: pitch_steps sets the pitch".into());
        }
        warnings.push(format!(
            "waypoints carry no yaw: within each pitch step, turn {step} deg clockwise from north per shot"
        ));
        let nodes: Vec<Node> = self
            .pitch_steps
            .iter()
            .flat_map(|&pitch_deg| {
                let node = Node {
                    gimbal: Some(Gimbal {
                        pitch_deg,
                        mode: GimbalMode::Fixed,
                    }),
                    ..Node::new([0.0, 0.0], Action::Photo)
                };
                std::iter::repeat_n(node, self.yaw_steps as usize)
            })
            .collect();
        let meta = [
            ("yaw_steps", f64::from(self.yaw_steps)),
            ("yaw_step_deg", step),
        ];
        Route {
            pattern: "panorama",
            altitude: self.altitude,
            camera: self.camera,
            terrain_follow: self.terrain_follow,
            home,
            terrain,
            max_waypoints,
            enu: Enu::new(self.point),
            meta: &meta,
            warnings,
        }
        .build(&nodes, |_, _| [0.0, 0.0])
    }
}
