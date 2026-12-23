//! `facade_scan` against P1..P5 (`common`; P6 is the oracle on the fixtures).

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::geo::LatLon;
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::obstacles::Building;
use droneos_engine::patterns::MissionSpec;
use droneos_engine::terrain::Terrain;
use droneos_engine::validate_ext::{ObstacleInput, check_obstacles};
use proptest::prelude::*;
use serde_json::json;

#[derive(Clone, Copy, Debug)]
struct Face {
    a: [f64; 2],
    b: [f64; 2],
    base: f64,
    top: f64,
    standoff: f64,
    v: f64,
    h: f64,
}

/// East-west wall 60 m north of home, so home is on its south side.
const WALL: Face = Face {
    a: [-20.0, 60.0],
    b: [30.0, 60.0],
    base: 3.0,
    top: 25.0,
    standoff: 8.0,
    v: 0.6,
    h: 0.6,
};

fn spec(f: Face) -> MissionSpec {
    serde_json::from_value(json!({"pattern": "facade_scan", "speed_mps": 2,
        "altitude": {"mode": "agl", "value_m": 30}, "face": ring_m(&[f.a, f.b]),
        "base_m": f.base, "top_m": f.top, "standoff_m": f.standoff,
        "vertical_overlap": f.v, "horizontal_overlap": f.h, "camera": CAM}))
    .unwrap()
}

fn xy(c: &CompiledMission) -> Vec<[f64; 2]> {
    c.pattern_waypoints()
        .iter()
        .map(|w| enu().to_xy(LatLon::new(w.lat, w.lon)))
        .collect()
}

/// Camera rows cover `base..top` and columns cover the face, with the overlaps.
fn check_coverage(c: &CompiledMission, f: Face) {
    let (foot_w, foot_h) = CAM.footprint_m(f.standoff);
    let mut rows: Vec<f64> = c
        .pattern_waypoints()
        .iter()
        .map(|w| w.alt_rel_home_m)
        .collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    assert!(
        rows[0] - foot_h / 2.0 <= f.base + 1e-6,
        "base uncovered {rows:?}"
    );
    assert!(
        rows[rows.len() - 1] + foot_h / 2.0 >= f.top - 1e-6,
        "top uncovered {rows:?}"
    );
    for r in rows.windows(2) {
        assert!(
            1.0 - (r[1] - r[0]) / foot_h >= f.v - 1e-6,
            "vertical overlap {rows:?}"
        );
    }
    let (dx, dy) = (f.b[0] - f.a[0], f.b[1] - f.a[1]);
    let len = dx.hypot(dy);
    let mut along: Vec<f64> = xy(c)
        .iter()
        .map(|p| ((p[0] - f.a[0]) * dx + (p[1] - f.a[1]) * dy) / len)
        .collect();
    along.sort_by(f64::total_cmp);
    along.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    assert!(along[0] - foot_w / 2.0 <= 1e-3 && along[along.len() - 1] + foot_w / 2.0 >= len - 1e-3);
    for s in along.windows(2) {
        assert!(
            1.0 - (s[1] - s[0]) / foot_w >= f.h - 1e-6,
            "horizontal overlap"
        );
    }
    for p in xy(c) {
        let d = ((p[0] - f.a[0]) * dy - (p[1] - f.a[1]) * dx).abs() / len;
        assert!((d - f.standoff).abs() < 0.05, "standoff {d}");
    }
}

fn band(f: Face) -> Vec<LatLon> {
    ring_m(&[
        [f.a[0] - 1.0, f.a[1] - f.standoff],
        [f.b[0] + 1.0, f.b[1] - f.standoff],
        [f.b[0] + 1.0, f.b[1]],
        [f.a[0] - 1.0, f.a[1]],
    ])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]
    #[test]
    fn p1_to_p5(len in 5.0..60.0f64, standoff in 6.0..30.0f64, base in 0.0..10.0f64,
                extra in 2.0..30.0f64, v in 0.0..0.7f64, h in 0.0..0.7f64) {
        let f = Face { b: [WALL.a[0] + len, 60.0], standoff, base, top: base + extra, v, h, ..WALL };
        for terrain in [flat(), hill()] {
            let i = input(spec(f), terrain.clone());
            check_p1(&i);
            check_p2(&i);
            let c = compile_ok(&i);
            check_p3(&c, &band(f), 1.0);
            if terrain.is_flat() {
                check_coverage(&c, f);
                check_p5(&c, &band(f), &terrain);
            }
        }
    }
}

#[test]
fn the_camera_faces_the_wall_from_the_home_side() {
    let c = compile_ok(&input(spec(WALL), flat()));
    assert!(xy(&c).iter().all(|p| p[1] < 60.0));
    for w in c.pattern_waypoints() {
        assert!(w.yaw_deg.unwrap().abs() < 1e-6, "north");
        assert_eq!(w.gimbal.unwrap().pitch_deg, 0.0);
    }
}

fn block(e: f64, n: f64, half: f64, height_m: f64) -> Building {
    Building {
        id: "b".into(),
        footprint: ring_m(&[
            [e - half, n - half],
            [e + half, n - half],
            [e + half, n + half],
            [e - half, n + half],
        ]),
        base_m: 400.0,
        height_m,
    }
}

#[test]
fn the_side_inside_a_site_building_is_avoided() {
    // the wall is the north wall of a building that lies between it and home
    let f = Face {
        a: [-10.0, 60.0],
        b: [10.0, 60.0],
        ..WALL
    };
    let mut i = input(spec(f), flat());
    i.buildings = vec![block(0.0, 45.0, 15.0, 30.0)];
    let c = compile_ok(&i);
    assert!(xy(&c).iter().all(|p| p[1] > 60.0), "{:?}", c.warnings);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    #[test]
    fn any_obstacle_breach_implies_a_warning(
        e in -60.0..60.0f64, n in -20.0..90.0f64, half in 1.0..20.0f64, height in 2.0..50.0f64,
        standoff in 4.0..20.0f64,
    ) {
        let mut i = input(spec(Face { standoff, ..WALL }), Terrain::Flat { elev_m: 400.0 });
        i.buildings = vec![block(e, n, half, height)];
        let c = compile_ok(&i);
        for f in c.flight_slices() {
            let found = check_obstacles(&ObstacleInput {
                mission: to_validator_mission(f, 2.0),
                home: i.home,
                terrain: i.terrain.clone(),
                buildings: i.buildings.clone(),
                surface: None,
                min_clearance_m: 5.0,
            })
            .unwrap();
            if !found.is_empty() {
                prop_assert!(c.warnings.iter().any(|w| w.starts_with("route breaks obstacle_clearance ")));
            }
        }
    }
}

#[test]
fn bad_input_is_an_error() {
    for f in [
        Face { top: 3.0, ..WALL },
        Face { b: WALL.a, ..WALL },
        Face {
            standoff: 1.0,
            ..WALL
        },
    ] {
        assert!(compile(&input(spec(f), flat())).is_err(), "{f:?}");
    }
    let mut v = serde_json::to_value(spec(WALL)).unwrap();
    v.as_object_mut().unwrap().remove("camera");
    let e = compile(&input(serde_json::from_value(v).unwrap(), flat())).unwrap_err();
    assert!(e.contains("camera"), "{e}");
}
