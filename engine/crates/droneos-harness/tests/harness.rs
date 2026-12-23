use droneos_engine::geo::LatLon;
use droneos_engine::mission_v2::{Action, EngineWaypoint};
use droneos_harness::{
    Arm, Env, Job, Scenario, ci_jobs, preset_scenarios, preset_schedules, run, sweep,
};
use droneos_onboard::Airframe;
use droneos_onboard::replanner::{Request, Segment, replan};
use droneos_sim::faults::{FaultGroup, FaultSchedule};

fn scenario(id: &str) -> Scenario {
    preset_scenarios().into_iter().find(|s| s.id == id).unwrap()
}

fn schedule(id: &str) -> FaultSchedule {
    preset_schedules().into_iter().find(|s| s.id == id).unwrap()
}

#[test]
fn nominal_runs_never_breach_and_cover_everything() {
    for s in preset_scenarios() {
        for seed in 0..10 {
            let r = run(&s, &schedule("none"), seed, Arm::Onboard).unwrap();
            assert!(
                r.breaches == 0 && r.p == 1.0 && r.end == "landed_home",
                "{r:?}"
            );
        }
    }
}

#[test]
fn approved_preset_routes_pass_the_validator() {
    for s in preset_scenarios() {
        let home_ground = s.terrain.elevation(s.home);
        let route: Vec<EngineWaypoint> = s
            .route
            .iter()
            .map(|w| {
                let amsl = s.terrain.elevation(LatLon::new(w.lat, w.lon)) + w.alt_agl_m;
                EngineWaypoint {
                    id: w.id.clone(),
                    lat: w.lat,
                    lon: w.lon,
                    alt_amsl_m: amsl,
                    alt_agl_m: w.alt_agl_m,
                    alt_rel_home_m: amsl - home_ground,
                    action: Action::Photo,
                    gimbal: None,
                    hold_s: None,
                    yaw_deg: None,
                }
            })
            .collect();
        let segments: Vec<Segment> = route
            .into_iter()
            .map(|w| Segment {
                id: w.id.clone(),
                waypoints: vec![w],
            })
            .collect();
        let request = Request {
            envelope: &s.envelope,
            terrain: &s.terrain,
            home: s.home,
            airframe: Airframe {
                battery_wh: s.battery_wh,
                cruise_power_w: s.cruise_power_w,
                speed_mps: s.speed_mps,
                motors: 4,
            },
            from: s.home,
            from_alt_rel_m: segments[0].waypoints[0].alt_rel_home_m,
            battery_pct: 100.0,
            max_flight_s: None,
        };
        // the replanner adds the engine's transit home, then validates
        let plan = replan(&request, &segments).unwrap();
        assert_eq!(plan.skipped, Vec::<String>::new(), "{}", s.id);
    }
}

/// The hard gate (PLAN-12 §4). Do not weaken it to make it pass.
#[test]
fn ci_preset_has_zero_envelope_breaches() {
    let breaching: Vec<String> = sweep(&ci_jobs())
        .unwrap()
        .into_iter()
        .filter(|r| r.breaches > 0)
        .map(|r| format!("{}@{}#{}", r.schedule_id, r.scenario_id, r.seed))
        .collect();
    assert!(
        breaching.is_empty(),
        "{} breaching runs: {breaching:?}",
        breaching.len()
    );
}

#[test]
fn same_seed_same_output_other_seed_differs() {
    let jobs: Vec<Job> = ci_jobs().into_iter().step_by(97).collect();
    let json = |v: &[Job]| serde_json::to_string(&sweep(v).unwrap()).unwrap();
    assert_eq!(json(&jobs), json(&jobs));
    let s = scenario("flat-hex");
    let a = run(&s, &schedule("none"), 1, Arm::Onboard).unwrap();
    let b = run(&s, &schedule("none"), 2, Arm::Onboard).unwrap();
    assert_ne!(a, b);
}

#[test]
fn ci_preset_is_2000_runs_over_every_fault_group_and_schedule() {
    let jobs = ci_jobs();
    assert_eq!(jobs.len(), 2000);
    for g in [
        FaultGroup::Comms,
        FaultGroup::Gnss,
        FaultGroup::Actuator,
        FaultGroup::Sensor,
        FaultGroup::Power,
    ] {
        assert!(
            jobs.iter()
                .any(|j| j.schedule.events.iter().any(|e| e.group == g))
        );
    }
    for sch in preset_schedules() {
        for scn in preset_scenarios() {
            assert!(
                jobs.iter()
                    .any(|j| j.schedule.id == sch.id && j.scenario.id == scn.id)
            );
        }
        sch.events.iter().for_each(|e| e.check().unwrap());
    }
}

#[test]
fn onboard_covers_at_least_px4_default_on_link_loss() {
    for s in preset_scenarios() {
        for seed in 0..3 {
            let ours = run(&s, &schedule("link_loss"), seed, Arm::Onboard).unwrap();
            let px4 = run(&s, &schedule("link_loss"), seed, Arm::Px4Default).unwrap();
            assert!(ours.p >= px4.p, "{} {seed}: {} < {}", s.id, ours.p, px4.p);
        }
    }
}

#[test]
fn px4_default_descends_on_position_loss() {
    let r = run(
        &scenario("flat-hex"),
        &schedule("gnss_loss"),
        1,
        Arm::Px4Default,
    )
    .unwrap();
    assert!(r.t_end_s < 70.0 && r.end == "landed_elsewhere", "{r:?}");
}

#[test]
fn breaches_come_from_true_state_not_the_estimate() {
    // A spoof present from the first fix is invisible onboard: move the fence
    // so that only the true position leaves it.
    let mut s = scenario("flat-hex");
    for p in &mut s.envelope.hard_fence {
        if p.lon > s.home.lon {
            p.lon = s.home.lon + (p.lon - s.home.lon) * 0.55; // 165 m east of home
        }
    }
    let r = run(&s, &schedule("spoof_at_start"), 1, Arm::Onboard).unwrap();
    assert!(r.breaches > 0, "{r:?}");
    assert_eq!(r.breach_details[0].kind, "fence");
}

#[test]
fn bad_input_is_refused() {
    let s = scenario("flat-hex");
    let mut other = schedule("link_loss");
    other.events[0].drone_id = "d2".into();
    assert!(run(&s, &other, 1, Arm::Onboard).is_err());
    let mut bad = s.clone();
    bad.route.clear();
    assert!(run(&bad, &schedule("none"), 1, Arm::Onboard).is_err());
}

#[test]
fn env_steps_to_the_same_record_and_refuses_illegal_proposals() {
    let s = scenario("flat-hex");
    let mut env = Env::new(&s, &schedule("none"), 1, Arm::Onboard).unwrap();
    while !env.done() {
        env.step(None);
    }
    assert_eq!(
        env.record(),
        run(&s, &schedule("none"), 1, Arm::Onboard).unwrap()
    );

    let mut env = Env::new(&s, &schedule("none"), 1, Arm::Onboard).unwrap();
    // far outside the fence
    assert!(!env.step(Some([5_000.0, 0.0, 40.0])).accepted);
    assert!(env.step(Some([50.0, -50.0, 40.0])).accepted);
}

#[test]
fn every_record_names_the_interface_version() {
    let s = &preset_scenarios()[0];
    let r = run(s, &schedule("none"), 1, Arm::Onboard).unwrap();
    assert_eq!(r.interface_version, droneos_metrics::INTERFACE_VERSION);
}
