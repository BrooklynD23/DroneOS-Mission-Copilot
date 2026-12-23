//! UTM projection and the long-route guard (WAVE-09 T09.3).

mod common;

use common::{HOME, enu};
use droneos_engine::geo::LatLon;
use droneos_engine::geo_utm::{Projection, Utm};
use geographiclib_rs::{Geodesic, InverseGeodesic};
use proptest::prelude::*;

fn geodesic_m(a: LatLon, b: LatLon) -> f64 {
    Geodesic::wgs84().inverse(a.lat, a.lon, b.lat, b.lon)
}

fn len(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn matches_the_meridian_arc_on_the_central_meridian() {
    // WGS84 meridian arc 0..45 deg = 4_984_944.378 m, times k0 = 0.9996
    let [e, n] = Utm::new(LatLon::new(45.0, 9.0)).forward(LatLon::new(45.0, 9.0));
    assert!((e - 500_000.0).abs() < 1e-3, "{e}");
    assert!((n - 4_982_950.400).abs() < 0.01, "{n}");
}

proptest! {
    #[test]
    fn round_trips_and_keeps_ground_distance(
        lat in -70.0f64..70.0, lon in -179.0f64..179.0,
        e in -20_000.0f64..20_000.0, n in -20_000.0f64..20_000.0,
    ) {
        let o = LatLon::new(lat, lon);
        let p = LatLon::new(lat + n / 111_200.0, lon + e / (111_200.0 * lat.to_radians().cos()));
        let utm = Utm::new(o);
        let q = utm.to_ll(utm.to_xy(p));
        prop_assert!((q.lat - p.lat).abs() < 1e-7 && (q.lon - p.lon).abs() < 1e-7, "{p:?} {q:?}");
        let d = len(utm.to_xy(o), utm.to_xy(p));
        let g = geodesic_m(o, p);
        prop_assert!((d - g).abs() <= 1e-3 * g + 0.01, "{d} vs {g}");
    }
}

#[test]
fn enu_and_utm_agree_within_half_a_percent_at_5_km() {
    let utm = Utm::new(HOME);
    for deg in (0..360).step_by(15) {
        let a = f64::from(deg).to_radians();
        let p = enu().to_ll([5000.0 * a.sin(), 5000.0 * a.cos()]);
        let d = len(utm.to_xy(HOME), utm.to_xy(p));
        assert!((d - 5000.0).abs() / 5000.0 < 0.005, "{deg}: {d}");
    }
}

#[test]
fn short_routes_use_enu_long_ones_utm_and_too_long_is_an_error() {
    let route = |m: f64| [HOME, enu().to_ll([m, 0.0])];
    assert!(matches!(
        Projection::for_route(&route(4_000.0)),
        Ok(Projection::Enu(_))
    ));
    assert!(matches!(
        Projection::for_route(&route(6_000.0)),
        Ok(Projection::Utm(_))
    ));
    let e = Projection::for_route(&route(60_000.0)).unwrap_err();
    assert!(e.contains("50 km") && e.contains("60."), "{e}");
}
