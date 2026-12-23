//! WAVE-09 review: a route the validator flags must carry a warning.

mod common;

use common::*;
use droneos_engine::api::{ValidateInput, compile, validate_input};
use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::patterns::{CompileInput, Limits, MissionSpec};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{AglLimits, ViolationCode};
use proptest::prelude::*;
use serde_json::{Value, json};

const PATTERNS: [&str; 15] = [
    "area_survey",
    "double_grid",
    "oblique",
    "orbit",
    "perimeter",
    "panorama",
    "poi_inspection",
    "corridor_scan",
    "line_follow",
    "expanding_square",
    "sector_search",
    "parallel_track",
    "creeping_line",
    "spray_swath",
    "patrol_loop",
];

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/../../fixtures/specs/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn spec(v: Value) -> MissionSpec {
    serde_json::from_value(v).unwrap()
}

fn limits(v: Value) -> Option<Limits> {
    Some(serde_json::from_value(v).unwrap())
}

fn ll(pts: &[[f64; 2]]) -> Value {
    serde_json::to_value(ring_m(pts)).unwrap()
}

/// A grid of `step` metres from -100 m to +`span` m east and north of home.
fn fine_grid(step: f64, span: f64, height: impl Fn(f64, f64) -> f64) -> Terrain {
    let e = Enu::new(HOME);
    let (lo, hi) = (
        e.to_ll([-100.0, -100.0]),
        e.to_ll([step - 100.0, step - 100.0]),
    );
    let (dlat, dlon) = (hi.lat - lo.lat, hi.lon - lo.lon);
    let n = ((span + 100.0) / step).ceil() as usize + 1;
    let heights_m = (0..n * n)
        .map(|i| {
            let p = e.to_xy(LatLon::new(
                lo.lat + (i / n) as f64 * dlat,
                lo.lon + (i % n) as f64 * dlon,
            ));
            height(p[0], p[1]) as f32
        })
        .collect();
    Terrain::Grid {
        lat0: lo.lat,
        lon0: lo.lon,
        dlat,
        dlon,
        rows: n,
        cols: n,
        heights_m,
    }
}

