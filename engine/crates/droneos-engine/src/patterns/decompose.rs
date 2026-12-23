//! Boustrophedon coverage of a simple polygon, concave or not (WAVE-09 T09.2).
//! Everything is in local metres (east, north). Shared by the area and search
//! patterns.
//!
//! Cells are found on the flown scan lines: an interval continues the cell of the
//! line below only if the two overlap one to one, so a cell ends exactly where a
//! critical vertex splits or merges the passes. Every connection between passes
//! and cells is checked against the polygon and, if a straight leg would leave it,
//! routed around the reflex vertices.

use crate::geo::{point_in_ring, segment_within_ring};

/// Pass ends and detour points sit this far inside the boundary, so rounding in
/// the projection never puts them outside.
const INSET_M: f64 = 0.05;
const DETOUR_INSET_M: f64 = 0.1;
/// Above this many cells the ordering uses straight-line distance and skips 2-opt.
// ponytail: keeps comb-shaped areas fast; cache the path lengths to lift it.
const MAX_ROUTED_CELLS: usize = 40;

/// One straight coverage pass, flown `from` -> `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub from: [f64; 2],
    pub to: [f64; 2],
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Legs that stay inside a polygon.
pub struct Interior {
    ring: Vec<[f64; 2]>,
    /// Reflex vertices, nudged inwards: the only places a shortest path turns.
    nodes: Vec<[f64; 2]>,
}

impl Interior {
    pub fn new(ring: &[[f64; 2]]) -> Self {
        let n = ring.len();
        let nodes = (0..n)
            .filter_map(|i| {
                let (p, v, q) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
                let (lp, lq) = (dist(v, p), dist(v, q));
                if lp == 0.0 || lq == 0.0 {
                    return None;
                }
                let d = [
                    (p[0] - v[0]) / lp + (q[0] - v[0]) / lq,
                    (p[1] - v[1]) / lp + (q[1] - v[1]) / lq,
                ];
                let l = d[0].hypot(d[1]);
                // away from the bisector is inside only at a reflex vertex
                let c = [
                    v[0] - DETOUR_INSET_M * d[0] / l,
                    v[1] - DETOUR_INSET_M * d[1] / l,
                ];
                (l > 1e-9 && point_in_ring(c, ring)).then_some(c)
            })
            .collect();
        Self {
            ring: ring.to_vec(),
            nodes,
        }
    }

    /// Does the straight leg `a` -> `b` stay inside the polygon?
    pub fn contains_leg(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        segment_within_ring(a, b, &self.ring)
    }

    /// The turning points (ends excluded) of the shortest inside path `a` -> `b`.
    /// `None` if there is none (an end outside, or a neck under 0.2 m).
    pub fn path(&self, a: [f64; 2], b: [f64; 2]) -> Option<Vec<[f64; 2]>> {
        if self.contains_leg(a, b) {
            return Some(Vec::new());
        }
        // Dijkstra over a (0), b (1) and the reflex nodes
        let pts: Vec<[f64; 2]> = [a, b].iter().chain(&self.nodes).copied().collect();
        let mut best = vec![f64::INFINITY; pts.len()];
        let mut prev = vec![0usize; pts.len()];
        let mut done = vec![false; pts.len()];
        best[0] = 0.0;
        while let Some(u) = (0..pts.len())
            .filter(|&i| !done[i] && best[i].is_finite())
            .min_by(|&i, &j| best[i].total_cmp(&best[j]))
        {
            if u == 1 {
                let mut out = Vec::new();
                let mut i = prev[1];
                while i != 0 {
                    out.push(pts[i]);
                    i = prev[i];
                }
                out.reverse();
                return Some(out);
            }
            done[u] = true;
            for v in 1..pts.len() {
                let d = best[u] + dist(pts[u], pts[v]);
                if !done[v] && d < best[v] && self.contains_leg(pts[u], pts[v]) {
                    best[v] = d;
                    prev[v] = u;
                }
            }
        }
        None
    }

