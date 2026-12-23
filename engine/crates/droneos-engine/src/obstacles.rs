//! Geometry for the obstacle checks: buildings as vertical prisms with an R-tree
//! over their footprints, and clearance above a surface grid. Both are solved
//! over the whole straight leg, not at sample points, so nothing narrow is
//! stepped over. The rule these serve is documented in `validate_ext`.

use crate::geo::{Enu, LatLon};
use crate::terrain::Terrain;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};
use serde::{Deserialize, Serialize};

/// One entry of a site pack's `buildings.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Building {
    pub id: String,
    pub footprint: Vec<LatLon>,
    /// Ground at the building, metres AMSL.
    pub base_m: f64,
    pub height_m: f64,
}

impl Building {
    pub fn check(&self) -> Result<(), String> {
        let finite = |p: &LatLon| p.lat.is_finite() && p.lon.is_finite();
        if self.footprint.len() < 3 || !self.footprint.iter().all(finite) {
            return Err(format!("building {}: bad footprint", self.id));
        }
        if !(self.base_m.is_finite() && self.height_m.is_finite() && self.height_m >= 0.0) {
            return Err(format!("building {}: bad base_m or height_m", self.id));
        }
        Ok(())
    }
}

/// A point in local metres with altitude AMSL.
pub type Xyz = [f64; 3];

struct Prism {
    ring: Vec<[f64; 2]>,
    top_m: f64,
}

/// Buildings as prisms in one local frame.
pub struct PrismIndex<'a> {
    buildings: &'a [Building],
    prisms: Vec<Prism>,
    tree: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>,
}

impl<'a> PrismIndex<'a> {
    pub fn new(buildings: &'a [Building], enu: &Enu) -> Self {
        let prisms: Vec<Prism> = buildings
            .iter()
            .map(|b| Prism {
                ring: b.footprint.iter().map(|p| enu.to_xy(*p)).collect(),
                top_m: b.base_m + b.height_m,
            })
            .collect();
        let boxes = prisms
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
                for v in &p.ring {
                    for k in 0..2 {
                        lo[k] = lo[k].min(v[k]);
                        hi[k] = hi[k].max(v[k]);
                    }
                }
                GeomWithData::new(Rectangle::from_corners(lo, hi), i)
            })
            .collect();
        Self {
            buildings,
            prisms,
            tree: RTree::bulk_load(boxes),
        }
    }

    /// Buildings closer than `clearance_m` to the segment `a`-`b`, with their
    /// minimum 3D distance, in input order.
    pub fn within(&self, a: Xyz, b: Xyz, clearance_m: f64) -> Vec<(&'a Building, f64)> {
        let c = clearance_m;
        let query = AABB::from_corners(
            [a[0].min(b[0]) - c, a[1].min(b[1]) - c],
            [a[0].max(b[0]) + c, a[1].max(b[1]) + c],
        );
        let mut near: Vec<usize> = self
            .tree
            .locate_in_envelope_intersecting(query)
            .map(|g| g.data)
            .collect();
        near.sort_unstable();
        near.into_iter()
            .filter_map(|i| {
                let d = distance(&self.prisms[i], a, b);
                (d < c).then(|| (&self.buildings[i], d))
            })
            .collect()
    }
}

/// Minimum distance from segment `a`-`b` to the prism, solid from its top
/// downwards. The nearest point is either an end of the segment lying over the
/// footprint, or nearest to one of the walls (an edge, everything below the top).
/// A wall is convex, so the distance to it is convex along the segment.
fn distance(p: &Prism, a: Xyz, b: Xyz) -> f64 {
    let at = |s: f64| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * s);
    let above = |q: Xyz| (q[2] - p.top_m).max(0.0);
    let mut best = f64::MAX;
    for q in [a, b] {
        if inside([q[0], q[1]], &p.ring) {
            best = best.min(above(q));
        }
    }
    let n = p.ring.len();
    for i in 0..n {
        let (e0, e1) = (p.ring[i], p.ring[(i + 1) % n]);
        let f = |s: f64| {
            let q = at(s);
            to_edge([q[0], q[1]], e0, e1).hypot(above(q))
        };
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..100 {
            let third = (hi - lo) / 3.0;
            if f(lo + third) <= f(hi - third) {
                hi -= third;
            } else {
                lo += third;
            }
        }
        best = best.min(f(lo)).min(f(0.0)).min(f(1.0));
    }
    // a segment through a wall ends the search within rounding of zero
    if best < 1e-9 { 0.0 } else { best }
}

