mod common;

use common::*;
use droneos_engine::geo::{LatLon, haversine_m};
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
    let raw = include_str!("../../../fixtures/specs/orbit.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "orbit");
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

fn spec(e: f64, n: f64, r: f64, laps: u32, ppl: u32, cw: bool, agl: f64) -> Value {
    json!({"pattern": "orbit", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": agl},
           "center": at(e, n), "radius_m": r, "laps": laps, "points_per_lap": ppl, "clockwise": cw})
}

/// A polygon around the circle, slightly generous.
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
    fn p1_to_p5(e in -60.0..120.0f64, n in -60.0..120.0f64, r in 10.0..80.0f64,
                laps in 1u32..3, ppl in 8u32..24, cw: bool, agl in 20.0..60.0f64) {
        properties(parse(spec(e, n, r, laps, ppl, cw, agl)), &disc(e, n, r), agl);
    }
}

#[test]
fn radius_is_held_even_between_terrain_samples() {
    for terrain in [flat(), hill()] {
        let c = compile_ok(&input(
            parse(spec(120.0, 120.0, 90.0, 1, 8, true, 30.0)),
            terrain,
        ));
        let center = enu().to_ll([120.0, 120.0]);
        for w in c.pattern_waypoints() {
            let d = haversine_m(center, LatLon::new(w.lat, w.lon));
            assert!((d - 90.0).abs() < 0.5, "{} {d}", w.id);
        }
    }
}

#[test]
fn camera_looks_at_the_centre_and_direction_follows_clockwise() {
    for (cw, sign) in [(true, 1.0), (false, -1.0)] {
        let c = compile_ok(&input(parse(spec(0.0, 0.0, 30.0, 1, 16, cw, 30.0)), flat()));
        let w = c.pattern_waypoints();
        assert_eq!(w.len(), 17); // closed circle
        for p in &w {
            let g = p.gimbal.expect("gimbal");
            assert_eq!(serde_json::to_value(g.mode).unwrap(), "poi");
            assert!((g.pitch_deg + 45.0).abs() < 1e-6, "{}", g.pitch_deg);
            assert_eq!(p.action, Action::Photo);
        }
        let bearing = |k: usize| {
            let p = enu().to_xy(LatLon::new(w[k].lat, w[k].lon));
            p[0].atan2(p[1]).to_degrees()
        };
        let step = (bearing(1) - bearing(0) + 540.0).rem_euclid(360.0) - 180.0;
        assert!((step - sign * 22.5).abs() < 1e-6, "{step}");
        assert!((c.meta["center_lat"] - HOME.lat).abs() < 1e-9);
    }
}

#[test]
fn over_budget_and_bad_input_are_errors() {
    let mut i = input(parse(spec(0.0, 0.0, 30.0, 5, 72, true, 30.0)), flat());
    i.max_waypoints = 100;
    let e = droneos_engine::api::compile(&i).unwrap_err();
    assert!(e.contains("max_waypoints"), "{e}");
    let i = input(parse(spec(0.0, 0.0, 1.0, 1, 8, true, 30.0)), flat());
    assert!(
        droneos_engine::api::compile(&i)
            .unwrap_err()
            .contains("radius_m")
    );
}
