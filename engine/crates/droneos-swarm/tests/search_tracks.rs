//! `search-tracks` (WAVE-24 T24.1): team and one-drone tracks, TIER A SIM.

use droneos_engine::export::sha256;
use droneos_harness::Wind;
use droneos_swarm::{SearchArm, scenario_from_json, tracks};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path)
}

fn search_tracks(out: &str, extra: &[&str]) -> (PathBuf, Output) {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(out);
    let _ = std::fs::remove_dir_all(&out);
    let done = Command::new(env!("CARGO_BIN_EXE_search-tracks"))
        .arg("--scenario")
        .arg(repo("sim/tests/fixtures/search/scenario.json"))
        .arg("--terrain")
        .arg(repo("public/sites/synthetic-hill/terrain.json"))
        .arg("--out")
        .arg(&out)
        .args(extra)
        .output()
        .unwrap();
    (out, done)
}

fn read(dir: &Path, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn keys(v: &Value) -> Vec<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

#[test]
fn each_seed_gives_a_team_and_a_one_drone_run_in_the_tracks_shape() {
    let (out, done) = search_tracks("shape", &["--seeds", "3..5"]);
    assert!(done.status.success(), "{done:?}");
    // the runs and one sidecar
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 5);
    let side: Value = serde_json::from_slice(&read(&out, "tracks-settings.json")).unwrap();
    for seed in [3, 4] {
        for arm in ["team", "one_drone"] {
            let name = format!("search-hill-n4-{seed}-{arm}.json");
            let run = &side["runs"][&name];
            assert_eq!(run["sha256"], sha256::hex(&read(&out, &name)));
            // no --wind is not calm: the sim's own default wind, written down
            assert_eq!(run["wind"]["mean_mps"], serde_json::json!([3.0, 1.0, 0.0]));
            assert_eq!(run["wind"]["source"], "sim default");
            assert_eq!(run["wind"]["gust_sigma_mps"], 1.0);
            assert_eq!(run["refused"], serde_json::json!([]));
        }
    }
    for seed in [3, 4] {
        for (arm, n) in [("team", 4), ("one_drone", 1)] {
            let name = format!("search-hill-n4-{seed}-{arm}.json");
            let v: Value = serde_json::from_slice(&read(&out, &name)).unwrap();
            assert_eq!(
                keys(&v),
                [
                    "arm",
                    "battery_pct_left",
                    "breaches",
                    "drones",
                    "end",
                    "scenario_id",
                    "seed",
                    "simulated",
                    "tracks"
                ]
            );
            assert_eq!(v["scenario_id"], "search-hill-n4");
            assert_eq!(v["seed"], seed);
            assert_eq!(v["arm"], arm);
            assert_eq!(v["simulated"], true);
            assert_eq!(v["breaches"], 0);
            assert_eq!(v["drones"].as_array().unwrap().len(), n);
            assert_eq!(keys(&v["drones"][0]), ["battery_wh", "home", "id"]);
            assert_eq!(v["drones"][0]["id"], "d1");
            assert_eq!(v["tracks"].as_array().unwrap().len(), n);
            assert_eq!(v["end"], serde_json::json!(vec!["home"; n]));
            for left in v["battery_pct_left"].as_array().unwrap() {
                let left = left.as_f64().unwrap();
                assert!(left > 20.0 && left < 100.0, "{left}");
            }
            assert_eq!(v["battery_pct_left"].as_array().unwrap().len(), n);
            let track = v["tracks"][0].as_array().unwrap();
            assert_eq!(keys(&track[0]), ["flying", "height_m", "lat", "lon", "t_s"]);
            // once a second from 0, on the ground first and last
            for (t, p) in track.iter().enumerate() {
                assert_eq!(p["t_s"], t as f64);
            }
            assert_eq!(track[0]["flying"], false);
            assert_eq!(track[0]["height_m"], 0.0);
            assert_eq!(track.last().unwrap()["flying"], false);
            // true height above the ground under the drone: mostly its own
            // layer (the way home is flown higher)
            let mut heights: Vec<f64> = track
                .iter()
                .filter(|p| p["flying"] == true)
                .map(|p| p["height_m"].as_f64().unwrap())
                .collect();
            heights.sort_by(f64::total_cmp);
            let middle = heights[heights.len() / 2];
            assert!((23.0..27.0).contains(&middle), "{middle}");
        }
    }
}

