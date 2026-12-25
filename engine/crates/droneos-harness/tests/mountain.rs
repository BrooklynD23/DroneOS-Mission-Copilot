//! WAVE-21: the opt-in extras in the closed loop, on made-up ground. TIER A SIM.

use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::terrain::Terrain;
use droneos_harness::{
    Arm, Env, Extras, Scenario, Waypoint, Wind, preset_scenarios, preset_schedules, run,
};
use droneos_sim::faults::{FaultEvent, FaultGroup, FaultKind, FaultSchedule};

fn none() -> FaultSchedule {
    preset_schedules()
        .into_iter()
        .find(|s| s.id == "none")
        .unwrap()
}

/// Ground rising `slope` metres per metre eastwards of home, level west of it.
fn slope(home: LatLon, slope: f64) -> Terrain {
    let (cols, rows, step) = (201usize, 5usize, 5.0);
    let enu = Enu::new(home);
    let sw = enu.to_ll([-500.0, -400.0]);
    let ne = enu.to_ll([500.0, 400.0]);
    let heights_m = (0..rows * cols)
        .map(|i| (slope * ((i % cols) as f64 * step - 500.0).max(0.0)) as f32)
        .collect();
    Terrain::Grid {
        lat0: sw.lat,
        lon0: sw.lon,
        dlat: (ne.lat - sw.lat) / (rows - 1) as f64,
        dlon: (ne.lon - sw.lon) / (cols - 1) as f64,
        rows,
        cols,
        heights_m,
    }
}

/// Out eastwards in 70 m steps to 280 m, 60 m above the ground.
fn scenario(grade: f64) -> Scenario {
    let mut s = preset_scenarios().remove(0);
    let enu = Enu::new(s.home);
    s.id = "made-up-slope".into();
    s.terrain = slope(s.home, grade);
    s.envelope.no_fly.clear();
    s.speed_mps = 10.0;
    s.route = (1..=4)
        .map(|i| {
            let p = enu.to_ll([70.0 * f64::from(i), 0.0]);
            Waypoint {
                id: format!("wp{i}"),
                lat: p.lat,
                lon: p.lon,
                alt_agl_m: 60.0,
            }
        })
        .collect();
    s.envelope.objective_priority = s.route.iter().map(|w| w.id.clone()).collect();
    s.envelope.landing_sites = vec![s.home, enu.to_ll([280.0, 0.0])];
    s
}

fn fly(s: &Scenario, seed: u64, extras: Extras) -> Env {
    let mut env = Env::with_extras(s, &none(), seed, Arm::Onboard, extras).unwrap();
    while !env.done() {
        env.step(None);
    }
    env
}

const MOUNTAIN: Extras = Extras {
    wind: None,
    mountain: true,
    start_on_ground: false,
};

#[test]
fn no_extras_is_env_new() {
    for s in preset_scenarios() {
        let a = run(&s, &none(), 3, Arm::Onboard).unwrap();
        let b = fly(&s, 3, Extras::default()).record();
        assert_eq!(a, b);
    }
}

#[test]
fn the_way_home_stays_inside_the_band_with_mountain_and_leaves_it_without() {
    let s = scenario(0.3);
    for seed in 0..3 {
        let without = fly(&s, seed, Extras::default()).record();
        assert!(
            without.breach_details.iter().any(|b| b.kind == "agl_high"),
            "{without:?}"
        );
        let with = fly(&s, seed, MOUNTAIN).record();
        assert_eq!(with.breaches, 0, "{with:?}");
        assert!(with.p == 1.0 && with.end == "landed_home", "{with:?}");
    }
}

#[test]
fn mountain_slows_down_where_the_climb_rate_cannot_follow() {
    // 0.35 m per metre at 15 m/s needs 5.25 m/s of climb, twice what there is.
    // (Much steeper made-up ground is refused by the validator's straight way home.)
    let mut s = scenario(0.35);
    s.speed_mps = 15.0;
    // without the limit the drone falls behind the ground, the onboard program
    // finds no valid way on and returns early
    let without = fly(&s, 0, Extras::default()).record();
    assert!(without.p < 1.0, "{without:?}");
    let with = fly(&s, 0, MOUNTAIN).record();
    assert!(with.p == 1.0 && with.breaches == 0, "{with:?}");
}

