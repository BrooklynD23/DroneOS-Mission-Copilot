//! Deterministic validator. Mirrors `src/lib/validator/validate.ts` rule for rule
//! (same codes, order, battery model, haversine lengths) so it can replace it
//! behind the same contract (PLAN-11 §6), and adds 2.5D terrain checks when a
//! terrain model is supplied. The Python shapely oracle stays independent.

use crate::geo::{
    LatLon, haversine_m, point_in_ring, ring_xy, segment_intersects_ring, segment_within_ring,
};
use crate::terrain::Terrain;
use serde::{Deserialize, Serialize};

/// Climb/descent rate for the battery model (m/s); same knob as the TS validator.
pub const CLIMB_RATE_MPS: f64 = 2.5;
/// Longest step between terrain samples along a leg; grid-line crossings and the
/// extrema between them are sampled too, so no DEM cell is stepped over.
pub const TERRAIN_SAMPLE_M: f64 = 10.0;
/// Sample step within `TERRAIN_SAMPLE_M` of home, where take-off and landing happen.
const HOME_SAMPLE_M: f64 = 0.5;
/// Take-off / landing rule: smallest climb (altitude above home per horizontal
/// metre from home) that counts as climbing out, so a low skim is at most
/// `(min_agl_m + CLIMB_OUT_RISE_M) / CLIMB_OUT_GRADIENT` long.
pub const CLIMB_OUT_GRADIENT: f64 = 0.05;
/// Take-off / landing rule: ground this far above home ground is rising terrain
/// (DEM noise below it), and nothing over it is excused.
pub const CLIMB_OUT_RISE_M: f64 = 2.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waypoint {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    /// Relative to home ground (the existing contract).
    pub alt_m: f64,
    pub action: String,
    pub hold_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mission {
    pub mission_id: String,
    pub speed_mps: f64,
    pub waypoints: Vec<Waypoint>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoFlyZone {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub ring: Vec<LatLon>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraints {
    pub geofence: Vec<LatLon>,
    pub no_fly: Vec<NoFlyZone>,
    pub ceiling_m: f64,
    pub min_alt_m: f64,
    pub max_waypoints: usize,
    pub max_leg_m: f64,
    pub battery_wh: f64,
    pub cruise_power_w: f64,
    pub reserve_pct: f64,
}

/// The subset of a scenario the validator reads (unknown scenario fields are ignored).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub home: LatLon,
    pub constraints: Constraints,
}

/// Height-above-ground limits for 2.5D missions (e.g. 120 m AGL rule).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AglLimits {
    pub min_agl_m: f64,
    pub max_agl_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViolationCode {
    Geofence,
    Ceiling,
    MinAlt,
    NoFly,
    Battery,
    MaxWaypoints,
    MaxLeg,
    /// 2.5D only: a leg passes closer to the ground than `min_agl_m`.
    TerrainClearance,
    /// 2.5D only: a leg rises more than `max_agl_m` above the ground.
    AglCeiling,
}

impl ViolationCode {
    /// The serialized name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Geofence => "geofence",
            Self::Ceiling => "ceiling",
            Self::MinAlt => "min_alt",
            Self::NoFly => "no_fly",
            Self::Battery => "battery",
            Self::MaxWaypoints => "max_waypoints",
            Self::MaxLeg => "max_leg",
            Self::TerrainClearance => "terrain_clearance",
            Self::AglCeiling => "agl_ceiling",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Violation {
    pub code: ViolationCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waypoint_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub route_m: f64,
    pub flight_s: f64,
    pub energy_wh: f64,
    pub reserve_left_pct: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValidationResult {
    pub ok: bool,
    pub violations: Vec<Violation>,
    pub stats: Stats,
}

/// JS `Math.round(n * 10) / 10` (rounds .5 towards +inf).
fn round1(n: f64) -> f64 {
    (n * 10.0 + 0.5).floor() / 10.0
}

fn v(code: ViolationCode, detail: String) -> Violation {
    Violation {
        code,
        waypoint_id: None,
        leg: None,
        zone_id: None,
        measured: None,
        limit: None,
        detail,
    }
}

struct Stop<'a> {
    id: &'a str,
    ll: LatLon,
    alt: f64,
}

/// The battery model's flight time: cruise, one climb and descent to the highest
/// altitude above home, and the holds.
pub fn flight_time_s(route_m: f64, max_alt_m: f64, hold_s: f64, speed_mps: f64) -> f64 {
    route_m / speed_mps + (2.0 * max_alt_m) / CLIMB_RATE_MPS + hold_s
}

/// Would the straight leg home -> `p` (or `p` -> home when `landing`), flown to
/// altitude `alt_m` above home, raise `terrain_clearance`? Same code as `validate`.
pub(crate) fn home_leg_breaches(
    t: &Terrain,
    lim: AglLimits,
    home: LatLon,
    p: LatLon,
    alt_m: f64,
    landing: bool,
) -> bool {
    let stop = |ll, alt| Stop { id: "", ll, alt };
    let stops = [stop(home, 0.0), stop(p, alt_m), stop(home, 0.0)];
    let legs = [(0, &stops[0], &stops[1]), (1, &stops[1], &stops[2])];
    let leg_m = [haversine_m(home, p), haversine_m(p, home)];
    let mut out = Vec::new();
    terrain_checks(&legs, &leg_m, t, lim, home, &mut out);
    let leg = usize::from(landing);
    out.iter()
        .any(|v| v.code == ViolationCode::TerrainClearance && v.leg == Some(leg))
}

/// Lowest height above ground of the straight leg from `a` at `za` to `b` at
/// `zb` (both AMSL), sampled like the validator's own legs.
pub(crate) fn lowest_clearance(t: &Terrain, a: LatLon, za: f64, b: LatLon, zb: f64) -> f64 {
    let at = |f: f64| {
        let z = t.elevation(LatLon::new(
            a.lat + (b.lat - a.lat) * f,
            a.lon + (b.lon - a.lon) * f,
        ));
        let clearance = za + (zb - za) * f - z;
        (clearance, clearance, z)
    };
    sample_fractions(t, a, b, haversine_m(a, b), at)
        .into_iter()
        .map(|f| at(f).0)
        .fold(f64::MAX, f64::min)
}

/// Lowest and highest ground on the straight segment `a` -> `b` (metres AMSL).
pub(crate) fn ground_range(t: &Terrain, a: LatLon, b: LatLon) -> (f64, f64) {
    let at = |f: f64| {
        let z = t.elevation(LatLon::new(
            a.lat + (b.lat - a.lat) * f,
            a.lon + (b.lon - a.lon) * f,
        ));
        (z, z, z)
    };
    sample_fractions(t, a, b, haversine_m(a, b), at)
        .into_iter()
        .map(|f| at(f).0)
        .fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)))
}