/// Horizontal distance from `p` to the solid footprint `ring` (0 inside).
pub(crate) fn footprint_distance(p: [f64; 2], ring: &[[f64; 2]]) -> f64 {
    if inside(p, ring) {
        return 0.0;
    }
    (0..ring.len())
        .map(|i| to_edge(p, ring[i], ring[(i + 1) % ring.len()]))
        .fold(f64::MAX, f64::min)
}

/// Non-zero winding, so an outline that laps or crosses itself stays solid
/// (even-odd would read a ring traced twice as empty).
fn inside(p: [f64; 2], ring: &[[f64; 2]]) -> bool {
    let mut winding = 0;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let side = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
        if a[1] <= p[1] && b[1] > p[1] && side > 0.0 {
            winding += 1;
        } else if a[1] > p[1] && b[1] <= p[1] && side < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

fn to_edge(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let u = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - u * dx).hypot(p[1] - a[1] - u * dy)
}

/// What the take-off (or landing) excuse needs to know about a home leg.
#[derive(Clone, Copy, Debug)]
pub struct TakeOff {
    /// The leg climbs steeply enough from home.
    pub climbs: bool,
    /// Highest surface (m AMSL) that still counts as open ground.
    pub open_below_m: f64,
}

/// Lowest height above `surface` of the straight leg from `a` (altitude `za`,
/// AMSL) to `b`, if it is under `min_m`. With `take_off`, `a` is home.
///
/// Between two grid lines the surface is one quadratic along the leg, so the
/// extremes of the height above it, and where it passes `open_below_m`, are
/// solved for, not sampled.
pub fn surface_breach(
    surface: &Terrain,
    (a, za): (LatLon, f64),
    (b, zb): (LatLon, f64),
    min_m: f64,
    take_off: Option<TakeOff>,
) -> Option<f64> {
    let ground = |f: f64| {
        surface.elevation(LatLon::new(
            a.lat + (b.lat - a.lat) * f,
            a.lon + (b.lon - a.lon) * f,
        ))
    };
    let gap = |f: f64| za + (zb - za) * f - ground(f);
    let mut fs = vec![0.0, 1.0];
    fs.extend(surface.grid_crossings(a, b));
    fs.sort_by(f64::total_cmp);
    let mut breaks = Vec::new();
    for w in fs.windows(2) {
        let (q0, qm, q1) = (ground(w[0]), ground((w[0] + w[1]) / 2.0), ground(w[1]));
        // surface = q0 + slope*u + curve*u^2 for u in 0..1 over this window
        let slope = 4.0 * qm - 3.0 * q0 - q1;
        let curve = 2.0 * (q0 + q1 - 2.0 * qm);
        let rise = (zb - za) * (w[1] - w[0]);
        let mut us = vec![(rise - slope) / (2.0 * curve)];
        if let Some(t) = take_off {
            let over = q0 - t.open_below_m;
            if curve.abs() > 1e-9 {
                let root = (slope * slope - 4.0 * curve * over).sqrt(); // NaN: no crossing
                us.extend([
                    (-slope - root) / (2.0 * curve),
                    (-slope + root) / (2.0 * curve),
                ]);
            } else {
                us.push(-over / slope);
            }
        }
        breaks.extend(
            us.into_iter()
                .filter(|u| *u > 0.0 && *u < 1.0)
                .map(|u| w[0] + (w[1] - w[0]) * u),
        );
    }
    fs.extend(breaks);
    fs.sort_by(f64::total_cmp);
    let gaps: Vec<f64> = fs.iter().map(|&f| gap(f)).collect();
    let lowest_from = |i: usize| gaps[i..].iter().copied().fold(f64::MAX, f64::min);

    let mut start = 0;
    if let Some(t) = take_off {
        // walk out from home until the leg is `min_m` clear of the surface
        while gaps[start] < min_m && start + 1 < fs.len() {
            let mid = (fs[start] + fs[start + 1]) / 2.0;
            let open =
                ground(mid) <= t.open_below_m + 1e-9 && ground(fs[start]) <= t.open_below_m + 1e-6;
            if !(t.climbs && open && gaps[start + 1] >= gaps[start] - 1e-9) {
                return Some(lowest_from(start));
            }
            start += 1;
        }
    }
    let lowest = lowest_from(start);
    (lowest < min_m).then_some(lowest)
}
