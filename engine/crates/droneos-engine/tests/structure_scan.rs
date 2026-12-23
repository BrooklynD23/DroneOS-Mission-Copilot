//! `structure_scan` against P1..P5 (`common`; P6 is the oracle on the fixtures).

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::geo::{LatLon, point_in_ring};
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::obstacles::Building;
use droneos_engine::patterns::{CompileInput, MissionSpec};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{AglLimits, ViolationCode};
use droneos_engine::validate_ext::{ObstacleInput, check_obstacles};
use proptest::prelude::*;
use serde_json::{Value, json};

fn rect(e: f64, n: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[e, n], [e + w, n], [e + w, n + h], [e, n + h]]
}

/// An L-shaped building: the concave case.
fn ell(e: f64, n: f64) -> Vec<[f64; 2]> {
    [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 15.0],
        [15.0, 15.0],
        [15.0, 40.0],
        [0.0, 40.0],
    ]
    .map(|p: [f64; 2]| [p[0] + e, p[1] + n])
    .to_vec()
}

fn spec(foot: &[[f64; 2]], standoff: f64, step: f64, top: Option<f64>) -> MissionSpec {
    let mut v = json!({"pattern": "structure_scan", "speed_mps": 3,
        "altitude": {"mode": "agl", "value_m": 30}, "footprint": ring_m(foot),
        "standoff_m": standoff, "layer_step_m": step});
    if let Some(t) = top {
        v["top_m"] = json!(t);
    }
    serde_json::from_value(v).unwrap()
}

fn distance(p: [f64; 2], ring: &[[f64; 2]]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let u =
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (p[0] - a[0] - u * dx).hypot(p[1] - a[1] - u * dy)
        })
        .fold(f64::MAX, f64::min)
}

/// Every waypoint and every point of every leg is `standoff` +- 0.5 m away.
fn check_standoff(c: &CompiledMission, foot: &[[f64; 2]], standoff: f64) {
    let pts: Vec<[f64; 2]> = c
        .pattern_waypoints()
        .iter()
        .map(|w| enu().to_xy(LatLon::new(w.lat, w.lon)))
        .collect();
    for w in pts.windows(2) {
        for k in 0..=20 {
            let t = f64::from(k) / 20.0;
            let p = [
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ];
            let d = distance(p, foot);
            assert!(
                (d - standoff).abs() <= 0.5,
                "{d} at {p:?}, standoff {standoff}"
            );
            assert!(!point_in_ring(p, foot));
        }
    }
}

fn heights(c: &CompiledMission) -> Vec<f64> {
    let mut h: Vec<f64> = c
        .pattern_waypoints()
        .iter()
        .map(|w| w.alt_rel_home_m)
        .collect();
    h.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    h
}