pub fn validate(
    mission: &Mission,
    site: &Site,
    terrain: Option<(&Terrain, AglLimits)>,
) -> ValidationResult {
    let c = &site.constraints;
    let wps = &mission.waypoints;
    let fence = ring_xy(&c.geofence);
    let mut out: Vec<Violation> = Vec::new();

    let home = Stop {
        id: "home",
        ll: site.home,
        alt: 0.0,
    };
    let mut stops = vec![Stop {
        id: home.id,
        ll: home.ll,
        alt: 0.0,
    }];
    stops.extend(wps.iter().map(|w| Stop {
        id: &w.id,
        ll: LatLon::new(w.lat, w.lon),
        alt: w.alt_m,
    }));
    stops.push(Stop {
        id: "home",
        ll: site.home,
        alt: 0.0,
    });
    let legs: Vec<(usize, &Stop, &Stop)> = stops
        .windows(2)
        .enumerate()
        .map(|(i, w)| (i, &w[0], &w[1]))
        .collect();
    let name = |a: &Stop, b: &Stop| format!("{}->{}", a.id, b.id);

    for w in wps {
        if !point_in_ring([w.lon, w.lat], &fence) {
            out.push(Violation {
                waypoint_id: Some(w.id.clone()),
                ..v(
                    ViolationCode::Geofence,
                    format!("{} is outside the geofence", w.id),
                )
            });
        }
    }
    for (i, a, b) in &legs {
        let (pa, pb) = (a.ll.xy(), b.ll.xy());
        if point_in_ring(pa, &fence)
            && point_in_ring(pb, &fence)
            && !segment_within_ring(pa, pb, &fence)
        {
            out.push(Violation {
                leg: Some(*i),
                ..v(
                    ViolationCode::Geofence,
                    format!("leg {i} ({}) leaves the geofence", name(a, b)),
                )
            });
        }
    }
    for w in wps.iter().filter(|w| w.alt_m > c.ceiling_m) {
        out.push(Violation {
            waypoint_id: Some(w.id.clone()),
            measured: Some(w.alt_m),
            limit: Some(c.ceiling_m),
            ..v(
                ViolationCode::Ceiling,
                format!(
                    "{} is {} m above the {} m ceiling",
                    w.id,
                    round1(w.alt_m - c.ceiling_m),
                    c.ceiling_m
                ),
            )
        });
    }
    for w in wps.iter().filter(|w| w.alt_m < c.min_alt_m) {
        out.push(Violation {
            waypoint_id: Some(w.id.clone()),
            measured: Some(w.alt_m),
            limit: Some(c.min_alt_m),
            ..v(
                ViolationCode::MinAlt,
                format!(
                    "{} is {} m below the {} m minimum altitude",
                    w.id,
                    round1(c.min_alt_m - w.alt_m),
                    c.min_alt_m
                ),
            )
        });
    }
    for z in &c.no_fly {
        let zr = ring_xy(&z.ring);
        for w in wps.iter().filter(|w| point_in_ring([w.lon, w.lat], &zr)) {
            out.push(Violation {
                waypoint_id: Some(w.id.clone()),
                zone_id: Some(z.id.clone()),
                ..v(
                    ViolationCode::NoFly,
                    format!("{} is inside no-fly zone {}", w.id, z.id),
                )
            });
        }
        for (i, a, b) in &legs {
            let (pa, pb) = (a.ll.xy(), b.ll.xy());
            if !point_in_ring(pa, &zr)
                && !point_in_ring(pb, &zr)
                && segment_intersects_ring(pa, pb, &zr)
            {
                out.push(Violation {
                    leg: Some(*i),
                    zone_id: Some(z.id.clone()),
                    ..v(
                        ViolationCode::NoFly,
                        format!("leg {i} ({}) crosses no-fly zone {}", name(a, b), z.id),
                    )
                });
            }
        }
    }

    let leg_m: Vec<f64> = legs
        .iter()
        .map(|(_, a, b)| haversine_m(a.ll, b.ll))
        .collect();
    let route_m: f64 = leg_m.iter().sum();
    let max_alt = wps
        .iter()
        .map(|w| w.alt_m)
        .fold(f64::NEG_INFINITY, f64::max);
    let hold_s: f64 = wps.iter().map(|w| w.hold_s).sum();
    let flight_s = flight_time_s(route_m, max_alt, hold_s, mission.speed_mps);
    let energy_wh = flight_s / 3600.0 * c.cruise_power_w;
    let reserve_left = 100.0 * (1.0 - energy_wh / c.battery_wh);
    if reserve_left < c.reserve_pct {
        out.push(Violation {
            measured: Some(round1(reserve_left)),
            limit: Some(c.reserve_pct),
            ..v(
                ViolationCode::Battery,
                format!(
                    "reserve {}% is below the {}% minimum",
                    round1(reserve_left),
                    c.reserve_pct
                ),
            )
        });
    }
    if wps.len() > c.max_waypoints {
        out.push(Violation {
            measured: Some(wps.len() as f64),
            limit: Some(c.max_waypoints as f64),
            ..v(
                ViolationCode::MaxWaypoints,
                format!(
                    "{} waypoints exceed the limit of {}",
                    wps.len(),
                    c.max_waypoints
                ),
            )
        });
    }
    for ((i, a, b), m) in legs.iter().zip(&leg_m) {
        if *m > c.max_leg_m {
            out.push(Violation {
                leg: Some(*i),
                measured: Some(round1(*m)),
                limit: Some(c.max_leg_m),
                ..v(
                    ViolationCode::MaxLeg,
                    format!(
                        "leg {i} ({}) is {} m over the {} m limit",
                        name(a, b),
                        round1(m - c.max_leg_m),
                        c.max_leg_m
                    ),
                )
            });
        }
    }

    if let Some((t, lim)) = terrain {
        terrain_checks(&legs, &leg_m, t, lim, site.home, &mut out);
    }

    out.sort_by_key(|x| x.code); // stable: keeps discovery order within a code, like the TS sort
    ValidationResult {
        ok: out.is_empty(),
        violations: out,
        stats: Stats {
            route_m,
            flight_s,
            energy_wh,
            reserve_left_pct: reserve_left,
        },
    }
}

