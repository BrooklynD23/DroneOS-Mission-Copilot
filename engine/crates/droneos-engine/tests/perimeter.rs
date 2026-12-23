mod common;

use common::*;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::MissionSpec;
use proptest::prelude::*;
use serde_json::{Value, json};

fn parse(v: Value) -> MissionSpec {
    serde_json::from_value(v).expect("spec parses")
}

#[test]
fn shared_fixture_compiles() {
    let raw = include_str!("../../../fixtures/specs/perimeter.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "perimeter");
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

fn spec(boundary: &[LatLon], offset: f64, agl: f64) -> Value {
    json!({"pattern": "perimeter", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": agl},
           "boundary": boundary, "offset_m": offset, "camera_inward": true})
}

fn rect(w: f64, h: f64) -> Vec<LatLon> {
    ring_m(&[
        [20.0, 20.0],
        [20.0 + w, 20.0],
        [20.0 + w, 20.0 + h],
        [20.0, 20.0 + h],
    ])
}

/// Distance in metres from `p` to the closed polyline `ring`.
fn distance(p: [f64; 2], ring: &[LatLon]) -> f64 {
    let xy: Vec<[f64; 2]> = ring.iter().map(|q| enu().to_xy(*q)).collect();
    (0..xy.len())
        .map(|i| {
            let (a, b) = (xy[i], xy[(i + 1) % xy.len()]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
            let t = t.clamp(0.0, 1.0);
            (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
        })
        .fold(f64::MAX, f64::min)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(w in 60.0..160.0f64, h in 60.0..160.0f64, offset in -20.0..30.0f64,
                agl in 20.0..60.0f64) {
        properties(parse(spec(&rect(w, h), offset, agl)), &rect(w, h), agl);
    }
}

#[test]
fn offset_distance_on_a_square_is_within_half_a_metre() {
    let square = rect(100.0, 100.0);
    for offset in [-30.0, -5.0, 0.0, 10.0, 40.0, 100.0] {
        let c = compile_ok(&input(parse(spec(&square, offset, 30.0)), flat()));
        let w = c.pattern_waypoints();
        let xy: Vec<[f64; 2]> = w
            .iter()
            .map(|p| enu().to_xy(LatLon::new(p.lat, p.lon)))
            .collect();
        assert_eq!(xy.first(), xy.last(), "loop is closed");
        for s in xy.windows(2) {
            // corners and leg midpoints
            for p in [s[0], [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0]] {
                let d = distance(p, &square);
                assert!((d - offset.abs()).abs() < 0.5, "offset {offset}: {d}");
            }
        }
        let flagged = c.warnings.iter().any(|w| w.contains("outside"));
        assert_eq!(flagged, offset > 0.0, "offset {offset}");
        let inside = xy
            .iter()
            .all(|p| p[0] > 19.5 && p[0] < 120.5 && p[1] > 19.5 && p[1] < 120.5);
        assert_eq!(inside, offset <= 0.0, "offset {offset}");
    }
}

#[test]
fn vanishing_inset_is_an_error_and_split_inset_warns() {
    let i = input(parse(spec(&rect(20.0, 20.0), -15.0, 30.0)), flat());
    let e = droneos_engine::api::compile(&i).unwrap_err();
    assert!(e.contains("offset_m"), "{e}");
    // two 60 m blocks joined by a 4 m neck
    let dumbbell = ring_m(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 28.0],
        [90.0, 28.0],
        [90.0, 0.0],
        [160.0, 0.0],
        [160.0, 60.0],
        [90.0, 60.0],
        [90.0, 32.0],
        [60.0, 32.0],
        [60.0, 60.0],
        [0.0, 60.0],
    ]);
    let c = compile_ok(&input(parse(spec(&dumbbell, -10.0, 30.0)), flat()));
    assert!(
        c.warnings.iter().any(|w| w.contains("separate loops")),
        "{:?}",
        c.warnings
    );
}
