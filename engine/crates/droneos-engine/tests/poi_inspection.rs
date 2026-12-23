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

#[test]
fn shared_fixture_compiles() {
    let raw = include_str!("../../../fixtures/specs/poi_inspection.json");
    let spec: MissionSpec = serde_json::from_str(raw).unwrap();
    let c = compile_ok(&input(spec, flat()));
    assert_eq!(c.pattern, "poi_inspection");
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

fn spec(pois: &[(f64, f64, f64, f64)], agl: f64) -> Value {
    let pois: Vec<Value> = pois
        .iter()
        .enumerate()
        .map(|(k, (e, n, standoff, hold))| {
            let p = enu().to_ll([*e, *n]);
            json!({"id": format!("p{k}"), "lat": p.lat, "lon": p.lon,
                   "standoff_m": standoff, "hold_s": hold})
        })
        .collect();
    json!({"pattern": "poi_inspection", "speed_mps": 3,
           "altitude": {"mode": "agl", "value_m": agl}, "pois": pois})
}

/// A box around every POI, widened by the largest standoff.
fn around(pois: &[(f64, f64, f64, f64)]) -> Vec<LatLon> {
    let r = pois.iter().map(|p| p.2).fold(0.0, f64::max);
    let lo = |f: fn(&(f64, f64, f64, f64)) -> f64| pois.iter().map(f).fold(f64::MAX, f64::min) - r;
    let hi = |f: fn(&(f64, f64, f64, f64)) -> f64| pois.iter().map(f).fold(f64::MIN, f64::max) + r;
    let (x0, x1, y0, y1) = (lo(|p| p.0), hi(|p| p.0), lo(|p| p.1), hi(|p| p.1));
    ring_m(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn p1_to_p5(pois in proptest::collection::vec(
                    (-100.0..180.0f64, -100.0..180.0f64, 2.0..30.0f64, 0.0..20.0f64), 1..5),
                agl in 20.0..60.0f64) {
        properties(parse(spec(&pois, agl)), &around(&pois), agl);
    }
}

#[test]
fn stands_off_towards_home_looks_back_holds_and_shoots() {
    let pois = [(0.0, 100.0, 8.0, 5.0), (-60.0, 0.0, 10.0, 10.0)];
    let c = compile_ok(&input(parse(spec(&pois, 30.0)), flat()));
    let w = c.pattern_waypoints();
    assert_eq!(w.len(), 2);
    for (p, (want, hold, standoff)) in w
        .iter()
        .zip([([0.0, 92.0], 5.0, 8.0f64), ([-50.0, 0.0], 10.0, 10.0)])
    {
        let xy = enu().to_xy(LatLon::new(p.lat, p.lon));
        assert!((xy[0] - want[0]).hypot(xy[1] - want[1]) < 0.01, "{xy:?}");
        assert_eq!(p.hold_s, Some(hold));
        assert_eq!(p.action, Action::Photo);
        let pitch = -(30.0f64.atan2(standoff)).to_degrees();
        assert!((p.gimbal.unwrap().pitch_deg - pitch).abs() < 0.01);
    }
}

#[test]
fn poi_under_home_still_gets_a_standoff() {
    let c = compile_ok(&input(parse(spec(&[(0.0, 0.0, 5.0, 1.0)], 30.0)), flat()));
    let p = c.pattern_waypoints()[0];
    assert!((haversine_m(HOME, LatLon::new(p.lat, p.lon)) - 5.0).abs() < 0.01);
}