/// Sample every leg (straight line, linear altitude; home is on the ground) and
/// compare with the ground.
///
/// Take-off rule (same as the Python oracle): on the leg leaving home, samples
/// below `min_agl_m` are excused only from home up to the first sample where any
/// of these fails: clearance is not negative and not shrinking; altitude above
/// home is at least `CLIMB_OUT_GRADIENT` x distance from home; the ground is at
/// most `CLIMB_OUT_RISE_M` above home ground. The far waypoint is never excused.
/// The leg returning home is the mirror image.
fn terrain_checks(
    legs: &[(usize, &Stop, &Stop)],
    leg_m: &[f64],
    t: &Terrain,
    lim: AglLimits,
    home: LatLon,
    out: &mut Vec<Violation>,
) {
    let home_ground = t.elevation(home);
    let last = legs.len().saturating_sub(1);
    for ((i, a, b), m) in legs.iter().zip(leg_m) {
        // (clearance, altitude above home, ground above home ground) at a fraction
        let at = |f: f64| {
            let p = LatLon::new(
                a.ll.lat + (b.ll.lat - a.ll.lat) * f,
                a.ll.lon + (b.ll.lon - a.ll.lon) * f,
            );
            let alt = a.alt + (b.alt - a.alt) * f;
            let rise = t.elevation(p) - home_ground;
            (alt - rise, alt, rise)
        };
        // `last == 0` is an empty mission: home to home, nothing is flown.
        let landing = *i == last;
        let mut fractions = sample_fractions(t, a.ll, b.ll, *m, at);
        // the take-off excuse is judged sample by sample, so sample the home end finely
        if (*i == 0 || landing) && *m > 0.0 {
            let near = (1..)
                .map(|k| f64::from(k) * HOME_SAMPLE_M)
                .take_while(|&d| d <= TERRAIN_SAMPLE_M && d < *m);
            fractions.extend(near.map(|d| if landing { 1.0 - d / m } else { d / m }));
            fractions.sort_by(f64::total_cmp);
        }
        let mut samples: Vec<(f64, f64, f64, f64)> = fractions
            .into_iter()
            .map(|f| {
                let (agl, alt, rise) = at(f);
                (f, agl, alt, rise)
            })
            .collect();
        let hi = samples.iter().map(|s| s.1).fold(f64::MIN, f64::max);
        if landing {
            samples.reverse(); // walk the landing leg from home, like the take-off leg
        }
        let skip = if *i == 0 || landing {
            let from_home = |f: f64| m * if landing { 1.0 - f } else { f };
            let mut prev = 0.0;
            samples[..samples.len() - 1]
                .iter()
                .take_while(|&&(f, agl, alt, rise)| {
                    let excused = agl >= prev
                        && agl < lim.min_agl_m
                        && alt >= CLIMB_OUT_GRADIENT * from_home(f)
                        && rise <= CLIMB_OUT_RISE_M;
                    prev = agl;
                    excused
                })
                .count()
        } else {
            0
        };
        let lo = samples[skip..].iter().map(|s| s.1).fold(f64::MAX, f64::min);
        if last > 0 && lo < lim.min_agl_m {
            out.push(Violation {
                leg: Some(*i),
                measured: Some(round1(lo)),
                limit: Some(lim.min_agl_m),
                ..v(
                    ViolationCode::TerrainClearance,
                    format!(
                        "leg {i} ({}->{}) comes within {} m of the ground (minimum {} m)",
                        a.id,
                        b.id,
                        round1(lo),
                        lim.min_agl_m
                    ),
                )
            });
        }
        if hi > lim.max_agl_m {
            out.push(Violation {
                leg: Some(*i),
                measured: Some(round1(hi)),
                limit: Some(lim.max_agl_m),
                ..v(
                    ViolationCode::AglCeiling,
                    format!(
                        "leg {i} ({}->{}) reaches {} m above ground (limit {} m)",
                        a.id,
                        b.id,
                        round1(hi),
                        lim.max_agl_m
                    ),
                )
            });
        }
    }
}

