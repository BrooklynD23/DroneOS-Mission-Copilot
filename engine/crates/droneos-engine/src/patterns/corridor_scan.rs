//! `corridor_scan`: parallel passes along a polyline.
//! Equivalent ideas: QGroundControl Corridor Scan, DJI Linear/Strip.
//!
//! Also home to the polyline helpers `line_follow` shares.

use crate::geo::{LatLon, haversine_m};
use crate::geo_utm::Projection;
use crate::mission_v2::{Action, CompiledMission, EngineWaypoint, Gimbal};
use crate::patterns::{Altitude, AltitudeMode, Modifiers, Trigger, in_range, overlap, points};
use crate::terrain::Terrain;
use std::collections::BTreeMap;

/// Longest step between terrain samples along a leg.
const SAMPLE_M: f64 = 5.0;
/// Terrain may stray this fraction of the height above ground from a leg's
/// straight line before the leg gets another waypoint.
const SAG_FRACTION: f64 = 0.1;
/// Sharpest turn kept as a mitred corner: 1 + cos(120 deg).
const MITRE_LIMIT: f64 = 0.5;

pattern_params! {
    pub struct CorridorScan {
        pub line: Vec<LatLon>,
        pub width_m: f64,
        pub side_overlap: f64,
        pub front_overlap: f64,
    }
}

impl CorridorScan {
    pub fn check(&self) -> Result<(), String> {
        self.check_common()?;
        points("line", &self.line, 2, 200)?;
        in_range("width_m", self.width_m, 1.0, 1000.0)?;
        overlap("side_overlap", self.side_overlap)?;
        overlap("front_overlap", self.front_overlap)
    }

    pub fn compile(
        &self,
        home: LatLon,
        terrain: &Terrain,
        max_waypoints: usize,
    ) -> Result<CompiledMission, String> {
        self.check()?;
        terrain.check()?;
        let mut warnings = unused_options("corridor_scan", self.trigger, self.modifiers);
        let camera = self.camera.ok_or("corridor_scan needs a camera")?;
        let agl = match self.altitude {
            Altitude::Gsd(g) => camera.agl_for_gsd(g.gsd_cm),
            Altitude::Height(h) if h.mode == AltitudeMode::Agl => h.value_m,
            Altitude::Height(_) => {
                return Err("corridor_scan supports only agl or gsd_cm altitude yet".into());
            }
        };
        if !(2.0..=500.0).contains(&agl) {
            return Err(format!("gsd gives {agl:.1} m above ground; allowed 2..500"));
        }
        let (across, along) = camera.footprint_m(agl);
        let spacing = across * (1.0 - self.side_overlap);
        let trigger = along * (1.0 - self.front_overlap);
        let strips = ((self.width_m / spacing).ceil() as usize).max(1);

        let (proj, line) = project_line(&self.line)?;
        // every strip has at least one waypoint per vertex: fail before allocating
        if strips.saturating_mul(line.len()) > max_waypoints {
            return Err(format!(
                "{strips} strips need more than max_waypoints {max_waypoints}; raise gsd or lower overlap"
            ));
        }
        let mut path = Vec::new();
        let mut sharp = false;
        let mut pass_len = 0.0;
        for k in 0..strips {
            let offset = (k as f64 - (strips as f64 - 1.0) / 2.0) * spacing;
            let (mut strip, bad) = offset_line(&line, offset);
            sharp |= bad;
            pass_len += strip
                .windows(2)
                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                .sum::<f64>();
            if k % 2 == 1 {
                strip.reverse();
            }
            path.extend(strip);
        }
        if sharp {
            warnings.push(
                "the line turns too sharply for the width; strips may run outside the corridor"
                    .into(),
            );
        }

        let flown = fly(&FlyPath {
            path: path.iter().map(|p| proj.to_ll(*p)).collect(),
            home,
            terrain,
            agl,
            follow: self.terrain_follow,
            gimbal: self.gimbal,
            max_waypoints,
        })?;
        warnings.extend(flown.warnings);

        Ok(CompiledMission {
            pattern: "corridor_scan".into(),
            meta: BTreeMap::from(
                [
                    ("agl_m", agl),
                    ("gsd_cm", camera.gsd_cm_at(agl)),
                    ("line_spacing_m", spacing),
                    ("trigger_distance_m", trigger),
                    ("passes", strips as f64),
                    ("route_m", flown.route_m),
                    (
                        "photo_estimate",
                        ((pass_len / trigger).ceil() as usize + strips) as f64,
                    ),
                ]
                .map(|(k, v)| (k.to_string(), v)),
            ),
            waypoints: flown.waypoints,
            warnings,
            breaches: vec![],
            envelope: None,
            flights: None,
        })
    }
}

