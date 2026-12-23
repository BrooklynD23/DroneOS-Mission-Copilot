//! The pipeline after a compiler: transit altitude on the home legs, and flights.

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::geo::LatLon;
use droneos_engine::mission_v2::{Action, CompiledMission};
use droneos_engine::patterns::{
    Altitude, AreaSurvey, CompileInput, Limits, MissionSpec, Modifiers,
};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{AglLimits, ViolationCode};

/// The survey of `tests/survey.rs` whose home legs cross the fixture hill.
fn hill_survey() -> CompileInput {
    let spec = AreaSurvey {
        area: ring_m(&[[20.0, 20.0], [280.0, 20.0], [280.0, 280.0], [20.0, 280.0]]),
        camera: Some(CAM),
        altitude: Altitude::gsd(2.0),
        gimbal: None,
        trigger: None,
        modifiers: None,
        front_overlap: 0.75,
        side_overlap: 0.65,
        heading_deg: Some(90.0),
        speed_mps: 10.0,
        terrain_follow: true,
        terrain_step_m: 25.0,
        turnaround_m: 0.0,
    };
    input(MissionSpec::AreaSurvey(spec), hill())
}

fn raw(i: &CompileInput) -> CompiledMission {
    i.spec
        .compile(i.home, &i.terrain, i.max_waypoints)
        .expect("compiles")
}

#[test]
fn hill_survey_gets_transit_and_validates_clean() {
    let i = hill_survey();
    let (before, c) = (raw(&i), compile_ok(&i));
    assert_eq!(c.meta["transit"], 1.0);
    let (out, back) = (
        c.meta["transit_out"] as usize,
        c.meta["transit_back"] as usize,
    );
    assert!(out > 0 && back > 0);
    assert_eq!(c.waypoints.len(), before.waypoints.len() + out + back);
    // straight up from home first, straight down onto home last
    for w in [&c.waypoints[0], c.waypoints.last().unwrap()] {
        assert_eq!((w.lat, w.lon), (HOME.lat, HOME.lon));
    }
    let n = c.waypoints.len();
    for w in c.waypoints[..out].iter().chain(&c.waypoints[n - back..]) {
        assert_eq!((w.action, w.gimbal, w.hold_s), (Action::None, None, None));
        assert!((w.alt_amsl_m - w.alt_rel_home_m - hill().elevation(HOME)).abs() < 1e-9);
        assert!(
            (w.alt_amsl_m - w.alt_agl_m - hill().elevation(LatLon::new(w.lat, w.lon))).abs() < 1e-9
        );
    }
    // the compiler's own waypoints are untouched apart from their ids
    for (a, b) in before.waypoints.iter().zip(c.pattern_waypoints()) {
        assert_eq!((a.lat, a.lon, a.alt_amsl_m), (b.lat, b.lon, b.alt_amsl_m));
    }
    assert_eq!(c.meta["route_m"], before.meta["route_m"]);
    check_p2(&i);
    check_p4(&c, c.meta["agl_m"], &hill());
    check_p5(&c, &ring_m(&[[20.0, 20.0], [280.0, 280.0]]), &hill());
    // and without transit it did fail
    assert!(!validate_flights(&before, &everywhere(), Some((&hill(), agl(&c)))).is_empty());
}

fn everywhere() -> droneos_engine::validate::Site {
    site(ring_m(&[
        [-9e3, -9e3],
        [9e3, -9e3],
        [9e3, 9e3],
        [-9e3, 9e3],
    ]))
}

fn agl(c: &CompiledMission) -> AglLimits {
    AglLimits {
        min_agl_m: 0.8 * c.meta["agl_m"],
        max_agl_m: 120.0,
    }
}

#[test]
fn a_route_that_needs_no_transit_is_byte_identical_to_the_compiler_output() {
    let area = ring_m(&[[50.0, 50.0], [200.0, 50.0], [200.0, 200.0], [50.0, 200.0]]);
    let mut i = hill_survey();
    if let MissionSpec::AreaSurvey(s) = &mut i.spec {
        s.area = area;
    }
    i.terrain = flat();
    assert_eq!(
        serde_json::to_string(&compile_ok(&i)).unwrap(),
        serde_json::to_string(&raw(&i)).unwrap()
    );
}

