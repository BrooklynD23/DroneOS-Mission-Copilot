//! `modifiers.split_by_battery` (WAVE-09 T09.6).

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::mission_v2::{Action, CompiledMission, EngineWaypoint};
use droneos_engine::modifiers::split::{SplitContext, split_by_battery};
use droneos_engine::patterns::{
    Altitude, AreaSurvey, Battery, CompileInput, Limits, MissionSpec, Modifiers,
};
use droneos_engine::terrain::Terrain;
use droneos_engine::transit::{TransitContext, add_transit, flight_seconds};
use droneos_engine::validate::{AglLimits, Site};

const SPEED: f64 = 10.0;
const POWER_W: f64 = 350.0;
const RESERVE: f64 = 25.0;

/// The battery whose usable part lasts exactly `seconds`.
fn battery_for(seconds: f64) -> Battery {
    Battery {
        battery_wh: seconds * POWER_W / 3600.0 / (1.0 - RESERVE / 100.0),
        cruise_power_w: POWER_W,
        reserve_pct: RESERVE,
    }
}

fn everywhere(b: Battery) -> Site {
    let mut s = site(ring_m(&[
        [-9e3, -9e3],
        [9e3, -9e3],
        [9e3, 9e3],
        [-9e3, 9e3],
    ]));
    s.constraints.battery_wh = b.battery_wh;
    s.constraints.cruise_power_w = b.cruise_power_w;
    s.constraints.reserve_pct = b.reserve_pct;
    s.constraints.max_leg_m = 1e5;
    s
}

fn survey(x0: f64, size: f64, terrain: Terrain) -> CompileInput {
    let (a, b) = (x0, x0 + size);
    let spec = AreaSurvey {
        area: ring_m(&[[a, a], [b, a], [b, b], [a, b]]),
        camera: Some(CAM),
        altitude: Altitude::gsd(2.0),
        gimbal: None,
        trigger: None,
        modifiers: Some(Modifiers {
            split_by_battery: Some(true),
            partition: None,
        }),
        front_overlap: 0.75,
        side_overlap: 0.65,
        heading_deg: Some(90.0),
        speed_mps: SPEED,
        terrain_follow: true,
        terrain_step_m: 25.0,
        turnaround_m: 0.0,
    };
    input(MissionSpec::AreaSurvey(spec), terrain)
}

fn with_battery(i: CompileInput, seconds: f64) -> CompileInput {
    CompileInput {
        limits: Some(Limits {
            battery: Some(battery_for(seconds)),
            ..Limits::default()
        }),
        ..i
    }
}

fn raw(i: &CompileInput) -> CompiledMission {
    i.spec
        .compile(i.home, &i.terrain, i.max_waypoints)
        .expect("compiles")
}

fn position(w: &EngineWaypoint) -> (f64, f64, f64) {
    (w.lat, w.lon, w.alt_amsl_m)
}

/// Flights are clean, start and end at home where they needed transit, and
/// their pattern waypoints add up to the unsplit route with every leg flown.
fn check_split(i: &CompileInput, c: &CompiledMission) {
    let b = i.limits.and_then(|l| l.battery).unwrap();
    let flights = c.flights.as_ref().expect("split");
    let lim = AglLimits {
        min_agl_m: 0.8 * c.meta["agl_m"],
        max_agl_m: 120.0,
    };
    let v = validate_flights(c, &everywhere(b), Some((&i.terrain, lim)));
    assert!(v.is_empty(), "{v:#?}");

    let original = raw(i).waypoints;
    let mut covered = 0; // waypoints of the original flown so far
    for (f, part) in flights.iter().zip(c.flight_slices()) {
        let own = &part[f.transit_out..part.len() - f.transit_back];
        assert_eq!(f.resume_index, covered.max(1) - 1, "resume where it left");
        for (k, w) in own.iter().enumerate() {
            assert_eq!(position(w), position(&original[f.resume_index + k]));
        }
        assert!(f.resume_index + own.len() > covered, "no progress");
        covered = f.resume_index + own.len();
    }
    assert_eq!(covered, original.len());
}

#[test]
fn a_route_that_fits_one_battery_is_unchanged() {
    let i = with_battery(survey(50.0, 150.0, flat()), 3000.0);
    let c = compile_ok(&i);
    assert!(c.flights.is_none() && c.warnings.is_empty(), "{c:#?}");
    assert_eq!(
        serde_json::to_string(&c).unwrap(),
        serde_json::to_string(&raw(&i)).unwrap()
    );
}

#[test]
fn a_big_survey_is_cut_into_clean_flights() {
    for terrain in [flat(), hill()] {
        let i = with_battery(survey(20.0, 260.0, terrain), 200.0);
        let c = compile_ok(&i);
        assert!(c.flights.as_ref().unwrap().len() > 2);
        check_split(&i, &c);
    }
}

