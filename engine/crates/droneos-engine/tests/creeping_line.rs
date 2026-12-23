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
    let raw = include_str!("../../../fixtures/specs/creeping_line.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "creeping_line");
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

/// Compass bearing (0..180) and length of the longest leg.
fn main_axis(c: &droneos_engine::mission_v2::CompiledMission) -> (f64, f64) {
    c.pattern_waypoints()
        .windows(2)
        .map(|p| {
            let (a, b) = (xy(p[0]), xy(p[1]));
            let d = [b[0] - a[0], b[1] - a[1]];
            (
                d[0].atan2(d[1]).to_degrees().rem_euclid(180.0).round() % 180.0,
                d[0].hypot(d[1]),
            )
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

fn spec(area: &[[f64; 2]], spacing: f64, major: bool, agl: f64) -> Value {
    json!({"pattern": "creeping_line", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": agl},
           "area": ll(area), "track_spacing_m": spacing, "along_major_axis": major})
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(e in -60.0..40.0f64, n in -60.0..40.0f64, w in 30.0..100.0f64, h in 30.0..100.0f64,
                s in 10.0..30.0f64, major: bool, agl in 20.0..60.0f64) {
        let area = rect(e, n, w, h);
        properties(parse(spec(&area, s, major, agl)), &ring_m(&area), agl);
    }
}

#[test]
fn concave_area_passes_p1_to_p5_and_no_leg_leaves_it() {
    for major in [true, false] {
        let s = parse(spec(&U, 15.0, major, 30.0));
        properties(s.clone(), &ring_m(&U), 30.0);
        legs_inside(&compile_ok(&input(s, flat())), &U);
    }
}

#[test]
fn creeping_along_the_major_axis_flies_the_short_way_across() {
    let area = rect(0.0, 0.0, 120.0, 60.0);
    for (major, bearing, len) in [(true, 0.0, 60.0), (false, 90.0, 120.0)] {
        let c = compile_ok(&input(parse(spec(&area, 20.0, major, 30.0)), flat()));
        let got = main_axis(&c);
        assert_eq!(got.0, bearing, "along_major_axis {major}");
        assert!((got.1 - len).abs() < 0.2, "{got:?}");
    }
}
