mod common;

use common::*;
use droneos_engine::geo::{LatLon, point_in_ring};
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
    let raw = include_str!("../../../fixtures/specs/spray_swath.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "spray_swath");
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

/// A U with arms 40 m wide and a 40 m notch.
const U: [[f64; 2]; 8] = [
    [-60.0, -40.0],
    [60.0, -40.0],
    [60.0, 60.0],
    [20.0, 60.0],
    [20.0, 0.0],
    [-20.0, 0.0],
    [-20.0, 60.0],
    [-60.0, 60.0],
];

fn rect(e: f64, n: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[e, n], [e + w, n], [e + w, n + h], [e, n + h]]
}

fn ll(pts: &[[f64; 2]]) -> Value {
    serde_json::to_value(ring_m(pts)).unwrap()
}

/// Every leg of the flown route stays inside `shape` (sampled every metre or so).
fn legs_inside(c: &droneos_engine::mission_v2::CompiledMission, shape: &[[f64; 2]]) {
    let w = c.pattern_waypoints();
    for pair in w.windows(2) {
        let (a, b) = (xy(pair[0]), xy(pair[1]));
        for i in 0..=100 {
            let t = f64::from(i) / 100.0;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            assert!(
                point_in_ring(p, shape),
                "leg {}-{} leaves the area at {p:?}",
                pair[0].id,
                pair[1].id
            );
        }
    }
}

fn spec(field: &[[f64; 2]], swath: f64, headland: f64, agl: f64) -> Value {
    json!({"pattern": "spray_swath", "speed_mps": 4, "altitude": {"mode": "agl", "value_m": agl},
           "field": ll(field), "swath_m": swath, "headland_m": headland, "heading_deg": 90})
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(e in -60.0..40.0f64, n in -60.0..40.0f64, w in 30.0..80.0f64, h in 30.0..80.0f64,
                swath in 4.0..10.0f64, headland in 0.0..12.0f64, agl in 3.0..10.0f64) {
        let field = rect(e, n, w, h);
        properties(parse(spec(&field, swath, headland, agl)), &ring_m(&field), agl);
    }
}

#[test]
fn concave_field_passes_p1_to_p5_and_no_leg_leaves_it() {
    for headland in [0.0, 6.0] {
        let s = parse(spec(&U, 8.0, headland, 5.0));
        properties(s.clone(), &ring_m(&U), 5.0);
        legs_inside(&compile_ok(&input(s, flat())), &U);
    }
}

#[test]
fn headland_loop_first_then_swaths_inside_it() {
    let field = rect(0.0, 0.0, 100.0, 60.0);
    let c = compile_ok(&input(parse(spec(&field, 10.0, 10.0, 5.0)), flat()));
    let w: Vec<[f64; 2]> = c.pattern_waypoints().iter().map(|p| xy(p)).collect();
    // one closed loop, 5 m in from the edge
    for p in &w[..5] {
        let edge = p[0].min(100.0 - p[0]).min(p[1].min(60.0 - p[1]));
        assert!((edge - 5.0).abs() < 0.05, "{p:?}");
    }
    assert!((w[0][0] - w[4][0]).hypot(w[0][1] - w[4][1]) < 1e-6);
    // then 4 swaths, 10 m apart, stopping at the headland
    let swaths = &w[5..];
    assert_eq!(swaths.len(), 8);
    for s in swaths.chunks(2) {
        assert!((s[0][1] - s[1][1]).abs() < 1e-6);
        assert!(((s[0][0] - s[1][0]).abs() - 80.0).abs() < 0.2, "{s:?}");
        // 40 m between the headlands, centred: lines at 15, 25, 35, 45
        assert!((14.9..45.1).contains(&s[0][1]), "{s:?}");
    }
    for p in swaths.chunks(2).collect::<Vec<_>>().windows(2) {
        assert!(((p[1][0][1] - p[0][0][1]).abs() - 10.0).abs() < 0.01);
    }
    assert_eq!(c.meta["headland_loops"], 1.0);
    assert_eq!(c.meta["passes"], 4.0);
}

#[test]
fn a_wide_headland_gets_several_loops_and_none_without_headland() {
    let field = rect(0.0, 0.0, 100.0, 60.0);
    for (headland, loops) in [(0.0, 0.0), (15.0, 2.0)] {
        let c = compile_ok(&input(parse(spec(&field, 10.0, headland, 5.0)), flat()));
        assert_eq!(c.meta["headland_loops"], loops);
    }
}

#[test]
fn a_headland_that_swallows_the_field_warns() {
    let field = rect(0.0, 0.0, 40.0, 30.0);
    let c = compile_ok(&input(parse(spec(&field, 10.0, 20.0, 5.0)), flat()));
    assert!(
        c.warnings.iter().any(|w| w.contains("no room for swaths")),
        "{:?}",
        c.warnings
    );
    assert_eq!(c.meta["passes"], 0.0);
}
