mod common;

use common::*;
use droneos_engine::geo::LatLon;
use droneos_engine::mission_v2::Action;
use droneos_engine::patterns::MissionSpec;
use proptest::prelude::*;
use serde_json::{Value, json};

fn parse(v: Value) -> MissionSpec {
    serde_json::from_value(v).expect("spec parses")
}

#[test]
fn shared_fixture_compiles() {
    let raw = include_str!("../../../fixtures/specs/patrol_loop.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "patrol_loop");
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

fn spec(route: &[LatLon], loops: u32, dwell: Value, agl: f64) -> Value {
    json!({"pattern": "patrol_loop", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": agl},
           "route": route, "loops": loops, "dwell": dwell})
}

fn rect(w: f64, h: f64) -> Vec<LatLon> {
    ring_m(&[
        [20.0, 20.0],
        [20.0 + w, 20.0],
        [20.0 + w, 20.0 + h],
        [20.0, 20.0 + h],
    ])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(w in 40.0..170.0f64, h in 40.0..170.0f64, loops in 1u32..4,
                hold in 0.0..30.0f64, agl in 20.0..60.0f64) {
        let dwell = json!([{"index": 2, "hold_s": hold}]);
        properties(parse(spec(&rect(w, h), loops, dwell, agl)), &rect(w, h), agl);
    }
}

#[test]
fn loops_close_and_dwell_every_time() {
    let route = rect(100.0, 80.0);
    let c = compile_ok(&input(
        parse(spec(&route, 3, json!([{"index": 1, "hold_s": 10}]), 30.0)),
        flat(),
    ));
    let w = c.pattern_waypoints();
    assert_eq!(w.len(), 3 * 4 + 1);
    assert_eq!((w[0].lat, w[0].lon), (w[12].lat, w[12].lon));
    for (k, p) in w.iter().enumerate() {
        let dwell = k < 12 && k % 4 == 1;
        assert_eq!(p.hold_s, dwell.then_some(10.0), "{k}");
        assert_eq!(p.action == Action::Hover, dwell, "{k}");
    }
}

#[test]
fn bad_dwell_and_huge_patrols_are_errors() {
    let route = rect(100.0, 80.0);
    for (dwell, what) in [
        (json!([{"index": 4, "hold_s": 1}]), "dwell.index"),
        (
            json!([{"index": 1, "hold_s": 1}, {"index": 1, "hold_s": 2}]),
            "twice",
        ),
    ] {
        let i = input(parse(spec(&route, 1, dwell, 30.0)), flat());
        let e = droneos_engine::api::compile(&i).unwrap_err();
        assert!(e.contains(what), "{e}");
    }
    let many: Vec<LatLon> = (0..200)
        .map(|k| enu().to_ll([f64::from(k), f64::from(k % 2)]))
        .collect();
    let i = input(parse(spec(&many, 20, json!([]), 30.0)), flat());
    assert!(
        droneos_engine::api::compile(&i)
            .unwrap_err()
            .contains("max_waypoints")
    );
}

#[test]
fn fixed_altitude_over_the_hill_is_flagged() {
    let mut v = spec(&rect(160.0, 160.0), 1, json!([]), 30.0);
    v["terrain_follow"] = json!(false);
    let c = compile_ok(&input(parse(v), hill()));
    assert!(
        c.warnings.iter().any(|w| w.contains("terrain_follow")),
        "{:?}",
        c.warnings
    );
}