#[test]
fn a_far_area_on_flat_ground_is_reached_at_height() {
    let mut i = hill_survey();
    if let MissionSpec::AreaSurvey(s) = &mut i.spec {
        s.area = ring_m(&[
            [1600.0, 0.0],
            [1700.0, 0.0],
            [1700.0, 100.0],
            [1600.0, 100.0],
        ]);
    }
    i.terrain = flat();
    let c = compile_ok(&i);
    assert_eq!(c.meta["transit"], 1.0);
    // the pattern altitude already clears flat ground: one point above home each way
    assert_eq!((c.meta["transit_out"], c.meta["transit_back"]), (1.0, 1.0));
    check_p4(&c, c.meta["agl_m"], &flat());
}

#[test]
fn max_waypoints_includes_the_transit_points() {
    let i = hill_survey();
    let n = raw(&i).waypoints.len();
    let e = compile(&CompileInput {
        max_waypoints: n,
        ..i
    })
    .unwrap_err();
    assert!(e.contains("transit") && e.contains("max_waypoints"), "{e}");
}

#[test]
fn an_impossible_transit_is_warned_about_not_hidden() {
    for limits in [
        Limits {
            ceiling_m: Some(60.0),
            ..Limits::default()
        },
        Limits {
            max_agl_m: Some(60.0),
            ..Limits::default()
        },
    ] {
        let i = CompileInput {
            limits: Some(limits),
            ..hill_survey()
        };
        let c = compile_ok(&i);
        assert!(!c.meta.contains_key("transit"), "{:?}", c.meta);
        assert_eq!(c.waypoints.len(), raw(&i).waypoints.len());
        assert_eq!(
            c.warnings
                .iter()
                .filter(|w| w.contains("no transit height"))
                .count(),
            2,
            "{:?}",
            c.warnings
        );
    }
}

#[test]
fn site_limits_set_the_transit_height() {
    let i = CompileInput {
        limits: Some(Limits {
            min_agl_m: Some(30.0),
            ..Limits::default()
        }),
        ..hill_survey()
    };
    let c = compile_ok(&i);
    let limits = AglLimits {
        min_agl_m: 30.0,
        max_agl_m: 120.0,
    };
    assert!(validate_flights(&c, &everywhere(), Some((&hill(), limits))).is_empty());
    assert!(c.waypoints[0].alt_rel_home_m < 30.0 + 61.0);
    let bad = CompileInput {
        limits: Some(Limits {
            min_agl_m: Some(f64::NAN),
            ..Limits::default()
        }),
        ..i
    };
    assert!(compile(&bad).unwrap_err().contains("limits"));
}

#[test]
fn a_waypoint_below_the_minimum_is_reported() {
    let i = CompileInput {
        limits: Some(Limits {
            min_agl_m: Some(100.0),
            max_agl_m: Some(500.0),
            ..Limits::default()
        }),
        ..hill_survey()
    };
    let c = compile_ok(&i);
    assert!(
        c.warnings.iter().any(|w| w.contains("below the minimum")),
        "{:?}",
        c.warnings
    );
    assert!(
        validate_flights(&c, &everywhere(), Some((&hill(), agl(&c))))
            .iter()
            .all(|v| v.code == ViolationCode::TerrainClearance)
    );
}

#[test]
fn split_is_a_stub_that_says_so() {
    let mut i = hill_survey();
    if let MissionSpec::AreaSurvey(s) = &mut i.spec {
        s.modifiers = Some(Modifiers {
            split_by_battery: Some(true),
            partition: None,
        });
    }
    i.terrain = Terrain::Flat { elev_m: 0.0 };
    let c = compile_ok(&i);
    assert!(c.flights.is_none());
    assert!(
        c.warnings.iter().any(|w| w.contains("split_by_battery")),
        "{:?}",
        c.warnings
    );
}
