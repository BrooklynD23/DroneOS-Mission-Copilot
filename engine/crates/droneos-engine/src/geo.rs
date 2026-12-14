//! Geodesy and planar geometry. Pure functions only.

use serde::{Deserialize, Serialize};

/// Mean Earth radius in metres; the value turf.js uses, so lengths match the TS validator.
pub const EARTH_R_M: f64 = 6_371_008.8;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    pub const fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }
    /// Planar (lon, lat) pair, the coordinate order turf uses for its planar predicates.
    pub const fn xy(self) -> [f64; 2] {
        [self.lon, self.lat]
    }
}

/// Great-circle distance (haversine), identical to `@turf/length` for a 2-point line.
pub fn haversine_m(a: LatLon, b: LatLon) -> f64 {
    let (p1, p2) = (a.lat.to_radians(), b.lat.to_radians());
    let dp = p2 - p1;
    let dl = (b.lon - a.lon).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_R_M * h.sqrt().atan2((1.0 - h).sqrt())
}

/// Local east/north tangent plane about an origin (equirectangular).
///
/// ponytail: error grows with distance from the origin (~0.1% at 5 km); fine for
/// single-site missions. Upgrade path: UTM via `geographiclib-rs` once corridor
/// missions span tens of km (PLAN-11 §3).
#[derive(Clone, Copy, Debug)]
pub struct Enu {
    origin: LatLon,
    m_per_deg_lat: f64,
    m_per_deg_lon: f64,
}

impl Enu {
    pub fn new(origin: LatLon) -> Self {
        let m_per_deg_lat = EARTH_R_M * std::f64::consts::PI / 180.0;
        Self {
            origin,
            m_per_deg_lat,
            m_per_deg_lon: m_per_deg_lat * origin.lat.to_radians().cos(),
        }
    }
    pub fn to_xy(&self, p: LatLon) -> [f64; 2] {
        [
            (p.lon - self.origin.lon) * self.m_per_deg_lon,
            (p.lat - self.origin.lat) * self.m_per_deg_lat,
        ]
    }
    pub fn to_ll(&self, xy: [f64; 2]) -> LatLon {
        LatLon {
            lat: self.origin.lat + xy[1] / self.m_per_deg_lat,
            lon: self.origin.lon + xy[0] / self.m_per_deg_lon,
        }
    }
}

/// Vertex average; good enough as a projection origin.
pub fn centroid(ring: &[LatLon]) -> LatLon {
    let n = ring.len().max(1) as f64;
    let (lat, lon) = ring
        .iter()
        .fold((0.0, 0.0), |(a, b), p| (a + p.lat, b + p.lon));
    LatLon::new(lat / n, lon / n)
}

fn on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    if cross.abs() > 1e-12 * (1.0 + a[0].abs() + a[1].abs()) {
        return false;
    }
    p[0] >= a[0].min(b[0]) - 1e-12
        && p[0] <= a[0].max(b[0]) + 1e-12
        && p[1] >= a[1].min(b[1]) - 1e-12
        && p[1] <= a[1].max(b[1]) + 1e-12
}