    fn path_len(&self, a: [f64; 2], b: [f64; 2]) -> f64 {
        self.path(a, b).map_or(f64::MAX / 1e6, |p| {
            let pts: Vec<[f64; 2]> = std::iter::once(a).chain(p).chain([b]).collect();
            pts.windows(2).map(|w| dist(w[0], w[1])).sum()
        })
    }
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

/// Cover `ring` with passes on compass bearing `heading_deg`, `spacing_m` apart and
/// centred across the polygon. Returns the cells in flying order, each a lawnmower
/// of passes alternating in direction, with ends just inside the boundary. Fly them
/// with [`join_passes`]. No cells means the polygon is degenerate.
pub fn boustrophedon(
    ring: &[[f64; 2]],
    heading_deg: f64,
    spacing_m: f64,
    max_passes: usize,
) -> Result<Vec<Vec<Pass>>, String> {
    if ring.len() < 3 || !(spacing_m > 0.0 && spacing_m.is_finite() && heading_deg.is_finite()) {
        return Err("coverage needs a polygon, a heading and a positive spacing".into());
    }
    let h = heading_deg.to_radians();
    // math angle of the pass direction; rotate the world so passes run along +x
    let alpha = h.cos().atan2(h.sin());
    let poly: Vec<[f64; 2]> = ring.iter().map(|p| rotate(*p, -alpha)).collect();
    let (ymin, ymax) = poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p[1]), hi.max(p[1]))
    });
    let height = ymax - ymin;
    let lines = ((height / spacing_m).ceil() as usize).max(1);
    let too_many = || {
        format!("over {max_passes} passes exceed max_waypoints; raise the spacing (gsd or overlap)")
    };
    if lines > max_passes {
        return Err(too_many());
    }
    let first = ymin + (height - (lines as f64 - 1.0) * spacing_m) / 2.0;

    let mut cells: Vec<Vec<(f64, f64, f64)>> = Vec::new(); // (x0, x1, y)
    let mut below: Vec<((f64, f64), usize)> = Vec::new();
    let mut total = 0;
    for k in 0..lines {
        let y = first + k as f64 * spacing_m;
        let ivs = scan_intervals(&poly, y);
        total += ivs.len();
        if total > max_passes {
            return Err(too_many());
        }
        let touch = |a: (f64, f64), b: (f64, f64)| a.0 < b.1 && b.0 < a.1;
        let here = ivs
            .iter()
            .map(|&iv| {
                let under: Vec<_> = below.iter().filter(|b| touch(b.0, iv)).collect();
                let id = match under.as_slice() {
                    [(b, id)] if ivs.iter().filter(|&&o| touch(*b, o)).count() == 1 => *id,
                    _ => {
                        cells.push(Vec::new());
                        cells.len() - 1
                    }
                };
                cells[id].push((iv.0, iv.1, y));
                (iv, id)
            })
            .collect();
        below = here;
    }

    let cells = cells
        .into_iter()
        .map(|c| {
            c.into_iter()
                .enumerate()
                .map(|(k, (a, b, y))| {
                    let inset = INSET_M.min((b - a) / 4.0);
                    let (from, to) = (rotate([a + inset, y], alpha), rotate([b - inset, y], alpha));
                    if k % 2 == 0 {
                        Pass { from, to }
                    } else {
                        Pass { from: to, to: from }
                    }
                })
                .collect()
        })
        .collect();
    Ok(order(&Interior::new(ring), cells))
}

fn reversed(cell: &[Pass]) -> Vec<Pass> {
    cell.iter()
        .rev()
        .map(|p| Pass {
            from: p.to,
            to: p.from,
        })
        .collect()
}

/// The same lawnmower with every pass flown the other way.
fn mirrored(cell: &[Pass]) -> Vec<Pass> {
    cell.iter()
        .map(|p| Pass {
            from: p.to,
            to: p.from,
        })
        .collect()
}

fn entry(c: &[Pass]) -> [f64; 2] {
    c.first().map_or([0.0; 2], |p| p.from)
}

fn exit(c: &[Pass]) -> [f64; 2] {
    c.last().map_or([0.0; 2], |p| p.to)
}

/// Nearest neighbour from the first cell, then 2-opt on the order.
fn order(inside: &Interior, mut left: Vec<Vec<Pass>>) -> Vec<Vec<Pass>> {
    if left.len() < 2 {
        return left;
    }
    let routed = left.len() <= MAX_ROUTED_CELLS;
    let cost = |a, b| {
        if routed {
            inside.path_len(a, b)
        } else {
            dist(a, b)
        }
    };
    let mut tour = vec![left.remove(0)];
    while !left.is_empty() {
        let at = exit(&tour[tour.len() - 1]);
        let mut best: Option<(f64, usize, Vec<Pass>)> = None;
        for (i, c) in left.iter().enumerate() {
            let m = mirrored(c);
            for o in [c.clone(), m.clone(), reversed(c), reversed(&m)] {
                let d = cost(at, entry(&o));
                if best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, i, o));
                }
            }
        }
        let Some((_, i, o)) = best else { break };
        left.remove(i);
        tour.push(o);
    }
    let mut improved = routed;
    while improved {
        improved = false;
        for i in 1..tour.len() {
            for j in i..tour.len() {
                // reversing tour[i..=j] flies the same cells backwards
                let before = cost(exit(&tour[i - 1]), entry(&tour[i]))
                    + tour
                        .get(j + 1)
                        .map_or(0.0, |n| cost(exit(&tour[j]), entry(n)));
                let after = cost(exit(&tour[i - 1]), exit(&tour[j]))
                    + tour
                        .get(j + 1)
                        .map_or(0.0, |n| cost(entry(&tour[i]), entry(n)));
                if after < before - 1e-6 {
                    tour[i..=j].reverse();
                    for c in &mut tour[i..=j] {
                        *c = reversed(c);
                    }
                    improved = true;
                }
            }
        }
    }
    tour
}

/// The points to fly `passes` in order. Turns that would leave the polygon are
/// routed inside it. `turnaround_m` extends both ends of each pass beyond the area.
pub fn join_passes(
    inside: &Interior,
    passes: &[Pass],
    turnaround_m: f64,
) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::with_capacity(2 * passes.len());
    let mut last: Option<[f64; 2]> = None;
    for p in passes {
        let len = dist(p.from, p.to);
        let step = |k: usize| {
            if len > 0.0 {
                turnaround_m * (p.to[k] - p.from[k]) / len
            } else {
                0.0
            }
        };
        if let Some(end) = last
            && !inside.contains_leg(end, p.from)
        {
            let detour = inside.path(end, p.from).ok_or(
                "cannot stay inside the area: it has a neck under 0.2 m or crosses itself",
            )?;
            if turnaround_m > 0.0 {
                out.push(end);
            }
            out.extend(detour);
            if turnaround_m > 0.0 {
                out.push(p.from);
            }
        }
        out.push([p.from[0] - step(0), p.from[1] - step(1)]);
        out.push([p.to[0] + step(0), p.to[1] + step(1)]);
        last = Some(p.to);
    }
    Ok(out)
}
