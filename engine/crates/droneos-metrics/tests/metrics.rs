//! Hand-computed fixtures for `metrics_version = "provisional-0"`.

use droneos_metrics::{METRICS_VERSION, MetricsError, RunRecord, compute};
use serde_json::{Value, json};

fn value(layout: &str, p: f64, p_pre: f64, p_dmg: f64, minus: Value) -> Value {
    json!({
        "scenario_id": "s", "schedule_id": "f", "seed": 1, "layout_id": layout,
        "arm": "baseline", "engine_version": "0.1.0", "interface_version": "0.4.0-draft",
        "P": p, "P_pre": p_pre, "P_dmg": p_dmg,
        "P_t": { "dt_s": 1.0, "pre": [0.0, p_pre], "dmg": [0.0, p_dmg], "rec": [0.0, p] },
        "P_minus_i": minus, "breaches": 0, "per_drone": [], "telemetry_path": "t.jsonl"
    })
}

fn record(layout: &str, p: f64, p_pre: f64, p_dmg: f64, minus: Value) -> RunRecord {
    serde_json::from_value(value(layout, p, p_pre, p_dmg, minus)).unwrap()
}

fn close(a: Option<f64>, b: f64) {
    let a = a.expect("defined");
    assert!((a - b).abs() < 1e-12, "{a} != {b}");
}

fn d_h(p: f64, p_pre: f64, p_dmg: f64) -> Option<f64> {
    let r = record("a", p, p_pre, p_dmg, json!({}));
    compute(METRICS_VERSION, &[r]).unwrap().d_h[0]
}

fn g(minus: Value) -> Option<f64> {
    let r = record("a", 0.9, 1.0, 0.5, minus);
    compute(METRICS_VERSION, &[r]).unwrap().g
}

#[test]
fn d_h_endpoint_form() {
    close(d_h(0.8, 0.9, 0.5), 0.75);
}

#[test]
fn d_h_is_clipped_to_unit_interval() {
    close(d_h(0.95, 0.9, 0.5), 1.0);
    close(d_h(0.4, 0.9, 0.5), 0.0);
}

#[test]
fn d_h_undefined_unless_denominator_above_0_01() {
    assert_eq!(d_h(0.5, 0.5, 0.5), None);
    assert_eq!(d_h(0.5, 0.505, 0.5), None);
    assert_eq!(d_h(0.5, 0.01, 0.0), None);
    assert_eq!(d_h(0.5, 0.4, 0.5), None);
    close(d_h(0.02, 0.02, 0.0), 1.0);
}

#[test]
fn even_impact_gives_zero_gini() {
    close(
        g(json!({"d1": 0.75, "d2": 0.75, "d3": 0.75, "d4": 0.75})),
        0.0,
    );
}

#[test]
fn one_unit_carrying_all_gives_n_minus_1_over_n() {
    close(g(json!({"d1": 0.4, "d2": 1.0, "d3": 1.0, "d4": 1.0})), 0.75);
}

#[test]
fn negative_impact_is_floored_at_zero_for_gini_only() {
    // I = [0.5, -0.2 -> 0]; G of [0.5, 0] = 0.5.
    let r = record("a", 0.9, 0.8, 0.5, json!({"d1": 0.3, "d2": 1.0}));
    close(
        compute(METRICS_VERSION, std::slice::from_ref(&r))
            .unwrap()
            .g,
        0.5,
    );
    assert_eq!(r.p_minus_i["d2"], 1.0);
}

#[test]
fn hand_computed_uneven_gini() {
    // I = [0.1, 0.2, 0.3]: sum |Ii-Ij| = 0.8; 0.8 / (2 * 3 * 0.6) = 2/9.
    close(g(json!({"d1": 0.9, "d2": 0.8, "d3": 0.7})), 2.0 / 9.0);
}

#[test]
fn gini_undefined_without_any_impact() {
    assert_eq!(g(json!({})), None);
    assert_eq!(g(json!({"d1": 1.0, "d2": 1.0})), None);
}

#[test]
fn gini_is_averaged_over_layouts_not_records() {
    let even = json!({"d1": 0.5, "d2": 0.5});
    let one = json!({"d1": 0.5, "d2": 1.0});
    let records = [
        record("a", 0.9, 1.0, 0.5, even.clone()),
        record("a", 0.9, 1.0, 0.5, even),
        record("b", 0.9, 1.0, 0.5, one),
    ];
    close(compute(METRICS_VERSION, &records).unwrap().g, 0.25);
}

#[test]
fn one_undefined_layout_leaves_the_average_undefined() {
    let records = [
        record("a", 0.9, 1.0, 0.5, json!({"d1": 0.5, "d2": 1.0})),
        record("b", 0.9, 1.0, 0.5, json!({"d1": 1.0})),
    ];
    assert_eq!(compute(METRICS_VERSION, &records).unwrap().g, None);
}

#[test]
fn recomputing_from_stored_records_matches() {
    let records = [
        record("a", 0.8, 0.9, 0.5, json!({"d1": 0.6, "d2": 0.7})),
        record("b", 0.7, 0.9, 0.5, json!({"d1": 0.8, "d2": 0.4})),
    ];
    let stored: Vec<String> = records
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect();
    let loaded: Vec<RunRecord> = stored
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let first = compute(METRICS_VERSION, &records).unwrap();
    assert_eq!(compute(METRICS_VERSION, &loaded).unwrap(), first);
    assert_eq!(first.metrics_version, "provisional-0");
}

#[test]
fn stored_records_carry_no_derived_metrics() {
    for key in ["D_H", "G"] {
        let mut v = value("a", 0.8, 0.9, 0.5, json!({}));
        v[key] = json!(0.5);
        assert!(serde_json::from_value::<RunRecord>(v).is_err());
    }
}

#[test]
fn a_breach_makes_the_run_invalid() {
    let mut r = record("a", 0.8, 0.9, 0.5, json!({}));
    r.breaches = 1;
    assert_eq!(compute(METRICS_VERSION, &[r]), Err(MetricsError::Breach));
}

#[test]
fn unknown_version_and_mixed_groups_are_refused() {
    let a = record("a", 0.8, 0.9, 0.5, json!({}));
    assert_eq!(
        compute("v9", std::slice::from_ref(&a)),
        Err(MetricsError::UnknownVersion)
    );
    let mut b = a.clone();
    b.arm = "learned:abc".into();
    assert_eq!(
        compute(METRICS_VERSION, &[a, b]),
        Err(MetricsError::MixedRuns)
    );
}
