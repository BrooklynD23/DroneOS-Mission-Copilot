//! WAVE-18 swarm replay export: the committed app replay must be this
//! simulator's output for one run of the stored E4 baseline set.

use droneos_swarm::replay::{OwnerEvent, demo_replay};

const COMMITTED: &str = include_str!("../../../../public/sim-runs/swarm.json");

#[test]
fn the_committed_replay_is_the_simulator_output() {
    let out = demo_replay().unwrap();
    assert_eq!(
        serde_json::to_string(&out).unwrap(),
        COMMITTED.trim_end(),
        "regenerate with scripts/build-sim-runs.sh"
    );
}

#[test]
fn replay_reproduces_the_stored_baseline_record() {
    let out = demo_replay().unwrap();
    assert_eq!(out.p, out.baseline_record_p);
    assert_eq!(out.breaches, 0);
    assert!(out.ledger.iter().any(|e| e.event == OwnerEvent::Orphaned));
    assert!(
        out.ledger
            .iter()
            .any(|e| e.event == OwnerEvent::Assigned && e.t_s > 0.0)
    );
}