/// Sorted fractions of a leg to sample: every `TERRAIN_SAMPLE_M`, every grid line,
/// the highest or lowest point of clearance and ground in between (both are
/// quadratics there), so the extremes are exact however fine the DEM, and both
/// sides of where the ground passes `CLIMB_OUT_RISE_M`, so the take-off excuse
/// ends there and not at the next sample.
fn sample_fractions(
    t: &Terrain,
    a: LatLon,
    b: LatLon,
    length_m: f64,
    at: impl Fn(f64) -> (f64, f64, f64),
) -> Vec<f64> {
    let n = (length_m / TERRAIN_SAMPLE_M).ceil().max(1.0) as usize;
    let mut fs: Vec<f64> = (0..=n).map(|s| s as f64 / n as f64).collect();
    fs.extend(t.grid_crossings(a, b));
    fs.sort_by(f64::total_cmp);
    let mut extrema = Vec::new();
    for w in fs.windows(2) {
        let (p0, pm, p1) = (at(w[0]), at((w[0] + w[1]) / 2.0), at(w[1]));
        for (y0, ym, y1) in [(p0.0, pm.0, p1.0), (p0.2, pm.2, p1.2)] {
            let curve = 2.0 * (y0 + y1 - 2.0 * ym);
            let u = (curve - (y1 - y0)) / (2.0 * curve);
            if curve.abs() > 1e-9 && u > 0.0 && u < 1.0 {
                extrema.push(w[0] + (w[1] - w[0]) * u);
            }
        }
        // ground = p0.2 + slope*u + curve*u^2 over this window
        let slope = 4.0 * pm.2 - 3.0 * p0.2 - p1.2;
        let curve = 2.0 * (p0.2 + p1.2 - 2.0 * pm.2);
        let over = p0.2 - CLIMB_OUT_RISE_M;
        let roots = if curve.abs() > 1e-9 {
            let d = (slope * slope - 4.0 * curve * over).sqrt(); // NaN: no crossing
            [(-slope - d) / (2.0 * curve), (-slope + d) / (2.0 * curve)]
        } else {
            [-over / slope; 2]
        };
        for u in roots.into_iter().filter(|u| (0.0..=1.0).contains(u)) {
            let f = w[0] + (w[1] - w[0]) * u;
            extrema.extend([(f - 1e-6).max(0.0), (f + 1e-6).min(1.0)]);
        }
    }
    fs.extend(extrema);
    fs.sort_by(f64::total_cmp);
    fs
}
