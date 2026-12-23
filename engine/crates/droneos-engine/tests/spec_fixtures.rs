//! The shared spec examples (`engine/fixtures/specs`): each one parses, passes
//! its range checks, and survives a serde round trip unchanged. The TS side of
//! the drift test is `src/lib/engine/engine.test.ts`.

use droneos_engine::patterns::MissionSpec;
use serde_json::Value;

/// Keys serde may add when a fixture leaves them to their default.
const DEFAULTED: [&str; 4] = [
    "terrain_follow",
    "terrain_step_m",
    "turnaround_m",
    "directions",
];

/// `back` equals `orig`: numbers by value (`5` is `5.0`), no key lost, and no
/// key added beyond the defaults.
fn same(orig: &Value, back: &Value, path: &str) {
    match (orig, back) {
        (Value::Number(a), Value::Number(b)) => assert_eq!(a.as_f64(), b.as_f64(), "{path}"),
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: length");
            a.iter().zip(b).for_each(|(a, b)| same(a, b, path));
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                let got = b.get(k).unwrap_or_else(|| panic!("{path}.{k} was lost"));
                same(v, got, &format!("{path}.{k}"));
            }
            for k in b.keys().filter(|k| !a.contains_key(*k)) {
                assert!(DEFAULTED.contains(&k.as_str()), "{path}.{k} was added");
            }
        }
        _ => assert_eq!(orig, back, "{path}"),
    }
}

macro_rules! fixture_tests {
    ($($name:ident),*) => {
        const NAMES: &[&str] = &[$(stringify!($name)),*];
        $(
            #[test]
            fn $name() {
                check(stringify!($name));
            }
        )*
    };
}

fn dir() -> String {
    format!("{}/../../fixtures/specs", env!("CARGO_MANIFEST_DIR"))
}

fn check(name: &str) {
    let path = format!("{}/{name}.json", dir());
    let raw = std::fs::read_to_string(&path).expect(&path);
    let orig: Value = serde_json::from_str(&raw).unwrap();
    let spec: MissionSpec = serde_json::from_value(orig.clone()).unwrap();
    spec.check().unwrap();
    assert_eq!(spec.pattern(), name);
    same(&orig, &serde_json::to_value(&spec).unwrap(), name);
}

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

#[test]
fn every_fixture_file_is_listed() {
    let mut files: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let mut names: Vec<String> = NAMES.iter().map(|n| format!("{n}.json")).collect();
    names.sort();
    assert_eq!(files, names);
}
