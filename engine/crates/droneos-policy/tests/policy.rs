use droneos_engine::export::sha256;
use droneos_policy::{MAX_FILE_BYTES, Policy, PolicyError};
use serde_json::{Value, json};

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() {
                T[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

fn file(arch: &str, layers: Value, activations: Value, w: &[f32]) -> Value {
    let bytes: Vec<u8> = w.iter().flat_map(|x| x.to_le_bytes()).collect();
    json!({
        "format_version": 1, "arch": arch, "layers": layers, "activations": activations,
        "weights_f32_b64": b64(&bytes), "sha256": sha256::hex(&bytes),
        "provenance": { "trainer": "test@0", "engine_version": "0.1.0",
                        "trained_on_schedules": ["train-a"] }
    })
}

// layer 1: W = [[1,0],[0,-1]], b = [0,0.5], relu; layer 2: W = [3,4], b = 1
const W: [f32; 9] = [1.0, 0.0, 0.0, -1.0, 0.0, 0.5, 3.0, 4.0, 1.0];

fn mlp() -> Value {
    file(
        "mlp",
        json!([{"kind":"dense","in":2,"out":2}, {"kind":"dense","in":2,"out":1}]),
        json!(["relu", "linear"]),
        &W,
    )
}

fn load(v: &Value) -> Result<Policy, PolicyError> {
    Policy::load(v.to_string().as_bytes(), &["held-x"])
}

fn run(p: &Policy, obs: &[f32]) -> f32 {
    p.propose(&[obs.to_vec()], &[vec![]]).unwrap()[0].values[0]
}

#[test]
fn mlp_known_outputs() {
    let p = load(&mlp()).unwrap();
    assert_eq!(run(&p, &[2.0, 3.0]), 7.0);
    assert_eq!(run(&p, &[1.0, -1.0]), 10.0);
}

#[test]
fn gnn_known_outputs() {
    // message: W=2, b=0; update: W=[1 (self), 10 (mean message)], b=0.5
    let v = file(
        "gnn",
        json!([{"kind":"message","in":1,"out":1}]),
        json!(["linear"]),
        &[2.0, 0.0, 1.0, 10.0, 0.5],
    );
    let p = load(&v).unwrap();
    let out = p
        .propose(
            &[vec![1.0], vec![3.0], vec![5.0]],
            &[vec![1], vec![0], vec![]],
        )
        .unwrap();
    let got: Vec<f32> = out.iter().map(|o| o.values[0]).collect();
    assert_eq!(got, [61.5, 23.5, 5.5]);
}

#[test]
fn checksum_mismatch_refused() {
    let mut v = mlp();
    v["sha256"] = json!("0".repeat(64));
    assert_eq!(load(&v).unwrap_err(), PolicyError::Checksum);
}

#[test]
fn held_out_provenance_refused() {
    let mut v = mlp();
    v["provenance"]["trained_on_schedules"] = json!(["train-a", "held-x"]);
    assert_eq!(load(&v).unwrap_err(), PolicyError::HeldOut("held-x".into()));
}

#[test]
fn non_finite_weights_refused() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut w = W;
        w[3] = bad;
        let v = file(
            "mlp",
            mlp()["layers"].clone(),
            json!(["relu", "linear"]),
            &w,
        );
        assert_eq!(load(&v).unwrap_err(), PolicyError::NonFinite);
    }
}

#[test]
fn oversized_and_malformed_refused() {
    let huge = vec![b' '; MAX_FILE_BYTES + 1];
    assert_eq!(Policy::load(&huge, &[]).unwrap_err(), PolicyError::TooLarge);

    let dense = |i: u64, o: u64| json!({"kind":"dense","in":i,"out":o});
    let cases: Vec<(&str, Value)> = vec![
        ("layers", json!([dense(u64::MAX, u64::MAX)])),
        ("layers", json!([dense(0, 1)])),
        ("layers", json!([dense(512, 512), dense(512, 512)])),
        ("layers", json!(vec![dense(1, 1); 9])),
        ("layers", json!([])),
        ("layers", json!([dense(2, 2), dense(3, 1)])),
        ("activations", json!(["relu"])),
        ("format_version", json!(2)),
        ("weights_f32_b64", json!("AAAA")),
        ("weights_f32_b64", json!("!".repeat(48))),
        ("arch", json!("cnn")),
        ("extra", json!(1)),
    ];
    for (key, val) in cases {
        let mut v = mlp();
        v[key] = val.clone();
        assert!(load(&v).is_err(), "{key} = {val}");
    }
    let message_in_mlp = file(
        "mlp",
        json!([{"kind":"message","in":1,"out":1}]),
        json!(["linear"]),
        &[0.0; 5],
    );
    assert!(load(&message_in_mlp).is_err());
}

#[test]
fn bad_inputs_refused() {
    let p = load(&mlp()).unwrap();
    for obs in [vec![1.0], vec![f32::NAN, 0.0]] {
        assert!(p.propose(&[obs], &[vec![]]).is_err());
    }
    assert!(p.propose(&[vec![0.0; 2]], &[]).is_err());
    assert!(p.propose(&[vec![0.0; 2]], &[vec![1]]).is_err());
    assert!(
        p.propose(&vec![vec![0.0; 2]; 17], &vec![vec![]; 17])
            .is_err()
    );
    // overflow never leaves as a proposal
    assert_eq!(
        p.propose(&[vec![f32::MAX, 0.0]], &[vec![]]).unwrap_err(),
        PolicyError::NonFinite
    );
}

#[test]
fn quantised_within_tolerance() {
    let p = load(&mlp()).unwrap();
    let q = p.quantised_int8();
    for obs in [[2.0, 3.0], [1.0, -1.0], [0.3, 0.7]] {
        assert!((run(&p, &obs) - run(&q, &obs)).abs() < 0.2);
    }
    assert!(!q.checksum_ok());
}

#[test]
fn bit_flips_are_deterministic_and_detected() {
    let p = load(&mlp()).unwrap();
    assert!(p.checksum_ok());
    let a = p.with_bit_flips(7, 3);
    assert_eq!(a.weights_bits(), p.with_bit_flips(7, 3).weights_bits());
    assert_ne!(a.weights_bits(), p.with_bit_flips(8, 3).weights_bits());
    let flipped: u32 = p
        .weights_bits()
        .iter()
        .zip(a.weights_bits())
        .map(|(x, y)| (x ^ y).count_ones())
        .sum();
    assert_eq!(flipped, 3);
    assert!(!a.checksum_ok());
    assert!(p.checksum_ok(), "original untouched");
}
