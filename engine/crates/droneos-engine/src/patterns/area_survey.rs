//! `area_survey`: polygon + camera + overlap -> terrain-following lawnmower.
//! Equivalent ideas: DJI Area route, QGroundControl Survey, UgCS Area scan.

use crate::geo::{Enu, LatLon, centroid, haversine_m};
use crate::camera::Camera;
use crate::mission_v2::{Action, CompiledMission, EngineWaypoint, Gimbal};
use crate::patterns::decompose::{Interior, Pass, boustrophedon, join_passes};
use crate::patterns::{
    Altitude, AltitudeMode, Modifiers, Trigger, heading, in_range, overlap, ring,
};
use crate::terrain::Terrain;
use std::collections::BTreeMap;

pattern_params! {
    pub struct AreaSurvey {
        /// Survey polygon (implicitly closed).
        pub area: Vec<LatLon>,
        /// Image overlap along the pass (0..0.95).
        pub front_overlap: f64,
        /// Overlap between neighbouring passes (0..0.95).
        pub side_overlap: f64,
        /// Compass bearing of the passes in degrees; `None` = along the longest edge.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub heading_deg: Option<f64>,
        /// Spacing of extra altitude waypoints along a pass when terrain-following.
        #[serde(default = "default_terrain_step")]
        pub terrain_step_m: f64,
        /// Overshoot beyond the polygon at each pass end, so the aircraft is straight
        /// and level before the first photo. Leaves the area; the geofence must allow it.
        #[serde(default)]
        pub turnaround_m: f64,
    }
}

pub(crate) const fn default_terrain_step() -> f64 {
    25.0
}

/// Field checks shared with `double_grid` and `oblique`.
pub(crate) fn check_area(
    area: &[LatLon],
    front_overlap: f64,
    side_overlap: f64,
    heading_deg: Option<f64>,
    terrain_step_m: f64,
    turnaround_m: f64,
) -> Result<(), String> {
    ring("area", area)?;
    if overlap("", front_overlap).is_err() || overlap("", side_overlap).is_err() {
        return Err("overlaps must be within 0..0.95".into());
    }
    heading(heading_deg)?;
    in_range("terrain_step_m", terrain_step_m, 5.0, 500.0)?;
    in_range("turnaround_m", turnaround_m, 0.0, 100.0)
}

impl AreaSurvey {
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
        compile_area_survey(self, home, terrain, max_waypoints)
    }
}

