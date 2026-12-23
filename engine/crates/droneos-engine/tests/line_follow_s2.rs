//! `line_follow` over buildings: the height is raised locally (WAVE-13 S2).

mod common;

use common::*;
use droneos_engine::geo::LatLon;
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::obstacles::Building;
use droneos_engine::patterns::{CompileInput, MissionSpec};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate_ext::{ObstacleInput, ObstacleViolation, check_obstacles};
use proptest::prelude::*;
use serde_json::json;

fn spec(line: &[[f64; 2]], height: f64) -> MissionSpec {
    serde_json::from_value(json!({"pattern": "line_follow", "speed_mps": 5,
        "altitude": {"mode": "agl", "value_m": height}, "line": ring_m(line),
        "offset_m": 0, "height_above_line_m": height}))
    .unwrap()
}

/// Is leg `leg` of `legs` part of the way from or to home (transit included)?
fn home_leg(c: &CompiledMission, leg: usize, legs: usize) -> bool {
    let meta = |k: &str| c.meta.get(k).map_or(0, |v| *v as usize);
    leg <= meta("transit_out") || leg >= legs - meta("transit_back")
}

const LINE: [[f64; 2]; 3] = [[30.0, 0.0], [30.0, 100.0], [100.0, 150.0]];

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

fn breaches(i: &CompileInput, c: &CompiledMission) -> Vec<(usize, usize, ObstacleViolation)> {
    c.flight_slices()
        .into_iter()
        .flat_map(|f| {
            let legs = f.len();
            check_obstacles(&ObstacleInput {
                mission: to_validator_mission(f, 5.0),
                home: i.home,
                terrain: i.terrain.clone(),
                buildings: i.buildings.clone(),
                surface: None,
                min_clearance_m: i.min_clearance_m.unwrap_or(5.0),
            })
            .unwrap()
            .into_iter()
            .map(move |v| (v.leg, legs, v))
        })
        .collect()
}

#[test]
fn climbs_over_a_building_on_the_line_and_comes_back_down() {
    let mut i = input(spec(&LINE, 15.0), flat());
    i.buildings = vec![block(30.0, 60.0, 8.0, 30.0)];
    let c = compile_ok(&i);
    // the straight return home crosses the building too: warned, not rerouted
    for (leg, legs, v) in breaches(&i, &c) {
        assert!(home_leg(&c, leg, legs), "{}", v.detail);
    }
    assert!(
        c.warnings
            .iter()
            .any(|w| w.starts_with("route breaks obstacle_clearance "))
    );
    assert_eq!(c.meta["raised_sections"], 1.0);
    let w = c.pattern_waypoints();
    assert!((w[0].alt_agl_m - 15.0).abs() < 1e-9);
    assert!((w[w.len() - 1].alt_agl_m - 15.0).abs() < 1e-9);
    let top = w.iter().map(|w| w.alt_agl_m).fold(0.0, f64::max);
    assert!((35.0..37.0).contains(&top), "{top}");
    // raised only near the building
    for p in w.iter().filter(|p| p.alt_agl_m > 16.0) {
        let n = enu().to_xy(LatLon::new(p.lat, p.lon))[1];
        assert!((44.0..=76.0).contains(&n), "{n}");
    }
}

#[test]
fn clear_line_is_unchanged() {
    let plain = compile_ok(&input(spec(&LINE, 15.0), flat()));
    let mut i = input(spec(&LINE, 15.0), flat());
    i.buildings = vec![block(-100.0, 60.0, 8.0, 30.0), block(30.0, 60.0, 8.0, 5.0)];
    assert_eq!(compile_ok(&i).waypoints, plain.waypoints);
}

#[test]
fn p1_p2_p4_p5_hold_with_buildings() {
    let mut i = input(spec(&LINE, 20.0), hill());
    let mut b = block(30.0, 60.0, 6.0, 40.0);
    b.base_m = hill().elevation(enu().to_ll([30.0, 60.0]));
    i.buildings = vec![b];
    check_p1(&i);
    check_p2(&i);
    let c = compile_ok(&i);
    assert!(
        breaches(&i, &c)
            .iter()
            .all(|(leg, legs, _)| home_leg(&c, *leg, *legs))
    );
    let shape = ring_m(&[[29.0, 0.0], [101.0, 150.0], [30.0, 150.0]]);
    check_p5(&c, &shape, &hill());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Legs along the line never breach; a breaching home leg is warned about.
    #[test]
    fn any_obstacle_breach_implies_a_warning(
        e in -20.0..120.0f64, n in -20.0..170.0f64, half in 1.0..25.0f64,
        height in 2.0..60.0f64, agl in 8.0..40.0f64, clearance in 1.0..12.0f64,
    ) {
        let mut i = input(spec(&LINE, agl), Terrain::Flat { elev_m: 400.0 });
        i.buildings = vec![block(e, n, half, height), block(e + 30.0, n + 20.0, half, height * 0.7)];
        i.min_clearance_m = Some(clearance);
        let c = compile_ok(&i);
        for (leg, legs, v) in breaches(&i, &c) {
            prop_assert!(home_leg(&c, leg, legs), "pattern leg breaches: {}", v.detail);
            prop_assert!(c.warnings.iter().any(|w| w.starts_with("route breaks obstacle_clearance ")));
        }
    }
}