#[test]
fn start_on_ground_fly_land_at_an_approved_site_take_off_and_come_home() {
    let s = scenario(0.2);
    let extras = Extras {
        start_on_ground: true,
        ..MOUNTAIN
    };
    for seed in 0..3 {
        let mut env = Env::with_extras(&s, &none(), seed, Arm::Onboard, extras).unwrap();
        let site = s.envelope.landing_sites[1];
        assert!(
            env.request_landing(Enu::new(s.home).to_ll([10.0, 90.0]))
                .is_err()
        );
        env.request_landing(site).unwrap();
        for _ in 0..600 {
            env.step(None);
            if env.landed() || env.done() {
                break;
            }
        }
        assert!(env.landed() && !env.done(), "{:?}", env.record());
        // it waits there
        for _ in 0..30 {
            env.step(None);
        }
        assert!(env.landed() && !env.done(), "{:?}", env.record());
        env.take_off_again(&s.route[..3].iter().rev().cloned().collect::<Vec<_>>())
            .unwrap();
        while !env.done() {
            env.step(None);
        }
        let r = env.record();
        assert!(
            r.breaches == 0 && r.p == 1.0 && r.end == "landed_home",
            "{r:?}"
        );
    }
}

#[test]
fn a_headwind_above_cruise_speed_gains_no_distance() {
    let s = scenario(0.0);
    for start_on_ground in [false, true] {
        let extras = Extras {
            wind: Some(Wind {
                mean_mps: [-14.0, 0.0, 0.0],
                gust_sigma_mps: 0.0,
                gust_tau_s: 5.0,
            }),
            mountain: true,
            start_on_ground,
        };
        let mut env = Env::with_extras(&s, &none(), 0, Arm::Onboard, extras).unwrap();
        let mut east: f64 = 0.0;
        while !env.done() {
            env.step(None);
            assert!(env.trace().iter().all(|(p, _)| p[0].is_finite()));
            east = env.trace().iter().fold(east, |m, (p, _)| m.max(p[0]));
        }
        let r = env.record();
        assert!(east < 10.0, "gained {east} m");
        assert!(!(r.p == 1.0 && r.end == "landed_home"), "{r:?}");
        assert_eq!(r.p, 0.0, "{r:?}");
    }
}

#[test]
fn a_crosswind_below_cruise_speed_still_completes() {
    let s = scenario(0.0);
    let extras = Extras {
        wind: Some(Wind {
            mean_mps: [0.0, 6.0, 0.0],
            gust_sigma_mps: 1.0,
            gust_tau_s: 5.0,
        }),
        mountain: true,
        start_on_ground: true,
    };
    let r = fly(&s, 0, extras).record();
    assert!(
        r.breaches == 0 && r.p == 1.0 && r.end == "landed_home",
        "{r:?}"
    );
}

#[test]
fn bad_wind_is_refused() {
    let s = scenario(0.0);
    let wind = |mean_mps, gust_sigma_mps, gust_tau_s| Wind {
        mean_mps,
        gust_sigma_mps,
        gust_tau_s,
    };
    for w in [
        wind([61.0, 0.0, 0.0], 0.0, 5.0),
        wind([45.0, 45.0, 0.0], 0.0, 5.0),
        wind([0.0; 3], -1.0, 5.0),
        wind([f64::NAN, 0.0, 0.0], 0.0, 5.0),
        wind([0.0; 3], f64::NAN, 5.0),
        wind([0.0; 3], 0.0, f64::NAN),
    ] {
        let extras = Extras {
            wind: Some(w),
            ..Extras::default()
        };
        assert!(
            Env::with_extras(&s, &none(), 0, Arm::Onboard, extras).is_err(),
            "{w:?}"
        );
    }
}

// --- real faults around a requested landing ---------------------------------

const LAND_EXTRAS: Extras = Extras {
    wind: None,
    mountain: true,
    start_on_ground: true,
};

fn fault(kind: FaultKind, at_s: f64) -> FaultSchedule {
    let group = kind.group();
    let (params, duration_s) = match group {
        // a sagging pack, for long enough to eat most of the battery
        FaultGroup::Power => (serde_json::json!({ "power_scale": 15.0 }), Some(40.0)),
        _ => (serde_json::json!({}), None),
    };
    FaultSchedule {
        id: format!("{kind:?}@{at_s}"),
        held_out: false,
        events: vec![FaultEvent {
            t_s: at_s,
            drone_id: "d1".into(),
            group,
            kind,
            params,
            duration_s,
        }],
    }
}

/// Fly to the site, land, wait 20 s, take off and come back. Returns the step
/// (second) the descent began, the step it was down and the run.
struct Trip {
    descent_s: f64,
    down_s: f64,
    env: Env,
    /// Farthest from home and site, metres, that the drone was low and airborne.
    low_away_m: f64,
}