/// Compass bearing (deg) of the longest polygon edge in local metres.
fn longest_edge_bearing(xy: &[[f64; 2]]) -> f64 {
    let n = xy.len();
    let (mut best, mut bearing) = (-1.0, 0.0);
    for i in 0..n {
        let (a, b) = (xy[i], xy[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len > best {
            best = len;
            bearing = dx.atan2(dy).to_degrees();
        }
    }
    bearing.rem_euclid(180.0)
}

/// The area in local metres and the bearing of the (first) grid's passes.
pub(crate) fn frame(area: &[LatLon], heading_deg: Option<f64>) -> (Enu, Vec<[f64; 2]>, f64) {
    let enu = Enu::new(centroid(area));
    let xy: Vec<[f64; 2]> = area.iter().map(|p| enu.to_xy(*p)).collect();
    let h = heading_deg.map_or_else(|| longest_edge_bearing(&xy), |h| h.rem_euclid(360.0));
    (enu, xy, h)
}

/// Flight height: given as agl, or from the GSD at `slant_cos` times the range
/// (1 for nadir; the cosine of the tilt for an oblique camera).
pub(crate) fn flight_agl(
    pattern: &str,
    camera: Camera,
    altitude: Altitude,
    slant_cos: f64,
) -> Result<f64, String> {
    let agl = match altitude {
        Altitude::Gsd(g) => camera.agl_for_gsd(g.gsd_cm) * slant_cos,
        Altitude::Height(h) if h.mode == AltitudeMode::Agl => h.value_m,
        Altitude::Height(_) => {
            return Err(format!("{pattern} supports only agl or gsd_cm altitude yet"));
        }
    };
    if !(2.0..=500.0).contains(&agl) {
        return Err(format!("gsd gives {agl:.1} m above ground; allowed 2..500"));
    }
    Ok(agl)
}

/// Contract options no grid pattern applies yet: say so instead of dropping them.
pub(crate) fn unapplied(
    pattern: &str,
    gimbal: Option<Gimbal>,
    trigger: Option<Trigger>,
    modifiers: Option<Modifiers>,
) -> Vec<String> {
    [
        (gimbal.is_some(), "gimbal"),
        (trigger.is_some(), "trigger"),
        (
            modifiers.is_some_and(|m| m.partition.is_some()),
            "modifiers.partition",
        ),
    ]
    .into_iter()
    .filter(|(set, _)| *set)
    .map(|(_, name)| format!("{name} is not applied by {pattern} yet"))
    .collect()
}

/// The passes of one grid in flying order, and the number of cells.
pub(crate) fn grid_passes(
    xy: &[[f64; 2]],
    heading_deg: f64,
    spacing: f64,
    max_waypoints: usize,
) -> Result<(Vec<Pass>, usize), String> {
    let cells = boustrophedon(xy, heading_deg, spacing, max_waypoints)?;
    let n = cells.len();
    Ok((cells.concat(), n))
}

/// One grid's points: passes joined without leaving `xy` (turnarounds excepted).
pub(crate) fn grid_points(
    xy: &[[f64; 2]],
    passes: &[Pass],
    turnaround_m: f64,
) -> Result<Vec<[f64; 2]>, String> {
    if passes.is_empty() {
        return Err("the area produced no waypoints; it is degenerate".into());
    }
    join_passes(&Interior::new(xy), passes, turnaround_m)
}

pub(crate) fn pass_length_m(passes: &[Pass]) -> f64 {
    passes
        .iter()
        .map(|p| (p.to[0] - p.from[0]).hypot(p.to[1] - p.from[1]))
        .sum()
}

pub(crate) struct Lift<'a> {
    pub home: LatLon,
    pub terrain: &'a Terrain,
    pub enu: Enu,
    pub agl: f64,
    pub terrain_follow: bool,
    pub terrain_step_m: f64,
    pub max_waypoints: usize,
}

impl Lift<'_> {
    /// Turn the path into waypoints. With terrain following, every leg (passes,
    /// turns and links alike) is sampled every `terrain_step_m`.
    pub(crate) fn waypoints(
        &self,
        path: &[([f64; 2], Option<Gimbal>)],
        warnings: &mut Vec<String>,
    ) -> Result<Vec<EngineWaypoint>, String> {
        let follow = self.terrain_follow && !self.terrain.is_flat();
        let over = || {
            format!(
                "route needs more than max_waypoints {}; raise gsd, overlap or terrain_step_m",
                self.max_waypoints
            )
        };
        let mut pts = Vec::new();
        for (i, &(b, gimbal)) in path.iter().enumerate() {
            if let Some(&(a, _)) = i.checked_sub(1).and_then(|j| path.get(j))
                && follow
            {
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                let steps = (len / self.terrain_step_m).ceil().max(1.0) as usize;
                pts.extend((1..steps).map(|s| {
                    let t = s as f64 / steps as f64;
                    ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], gimbal)
                }));
            }
            pts.push((b, gimbal));
            if pts.len() > self.max_waypoints {
                return Err(over());
            }
        }

        let home_ground = self.terrain.elevation(self.home);
        let waypoints: Vec<EngineWaypoint> = pts
            .into_iter()
            .enumerate()
            .map(|(i, (p, gimbal))| {
                let ll = self.enu.to_ll(p);
                let ground = self.terrain.elevation(ll);
                let amsl = if follow { ground } else { home_ground } + self.agl;
                EngineWaypoint {
                    id: format!("wp{}", i + 1),
                    lat: ll.lat,
                    lon: ll.lon,
                    alt_amsl_m: amsl,
                    alt_agl_m: amsl - ground,
                    alt_rel_home_m: amsl - home_ground,
                    action: Action::None,
                    gimbal,
                    hold_s: None,
                }
            })
            .collect();

        if !self.terrain.is_flat() {
            // sample along legs, not just at waypoints: a hill can sit mid-leg
            let min_agl = waypoints
                .windows(2)
                .flat_map(|w| {
                    let (a, b) = (&w[0], &w[1]);
                    let d = haversine_m(LatLon::new(a.lat, a.lon), LatLon::new(b.lat, b.lon));
                    let n = (d / 10.0).ceil().max(1.0) as usize;
                    (0..=n).map(move |i| {
                        let f = i as f64 / n as f64;
                        let p = LatLon::new(
                            a.lat + (b.lat - a.lat) * f,
                            a.lon + (b.lon - a.lon) * f,
                        );
                        a.alt_amsl_m + (b.alt_amsl_m - a.alt_amsl_m) * f
                            - self.terrain.elevation(p)
                    })
                })
                .fold(f64::MAX, f64::min);
            if min_agl < 0.8 * self.agl {
                let (kind, fix) = if follow {
                    ("between waypoints", "lower terrain_step_m")
                } else {
                    ("fixed altitude", "enable terrain_follow")
                };
                warnings.push(format!(
                    "{kind}: lowest point is {min_agl:.1} m above ground (target {:.1}); {fix}",
                    self.agl
                ));
            }
        }
        Ok(waypoints)
    }
}

