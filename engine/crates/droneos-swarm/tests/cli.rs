//! `swarm-eval` over the committed E4 baseline set (TIER A SIM). The policies
//! are zero-weight fixtures, not trained.

use droneos_engine::export::sha256;
use droneos_harness::policy_arm::{ACTION_LEN, OBS_LEN};
use droneos_metrics::RunRecord;
use std::path::{Path, PathBuf};
use std::process::Command;

fn baseline() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/experiments/e4/baseline")
}

fn records(path: &Path) -> Vec<RunRecord> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// Zero weights: 4 bytes each, so base64 is all `A`.
fn policy(name: &str, trained_on: &str) -> PathBuf {
    let bytes = 4 * (OBS_LEN * ACTION_LEN + ACTION_LEN);
    let mut b64 = "A".repeat((bytes * 4).div_ceil(3));
    while !b64.len().is_multiple_of(4) {
        b64.push('=');
    }
    let json = serde_json::json!({
        "format_version": 1,
        "arch": "mlp",
        "layers": [{ "kind": "dense", "in": OBS_LEN, "out": ACTION_LEN }],
        "activations": ["linear"],
        "weights_f32_b64": b64,
        "sha256": sha256::hex(&vec![0; bytes]),
        "provenance": {
            "trainer": "test fixture, not trained",
            "engine_version": "0.1.0",
            "trained_on_schedules": [trained_on],
        },
    });
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, json.to_string()).unwrap();
    path
}

fn eval(policy: &Path, out: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_swarm-eval"))
        .arg("--arm")
        .arg(format!("learned:{}", policy.display()))
        .arg("--baseline")
        .arg(baseline())
        .arg("--out")
        .arg(out)
        .output()
        .unwrap()
}

#[test]
fn a_trivial_policy_gives_the_floor_of_every_matched_baseline_run() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("learned.jsonl");
    let done = eval(&policy("trivial.json", "motor_out"), &out);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let base = records(&baseline().join("records.jsonl"));
    let learned = records(&out);
    assert_eq!(learned.len(), base.len());
    for (l, b) in learned.iter().zip(&base) {
        let key = |r: &RunRecord| {
            (
                r.scenario_id.clone(),
                r.schedule_id.clone(),
                r.layout_id.clone(),
                r.seed,
            )
        };
        assert_eq!(key(l), key(b));
        assert!(l.arm.starts_with("learned:"));
        // the committed files hold nine decimals
        assert!((l.p - b.p_dmg).abs() < 1e-8, "{:?}", key(l));
        assert!((l.p_pre - b.p_pre).abs() < 1e-8);
    }
}

#[test]
fn a_policy_trained_on_a_held_out_schedule_aborts_the_run() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("leak.jsonl");
    let done = eval(&policy("leak.json", "camera"), &out);
    assert!(!done.status.success());
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains("held-out schedule camera"), "{err}");
    assert!(!out.exists());
}
