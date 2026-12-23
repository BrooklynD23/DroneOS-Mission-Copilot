mod common;

use common::*;
use droneos_engine::geo::{LatLon, haversine_m};
use droneos_engine::patterns::MissionSpec;
use proptest::prelude::*;
use serde_json::{Value, json};

fn parse(v: Value) -> MissionSpec {
    serde_json::from_value(v).expect("spec parses")
}

fn xy(w: &droneos_engine::mission_v2::EngineWaypoint) -> [f64; 2] {
    enu().to_xy(LatLon::new(w.lat, w.lon))
}

#[test]
fn shared_fixture_compiles() {
    let raw = include_str!("../../../fixtures/specs/sector_search.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "sector_search");
    assert!(!c.waypoints.is_empty());
}

/// P1..P5 on flat ground and the fixture hill; `shape` is what P3 and P5 use.
fn properties(spec: MissionSpec, shape: &[LatLon], agl: f64) {
    for terrain in [flat(), hill()] {
        let i = input(spec.clone(), terrain.clone());
        check_p1(&i);
        check_p2(&i);
        let c = compile_ok(&i);
        check_p3(&c, shape, 1.0);
        check_p4(&c, agl, &terrain);
        check_p5(&c, shape, &terrain);
    }
}

fn at(e: f64, n: f64) -> Value {
    serde_json::to_value(enu().to_ll([e, n])).unwrap()
}

fn spec(e: f64, n: f64, r: f64, sectors: u8, agl: f64) -> Value {
    json!({"pattern": "sector_search", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": agl},
           "datum": at(e, n), "radius_m": r, "sectors": sectors})
}

fn disc(e: f64, n: f64, r: f64) -> Vec<LatLon> {
    let pts: Vec<[f64; 2]> = (0..72)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::TAU / 72.0;
            [e + (r + 1.0) * a.cos(), n + (r + 1.0) * a.sin()]
        })
        .collect();
    ring_m(&pts)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(e in -40.0..80.0f64, n in -40.0..80.0f64, r in 10.0..80.0f64,
                six: bool, agl in 20.0..60.0f64) {
        let sectors = if six { 6 } else { 3 };
        properties(parse(spec(e, n, r, sectors, agl)), &disc(e, n, r), agl);
    }
}

/// Bearings (deg) of every leg, checking each is one radius long.
fn bearings(sectors: u8) -> Vec<f64> {
    let r = 60.0;
    let c = compile_ok(&input(parse(spec(10.0, 20.0, r, sectors, 30.0)), flat()));
    let w = c.pattern_waypoints();
    assert_eq!(w.len(), 3 * usize::from(sectors) + 1);
    // every sector returns to the datum
    for (k, p) in w.iter().enumerate() {
        let d = haversine_m(enu().to_ll([10.0, 20.0]), LatLon::new(p.lat, p.lon));
        let want = if k % 3 == 0 { 0.0 } else { r };
        assert!((d - want).abs() < 0.2, "wp {k}: {d} from datum");
    }
    w.windows(2)
        .map(|p| {
            let (a, b) = (xy(p[0]), xy(p[1]));
            let d = [b[0] - a[0], b[1] - a[1]];
            assert!((d[0].hypot(d[1]) - r).abs() < 0.01);
            d[0].atan2(d[1]).to_degrees().rem_euclid(360.0).round() % 360.0
        })
        .collect()
}

#[test]
fn three_sectors_turn_120_degrees_and_cross_the_datum() {
    assert_eq!(
        bearings(3),
        [0.0, 120.0, 240.0, 240.0, 0.0, 120.0, 120.0, 240.0, 0.0]
    );
}

#[test]
fn six_sectors_repeat_the_pattern_turned_60_degrees() {
    let b = bearings(6);
    let first = bearings(3);
    for k in 0..9 {
        assert_eq!(b[k], first[k]);
        assert_eq!(b[k + 9], (first[k] + 60.0) % 360.0);
    }
}
