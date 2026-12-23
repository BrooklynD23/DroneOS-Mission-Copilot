//! MissionSpec contract: every pattern of the WAVE-08 table deserialises, is strict,
//! range-checked, and (until WAVE-09/13) refuses to compile.

use droneos_engine::geo::LatLon;
use droneos_engine::patterns::MissionSpec;
use droneos_engine::terrain::Terrain;
use serde_json::{Value, json};

const HOME: LatLon = LatLon::new(47.397742, 8.545594);

fn p(n: u32) -> Value {
    json!({"lat": 47.398 + f64::from(n) * 0.0001, "lon": 8.546 + f64::from(n % 2) * 0.0002})
}
fn ring() -> Value {
    json!([p(0), p(1), p(2)])
}
fn camera() -> Value {
    json!({"sensor_w_mm": 13.2, "sensor_h_mm": 8.8, "focal_mm": 8.8, "image_w_px": 5472, "image_h_px": 3648})
}

/// (pattern, pattern-specific fields, out-of-range overrides)
type Example = (&'static str, Value, Vec<(&'static str, Value)>);

fn examples() -> Vec<Example> {
    let survey =
        json!({"area": ring(), "front_overlap": 0.75, "side_overlap": 0.65, "camera": camera()});
    let mut oblique = survey.clone();
    oblique["tilt_deg"] = json!(45);
    let long = json!(vec![p(0); 201]);
    let big_ring = json!(vec![p(0); 101]);
    vec![
        (
            "area_survey",
            survey.clone(),
            vec![
                ("front_overlap", json!(0.96)),
                ("area", big_ring.clone()),
                ("heading_deg", json!(361)),
                ("turnaround_m", json!(101)),
            ],
        ),
        ("double_grid", survey, vec![("terrain_step_m", json!(4))]),
        (
            "oblique",
            oblique,
            vec![("tilt_deg", json!(61)), ("directions", json!(3))],
        ),
        (
            "orbit",
            json!({"center": p(0), "radius_m": 30, "laps": 1, "points_per_lap": 24, "clockwise": true}),
            vec![
                ("radius_m", json!(501)),
                ("laps", json!(6)),
                ("points_per_lap", json!(7)),
            ],
        ),
        (
            "structure_scan",
            json!({"footprint": ring(), "standoff_m": 8, "layer_step_m": 3}),
            vec![
                ("standoff_m", json!(1)),
                ("layer_step_m", json!(51)),
                ("top_m", json!(1)),
            ],
        ),
        (
            "facade_scan",
            json!({"face": [p(0), p(1)], "base_m": 2, "top_m": 12, "standoff_m": 8,
                   "vertical_overlap": 0.7, "horizontal_overlap": 0.7}),
            vec![
                ("vertical_overlap", json!(0.96)),
                ("base_m", json!(-1)),
                ("top_m", json!(501)),
                ("standoff_m", json!(101)),
            ],
        ),
        (
            "perimeter",
            json!({"boundary": ring(), "offset_m": 10, "camera_inward": true}),
            vec![("offset_m", json!(101))],
        ),
        (
            "panorama",
            json!({"point": p(0), "yaw_steps": 8, "pitch_steps": [0, -30]}),
            vec![
                ("yaw_steps", json!(3)),
                ("pitch_steps", json!([31])),
                ("pitch_steps", json!([])),
                ("pitch_steps", json!(vec![0; 11])),
            ],
        ),
        (
            "viewpoint_3d",
            json!({"mesh_id": "roof", "standoff_m": 8, "max_incidence_deg": 60, "target_coverage": 0.9}),
            vec![
                ("target_coverage", json!(1.0)),
                ("mesh_id", json!("x".repeat(65))),
                ("max_incidence_deg", json!(91)),
            ],
        ),
        (
            "poi_inspection",
            json!({"pois": [{"id": "a", "lat": 47.398, "lon": 8.546, "standoff_m": 5, "hold_s": 3}]}),
            vec![
                ("pois", json!([])),
                (
                    "pois",
                    json!([{"id": "a", "lat": 47, "lon": 8, "standoff_m": 5, "hold_s": 61}]),
                ),
                (
                    "pois",
                    json!([{"id": "", "lat": 47, "lon": 8, "standoff_m": 5, "hold_s": 1}]),
                ),
            ],
        ),
        (
            "corridor_scan",
            json!({"line": [p(0), p(1)], "width_m": 40, "side_overlap": 0.6, "front_overlap": 0.7}),
            vec![
                ("line", json!([p(0)])),
                ("line", long.clone()),
                ("width_m", json!(1001)),
            ],
        ),
        (
            "line_follow",
            json!({"line": [p(0), p(1)], "offset_m": 5, "height_above_line_m": 10}),
            vec![("offset_m", json!(-101)), ("height_above_line_m", json!(1))],
        ),
        (
            "expanding_square",
            json!({"datum": p(0), "track_spacing_m": 20, "legs": 12}),
            vec![("legs", json!(3)), ("track_spacing_m", json!(4))],
        ),
        (
            "sector_search",
            json!({"datum": p(0), "radius_m": 100, "sectors": 3}),
            vec![("sectors", json!(4)), ("radius_m", json!(501))],
        ),
        (
            "parallel_track",
            json!({"area": ring(), "track_spacing_m": 20}),
            vec![("track_spacing_m", json!(501)), ("heading_deg", json!(-1))],
        ),
        (
            "creeping_line",
            json!({"area": ring(), "track_spacing_m": 20, "along_major_axis": true}),
            vec![("area", json!([p(0), p(1)]))],
        ),
        (
            "spray_swath",
            json!({"field": ring(), "swath_m": 5, "headland_m": 3}),
            vec![("swath_m", json!(51)), ("headland_m", json!(-1))],
        ),
        (
            "patrol_loop",
            json!({"route": ring(), "loops": 2, "dwell": [{"index": 0, "hold_s": 5}]}),
            vec![
                ("loops", json!(21)),
                ("dwell", json!([{"index": 200, "hold_s": 1}])),
                ("route", long),
            ],
        ),
        (
            "waypoints",
            json!({"mission": {"mission_id": "m", "speed_mps": 5, "notes": [], "waypoints": [
                {"id": "wp1", "lat": 47.398, "lon": 8.546, "alt_m": 20, "action": "photo", "hold_s": 0}]}}),
            vec![("speed_mps", json!(26))],
        ),
    ]
}

