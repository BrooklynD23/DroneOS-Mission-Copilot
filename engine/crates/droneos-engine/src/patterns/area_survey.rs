//! `area_survey`: polygon + camera + overlap -> terrain-following lawnmower.
//! Equivalent ideas: DJI Area route, QGroundControl Survey, UgCS Area scan.

use crate::geo::{Enu, LatLon, centroid, haversine_m};
use crate::mission_v2::{Action, CompiledMission, EngineWaypoint};
use crate::patterns::{Altitude, AltitudeMode, heading, in_range, overlap, ring};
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

fn rotate(p: [f64; 2], ang: f64) -> [f64; 2] {
    let (s, c) = ang.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// x-intervals where the horizontal line y crosses the polygon interior.
fn scan_intervals(poly: &[[f64; 2]], y: f64) -> Vec<(f64, f64)> {
    let n = poly.len();
    let mut xs: Vec<f64> = (0..n)
        .filter_map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let crosses = (a[1] <= y && y < b[1]) || (b[1] <= y && y < a[1]);
            crosses.then(|| a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]))
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

fn compile_area_survey(
    s: &AreaSurvey,
    home: LatLon,
    terrain: &Terrain,
    max_waypoints: usize,
) -> Result<CompiledMission, String> {
    s.check()?;
    terrain.check()?;
    let mut warnings = Vec::new();
    // ponytail: accepted by the contract but not applied yet; say so instead of
    // dropping them silently (WAVE-09 applies them).
    for (set, name) in [
        (s.gimbal.is_some(), "gimbal"),
        (s.trigger.is_some(), "trigger"),
        (
            s.modifiers.is_some_and(|m| m.partition.is_some()),
            "modifiers.partition",
        ),
    ] {
        if set {
            warnings.push(format!("{name} is not applied by area_survey yet"));
        }
    }

    let camera = s.camera.ok_or("area_survey needs a camera")?;
    let agl = match s.altitude {
        Altitude::Gsd(g) => camera.agl_for_gsd(g.gsd_cm),
        Altitude::Height(h) if h.mode == AltitudeMode::Agl => h.value_m,
        Altitude::Height(_) => {
            return Err("area_survey supports only agl or gsd_cm altitude yet".into());
        }
    };
    if !(2.0..=500.0).contains(&agl) {
        return Err(format!("gsd gives {agl:.1} m above ground; allowed 2..500"));
    }
    let gsd_cm = camera.gsd_cm_at(agl);
    let (across, along) = camera.footprint_m(agl);
    let spacing = across * (1.0 - s.side_overlap);
    let trigger = along * (1.0 - s.front_overlap);

    let enu = Enu::new(centroid(&s.area));
    let xy: Vec<[f64; 2]> = s.area.iter().map(|p| enu.to_xy(*p)).collect();
    let heading = s
        .heading_deg
        .map_or_else(|| longest_edge_bearing(&xy), |h| h.rem_euclid(360.0));
    // math angle of the pass direction; rotate the world so passes run along +x
    let alpha = heading.to_radians().cos().atan2(heading.to_radians().sin());
    let poly: Vec<[f64; 2]> = xy.iter().map(|p| rotate(*p, -alpha)).collect();
    let (ymin, ymax) = poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p[1]), hi.max(p[1]))
    });

    let height = ymax - ymin;
    let lines = ((height / spacing).ceil() as usize).max(1);
    if lines > max_waypoints {
        return Err(format!(
            "{lines} passes exceed max_waypoints {max_waypoints}; raise gsd or overlap"
        ));
    }
    let first = ymin + (height - (lines as f64 - 1.0) * spacing) / 2.0;

    let follow = s.terrain_follow && !terrain.is_flat();
    let home_ground = terrain.elevation(home);
    let fixed_amsl = home_ground + agl;
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut passes = 0usize;
    let mut pass_len = 0.0;

    for k in 0..lines {
        let y = first + k as f64 * spacing;
        let mut ivs = scan_intervals(&poly, y);
        if ivs.len() > 1 {
            // ponytail: concave rows are flown in order, transiting across the gap;
            // the validator catches a transit that leaves the geofence. Upgrade:
            // boustrophedon cell decomposition (WAVE-09 T09.2).
            warnings.push(format!(
                "pass {k} has {} segments (concave area)",
                ivs.len()
            ));
        }
        if k % 2 == 1 {
            ivs.reverse();
        }
        for (a, b) in ivs {
            let (x0, x1) = if k % 2 == 0 {
                (a - s.turnaround_m, b + s.turnaround_m)
            } else {
                (b + s.turnaround_m, a - s.turnaround_m)
            };
            let len = (x1 - x0).abs();
            pass_len += (b - a).abs();
            passes += 1;
            let steps = if follow {
                (len / s.terrain_step_m).ceil().max(1.0) as usize
            } else {
                1
            };
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                pts.push([x0 + (x1 - x0) * t, y]);
            }
        }
        if pts.len() > max_waypoints {
            return Err(format!(
                "route needs more than max_waypoints {max_waypoints}; raise gsd, overlap or terrain_step_m"
            ));
        }
    }
    if pts.is_empty() {
        return Err("area_survey produced no waypoints; the area is degenerate".into());
    }
    if s.turnaround_m > 0.0 {
        warnings.push(format!(
            "turnarounds extend {} m beyond the area",
            s.turnaround_m
        ));
    }

    let waypoints: Vec<EngineWaypoint> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let ll = enu.to_ll(rotate(*p, alpha));
            let ground = terrain.elevation(ll);
            let amsl = if follow { ground + agl } else { fixed_amsl };
            EngineWaypoint {
                id: format!("wp{}", i + 1),
                lat: ll.lat,
                lon: ll.lon,
                alt_amsl_m: amsl,
                alt_agl_m: amsl - ground,
                alt_rel_home_m: amsl - home_ground,
                action: Action::None,
                gimbal: None,
                hold_s: None,
            }
        })
        .collect();

    if !follow && !terrain.is_flat() {
        // sample along legs, not just at waypoints: a hill can sit mid-pass
        let min_agl = waypoints
            .windows(2)
            .flat_map(|w| {
                let (a, b) = (
                    LatLon::new(w[0].lat, w[0].lon),
                    LatLon::new(w[1].lat, w[1].lon),
                );
                let n = (haversine_m(a, b) / s.terrain_step_m).ceil().max(1.0) as usize;
                (0..=n).map(move |i| {
                    let f = i as f64 / n as f64;
                    LatLon::new(a.lat + (b.lat - a.lat) * f, a.lon + (b.lon - a.lon) * f)
                })
            })
            .map(|p| fixed_amsl - terrain.elevation(p))
            .fold(f64::MAX, f64::min);
        if min_agl < 0.8 * agl {
            warnings.push(format!(
                "fixed altitude: lowest point is {min_agl:.1} m above ground (target {agl:.1}); enable terrain_follow"
            ));
        }
    }

    let stops: Vec<LatLon> = std::iter::once(home)
        .chain(waypoints.iter().map(|w| LatLon::new(w.lat, w.lon)))
        .chain(std::iter::once(home))
        .collect();
    let route_m = stops.windows(2).map(|w| haversine_m(w[0], w[1])).sum();

    Ok(CompiledMission {
        pattern: "area_survey".into(),
        meta: BTreeMap::from(
            [
                ("agl_m", agl),
                ("gsd_cm", gsd_cm),
                ("line_spacing_m", spacing),
                // distance trigger (MAV_CMD_DO_SET_CAM_TRIGG_DIST / DJI distance interval)
                ("trigger_distance_m", trigger),
                ("heading_deg", heading),
                ("passes", passes as f64),
                ("route_m", route_m),
                (
                    "photo_estimate",
                    ((pass_len / trigger).ceil() as usize + passes) as f64,
                ),
            ]
            .map(|(k, v)| (k.to_string(), v)),
        ),
        waypoints,
        warnings,
        envelope: None,
        flights: None,
    })
}
