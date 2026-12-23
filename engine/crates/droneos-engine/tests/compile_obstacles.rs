//! WAVE-11 prerequisite: `compile` warns when a route breaks obstacle or
//! surface clearance.

mod common;

use common::*;
use droneos_engine::api::{MAX_INPUT_BYTES, compile, compile_json};
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::patterns::CompileInput;
use droneos_engine::validate_ext::{ObstacleCode, ObstacleInput, check_obstacles};
use proptest::prelude::*;
use serde_json::{Value, json};

fn pt(e: f64, n: f64) -> Value {
    serde_json::to_value(enu().to_ll([e, n])).unwrap()
}

fn block(id: &str, e: f64, n: f64, half: f64, height_m: f64) -> Value {
    json!({"id": id, "base_m": 400.0, "height_m": height_m, "footprint": [
        pt(e - half, n - half), pt(e + half, n - half),
        pt(e + half, n + half), pt(e - half, n + half)]})
}

fn orbit(radius: f64, agl: f64, extra: Value) -> Value {
    let mut v = json!({
        "spec": {"pattern": "orbit", "speed_mps": 5,
                 "altitude": {"mode": "agl", "value_m": agl},
                 "center": pt(0.0, 0.0), "radius_m": radius, "laps": 1,
                 "points_per_lap": 16, "clockwise": true},
        "home": HOME,
        "terrain": {"kind": "flat", "elev_m": 400.0},
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    v
}

fn parse(v: Value) -> CompileInput {
    serde_json::from_value(v).expect("input parses")
}

fn run(v: Value) -> CompiledMission {
    compile(&parse(v)).expect("compiles")
}

fn count(c: &CompiledMission, code: &str) -> usize {
    let start = format!("route breaks {code} ");
    c.warnings.iter().filter(|w| w.starts_with(&start)).count()
}

#[test]
fn one_warning_per_code_over_all_flights() {
    // 30 m towers on the circle, canopy (surface 25 m up) everywhere
    let surface = json!({"kind": "flat", "elev_m": 425.0});
    let c = run(orbit(
        40.0,
        20.0,
        json!({"buildings": [block("a", 40.0, 0.0, 5.0, 30.0), block("b", -40.0, 0.0, 5.0, 30.0)],
               "surface": surface}),
    ));
    assert_eq!(count(&c, "obstacle_clearance"), 1, "{:?}", c.warnings);
    assert_eq!(count(&c, "surface_clearance"), 1, "{:?}", c.warnings);
}

#[test]
fn min_clearance_defaults_to_5_m_and_can_be_set() {
    // wall face 8 m outside the circle
    let wall = json!({"buildings": [block("w", 50.0, 0.0, 2.0, 50.0)]});
    let c = run(orbit(40.0, 20.0, wall.clone()));
    assert_eq!(count(&c, "obstacle_clearance"), 0, "{:?}", c.warnings);
    let mut wide = wall;
    wide["min_clearance_m"] = json!(12.0);
    let c = run(orbit(40.0, 20.0, wide));
    assert_eq!(count(&c, "obstacle_clearance"), 1, "{:?}", c.warnings);
}

#[test]
fn the_route_itself_is_not_changed() {
    let plain = run(orbit(40.0, 20.0, json!({})));
    let hit = run(orbit(
        40.0,
        20.0,
        json!({"buildings": [block("a", 40.0, 0.0, 5.0, 30.0)]}),
    ));
    assert_eq!(plain.waypoints, hit.waypoints);
}

#[test]
fn bad_obstacle_input_is_an_error() {
    for extra in [
        json!({"min_clearance_m": 0.0}),
        json!({"min_clearance_m": 101.0}),
        json!({"buildings": [{"id": "x", "base_m": 0.0, "height_m": 1.0, "footprint": []}]}),
        json!({"surface": {"kind": "grid", "lat0": 0.0, "lon0": 0.0, "dlat": 1.0,
                           "dlon": 1.0, "rows": 2, "cols": 2, "heights_m": [1.0]}}),
        json!({"buildings": vec![block("a", 0.0, 0.0, 1.0, 1.0); 20_001]}),
    ] {
        assert!(compile(&parse(orbit(40.0, 20.0, extra))).is_err());
    }
}

#[test]
fn the_size_cap_fits_a_site_pack() {
    // terrain.json and surface.json are capped at 2 MB each by the pack writer
    assert_eq!(MAX_INPUT_BYTES, 8 * 1024 * 1024);
    let mut json = orbit(40.0, 20.0, json!({})).to_string();
    json.push_str(&" ".repeat(MAX_INPUT_BYTES - json.len()));
    assert!(compile_json(&json).is_ok());
    json.push(' ');
    assert!(compile_json(&json).unwrap_err().contains("limit"));
}

#[test]
fn check_obstacles_range_checks_coordinates() {
    let good: ObstacleInput = serde_json::from_value(json!({
        "mission": {"mission_id": "m", "speed_mps": 5.0, "notes": [], "waypoints": [
            {"id": "wp1", "lat": 47.4, "lon": 8.5, "alt_m": 30.0, "action": "none", "hold_s": 0.0}]},
        "home": HOME,
        "terrain": {"kind": "flat", "elev_m": 0.0},
        "buildings": [block("a", 0.0, 0.0, 1.0, 1.0)],
        "min_clearance_m": 5.0,
    }))
    .unwrap();
    assert!(check_obstacles(&good).is_ok());
    for (lat, lon) in [(91.0, 0.0), (0.0, 181.0), (f64::NAN, 0.0)] {
        let mut i = good.clone();
        i.home.lat = lat;
        i.home.lon = lon;
        assert!(check_obstacles(&i).is_err(), "home {lat} {lon}");
        let mut i = good.clone();
        i.mission.waypoints[0].lat = lat;
        i.mission.waypoints[0].lon = lon;
        assert!(check_obstacles(&i).is_err(), "waypoint {lat} {lon}");
        let mut i = good.clone();
        i.buildings[0].footprint[0].lat = lat;
        i.buildings[0].footprint[0].lon = lon;
        assert!(check_obstacles(&i).is_err(), "footprint {lat} {lon}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Any violation found on any flight implies a warning with its code.
    #[test]
    fn any_violation_implies_a_warning(
        radius in 10.0..80.0f64, agl in 10.0..50.0f64,
        e in -100.0..100.0f64, n in -100.0..100.0f64, half in 1.0..30.0f64,
        height in 1.0..60.0f64, canopy in 0.0..40.0f64, clearance in 0.5..15.0f64,
        split: bool,
    ) {
        let mut v = orbit(radius, agl, json!({
            "buildings": [block("a", e, n, half, height)],
            "surface": {"kind": "flat", "elev_m": 400.0 + canopy},
            "min_clearance_m": clearance,
        }));
        if split {
            v["spec"]["modifiers"] = json!({"split_by_battery": true});
            v["limits"] = json!({"battery":
                {"battery_wh": 12.0, "cruise_power_w": 350.0, "reserve_pct": 25.0}});
        }
        let i = parse(v);
        let Ok(c) = compile(&i) else { return Ok(()) };
        for flight in c.flight_slices() {
            let found = check_obstacles(&ObstacleInput {
                mission: to_validator_mission(flight, 5.0),
                home: i.home,
                terrain: i.terrain.clone(),
                buildings: i.buildings.clone(),
                surface: i.surface.clone(),
                min_clearance_m: clearance,
            }).unwrap();
            for violation in found {
                let code = match violation.code {
                    ObstacleCode::ObstacleClearance => "obstacle_clearance",
                    ObstacleCode::SurfaceClearance => "surface_clearance",
                };
                prop_assert_eq!(count(&c, code), 1, "{:?}", c.warnings);
            }
        }
    }
}

#[test]
fn check_obstacles_json_matches_the_typed_call_and_caps_input() {
    let input = json!({
        "mission": {"mission_id": "m", "speed_mps": 5.0, "waypoints": [
            {"id": "wp1", "lat": 47.001, "lon": 8.0, "alt_m": 10.0, "action": "none", "hold_s": 0.0}
        ]},
        "home": {"lat": 47.0, "lon": 8.0},
        "terrain": {"kind": "flat", "elev_m": 0.0},
        "buildings": [{"id": "b1", "base_m": 0.0, "height_m": 30.0, "footprint": [
            {"lat": 47.0004, "lon": 7.9999},
            {"lat": 47.0004, "lon": 8.0001},
            {"lat": 47.0006, "lon": 8.0001}
        ]}],
        "min_clearance_m": 5.0
    });
    let typed: ObstacleInput = serde_json::from_value(input.clone()).unwrap();
    let out = droneos_engine::api::check_obstacles_json(&input.to_string()).unwrap();
    let got: Vec<droneos_engine::validate_ext::ObstacleViolation> =
        serde_json::from_str(&out).unwrap();
    assert!(!got.is_empty());
    assert_eq!(got, check_obstacles(&typed).unwrap());

    let huge = " ".repeat(droneos_engine::api::MAX_INPUT_BYTES + 1);
    let err = droneos_engine::api::check_obstacles_json(&huge).unwrap_err();
    assert!(err.contains("limit"), "{err}");
    assert!(droneos_engine::api::check_obstacles_json("{}").is_err());
}
