//! WAVE-18 replay export: the committed app replay must be this simulator's
//! output, not a hand-written file.

use droneos_harness::replay::{demo_fault_replay, fault_replay};
use droneos_harness::{Arm, preset_scenarios, preset_schedules, run};

const COMMITTED: &str = include_str!("../../../../public/sim-runs/fault.json");

#[test]
fn the_committed_replay_is_the_simulator_output() {
    let out = demo_fault_replay().unwrap();
    assert_eq!(
        serde_json::to_string(&out).unwrap(),
        COMMITTED.trim_end(),
        "regenerate with scripts/build-sim-runs.sh"
    );
}

#[test]
fn replay_matches_the_plain_run_and_every_change_has_a_condition() {
    let scn = &preset_scenarios()[0];
    let schedule = preset_schedules()
        .into_iter()
        .find(|s| s.id == "link_loss")
        .unwrap();
    let out = fault_replay(scn, &schedule, 3).unwrap();
    let record = run(scn, &schedule, 3, Arm::Onboard).unwrap();
    assert_eq!(out.breaches.len(), record.breaches);
    assert_eq!(out.end, record.end);
    assert!((out.p - record.p).abs() < 1e-9);
    assert!(out.decisions.iter().any(|d| d.to == "rth"));
    for d in &out.decisions {
        assert!(d.to == "continue" || !d.conditions.is_empty() || d.guard_override.is_some());
    }
}

#[test]
fn a_height_clamp_is_not_reported_as_a_guard_override() {
    let out = demo_fault_replay().unwrap();
    let repeats: Vec<_> = out
        .decisions
        .iter()
        .filter(|d| d.from == d.to)
        .map(|d| (d.t_s, d.to, d.guard_override))
        .collect();
    assert!(repeats.is_empty(), "{repeats:?}");
}