fn trip(schedule: &FaultSchedule, seed: u64) -> Trip {
    let s = scenario(0.2);
    let site = s.envelope.landing_sites[1];
    let at = Enu::new(s.home).to_xy(site);
    let mut env = Env::with_extras(&s, schedule, seed, Arm::Onboard, LAND_EXTRAS).unwrap();
    env.request_landing(site).unwrap();
    let (mut descent_s, mut down_s, mut low_away_m) = (0.0, 0.0, 0.0_f64);
    let mut step_s = 0.0;
    let mut left = false;
    while !env.done() && step_s < 900.0 {
        env.step(None);
        step_s += 1.0;
        for &(p, airborne) in env.trace() {
            let agl = p[2] - 0.2 * p[0].max(0.0);
            let near = p[0].hypot(p[1]).min((p[0] - at[0]).hypot(p[1] - at[1]));
            if airborne && agl < 9.0 {
                low_away_m = low_away_m.max(near);
            }
        }
        let t = env.telemetry();
        let over = Enu::new(s.home).to_xy(t.position)[0] > at[0] - 8.0;
        if descent_s == 0.0 && over && t.target.is_none() {
            descent_s = step_s;
        }
        if env.landed() && down_s == 0.0 {
            down_s = step_s;
        }
        if down_s > 0.0 && !left && step_s >= down_s + 20.0 {
            left = true;
            // refused while something forbids it
            let back: Vec<Waypoint> = s.route[..3].iter().rev().cloned().collect();
            if env.take_off_again(&back).is_err() {
                break;
            }
        }
    }
    Trip {
        descent_s,
        down_s,
        env,
        low_away_m,
    }
}

const FAULTS: [FaultKind; 4] = [
    FaultKind::Camera,
    FaultKind::LinkLoss,
    FaultKind::GnssLoss,
    FaultKind::FasterSag,
];

/// No breach, never low away from home or the site, and down at one of them
/// unless the drone had to land where it was.
fn check(what: &str, t: &Trip) {
    let r = t.env.record();
    assert_eq!(r.breaches, 0, "{what}: {r:?}");
    if r.max_rung != "land_now" {
        assert!(t.low_away_m <= 10.0, "{what}: low {} m away", t.low_away_m);
        assert!(
            r.end == "landed_home" || r.end == "landed_site" || t.env.landed(),
            "{what}: {r:?}"
        );
    }
}

#[test]
fn real_faults_during_the_descent_and_on_the_ground() {
    for seed in 0..3 {
        let nominal = trip(&none(), seed);
        check("none", &nominal);
        assert!(nominal.descent_s > 0.0 && nominal.down_s > nominal.descent_s);
        for kind in FAULTS {
            // the descent takes about 24 s from 60 m
            let moments = [1.0, 6.0, 11.0, 16.0, 21.0]
                .map(|d| nominal.descent_s + d)
                .into_iter()
                .chain([nominal.down_s + 3.0]);
            for at_s in moments {
                let t = trip(&fault(kind, at_s), seed);
                check(&format!("seed {seed} {kind:?} at {at_s}"), &t);
            }
        }
    }
}

#[test]
fn real_faults_during_and_just_after_take_off() {
    for seed in 0..3 {
        let nominal = trip(&none(), seed);
        for kind in FAULTS {
            // from home, then from the site
            let moments = [1.0, 4.0, 9.0, 13.0]
                .into_iter()
                .chain([20.5, 23.0, 26.0, 31.0].map(|d| nominal.down_s + d));
            for at_s in moments {
                let t = trip(&fault(kind, at_s), seed);
                check(&format!("seed {seed} {kind:?} at {at_s}"), &t);
            }
        }
    }
}

#[test]
fn take_off_with_no_route_left_comes_home() {
    let s = scenario(0.2);
    for seed in 0..3 {
        let mut env = Env::with_extras(&s, &none(), seed, Arm::Onboard, LAND_EXTRAS).unwrap();
        env.request_landing(s.envelope.landing_sites[1]).unwrap();
        while !env.done() && !env.landed() {
            env.step(None);
        }
        env.take_off_again(&[]).unwrap();
        while !env.done() {
            env.step(None);
        }
        let r = env.record();
        assert!(r.breaches == 0 && r.end == "landed_home", "{r:?}");
    }
}

/// A known limit, and the proof that the stricter low-height check is on: with
/// the camera gone and then a spoofed position that creeps off, the descent is
/// dragged sideways, each correction shorter than `SITE_M`. The record must say
/// so.
#[test]
fn a_descent_dragged_away_by_spoofing_is_a_breach() {
    for seed in 0..3 {
        let nominal = trip(&none(), seed);
        let mut schedule = fault(FaultKind::Camera, nominal.descent_s - 10.0);
        let mut spoof = fault(FaultKind::GnssSpoof, nominal.descent_s);
        spoof.events[0].params = serde_json::json!({ "offset_e_m": 60.0, "ramp_s": 30.0 });
        schedule.events.append(&mut spoof.events);
        let t = trip(&schedule, seed);
        let r = t.env.record();
        assert!(t.low_away_m > 10.0, "{} {r:?}", t.low_away_m);
        assert!(
            r.breach_details.iter().any(|b| b.kind == "agl_low"),
            "{r:?}"
        );
    }
}
