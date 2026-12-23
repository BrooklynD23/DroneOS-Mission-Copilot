//! `orbit`: circles around a centre point.

use crate::geo::{Enu, LatLon};
use crate::mission_v2::{Action, CompiledMission};
use crate::patterns::{in_range, point};
use crate::terrain::Terrain;

pattern_params! {
    pub struct Orbit {
        pub center: LatLon,
        pub radius_m: f64,
        pub laps: u32,
        pub points_per_lap: u32,
        pub clockwise: bool,
    }
}

impl Orbit {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        point("center", self.center)?;
        in_range("radius_m", self.radius_m, 5.0, 500.0)?;
        in_range("laps", self.laps, 1, 5)?;
        in_range("points_per_lap", self.points_per_lap, 8, 72)
    }

    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        let enu = Enu::new(self.center);
        let h = enu.to_xy(home);
        // start on the side facing home; bearings are clockwise from north
        let start = h[0].atan2(h[1]);
        let n = (self.laps * self.points_per_lap) as usize;
        let sign = if self.clockwise { 1.0 } else { -1.0 };
        let step = sign * std::f64::consts::TAU / f64::from(self.points_per_lap);
        let on_circle = |k: f64| {
            let b = start + step * k;
            [self.radius_m * b.sin(), self.radius_m * b.cos()]
        };
        let inward = |p: [f64; 2]| Some(route::compass([-p[0], -p[1]]));
        let nodes: Vec<route::Node> = (0..=n)
            .map(|k| route::Node {
                yaw: inward(on_circle(k as f64)),
                aim: Some([0.0, 0.0]),
                gimbal: self.gimbal,
                ..route::Node::new(on_circle(k as f64), Action::Photo)
            })
            .collect();
        let meta = [
            ("center_lat", self.center.lat),
            ("center_lon", self.center.lon),
            ("radius_m", self.radius_m),
            ("laps", f64::from(self.laps)),
        ];
        route::Route {
            pattern: "orbit",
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
        // legs are sampled along the arc, so terrain points stay on the radius
        .build_with_yaw(
            &nodes,
            |leg, t| on_circle(leg as f64 + t),
            |leg, t| inward(on_circle(leg as f64 + t)),
        )
    }
}

/// Waypoint building shared by the point patterns: altitude frames, terrain
/// sampling along the legs, the waypoint cap and camera aim.
pub(crate) mod route {
    use crate::camera::Camera;
    use crate::geo::{Enu, LatLon, haversine_m};
    use crate::geo_utm::UTM_MAX_M;
    use crate::mission_v2::{Action, CompiledMission, EngineWaypoint, Gimbal, GimbalMode};
    use crate::patterns::{Altitude, AltitudeMode, Modifiers, Trigger};
    use crate::terrain::Terrain;

    /// Terrain sample spacing along a leg.
    const SAMPLE_M: f64 = 2.0;
    /// A leg is not cut shorter than this.
    const MIN_LEG_M: f64 = 5.0;
    /// Terrain following: cut a leg that drops below this share of the height.
    const SPLIT_BELOW: f64 = 0.9;
    /// Warn under this share; the pipeline's default minimum clearance.
    const WARN_BELOW: f64 = 0.8;
    const MAX_AGL_M: f64 = 120.0;

    /// A point the pattern asks for, in the local metres of `Route::enu`.
    #[derive(Clone, Copy)]
    pub(crate) struct Node {
        pub xy: [f64; 2],
        pub action: Action,
        pub hold_s: Option<f64>,
        pub gimbal: Option<Gimbal>,
        /// Ground point the camera pitches at; an explicit `gimbal` wins.
        pub aim: Option<[f64; 2]>,
        /// Camera heading here, degrees clockwise from north.
        pub yaw: Option<f64>,
    }

    impl Node {
        pub fn new(xy: [f64; 2], action: Action) -> Self {
            Self {
                xy,
                action,
                hold_s: None,
                gimbal: None,
                aim: None,
                yaw: None,
            }
        }
    }

    /// Compass bearing of the vector `(east, north)`, 0..360.
    pub(crate) fn compass(d: [f64; 2]) -> f64 {
        let deg = d[0].atan2(d[1]).to_degrees().rem_euclid(360.0);
        // rounding can leave -0.0 or a hair under 360
        if deg >= 360.0 - 1e-9 { 0.0 } else { deg + 0.0 }
    }

