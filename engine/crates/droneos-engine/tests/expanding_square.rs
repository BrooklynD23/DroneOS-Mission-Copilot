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
    let raw = include_str!("../../../fixtures/specs/expanding_square.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "expanding_square");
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

fn square(e: f64, n: f64, half: f64) -> Vec<LatLon> {
    ring_m(&[
        [e - half, n - half],
        [e + half, n - half],
        [e + half, n + half],
        [e - half, n + half],
    ])
}

fn spec(e: f64, n: f64, spacing: f64, legs: u32, agl: f64) -> Value {
    json!({"pattern": "expanding_square", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": agl},
           "datum": at(e, n), "track_spacing_m": spacing, "legs": legs})
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(e in -40.0..80.0f64, n in -40.0..80.0f64, s in 5.0..25.0f64,
                legs in 4u32..12, agl in 20.0..60.0f64) {
        let half = f64::from(legs / 2 + 1) * s;
        properties(parse(spec(e, n, s, legs, agl)), &square(e, n, half), agl);
    }
}

#[test]
fn legs_are_1_1_2_2_3_3_spacings_turning_right_from_the_datum() {
    let c = compile_ok(&input(parse(spec(10.0, 20.0, 25.0, 9, 30.0)), flat()));
    let w = c.pattern_waypoints();
    assert_eq!(w.len(), 10);
    let start = xy(w[0]);
    assert!((start[0] - 10.0).abs() < 1e-6 && (start[1] - 20.0).abs() < 1e-6);
    let want = [1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0];
    for (k, pair) in w.windows(2).enumerate() {
        let (a, b) = (xy(pair[0]), xy(pair[1]));
        let d = [b[0] - a[0], b[1] - a[1]];
        assert!(
            (d[0].hypot(d[1]) - want[k] * 25.0).abs() < 0.01,
            "leg {k}: {d:?}"
        );
        // north, east, south, west, ...
        let bearing = d[0].atan2(d[1]).to_degrees().rem_euclid(360.0);
        let off = (bearing - 90.0 * (k % 4) as f64 + 180.0).rem_euclid(360.0) - 180.0;
        assert!(off.abs() < 0.01, "leg {k}: bearing {bearing}");
    }
    assert!(haversine_m(enu().to_ll([10.0, 20.0]), LatLon::new(w[0].lat, w[0].lon)) < 0.01);
    assert_eq!(c.meta["track_spacing_m"], 25.0);
}