fn properties(foot: &[[f64; 2]], standoff: f64, step: f64, top: f64) {
    for terrain in [flat(), hill()] {
        let i = input(spec(foot, standoff, step, Some(top)), terrain.clone());
        check_p1(&i);
        check_p2(&i);
        let c = compile_ok(&i);
        let shape = ring_m(foot);
        check_p3(&c, &shape, 1.0);
        check_standoff(&c, foot, standoff);
        if terrain.is_flat() {
            check_p5(&c, &shape, &terrain);
        }
        let limits = AglLimits {
            min_agl_m: 1.0,
            max_agl_m: 500.0,
        };
        let everywhere = ring_m(&rect(-9e3, -9e3, 18e3, 18e3));
        let low: Vec<_> = validate_flights(&c, &site(everywhere), Some((&terrain, limits)))
            .into_iter()
            .filter(|v| v.code == ViolationCode::TerrainClearance)
            .collect();
        assert!(low.is_empty(), "{low:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]
    #[test]
    fn p1_to_p5(e in -80.0..40.0f64, n in 30.0..80.0f64, w in 10.0..50.0f64, h in 10.0..50.0f64,
                standoff in 6.0..30.0f64, step in 3.0..10.0f64, top in 4.0..30.0f64, l: bool) {
        let foot = if l { ell(e, n) } else { rect(e, n, w, h) };
        properties(&foot, standoff, step, top);
    }
}

#[test]
fn layers_run_from_base_to_top_with_the_camera_on_the_wall() {
    let foot = rect(20.0, 40.0, 30.0, 20.0);
    let c = compile_ok(&input(spec(&foot, 10.0, 5.0, Some(18.0)), flat()));
    assert_eq!(heights(&c), [5.0, 10.0, 15.0, 18.0]);
    assert_eq!(c.meta["layers"], 4.0);
    for w in c.pattern_waypoints() {
        let p = enu().to_xy(LatLon::new(w.lat, w.lon));
        let yaw = w.yaw_deg.unwrap().to_radians();
        // 10 m ahead of the camera lies the footprint
        let q = [p[0] + 10.3 * yaw.sin(), p[1] + 10.3 * yaw.cos()];
        assert!(distance(q, &foot) < 0.8, "{} looks away", w.id);
        assert_eq!(w.gimbal.unwrap().pitch_deg, 0.0);
    }
}

fn building(foot: &[[f64; 2]], height_m: f64) -> Building {
    Building {
        id: "b".into(),
        footprint: ring_m(foot),
        base_m: 400.0,
        height_m,
    }
}

#[test]
fn top_comes_from_the_site_building_when_absent() {
    let foot = rect(20.0, 40.0, 30.0, 20.0);
    let mut i = input(spec(&foot, 10.0, 5.0, None), flat());
    let e = compile(&i).unwrap_err();
    assert!(e.contains("top_m"), "{e}");
    i.buildings = vec![building(&foot, 12.0)];
    assert_eq!(heights(&compile_ok(&i)), [5.0, 10.0, 12.0]);
}

fn breaches(i: &CompileInput, c: &CompiledMission, buildings: &[Building]) -> usize {
    c.flight_slices()
        .into_iter()
        .map(|f| {
            check_obstacles(&ObstacleInput {
                mission: to_validator_mission(f, 3.0),
                home: i.home,
                terrain: i.terrain.clone(),
                buildings: buildings.to_vec(),
                surface: None,
                min_clearance_m: 5.0,
            })
            .unwrap()
            .len()
        })
        .sum()
}

fn warned(c: &CompiledMission) -> bool {
    c.warnings
        .iter()
        .any(|w| w.starts_with("route breaks obstacle_clearance "))
}

/// The drawn structure is an obstacle even with no site data: home behind it
/// relative to nothing is fine, a home leg through it is not.
#[test]
fn the_drawn_structure_counts_as_an_obstacle() {
    let foot = rect(-15.0, -15.0, 30.0, 30.0); // home inside the footprint
    let c = compile_ok(&input(spec(&foot, 10.0, 5.0, Some(15.0)), flat()));
    assert!(warned(&c), "{:?}", c.warnings);
    assert!(!c.breaches.is_empty(), "a breach must block, not only warn");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    #[test]
    fn any_obstacle_breach_implies_a_warning(
        be in -80.0..80.0f64, bn in -20.0..100.0f64, size in 4.0..30.0f64, height in 2.0..50.0f64,
        standoff in 6.0..30.0f64, top in 4.0..30.0f64,
    ) {
        let foot = rect(-10.0, 50.0, 25.0, 20.0);
        let mut i = input(spec(&foot, standoff, 5.0, Some(top)), Terrain::Flat { elev_m: 400.0 });
        i.buildings = vec![building(&rect(be, bn, size, size), height)];
        let c = compile_ok(&i);
        if breaches(&i, &c, &i.buildings) > 0 {
            prop_assert!(warned(&c), "{:?}", c.warnings);
        }
    }
}

#[test]
fn loops_stay_above_rising_terrain() {
    // the ground climbs 1 m per 2 m northwards under the footprint
    let slope = grid(|_, n| 400.0 + n.max(0.0) / 2.0);
    let foot = rect(-10.0, 100.0, 20.0, 40.0);
    let c = compile_ok(&input(spec(&foot, 10.0, 5.0, Some(15.0)), slope));
    assert!(
        c.pattern_waypoints()
            .iter()
            .all(|w| w.alt_agl_m >= 5.0 - 1e-6)
    );
    assert!(
        c.warnings.iter().any(|w| w.contains("terrain")),
        "{:?}",
        c.warnings
    );
    check_standoff(&c, &foot, 10.0);
}

#[test]
fn bad_input_is_an_error() {
    let foot = rect(20.0, 40.0, 30.0, 20.0);
    let v: Value = serde_json::to_value(spec(&foot, 10.0, 5.0, Some(15.0))).unwrap();
    let line = [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]];
    for (k, x) in [
        ("standoff_m", json!(1)),
        ("footprint", json!(ring_m(&line))),
    ] {
        let mut bad = v.clone();
        bad[k] = x;
        assert!(
            compile(&input(serde_json::from_value(bad).unwrap(), flat())).is_err(),
            "{k}"
        );
    }
    let mut i = input(spec(&foot, 10.0, 5.0, None), flat());
    i.buildings = vec![building(&foot, 900.0)];
    assert!(compile(&i).unwrap_err().contains("top_m"));
    let _: LatLon = HOME;
    let _: Terrain = flat();
}
