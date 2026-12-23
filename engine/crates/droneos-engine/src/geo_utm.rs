//! UTM projection for routes spanning more than 5 km (WAVE-09 T09.3).
//!
//! geographiclib-rs has geodesics but no transverse Mercator, so it measures the
//! route and the projection is the Krüger series to third order (mm inside a
//! UTM zone).

use crate::geo::{Enu, LatLon};
use geographiclib_rs::{Geodesic, InverseGeodesic};

/// Longest route still projected on the local ENU tangent plane.
pub const ENU_MAX_M: f64 = 5_000.0;
/// Longest route the engine accepts.
pub const UTM_MAX_M: f64 = 50_000.0;

const WGS84_A: f64 = 6_378_137.0;
const WGS84_F: f64 = 1.0 / 298.257_223_563;
const K0: f64 = 0.9996;
const N: f64 = WGS84_F / (2.0 - WGS84_F);
/// Rectifying radius.
const A: f64 = WGS84_A / (1.0 + N) * (1.0 + N * N / 4.0 + N * N * N * N / 64.0);
const ALPHA: [f64; 3] = [
    N / 2.0 - 2.0 * N * N / 3.0 + 5.0 * N * N * N / 16.0,
    13.0 * N * N / 48.0 - 3.0 * N * N * N / 5.0,
    61.0 * N * N * N / 240.0,
];
const BETA: [f64; 3] = [
    N / 2.0 - 2.0 * N * N / 3.0 + 37.0 * N * N * N / 96.0,
    N * N / 48.0 + N * N * N / 15.0,
    17.0 * N * N * N / 480.0,
];
const DELTA: [f64; 3] = [
    2.0 * N - 2.0 * N * N / 3.0 - 2.0 * N * N * N,
    7.0 * N * N / 3.0 - 8.0 * N * N * N / 5.0,
    56.0 * N * N * N / 15.0,
];

/// UTM in the zone of an origin point. `to_xy`/`to_ll` are ground metres about
/// that origin (the grid scale there is divided out).
#[derive(Clone, Copy, Debug)]
pub struct Utm {
    /// Central meridian, degrees.
    lon0: f64,
    origin: [f64; 2],
    scale: f64,
}

impl Utm {
    pub fn new(origin: LatLon) -> Self {
        let zone = ((origin.lon + 180.0) / 6.0).floor().clamp(0.0, 59.0);
        let mut utm = Self {
            lon0: zone * 6.0 - 177.0,
            origin: [0.0, 0.0],
            scale: K0,
        };
        utm.origin = utm.forward(origin);
        let x = (utm.origin[0] - 500_000.0) / crate::geo::EARTH_R_M;
        utm.scale = K0 * (1.0 + x * x / (2.0 * K0 * K0));
        utm
    }

    /// (easting, northing) with the 500 km false easting and no false northing
    /// (south of the equator northings are negative).
    pub fn forward(&self, p: LatLon) -> [f64; 2] {
        let s = p.lat.to_radians().sin();
        let c = 2.0 * N.sqrt() / (1.0 + N);
        let t = (s.atanh() - c * (c * s).atanh()).sinh();
        let dl = ((p.lon - self.lon0 + 540.0).rem_euclid(360.0) - 180.0).to_radians();
        let xi = t.atan2(dl.cos());
        let eta = (dl.sin() / t.hypot(1.0)).atanh();
        let (mut x, mut y) = (eta, xi);
        for (j, a) in ALPHA.iter().enumerate() {
            let k = 2.0 * (j + 1) as f64;
            x += a * (k * xi).cos() * (k * eta).sinh();
            y += a * (k * xi).sin() * (k * eta).cosh();
        }
        [500_000.0 + K0 * A * x, K0 * A * y]
    }

    fn inverse(&self, en: [f64; 2]) -> LatLon {
        let (xi, eta) = (en[1] / (K0 * A), (en[0] - 500_000.0) / (K0 * A));
        let (mut x, mut y) = (xi, eta);
        for (j, b) in BETA.iter().enumerate() {
            let k = 2.0 * (j + 1) as f64;
            x -= b * (k * xi).sin() * (k * eta).cosh();
            y -= b * (k * xi).cos() * (k * eta).sinh();
        }
        let chi = (x.sin() / y.cosh()).asin();
        let mut lat = chi;
        for (j, d) in DELTA.iter().enumerate() {
            lat += d * (2.0 * (j + 1) as f64 * chi).sin();
        }
        let lon = self.lon0 + y.sinh().atan2(x.cos()).to_degrees();
        LatLon::new(lat.to_degrees(), (lon + 540.0).rem_euclid(360.0) - 180.0)
    }

    pub fn to_xy(&self, p: LatLon) -> [f64; 2] {
        let en = self.forward(p);
        [
            (en[0] - self.origin[0]) / self.scale,
            (en[1] - self.origin[1]) / self.scale,
        ]
    }

    pub fn to_ll(&self, xy: [f64; 2]) -> LatLon {
        self.inverse([
            self.origin[0] + xy[0] * self.scale,
            self.origin[1] + xy[1] * self.scale,
        ])
    }
}

/// The planar frame a route is built in.
#[derive(Clone, Copy, Debug)]
pub enum Projection {
    Enu(Enu),
    Utm(Utm),
}

impl Projection {
    /// ENU up to `ENU_MAX_M` of line, UTM up to `UTM_MAX_M`, an error beyond.
    /// The origin is the first point.
    pub fn for_route(line: &[LatLon]) -> Result<Self, String> {
        let first = *line.first().ok_or("line is empty")?;
        let geodesic = Geodesic::wgs84();
        let length: f64 = line
            .windows(2)
            .map(|w| {
                let m: f64 = geodesic.inverse(w[0].lat, w[0].lon, w[1].lat, w[1].lon);
                m
            })
            .sum();
        if length > UTM_MAX_M {
            return Err(format!(
                "line is {:.1} km long; routes are limited to {:.0} km, split it",
                length / 1000.0,
                UTM_MAX_M / 1000.0
            ));
        }
        if line.iter().any(|p| (p.lon - first.lon).abs() > 180.0) {
            return Err("line crosses the antimeridian; split it there".into());
        }
        if length <= ENU_MAX_M {
            return Ok(Self::Enu(Enu::new(first)));
        }
        if line.iter().any(|p| !(-80.0..=84.0).contains(&p.lat)) {
            return Err("line is outside the UTM latitudes -80..84".into());
        }
        Ok(Self::Utm(Utm::new(first)))
    }

    pub fn to_xy(&self, p: LatLon) -> [f64; 2] {
        match self {
            Self::Enu(e) => e.to_xy(p),
            Self::Utm(u) => u.to_xy(p),
        }
    }

    pub fn to_ll(&self, xy: [f64; 2]) -> LatLon {
        match self {
            Self::Enu(e) => e.to_ll(xy),
            Self::Utm(u) => u.to_ll(xy),
        }
    }
}