/// The validator's codes over every flight, with the limits the pipeline uses.
fn broken(i: &CompileInput, c: &CompiledMission) -> Vec<ViolationCode> {
    let l = i
        .limits
        .map_or(Value::Null, |l| serde_json::to_value(l).unwrap());
    let get = |k: &str| l.get(k).and_then(Value::as_f64);
    let lowest = c
        .pattern_waypoints()
        .iter()
        .map(|w| w.alt_agl_m)
        .fold(f64::MAX, f64::min);
    let agl = AglLimits {
        min_agl_m: get("min_agl_m").unwrap_or((0.8 * lowest).max(0.0)),
        max_agl_m: get("max_agl_m").unwrap_or(120.0),
    };
    let mut site = site(ring_m(&[
        [-9e4, -9e4],
        [9e4, -9e4],
        [9e4, 9e4],
        [-9e4, 9e4],
    ]));
    let k = &mut site.constraints;
    k.ceiling_m = get("ceiling_m").unwrap_or(f64::MAX);
    k.max_leg_m = get("max_leg_m").unwrap_or(f64::MAX);
    k.min_alt_m = f64::MIN;
    let b = |key: &str, or| l["battery"][key].as_f64().unwrap_or(or);
    k.battery_wh = b("battery_wh", f64::MAX);
    k.cruise_power_w = b("cruise_power_w", 1.0);
    k.reserve_pct = b("reserve_pct", 0.0);
    let mut codes: Vec<ViolationCode> = c
        .flight_slices()
        .into_iter()
        .flat_map(|f| {
            validate_input(&ValidateInput {
                mission: to_validator_mission(f, i.spec.speed_mps()),
                site: site.clone(),
                terrain: Some(i.terrain.clone()),
                agl: Some(agl),
            })
            .expect("validates")
            .violations
        })
        .map(|v| v.code)
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

fn name(code: ViolationCode) -> String {
    serde_json::to_value(code).unwrap().as_str().unwrap().into()
}

/// Every broken code has a warning that names it; returns the codes.
fn assert_warned(i: &CompileInput) -> Vec<ViolationCode> {
    let c = compile_ok(i);
    let codes = broken(i, &c);
    for code in &codes {
        let start = format!("route breaks {} ", name(*code));
        let n = c.warnings.iter().filter(|w| w.starts_with(&start)).count();
        assert_eq!(n, 1, "{}: {code:?} in {:?}", c.pattern, c.warnings);
    }
    codes
}

fn ridge_survey(pattern: &str) -> CompileInput {
    let mut s = fixture(pattern);
    s["area"] = ll(&[[60.0, 60.0], [200.0, 60.0], [200.0, 200.0], [60.0, 200.0]]);
    s["altitude"] = json!({"mode": "agl", "value_m": 30});
    s["terrain_follow"] = json!(true);
    s["front_overlap"] = json!(0.7);
    s["side_overlap"] = json!(0.6);
    s["camera"] = serde_json::to_value(CAM).unwrap();
    s.as_object_mut().unwrap().remove("heading_deg");
    let ridge = |_: f64, n: f64| {
        if (n - 103.0).abs() <= 3.0 {
            428.0
        } else {
            400.0
        }
    };
    input(spec(s), fine_grid(2.0, 240.0, ridge))
}

#[test]
fn a_narrow_ridge_between_survey_samples_is_warned_about() {
    for pattern in ["area_survey", "double_grid"] {
        let i = ridge_survey(pattern);
        // the compiler's own warning, before the pipeline's validator pass
        let raw = i.spec.compile(i.home, &i.terrain, 999).unwrap();
        assert!(
            raw.warnings.iter().any(|w| w.contains("above ground")),
            "{pattern}: {:?}",
            raw.warnings
        );
        assert!(assert_warned(&i).contains(&ViolationCode::TerrainClearance));
    }
}

#[test]
fn a_leg_home_high_over_a_valley_is_warned_about() {
    let valley = |e: f64, _: f64| 400.0 - (200.0 - 3.0 * (e - 100.0).abs()).clamp(0.0, 150.0);
    let mut line = fixture("line_follow");
    line["line"] = ll(&[[200.0, 0.0], [200.0, 90.0]]);
    line["offset_m"] = json!(0);
    line["height_above_line_m"] = json!(16);
    line["altitude"] = json!({"mode": "agl", "value_m": 16});
    let mut creep = fixture("creeping_line");
    creep["area"] = ll(&[[180.0, 0.0], [240.0, 0.0], [240.0, 90.0], [180.0, 90.0]]);
    creep["track_spacing_m"] = json!(30);
    creep["altitude"] = json!({"mode": "agl", "value_m": 16});
    for s in [line, creep] {
        let i = input(spec(s), fine_grid(10.0, 300.0, valley));
        assert_eq!(assert_warned(&i), [ViolationCode::AglCeiling]);
    }
}

fn at_60_m(pattern: &str) -> Value {
    let mut s = fixture(pattern);
    s["altitude"] = json!({"mode": "agl", "value_m": 60});
    if pattern == "line_follow" {
        s["height_above_line_m"] = json!(60);
    }
    s
}

#[test]
fn every_pattern_over_the_ceiling_and_max_agl_says_so() {
    for pattern in PATTERNS {
        let i = CompileInput {
            limits: limits(json!({"ceiling_m": 40, "max_agl_m": 50})),
            ..input(spec(at_60_m(pattern)), flat())
        };
        let codes = assert_warned(&i);
        assert!(
            codes.contains(&ViolationCode::Ceiling),
            "{pattern}: {codes:?}"
        );
        assert!(
            codes.contains(&ViolationCode::AglCeiling),
            "{pattern}: {codes:?}"
        );
    }
}

#[test]
fn a_battery_too_small_without_splitting_is_warned_about() {
    let i = CompileInput {
        limits: limits(json!({"battery":
            {"battery_wh": 1, "cruise_power_w": 350, "reserve_pct": 25}})),
        ..input(spec(fixture("orbit")), flat())
    };
    assert_eq!(assert_warned(&i), [ViolationCode::Battery]);
}

#[test]
fn a_leg_over_max_leg_m_is_warned_about() {
    let i = CompileInput {
        limits: limits(json!({"max_leg_m": 10})),
        ..input(spec(fixture("orbit")), flat())
    };
    assert_eq!(assert_warned(&i), [ViolationCode::MaxLeg]);
    for bad in [0.0, -1.0, 1e9] {
        let i = CompileInput {
            limits: limits(json!({"max_leg_m": bad})),
            ..i.clone()
        };
        assert!(compile(&i).unwrap_err().contains("max_leg_m"));
    }
}

#[test]
fn over_long_patrols_and_inspections_are_errors() {
    let mut patrol = fixture("patrol_loop");
    patrol["route"] = ll(&[[0.0, 0.0], [2000.0, 0.0], [2000.0, 2000.0]]);
    patrol["loops"] = json!(8); // 54.6 km
    patrol["dwell"] = json!([]);
    let mut poi = fixture("poi_inspection");
    let far = ring_m(&[[0.0, 0.0], [60_000.0, 0.0]]);
    poi["pois"] = far
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({"id": format!("p{i}"), "lat": p.lat, "lon": p.lon,
            "standoff_m": 10, "hold_s": 0})
        })
        .collect();
    for s in [patrol, poi] {
        let e = compile(&input(spec(s), flat())).unwrap_err();
        assert!(e.contains("km"), "{e}");
    }
}