    pub(crate) fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// Accepted by the contract but not applied: say so.
    pub(crate) fn ignored(trigger: Option<Trigger>, modifiers: Option<Modifiers>) -> Vec<String> {
        [
            (trigger.is_some(), "trigger"),
            (
                modifiers.is_some_and(|m| m.partition.is_some()),
                "modifiers.partition",
            ),
        ]
        .into_iter()
        .filter(|(set, _)| *set)
        .map(|(_, name)| format!("{name} is not applied by this pattern yet"))
        .collect()
    }

    /// The corridor patterns' `UTM_MAX_M` for routes through drawn points.
    pub(crate) fn check_length(enu: &Enu, nodes: &[Node]) -> Result<(), String> {
        let length: f64 = nodes
            .windows(2)
            .map(|w| haversine_m(enu.to_ll(w[0].xy), enu.to_ll(w[1].xy)))
            .sum();
        if length > UTM_MAX_M {
            return Err(format!(
                "route is {:.1} km long; routes are limited to {:.0} km, split it",
                length / 1000.0,
                UTM_MAX_M / 1000.0
            ));
        }
        Ok(())
    }

    pub(crate) struct Route<'a> {
        pub pattern: &'a str,
        pub altitude: Altitude,
        pub camera: Option<Camera>,
        pub terrain_follow: bool,
        pub home: LatLon,
        pub terrain: &'a Terrain,
        pub max_waypoints: usize,
        pub enu: Enu,
        pub meta: &'a [(&'a str, f64)],
        pub warnings: Vec<String>,
    }

    /// Height above sea level as a function of position.
    #[derive(Clone, Copy)]
    enum Level {
        Above(f64),
        Fixed(f64),
    }

    impl Route<'_> {
        fn level(&self) -> Result<Level, String> {
            let home_ground = self.terrain.elevation(self.home);
            let agl = match self.altitude {
                Altitude::Gsd(g) => self
                    .camera
                    .ok_or("altitude.gsd_cm needs a camera")?
                    .agl_for_gsd(g.gsd_cm),
                Altitude::Height(h) => match h.mode {
                    AltitudeMode::Agl => h.value_m,
                    AltitudeMode::Amsl => return Ok(Level::Fixed(h.value_m)),
                    AltitudeMode::RelHome => return Ok(Level::Fixed(home_ground + h.value_m)),
                },
            };
            if !(2.0..=500.0).contains(&agl) {
                return Err(format!("gsd gives {agl:.1} m above ground; allowed 2..500"));
            }
            Ok(if self.terrain_follow && !self.terrain.is_flat() {
                Level::Above(agl)
            } else {
                Level::Fixed(home_ground + agl)
            })
        }

        fn amsl(&self, level: Level, p: LatLon) -> f64 {
            match level {
                Level::Above(agl) => self.terrain.elevation(p) + agl,
                Level::Fixed(z) => z,
            }
        }

        /// Lowest and highest clearance of the straight leg as it will be flown.
        fn clearance(&self, level: Level, a: LatLon, b: LatLon) -> (f64, f64) {
            let (z0, z1) = (self.amsl(level, a), self.amsl(level, b));
            let n = (haversine_m(a, b) / SAMPLE_M).ceil().max(1.0) as usize;
            (0..=n)
                .map(|i| i as f64 / n as f64)
                .chain(self.terrain.grid_crossings(a, b))
                .map(|f| {
                    let p = LatLon::new(a.lat + (b.lat - a.lat) * f, a.lon + (b.lon - a.lon) * f);
                    z0 + (z1 - z0) * f - self.terrain.elevation(p)
                })
                .fold((f64::MAX, f64::MIN), |(lo, hi), c| (lo.min(c), hi.max(c)))
        }

        fn waypoint(&self, level: Level, node: &Node) -> EngineWaypoint {
            let ll = self.enu.to_ll(node.xy);
            let amsl = self.amsl(level, ll);
            let gimbal = node.gimbal.or_else(|| {
                node.aim.map(|aim| {
                    let dist = (aim[0] - node.xy[0]).hypot(aim[1] - node.xy[1]);
                    let drop = amsl - self.terrain.elevation(self.enu.to_ll(aim));
                    Gimbal {
                        pitch_deg: (-drop.atan2(dist).to_degrees()).clamp(-90.0, 30.0),
                        mode: GimbalMode::Poi,
                    }
                })
            });
            EngineWaypoint {
                id: String::new(),
                lat: ll.lat,
                lon: ll.lon,
                alt_amsl_m: amsl,
                alt_agl_m: amsl - self.terrain.elevation(ll),
                alt_rel_home_m: amsl - self.terrain.elevation(self.home),
                action: node.action,
                gimbal,
                hold_s: node.hold_s,
                yaw_deg: node.yaw,
            }
        }

        fn push(&self, out: &mut Vec<EngineWaypoint>, mut w: EngineWaypoint) -> Result<(), String> {
            if out.len() >= self.max_waypoints {
                return Err(format!(
                    "{} needs more than max_waypoints {}",
                    self.pattern, self.max_waypoints
                ));
            }
            w.id = format!("wp{}", out.len() + 1);
            out.push(w);
            Ok(())
        }

        /// Add terrain points between parameters `t0` and `t1` of a leg.
        fn refine(
            &self,
            out: &mut Vec<EngineWaypoint>,
            agl: f64,
            curve: &impl Fn(f64) -> [f64; 2],
            yaw: &impl Fn(f64) -> Option<f64>,
            (t0, t1): (f64, f64),
        ) -> Result<(), String> {
            let (a, b) = (self.enu.to_ll(curve(t0)), self.enu.to_ll(curve(t1)));
            if haversine_m(a, b) <= MIN_LEG_M
                || self.clearance(Level::Above(agl), a, b).0 >= SPLIT_BELOW * agl
            {
                return Ok(());
            }
            let tm = (t0 + t1) / 2.0;
            self.refine(out, agl, curve, yaw, (t0, tm))?;
            let mid = Node {
                yaw: yaw(tm),
                ..Node::new(curve(tm), Action::None)
            };
            self.push(out, self.waypoint(Level::Above(agl), &mid))?;
            self.refine(out, agl, curve, yaw, (tm, t1))
        }

        /// `curve(leg, t)` is the path from `nodes[leg]` (t = 0) to the next (t = 1).
        pub fn build(
            self,
            nodes: &[Node],
            curve: impl Fn(usize, f64) -> [f64; 2],
        ) -> Result<CompiledMission, String> {
            self.build_with_yaw(nodes, curve, |_, _| None)
        }

        /// `build`, with `yaw(leg, t)` heading the terrain samples along a leg.
        pub fn build_with_yaw(
            mut self,
            nodes: &[Node],
            curve: impl Fn(usize, f64) -> [f64; 2],
            yaw: impl Fn(usize, f64) -> Option<f64>,
        ) -> Result<CompiledMission, String> {
            self.terrain.check()?;
            let level = self.level()?;
            let mut out = Vec::new();
            for (i, node) in nodes.iter().enumerate() {
                if let (Level::Above(agl), Some(leg)) = (level, i.checked_sub(1)) {
                    let (at, facing) = (|t| curve(leg, t), |t| yaw(leg, t));
                    self.refine(&mut out, agl, &at, &facing, (0.0, 1.0))?;
                }
                self.push(&mut out, self.waypoint(level, node))?;
            }
            self.check_clearance(level, &out);

            let stops: Vec<LatLon> = std::iter::once(self.home)
                .chain(out.iter().map(|w| LatLon::new(w.lat, w.lon)))
                .chain(std::iter::once(self.home))
                .collect();
            let route_m = stops.windows(2).map(|w| haversine_m(w[0], w[1])).sum();
            let agl = out.iter().map(|w| w.alt_agl_m).fold(f64::MAX, f64::min);
            Ok(CompiledMission {
                pattern: self.pattern.into(),
                meta: self
                    .meta
                    .iter()
                    .chain(&[("agl_m", agl), ("route_m", route_m)])
                    .map(|(k, v)| (k.to_string(), *v))
                    .collect(),
                waypoints: out,
                warnings: self.warnings,
                breaches: vec![],
                envelope: None,
                flights: None,
            })
        }

        fn check_clearance(&mut self, level: Level, out: &[EngineWaypoint]) {
            let target = out.iter().map(|w| w.alt_agl_m).fold(f64::MAX, f64::min);
            let ll = |w: &EngineWaypoint| LatLon::new(w.lat, w.lon);
            let (lo, hi) = out
                .windows(2)
                .map(|w| self.clearance(level, ll(&w[0]), ll(&w[1])))
                .fold((target, target), |(lo, hi), c| (lo.min(c.0), hi.max(c.1)));
            if target < 2.0 || lo < WARN_BELOW * target {
                self.warnings.push(format!(
                    "lowest point is {lo:.1} m above ground; use agl altitude with terrain_follow"
                ));
            }
            if hi > MAX_AGL_M {
                self.warnings
                    .push(format!("route reaches {hi:.1} m above ground"));
            }
        }
    }
}