#[test]
fn same_seed_same_file_and_wind_changes_the_flight() {
    let name = "search-hill-n4-7-team.json";
    let (a, done) = search_tracks("same-a", &["--seeds", "7..8"]);
    assert!(done.status.success(), "{done:?}");
    let (b, _) = search_tracks("same-b", &["--seeds", "7..8"]);
    assert_eq!(read(&a, name), read(&b, name));
    let (windy, done) = search_tracks("windy", &["--seeds", "7..8", "--wind", "6,0"]);
    assert!(done.status.success(), "{done:?}");
    assert_ne!(read(&a, name), read(&windy, name));
    let side: Value = serde_json::from_slice(&read(&windy, "tracks-settings.json")).unwrap();
    assert_eq!(side["runs"][name]["wind"]["source"], "--wind");
    assert_eq!(
        side["runs"][name]["wind"]["mean_mps"],
        serde_json::json!([6.0, 0.0, 0.0])
    );
}

#[test]
fn bad_arguments_are_refused() {
    for (out, extra) in [
        ("no-seeds", &[][..]),
        ("empty-seeds", &["--seeds", "3..3"]),
        ("bad-wind", &["--seeds", "0..1", "--wind", "6"]),
        ("hurricane", &["--seeds", "0..1", "--wind", "90,0"]),
        ("unknown", &["--seeds", "0..1", "--fast", "1"]),
    ] {
        let (_, done) = search_tracks(out, extra);
        assert_eq!(done.status.code(), Some(2), "{out}: {done:?}");
    }
}

/// A folder with something in it would mix old runs into new ones.
#[test]
fn a_folder_that_is_not_empty_is_refused() {
    let (out, done) = search_tracks("reused", &["--seeds", "0..1"]);
    assert!(done.status.success(), "{done:?}");
    let before = read(&out, "tracks-settings.json");
    let again = Command::new(env!("CARGO_BIN_EXE_search-tracks"))
        .arg("--scenario")
        .arg(repo("sim/tests/fixtures/search/scenario.json"))
        .arg("--terrain")
        .arg(repo("public/sites/synthetic-hill/terrain.json"))
        .arg("--out")
        .arg(&out)
        .args(["--seeds", "1..2", "--wind", "6,0"])
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(2), "{again:?}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
    assert_eq!(read(&out, "tracks-settings.json"), before);
}

/// The preflight check of each launch sits in the same wind as the flight. In
/// the sim a parked drone slides in a gale, so later launches are refused.
#[test]
fn the_preflight_check_uses_the_wind() {
    let text = |p: &str| std::fs::read_to_string(repo(p)).unwrap();
    let terrain = serde_json::from_str(&text("public/sites/synthetic-hill/terrain.json")).unwrap();
    let s = scenario_from_json(
        &text("sim/tests/fixtures/search/scenario.json"),
        Some(terrain),
    )
    .unwrap();
    let default_wind = tracks(&s, 0, SearchArm::Team, None).unwrap();
    assert!(
        default_wind.refused.is_empty(),
        "{:?}",
        default_wind.refused
    );
    let gale = Wind {
        mean_mps: [55.0, 0.0, 0.0],
        gust_sigma_mps: 1.0,
        gust_tau_s: 5.0,
    };
    let windy = tracks(&s, 0, SearchArm::Team, Some(gale)).unwrap();
    // d1 launches at once; the last one has sat in the gale longest
    assert!(!windy.refused.contains(&"d1".into()), "{:?}", windy.refused);
    assert!(windy.refused.contains(&"d4".into()), "{:?}", windy.refused);
}