#[test]
fn home_out_of_range_is_an_error() {
    for (lat, lon) in [(91.0, 8.0), (-91.0, 8.0), (47.0, 181.0), (47.0, f64::NAN)] {
        let i = CompileInput {
            home: LatLon::new(lat, lon),
            ..input(spec(fixture("orbit")), flat())
        };
        let e = compile(&i).unwrap_err();
        assert!(e.contains("home"), "{e}");
    }
}

fn terrains() -> [Terrain; 3] {
    let ridge = |_: f64, n: f64| {
        if (n - 43.0).abs() <= 3.0 {
            428.0
        } else {
            400.0
        }
    };
    [flat(), hill(), fine_grid(2.0, 320.0, ridge)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn a_validator_violation_implies_a_warning(
        ceiling in proptest::option::of(10.0f64..80.0),
        max_agl in proptest::option::of(20.0f64..90.0),
        min_agl in proptest::option::of(2.0f64..60.0),
        max_leg in proptest::option::of(5.0f64..200.0),
        battery_wh in proptest::option::of(2.0f64..100.0),
        split in proptest::bool::ANY,
    ) {
        let mut l = serde_json::Map::new();
        for (k, v) in [("ceiling_m", ceiling), ("max_agl_m", max_agl),
                       ("min_agl_m", min_agl), ("max_leg_m", max_leg)] {
            if let Some(v) = v {
                l.insert(k.into(), v.into());
            }
        }
        if let Some(wh) = battery_wh {
            l.insert("battery".into(),
                json!({"battery_wh": wh, "cruise_power_w": 350, "reserve_pct": 25}));
        }
        for pattern in PATTERNS {
            let mut s = fixture(pattern);
            if split {
                s["modifiers"] = json!({"split_by_battery": true});
            }
            for terrain in terrains() {
                let i = CompileInput {
                    limits: limits(Value::Object(l.clone())),
                    ..input(spec(s.clone()), terrain)
                };
                // an error (battery too small to split at all) is not silent
                if compile(&i).is_ok() {
                    assert_warned(&i);
                }
            }
        }
    }
}

/// Home on a 10 m wide ridge: the ground falls away within the first sample.
#[test]
fn a_take_off_from_a_narrow_ridge_top_is_not_flown_too_low_in_silence() {
    let ridge = |_: f64, n: f64| if n.abs() < 1.0 { 410.0 } else { 400.0 };
    let mut s = fixture("orbit");
    s["center"] = serde_json::to_value(Enu::new(HOME).to_ll([0.0, 100.0])).unwrap();
    s["radius_m"] = json!(30);
    s["altitude"] = json!({"mode": "agl", "value_m": 8});
    let i = input(spec(s), fine_grid(5.0, 200.0, ridge));
    let c = compile_ok(&i);
    let lowest = c.pattern_waypoints().len();
    assert!(
        c.waypoints.len() > lowest || c.warnings.iter().any(|w| w.contains("terrain_clearance")),
        "{} waypoints, {:?}",
        c.waypoints.len(),
        c.warnings
    );
}
