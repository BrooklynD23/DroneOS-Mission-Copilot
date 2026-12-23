//! `yaw_deg`: camera heading, degrees clockwise from north, where it is known.

mod common;

use common::*;
use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::mission_v2::{CompiledMission, EngineWaypoint};
use droneos_engine::patterns::MissionSpec;
use droneos_engine::terrain::Terrain;
use serde_json::{Value, json};

fn run(v: Value, terrain: Terrain) -> CompiledMission {
    let spec: MissionSpec = serde_json::from_value(v).expect("spec parses");
    compile_ok(&input(spec, terrain))
}

fn pt(e: f64, n: f64) -> Value {
    serde_json::to_value(enu().to_ll([e, n])).unwrap()
}

/// `yaw_deg` as it leaves the engine.
fn yaw(w: &EngineWaypoint) -> Option<f64> {
    serde_json::to_value(w).unwrap()["yaw_deg"].as_f64()
}

fn bearing(from: &EngineWaypoint, to: LatLon) -> f64 {
    let [e, n] = Enu::new(LatLon::new(from.lat, from.lon)).to_xy(to);
    e.atan2(n).to_degrees().rem_euclid(360.0)
}

fn off(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

#[test]
fn orbit_faces_the_centre_terrain_samples_included() {
    for terrain in [flat(), hill()] {
        let c = run(
            json!({"pattern": "orbit", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": 30},
                   "center": pt(120.0, 120.0), "radius_m": 90, "laps": 1,
                   "points_per_lap": 8, "clockwise": true}),
            terrain,
        );
        let center = enu().to_ll([120.0, 120.0]);
        for w in c.pattern_waypoints() {
            let y = yaw(w).expect("yaw");
            assert!((0.0..360.0).contains(&y), "{y}");
            assert!(off(y, bearing(w, center)) < 0.5, "{} {y}", w.id);
        }
    }
}

#[test]
fn panorama_turns_by_the_yaw_step() {
    let c = run(
        json!({"pattern": "panorama", "speed_mps": 5, "altitude": {"mode": "agl", "value_m": 30},
               "point": pt(10.0, 10.0), "yaw_steps": 8, "pitch_steps": [0, -30]}),
        flat(),
    );
    let got: Vec<_> = c.pattern_waypoints().iter().map(|w| yaw(w)).collect();
    let want: Vec<_> = (0..16).map(|k| Some(f64::from(k % 8) * 45.0)).collect();
    assert_eq!(got, want);
    assert_eq!(c.meta["yaw_step_deg"], 45.0);
    assert!(c.warnings.iter().all(|w| !w.contains("no yaw")));
}

#[test]
fn oblique_grids_face_their_look_and_nadir_is_unknown() {
    for terrain in [flat(), hill()] {
        let c = run(
            json!({"pattern": "oblique", "speed_mps": 5, "altitude": {"gsd_cm": 1.5},
                   "camera": CAM, "front_overlap": 0.7, "side_overlap": 0.6,
                   "area": [pt(20.0, 20.0), pt(120.0, 20.0), pt(120.0, 120.0), pt(20.0, 120.0)],
                   "heading_deg": 90, "tilt_deg": 45}),
            terrain,
        );
        let mut seen = std::collections::BTreeSet::new();
        for w in c.pattern_waypoints() {
            if w.gimbal.unwrap().pitch_deg == -90.0 {
                assert_eq!(yaw(w), None, "{}", w.id);
            } else {
                seen.insert(yaw(w).expect("yaw") as i64);
            }
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 90, 180, 270]);
        let first = c.meta["look_2_first_wp"] as usize - 1;
        assert_eq!(yaw(&c.waypoints[first]), Some(c.meta["look_2_yaw_deg"]));
        assert!(c.warnings.iter().all(|w| !w.contains("camera yaw")));
    }
}

#[test]
fn perimeter_faces_in_or_out() {
    let center = enu().to_ll([70.0, 70.0]);
    for inward in [true, false] {
        for offset in [0.0, 10.0, -10.0] {
            let c = run(
                json!({"pattern": "perimeter", "speed_mps": 5,
                       "altitude": {"mode": "agl", "value_m": 30}, "offset_m": offset,
                       "camera_inward": inward,
                       "boundary": [pt(20.0, 20.0), pt(120.0, 20.0), pt(120.0, 120.0), pt(20.0, 120.0)]}),
                flat(),
            );
            for w in c.pattern_waypoints() {
                let to_center = bearing(w, center);
                let want = if inward { to_center } else { to_center + 180.0 };
                // corners of a square face the diagonal
                let tol = if offset > 0.0 { 46.0 } else { 0.5 };
                assert!(off(yaw(w).expect("yaw"), want) < tol, "{} {offset}", w.id);
            }
            assert!(c.warnings.iter().all(|w| !w.contains("no yaw")));
        }
    }
}

#[test]
fn unknown_heading_is_omitted() {
    let c = run(
        json!({"pattern": "area_survey", "speed_mps": 5, "altitude": {"gsd_cm": 2}, "camera": CAM,
               "front_overlap": 0.7, "side_overlap": 0.6,
               "area": [pt(20.0, 20.0), pt(120.0, 20.0), pt(120.0, 120.0), pt(20.0, 120.0)]}),
        flat(),
    );
    assert!(
        c.waypoints
            .iter()
            .all(|w| { serde_json::to_value(w).unwrap().get("yaw_deg").is_none() })
    );
}