/// Home, the waypoints, home.
pub(crate) fn route_m(home: LatLon, waypoints: &[EngineWaypoint]) -> f64 {
    let stops: Vec<LatLon> = std::iter::once(home)
        .chain(waypoints.iter().map(|w| LatLon::new(w.lat, w.lon)))
        .chain(std::iter::once(home))
        .collect();
    stops.windows(2).map(|w| haversine_m(w[0], w[1])).sum()
}

pub(crate) fn mission(
    pattern: &str,
    waypoints: Vec<EngineWaypoint>,
    meta: impl IntoIterator<Item = (&'static str, f64)>,
    warnings: Vec<String>,
) -> CompiledMission {
    CompiledMission {
        pattern: pattern.into(),
        meta: meta.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<BTreeMap<_, _>>(),
        waypoints,
        warnings,
        envelope: None,
        flights: None,
    }
}

pub(crate) fn area_warnings(cells: usize, turnaround_m: f64, warnings: &mut Vec<String>) {
    if cells > 1 {
        warnings.push(format!(
            "concave area: flown as {cells} cells; links between them stay in the area"
        ));
    }
    if turnaround_m > 0.0 {
        warnings.push(format!(
            "turnarounds extend {turnaround_m} m beyond the area"
        ));
    }
}

fn compile_area_survey(
    s: &AreaSurvey,
    home: LatLon,
    terrain: &Terrain,
    max_waypoints: usize,
) -> Result<CompiledMission, String> {
    s.check()?;
    terrain.check()?;
    let mut warnings = unapplied("area_survey", s.gimbal, s.trigger, s.modifiers);
    let camera = s.camera.ok_or("area_survey needs a camera")?;
    let agl = flight_agl("area_survey", camera, s.altitude, 1.0)?;
    let (across, along) = camera.footprint_m(agl);
    let spacing = across * (1.0 - s.side_overlap);
    let trigger = along * (1.0 - s.front_overlap);

    let (enu, xy, heading) = frame(&s.area, s.heading_deg);
    let (passes, cells) = grid_passes(&xy, heading, spacing, max_waypoints)?;
    let path: Vec<_> = grid_points(&xy, &passes, s.turnaround_m)?
        .into_iter()
        .map(|p| (p, None))
        .collect();
    area_warnings(cells, s.turnaround_m, &mut warnings);
    let waypoints = Lift {
        home,
        terrain,
        enu,
        agl,
        terrain_follow: s.terrain_follow,
        terrain_step_m: s.terrain_step_m,
        max_waypoints,
    }
    .waypoints(&path, &mut warnings)?;

    let meta = [
        ("agl_m", agl),
        ("gsd_cm", camera.gsd_cm_at(agl)),
        ("line_spacing_m", spacing),
        // distance trigger (MAV_CMD_DO_SET_CAM_TRIGG_DIST / DJI distance interval)
        ("trigger_distance_m", trigger),
        ("heading_deg", heading),
        ("passes", passes.len() as f64),
        ("cells", cells as f64),
        ("route_m", route_m(home, &waypoints)),
        (
            "photo_estimate",
            ((pass_length_m(&passes) / trigger).ceil() as usize + passes.len()) as f64,
        ),
    ];
    Ok(mission("area_survey", waypoints, meta, warnings))
}
