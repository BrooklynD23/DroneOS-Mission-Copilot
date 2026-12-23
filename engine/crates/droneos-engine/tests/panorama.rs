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

fn at(e: f64, n: f64) -> Value {
    serde_json::to_value(enu().to_ll([e, n])).unwrap()
}

#[test]
fn shared_fixture_compiles() {
    let raw = include_str!("../../../fixtures/specs/panorama.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "panorama");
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

fn spec(e: f64, n: f64, yaw: u32, pitch: &[f64], agl: f64) -> Value {
    json!({"pattern": "panorama", "speed_mps": 3, "altitude": {"mode": "agl", "value_m": agl},
           "point": at(e, n), "yaw_steps": yaw, "pitch_steps": pitch})
}

fn around(e: f64, n: f64) -> Vec<LatLon> {
    ring_m(&[
        [e - 2.0, n - 2.0],
        [e + 2.0, n - 2.0],
        [e + 2.0, n + 2.0],
        [e - 2.0, n + 2.0],
    ])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(e in -100.0..180.0f64, n in -100.0..180.0f64, yaw in 4u32..36,
                pitch in proptest::collection::vec(-90.0..30.0f64, 1..4), agl in 20.0..60.0f64) {
        properties(parse(spec(e, n, yaw, &pitch, agl)), &around(e, n), agl);
    }
}

#[test]
fn one_point_with_a_photo_per_yaw_and_pitch_step() {
    let c = compile_ok(&input(
        parse(spec(40.0, 40.0, 12, &[0.0, -30.0, -60.0], 30.0)),
        flat(),
    ));
    let w = c.pattern_waypoints();
    assert_eq!(w.len(), 36);
    for (k, p) in w.iter().enumerate() {
        assert_eq!((p.lat, p.lon), (w[0].lat, w[0].lon));
        assert_eq!(p.action, Action::Photo);
        assert_eq!(p.gimbal.unwrap().pitch_deg, [0.0, -30.0, -60.0][k / 12]);
    }
    assert_eq!(c.meta["yaw_step_deg"], 30.0);
    // the contract has no yaw field: say so instead of implying it is encoded
    assert!(
        c.warnings.iter().any(|w| w.contains("yaw")),
        "{:?}",
        c.warnings
    );
}