#[test]
fn far_flights_are_costed_with_their_transit() {
    let i = with_battery(survey(1600.0, 200.0, flat()), 600.0);
    let c = compile_ok(&i);
    assert_eq!(c.meta["transit"], 1.0);
    for part in c.flight_slices() {
        for w in [&part[0], part.last().unwrap()] {
            assert_eq!((w.lat, w.lon), (HOME.lat, HOME.lon));
        }
    }
    check_split(&i, &c);
}

#[test]
fn max_waypoints_covers_all_flights() {
    let mut i = with_battery(survey(20.0, 260.0, flat()), 200.0);
    i.max_waypoints = raw(&i).waypoints.len();
    let e = compile(&i).unwrap_err();
    assert!(e.contains("max_waypoints"), "{e}");
}

/// Waypoints `east` metres from home at `alt` above flat ground.
fn line(east: &[f64], alt: f64) -> Vec<EngineWaypoint> {
    east.iter()
        .enumerate()
        .map(|(i, e)| {
            let p = enu().to_ll([*e, 0.0]);
            EngineWaypoint {
                id: format!("wp{}", i + 1),
                lat: p.lat,
                lon: p.lon,
                alt_amsl_m: 400.0 + alt,
                alt_agl_m: alt,
                alt_rel_home_m: alt,
                action: Action::Photo,
                gimbal: None,
                hold_s: None,
                yaw_deg: None,
            }
        })
        .collect()
}

fn ctx(terrain: &Terrain, seconds: f64) -> SplitContext<'_> {
    SplitContext {
        transit: TransitContext {
            home: HOME,
            terrain,
            agl: AglLimits {
                min_agl_m: 20.0,
                max_agl_m: 120.0,
            },
            ceiling_m: None,
        },
        battery: battery_for(seconds),
        speed_mps: SPEED,
        max_waypoints: 999,
    }
}

/// Battery-model seconds of `route` flown as one flight, with transit.
fn flown(route: &[EngineWaypoint], c: &SplitContext) -> f64 {
    let t = add_transit(route, &c.transit);
    flight_seconds(c.transit.home, &t.waypoints, c.speed_mps)
}

#[test]
fn each_flight_reaches_as_far_as_the_battery_allows() {
    let t = flat();
    let route = line(&[300.0, 100.0, 300.0], 30.0);
    // all three are 1000 m (124 s); the first two are 600 m (84 s)
    let c = ctx(&t, 110.0);
    assert!(flown(&route, &c) > 110.0);
    // the second flight starts on wp2, so the leg wp2->wp3 is still flown
    let s = split_by_battery(&route, &c).unwrap();
    assert_eq!(s.flights, [0..2, 1..3]);
    assert!(s.warnings.is_empty());
}

#[test]
fn what_one_battery_cannot_do_is_an_error() {
    let t = flat();
    let far = line(&[100.0, 2000.0], 30.0);
    let e = split_by_battery(&far, &ctx(&t, 100.0)).unwrap_err();
    assert!(e.contains("wp2") && e.contains("battery"), "{e}");
    // both ends are reachable, the leg between them plus the way home is not
    let wide = line(&[-400.0, 400.0], 30.0);
    let e = split_by_battery(&wide, &ctx(&t, 120.0)).unwrap_err();
    assert!(e.contains("wp1->wp2"), "{e}");
}

#[test]
fn holds_count_against_the_battery() {
    let t = flat();
    let mut route = line(&[100.0, 110.0, 120.0, 130.0], 30.0);
    let c = ctx(&t, 80.0);
    assert_eq!(
        split_by_battery(&route, &c).unwrap().flights,
        [std::ops::Range { start: 0, end: 4 }]
    );
    for w in &mut route {
        w.hold_s = Some(10.0);
    }
    let s = split_by_battery(&route, &c).unwrap();
    assert!(
        s.flights.len() > 1
            && s.flights
                .iter()
                .all(|f| flown(&route[f.clone()], &c) <= 80.0)
    );
}

#[test]
fn transit_climb_over_the_hill_counts() {
    // the straight way home from beyond the summit needs a climb over it
    let t = hill();
    let p = enu().to_ll([250.0, 250.0]);
    let mut route = line(&[0.0], 40.0);
    route[0].lat = p.lat;
    route[0].lon = p.lon;
    route[0].alt_agl_m = 400.0 + 40.0 - t.elevation(p);
    let c = ctx(&t, 1.0);
    let (without, with) = (flight_seconds(HOME, &route, SPEED), flown(&route, &c));
    assert!(with > without + 10.0, "{without} {with}");
    let between = SplitContext {
        battery: battery_for((without + with) / 2.0),
        ..c
    };
    assert!(split_by_battery(&route, &between).is_err());
}

#[test]
fn an_empty_route_is_one_empty_flight() {
    let t = flat();
    let s = split_by_battery(&[], &ctx(&t, 100.0)).unwrap();
    assert_eq!(s.flights, [std::ops::Range { start: 0, end: 0 }]);
}