fn spec_json(name: &str, extra: &Value) -> Value {
    let mut v =
        json!({"pattern": name, "altitude": {"mode": "agl", "value_m": 30}, "speed_mps": 5});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn example(name: &str) -> Value {
    let (n, extra, _) = examples().into_iter().find(|e| e.0 == name).unwrap();
    spec_json(n, &extra)
}

fn parse(v: &Value) -> Result<MissionSpec, String> {
    let s: MissionSpec = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    s.check()?;
    Ok(s)
}

#[test]
fn every_pattern_parses_round_trips_and_is_strict() {
    let all = examples();
    assert_eq!(all.len(), 19);
    for (name, extra, bad) in all {
        let v = spec_json(name, &extra);
        let s = parse(&v).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(s.pattern(), name);
        let back = serde_json::to_value(&s).unwrap();
        assert_eq!(back["pattern"], name);
        assert!(!back.to_string().contains("null"), "{name}: {back}");
        assert_eq!(parse(&back).unwrap(), s, "{name}");

        let mut unknown = v.clone();
        unknown["ignore_geofence"] = json!(true);
        assert!(parse(&unknown).is_err(), "{name}: unknown field accepted");

        for (field, value) in bad {
            let mut out = v.clone();
            out[field] = value.clone();
            assert!(parse(&out).is_err(), "{name}: {field} = {value} accepted");
        }
    }
}

#[test]
fn common_fields_are_range_checked() {
    let ok = example("orbit");
    for (field, value) in [
        ("speed_mps", json!(0.5)),
        ("speed_mps", json!(26)),
        ("altitude", json!({"gsd_cm": 2.0})), // no camera
        (
            "altitude",
            json!({"mode": "agl", "value_m": 30, "gsd_cm": 2}),
        ),
        ("altitude", json!({"mode": "msl", "value_m": 30})),
        ("altitude", json!({"mode": "agl", "value_m": 1})),
        ("altitude", json!({"mode": "amsl", "value_m": 9001})),
        ("altitude", json!({"mode": "rel_home", "value_m": -501})),
        ("gimbal", json!({"pitch_deg": -91, "mode": "fixed"})),
        ("gimbal", json!({"pitch_deg": 0, "mode": "fixed", "x": 1})),
        ("gimbal", json!({"pitch_deg": 0})),
        ("trigger", json!({"kind": "distance", "value": 0})),
        ("trigger", json!({"kind": "time", "value": 1001})),
        ("modifiers", json!({"partition": {"drones": 17}})),
        ("modifiers", json!({"partition": {}})),
        ("modifiers", json!({"nope": true})),
        (
            "camera",
            json!({"sensor_w_mm": 1, "sensor_h_mm": 1, "focal_mm": 1,
                   "image_w_px": 100_001, "image_h_px": 1}),
        ),
    ] {
        let mut v = ok.clone();
        v[field] = value.clone();
        assert!(parse(&v).is_err(), "{field} = {value} accepted");
    }
    for gsd in [0.09, 51.0] {
        let mut v = ok.clone();
        v["camera"] = camera();
        v["altitude"] = json!({ "gsd_cm": gsd });
        assert!(parse(&v).is_err(), "gsd {gsd} accepted");
    }
    let mut full = ok.clone();
    full["camera"] = camera();
    full["altitude"] = json!({"gsd_cm": 2.0});
    full["gimbal"] = json!({"pitch_deg": -45, "mode": "poi"});
    full["trigger"] = json!({"kind": "per_waypoint", "value": 1});
    full["modifiers"] = json!({"split_by_battery": true, "partition": {"drones": 2}});
    parse(&full).unwrap();
}

#[test]
fn unimplemented_patterns_say_so() {
    // The WAVE-09 patterns are left out: their own test files cover them.
    const LATER: [&str; 4] = ["structure_scan", "facade_scan", "viewpoint_3d", "waypoints"];
    let mut n = 0;
    for (name, extra, _) in examples() {
        if !LATER.contains(&name) {
            continue;
        }
        let e = parse(&spec_json(name, &extra))
            .unwrap()
            .compile(HOME, &Terrain::default(), 999)
            .unwrap_err();
        assert_eq!(e, format!("pattern {name} not implemented yet"));
        n += 1;
    }
    assert_eq!(n, 4);
}

#[test]
fn area_survey_never_ignores_options_silently() {
    let mut v = example("area_survey");
    v["gimbal"] = json!({"pitch_deg": -90, "mode": "fixed"});
    v["modifiers"] = json!({"partition": {"drones": 2}});
    let c = parse(&v)
        .unwrap()
        .compile(HOME, &Terrain::default(), 999)
        .unwrap();
    assert!(!c.waypoints.is_empty());
    assert!(c.warnings.iter().any(|w| w.contains("gimbal")));
    assert!(c.warnings.iter().any(|w| w.contains("modifiers")));

    v["altitude"] = json!({"mode": "amsl", "value_m": 500});
    let e = parse(&v)
        .unwrap()
        .compile(HOME, &Terrain::default(), 999)
        .unwrap_err();
    assert!(e.contains("agl"), "{e}");
}

/// The shared examples written by T08.2; WAVE-09 T09.1 removes the `ignore`s.
macro_rules! fixture_tests {
    ($($name:ident),*) => {$(
        #[test]
        #[ignore = "shared fixture from T08.2; un-ignored in WAVE-09 T09.1"]
        fn $name() {
            let path = concat!(
                env!("CARGO_MANIFEST_DIR"), "/../../fixtures/specs/", stringify!($name), ".json"
            );
            let raw = std::fs::read_to_string(path).expect(path);
            let v: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(parse(&v).unwrap().pattern(), stringify!($name));
        }
    )*};
}

mod fixtures {
    use super::*;
    fixture_tests!(
        area_survey,
        double_grid,
        oblique,
        orbit,
        structure_scan,
        facade_scan,
        perimeter,
        panorama,
        viewpoint_3d,
        poi_inspection,
        corridor_scan,
        line_follow,
        expanding_square,
        sector_search,
        parallel_track,
        creeping_line,
        spray_swath,
        patrol_loop,
        waypoints
    );
}

#[test]
fn camera_is_only_required_by_the_contract_for_gsd_altitude() {
    for name in ["area_survey", "double_grid", "oblique"] {
        let mut v = example(name);
        v.as_object_mut().unwrap().remove("camera");
        parse(&v).unwrap_or_else(|e| panic!("{name}: {e}"));
        v["altitude"] = json!({"gsd_cm": 2.0});
        assert!(parse(&v).unwrap_err().contains("camera"), "{name}");
    }
    // area_survey cannot space passes without one, and says so when compiling
    let mut v = example("area_survey");
    v.as_object_mut().unwrap().remove("camera");
    let e = parse(&v)
        .unwrap()
        .compile(HOME, &Terrain::default(), 999)
        .unwrap_err();
    assert!(e.contains("camera"), "{e}");
}