/// Point in polygon (implicitly closed ring). Boundary counts as inside,
/// matching `@turf/boolean-point-in-polygon` with its default `ignoreBoundary: false`.
pub fn point_in_ring(p: [f64; 2], ring: &[[f64; 2]]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        if on_segment(p, a, b) {
            return true;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Closed-segment intersection test (touching counts).
pub fn segments_intersect(p1: [f64; 2], p2: [f64; 2], q1: [f64; 2], q2: [f64; 2]) -> bool {
    let d1 = orient(q1, q2, p1);
    let d2 = orient(q1, q2, p2);
    let d3 = orient(p1, p2, q1);
    let d4 = orient(p1, p2, q2);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    on_segment(p1, q1, q2)
        || on_segment(p2, q1, q2)
        || on_segment(q1, p1, p2)
        || on_segment(q2, p1, p2)
}

/// Proper crossing only (endpoints on the boundary do not count).
pub fn segments_cross(p1: [f64; 2], p2: [f64; 2], q1: [f64; 2], q2: [f64; 2]) -> bool {
    let d1 = orient(q1, q2, p1);
    let d2 = orient(q1, q2, p2);
    let d3 = orient(p1, p2, q1);
    let d4 = orient(p1, p2, q2);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Does segment a-b touch the ring's boundary or interior?
pub fn segment_intersects_ring(a: [f64; 2], b: [f64; 2], ring: &[[f64; 2]]) -> bool {
    if point_in_ring(a, ring) || point_in_ring(b, ring) {
        return true;
    }
    let n = ring.len();
    (0..n).any(|i| segments_intersect(a, b, ring[i], ring[(i + 1) % n]))
}

/// Is segment a-b fully inside the ring? Exact for concave rings: both ends inside,
/// no proper crossing of any edge, and the midpoint inside.
pub fn segment_within_ring(a: [f64; 2], b: [f64; 2], ring: &[[f64; 2]]) -> bool {
    if !point_in_ring(a, ring) || !point_in_ring(b, ring) {
        return false;
    }
    let n = ring.len();
    if (0..n).any(|i| segments_cross(a, b, ring[i], ring[(i + 1) % n])) {
        return false;
    }
    point_in_ring([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], ring)
}

pub fn ring_xy(ring: &[LatLon]) -> Vec<[f64; 2]> {
    ring.iter().map(|p| p.xy()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQ: [[f64; 2]; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    // U shape: notch from x 4..6, y 4..10
    const U: [[f64; 2]; 8] = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [6.0, 10.0],
        [6.0, 4.0],
        [4.0, 4.0],
        [4.0, 10.0],
        [0.0, 10.0],
    ];

    #[test]
    fn pip_inside_outside_boundary() {
        assert!(point_in_ring([5.0, 5.0], &SQ));
        assert!(!point_in_ring([11.0, 5.0], &SQ));
        assert!(point_in_ring([10.0, 5.0], &SQ));
        assert!(point_in_ring([0.0, 0.0], &SQ));
        assert!(!point_in_ring([5.0, 6.0], &U));
    }

    #[test]
    fn concave_leg_leaving_ring_detected() {
        // both ends inside the U arms, leg crosses the notch
        assert!(!segment_within_ring([2.0, 8.0], [8.0, 8.0], &U));
        assert!(segment_within_ring([2.0, 2.0], [8.0, 2.0], &U));
    }

    #[test]
    fn segment_ring_intersection() {
        assert!(segment_intersects_ring([-1.0, 5.0], [11.0, 5.0], &SQ));
        assert!(!segment_intersects_ring([-1.0, 11.0], [11.0, 11.0], &SQ));
        assert!(segment_intersects_ring([-1.0, 10.0], [11.0, 10.0], &SQ));
    }

    #[test]
    fn haversine_known_distance() {
        // 1 degree of latitude on the mean sphere
        let d = haversine_m(LatLon::new(0.0, 0.0), LatLon::new(1.0, 0.0));
        assert!((d - 111_195.08).abs() < 0.1, "{d}");
    }

    #[test]
    fn enu_round_trip() {
        let enu = Enu::new(LatLon::new(47.3977, 8.5456));
        let p = LatLon::new(47.4012, 8.5501);
        let q = enu.to_ll(enu.to_xy(p));
        assert!((p.lat - q.lat).abs() < 1e-12 && (p.lon - q.lon).abs() < 1e-12);
        let xy = enu.to_xy(p);
        let d = (xy[0].powi(2) + xy[1].powi(2)).sqrt();
        let h = haversine_m(LatLon::new(47.3977, 8.5456), p);
        assert!((d - h).abs() / h < 1e-3, "{d} vs {h}");
    }
}