/// Options the contract accepts and the linear patterns do not apply yet.
pub(crate) fn unused_options(
    pattern: &str,
    trigger: Option<Trigger>,
    modifiers: Option<Modifiers>,
) -> Vec<String> {
    [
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

/// The polyline in planar metres, without repeated points.
pub(crate) fn project_line(line: &[LatLon]) -> Result<(Projection, Vec<[f64; 2]>), String> {
    let proj = Projection::for_route(line)?;
    let mut xy: Vec<[f64; 2]> = line.iter().map(|p| proj.to_xy(*p)).collect();
    xy.dedup_by(|b, a| (b[0] - a[0]).hypot(b[1] - a[1]) < 0.1);
    if xy.len() < 2 {
        return Err("line needs at least two distinct points".into());
    }
    Ok((proj, xy))
}

/// `line` (no repeated points) moved `offset` metres to the right of travel, with
/// mitred joins (bevelled past `MITRE_LIMIT`). The flag says a corner was too
/// sharp: bevelled, or a segment came out pointing backwards.
pub(crate) fn offset_line(line: &[[f64; 2]], offset: f64) -> (Vec<[f64; 2]>, bool) {
    let dirs: Vec<[f64; 2]> = line
        .windows(2)
        .map(|w| {
            let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            let l = dx.hypot(dy);
            [dx / l, dy / l]
        })
        .collect();
    let right = |d: [f64; 2]| [d[1], -d[0]];
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(line.len());
    let mut sharp = false;
    for (i, p) in line.iter().enumerate() {
        let a = right(dirs[i.saturating_sub(1)]);
        let b = right(dirs[i.min(dirs.len() - 1)]);
        let at = |n: [f64; 2], k: f64| [p[0] + n[0] * k, p[1] + n[1] * k];
        let denom = 1.0 + a[0] * b[0] + a[1] * b[1];
        let first = out.len();
        if denom >= MITRE_LIMIT {
            out.push(at([a[0] + b[0], a[1] + b[1]], offset / denom));
        } else {
            sharp = true;
            out.push(at(a, offset));
            out.push(at(b, offset));
        }
        if i > 0 {
            let (s, e, d) = (out[first - 1], out[first], dirs[i - 1]);
            sharp |= (e[0] - s[0]) * d[0] + (e[1] - s[1]) * d[1] < 0.0;
        }
    }
    (out, sharp && offset != 0.0)
}

pub(crate) struct FlyPath<'a> {
    pub path: Vec<LatLon>,
    pub home: LatLon,
    pub terrain: &'a Terrain,
    pub agl: f64,
    pub follow: bool,
    pub gimbal: Option<Gimbal>,
    pub max_waypoints: usize,
}

pub(crate) struct Flown {
    pub waypoints: Vec<EngineWaypoint>,
    pub route_m: f64,
    pub warnings: Vec<String>,
}

/// Ground under samples of the straight lat/lon leg `a`->`b`, as (fraction, m).
fn profile(t: &Terrain, a: LatLon, b: LatLon) -> Vec<(f64, f64)> {
    let n = (haversine_m(a, b) / SAMPLE_M).ceil().max(1.0) as usize;
    let mut fs: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
    fs.extend(t.grid_crossings(a, b));
    fs.sort_by(f64::total_cmp);
    fs.into_iter()
        .map(|f| (f, t.elevation(lerp(a, b, f))))
        .collect()
}

fn lerp(a: LatLon, b: LatLon, f: f64) -> LatLon {
    LatLon::new(a.lat + (b.lat - a.lat) * f, a.lon + (b.lon - a.lon) * f)
}

/// Add waypoints along each leg until a straight climb or descent between
/// neighbours stays within `SAG_FRACTION` of `agl` of the ground's shape.
fn follow_terrain(p: &FlyPath) -> Result<Vec<LatLon>, String> {
    let too_many = || {
        format!(
            "route needs more than max_waypoints {}; shorten the line or fly higher",
            p.max_waypoints
        )
    };
    let mut out: Vec<LatLon> = p.path.first().copied().into_iter().collect();
    for leg in p.path.windows(2) {
        // pieces still to check, the next one on top
        let mut todo = vec![(leg[0], leg[1])];
        while let Some((a, b)) = todo.pop() {
            let ground = profile(p.terrain, a, b);
            let (z0, z1) = (p.terrain.elevation(a), p.terrain.elevation(b));
            let worst = ground
                .iter()
                .map(|&(f, z)| (f, (z - (z0 + (z1 - z0) * f)).abs()))
                .filter(|(f, _)| *f > 0.0 && *f < 1.0)
                .max_by(|x, y| x.1.total_cmp(&y.1));
            match worst {
                Some((f, sag)) if sag > SAG_FRACTION * p.agl && haversine_m(a, b) > 1.0 => {
                    let m = lerp(a, b, f);
                    todo.push((m, b));
                    todo.push((a, m));
                }
                _ => out.push(b),
            }
            if out.len() + todo.len() > p.max_waypoints {
                return Err(too_many());
            }
        }
    }
    if out.len() > p.max_waypoints {
        return Err(too_many());
    }
    Ok(out)
}

/// Turn a planned ground track into waypoints at `agl` (or at one fixed altitude).
pub(crate) fn fly(p: &FlyPath) -> Result<Flown, String> {
    let follow = p.follow && !p.terrain.is_flat();
    let track = if follow {
        follow_terrain(p)?
    } else if p.path.len() > p.max_waypoints {
        return Err(format!(
            "route needs {} waypoints, over max_waypoints {}",
            p.path.len(),
            p.max_waypoints
        ));
    } else {
        p.path.clone()
    };
    let home_ground = p.terrain.elevation(p.home);
    let fixed_amsl = home_ground + p.agl;
    let waypoints: Vec<EngineWaypoint> = track
        .iter()
        .enumerate()
        .map(|(i, ll)| {
            let ground = p.terrain.elevation(*ll);
            let amsl = if follow { ground + p.agl } else { fixed_amsl };
            EngineWaypoint {
                id: format!("wp{}", i + 1),
                lat: ll.lat,
                lon: ll.lon,
                alt_amsl_m: amsl,
                alt_agl_m: amsl - ground,
                alt_rel_home_m: amsl - home_ground,
                action: Action::None,
                gimbal: p.gimbal,
                hold_s: None,
                yaw_deg: None,
            }
        })
        .collect();

    let mut warnings = Vec::new();
    if !follow && !p.terrain.is_flat() {
        let lowest = track
            .windows(2)
            .flat_map(|w| profile(p.terrain, w[0], w[1]))
            .map(|(_, z)| fixed_amsl - z)
            .fold(f64::MAX, f64::min);
        if lowest < 0.8 * p.agl {
            warnings.push(format!(
                "fixed altitude: lowest point is {lowest:.1} m above ground (target {:.1}); enable terrain_follow",
                p.agl
            ));
        }
    }

    let stops: Vec<LatLon> = std::iter::once(p.home)
        .chain(track.iter().copied())
        .chain(std::iter::once(p.home))
        .collect();
    let route_m = stops.windows(2).map(|w| haversine_m(w[0], w[1])).sum();
    Ok(Flown {
        waypoints,
        route_m,
        warnings,
    })
}
