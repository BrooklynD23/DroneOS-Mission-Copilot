//! WAVE-16 T16.3, TIER A SIM: a learned arm through the swarm loop, guard and
//! validator. The policies here are hand-written fixtures, not trained.

use droneos_engine::export::sha256;
use droneos_engine::geo::{Enu, LatLon};
use droneos_harness::policy_arm::{ACTION_LEN, OBS_LEN, PolicyArm};
use droneos_harness::{preset_scenarios, preset_schedules};
use droneos_sim::comms::LinkParams;
use droneos_sim::faults::FaultSchedule;
use droneos_swarm::{Drone, Episode, Split, SwarmScenario, cells_along};
use serde_json::{Value, json};
use std::path::PathBuf;

fn scenario() -> SwarmScenario {
    let p = &preset_scenarios()[1];
    let route: Vec<LatLon> = p.route.iter().map(|w| LatLon::new(w.lat, w.lon)).collect();
    let enu = Enu::new(p.home);
    SwarmScenario {
        id: "flat-quad-n3".into(),
        drones: (0..3)
            .map(|i| Drone {
                id: format!("d{}", i + 1),
                home: enu.to_ll([f64::from(i - 1) * 12.0, 0.0]),
                battery_wh: p.battery_wh,
            })
            .collect(),
        terrain: p.terrain.clone(),
        envelope: p.envelope.clone(),
        airframe: p.airframe,
        cruise_power_w: p.cruise_power_w,
        speed_mps: p.speed_mps,
        cells: cells_along(&route, 50.0),
        split: Split::Strips,
        comms: LinkParams::NOMINAL,
        t_max_s: 600.0,
    }
}

fn motor_out() -> FaultSchedule {
    let mut s = preset_schedules()
        .into_iter()
        .find(|s| s.id == "motor_out")
        .unwrap();
    s.events[0].drone_id = "d2".into();
    s.events[0].t_s = 20.0;
    s
}

fn b64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() {
                A[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// One linear layer with zero weights and the given bias.
fn policy(inputs: usize, bias: &[f32], trained_on: &[&str]) -> Value {
    let mut weights = vec![0.0f32; inputs * bias.len()];
    weights.extend_from_slice(bias);
    let raw: Vec<u8> = weights.iter().flat_map(|w| w.to_le_bytes()).collect();
    json!({
        "format_version": 1,
        "arch": "mlp",
        "layers": [{ "kind": "dense", "in": inputs, "out": bias.len() }],
        "activations": ["linear"],
        "weights_f32_b64": b64(&raw),
        "sha256": sha256::hex(&raw),
        "provenance": {
            "trainer": "test fixture, not trained",
            "engine_version": "0.1.0",
            "trained_on_schedules": trained_on,
        },
    })
}

fn file(name: &str, v: &Value) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.json"));
    std::fs::write(&path, v.to_string()).unwrap();
    path
}

fn load(name: &str, v: &Value, held_out: &[&str]) -> Result<PolicyArm, String> {
    PolicyArm::parse(&format!("learned:{}", file(name, v).display()), held_out)
}

fn episode(seed: u64) -> Episode {
    Episode::new(scenario(), motor_out(), seed, "l0", false).unwrap()
}

#[test]
fn continuing_the_current_waypoint_reproduces_the_no_recovery_floor() {
    let v = policy(OBS_LEN, &[0.0; ACTION_LEN], &["motor_out"]);
    let arm = load("trivial", &v, &["held"]).unwrap();
    assert_eq!(
        arm.arm(),
        format!("learned:{}", v["sha256"].as_str().unwrap())
    );
    for seed in 0..3 {
        let r = arm.run(&mut episode(seed)).unwrap();
        let base = droneos_swarm::record(&scenario(), &motor_out(), seed, "l0").unwrap();
        assert_eq!(r.p, base.p_dmg, "seed {seed}");
        assert_eq!(r.p_dmg, base.p_dmg);
        assert_eq!(r.p_pre, base.p_pre);
        assert_eq!(r.p_t.rec, r.p_t.dmg);
        assert_eq!(r.p_minus_i, base.p_minus_i);
        assert_eq!(r.arm, arm.arm());
        assert_eq!(r.interface_version, base.interface_version);
        assert_eq!(r.breaches, 0);
        assert!(
            r.p < base.p,
            "the baseline recovers, so the floor is below it"
        );
    }
}

#[test]
fn proposals_are_guarded_and_counted() {
    // 30 m east of every current waypoint
    let arm = load("east", &policy(OBS_LEN, &[30.0, 0.0], &[]), &[]).unwrap();
    let r = arm.run(&mut episode(1)).unwrap();
    let total = |k: &str| {
        r.per_drone
            .iter()
            .map(|d| d[k].as_u64().unwrap())
            .sum::<u64>()
    };
    assert!(total("proposals_accepted") > 0);
    assert_eq!(r.breaches, 0);
}

#[test]
fn a_checksum_mismatch_aborts() {
    let mut v = policy(OBS_LEN, &[0.0; ACTION_LEN], &[]);
    v["sha256"] = json!("0".repeat(64));
    let e = load("bad_sum", &v, &[]).err().unwrap();
    assert!(e.contains("do not match sha256"), "{e}");
}

#[test]
fn held_out_schedules_in_provenance_abort() {
    let v = policy(OBS_LEN, &[0.0; ACTION_LEN], &["motor_out", "secret"]);
    let e = load("leak", &v, &["secret"]).err().unwrap();
    assert!(e.contains("held-out schedule secret"), "{e}");
}

#[test]
fn wrong_shapes_and_arm_strings_abort_clearly() {
    let e = load("in", &policy(3, &[0.0; ACTION_LEN], &[]), &[])
        .err()
        .unwrap();
    assert!(e.contains("observation"), "{e}");
    let e = load("out", &policy(OBS_LEN, &[0.0; 3], &[]), &[])
        .err()
        .unwrap();
    assert!(e.contains("action"), "{e}");
    let e = PolicyArm::parse("learned:/no/such/file", &[])
        .err()
        .unwrap();
    assert!(e.contains("/no/such/file"), "{e}");
    assert!(PolicyArm::parse("baseline", &[]).is_err());
}

#[test]
fn a_non_finite_output_is_an_error_not_a_panic() {
    let arm = load(
        "huge",
        &{
            // overflows f32 once multiplied by any observation above 1
            let mut weights = vec![f32::MAX; OBS_LEN * ACTION_LEN];
            weights.extend([0.0; ACTION_LEN]);
            let raw: Vec<u8> = weights.iter().flat_map(|w| w.to_le_bytes()).collect();
            let mut v = policy(OBS_LEN, &[0.0; ACTION_LEN], &[]);
            v["weights_f32_b64"] = json!(b64(&raw));
            v["sha256"] = json!(sha256::hex(&raw));
            v
        },
        &[],
    )
    .unwrap();
    let e = arm.run(&mut episode(1)).unwrap_err();
    assert!(e.contains("non-finite"), "{e}");
}

#[test]
fn a_learned_label_is_refused_while_the_auction_is_on() {
    let v = policy(OBS_LEN, &[0.0; ACTION_LEN], &[]);
    let arm = load("auction_on", &v, &[]).unwrap();
    let mut e = Episode::new(scenario(), motor_out(), 1, "l0", true).unwrap();
    let why = arm.run(&mut e).unwrap_err();
    assert!(why.contains("recovery"), "{why}");
}
