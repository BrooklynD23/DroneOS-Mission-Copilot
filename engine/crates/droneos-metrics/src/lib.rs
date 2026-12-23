//! D̃_H and Gini G, derived from stored RunRecords (INTERFACE-01 §4).
//! Records hold raw data only, so a new `metrics_version` recomputes them
//! without rerunning anything. Definitions wait for NeuroGenesis (D21).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const METRICS_VERSION: &str = "provisional-0";

/// Version of `docs/INTERFACE-01-neurogenesis.md`, recorded in every RunRecord.
pub const INTERFACE_VERSION: &str = "0.4.0-draft";

/// Performance curves of the matched null, no-recovery and recovery runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curves {
    pub dt_s: f64,
    pub pre: Vec<f64>,
    pub dmg: Vec<f64>,
    pub rec: Vec<f64>,
}

/// INTERFACE-01 §5. Unknown fields (including `D_H`, `G`) are refused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub scenario_id: String,
    pub schedule_id: String,
    pub seed: u64,
    pub layout_id: String,
    pub arm: String,
    pub engine_version: String,
    pub interface_version: String,
    /// Performance with recovery (`P_H`).
    #[serde(rename = "P")]
    pub p: f64,
    #[serde(rename = "P_pre")]
    pub p_pre: f64,
    #[serde(rename = "P_dmg")]
    pub p_dmg: f64,
    #[serde(rename = "P_t")]
    pub p_t: Curves,
    /// Performance with only that unit removed.
    #[serde(rename = "P_minus_i")]
    pub p_minus_i: BTreeMap<String, f64>,
    pub breaches: u32,
    pub per_drone: Vec<Value>,
    pub telemetry_path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Metrics {
    pub metrics_version: &'static str,
    /// D̃_H per input record, in order; `None` = undefined.
    pub d_h: Vec<Option<f64>>,
    /// G of each record, averaged within then across `layout_id`s;
    /// `None` if any record's G is undefined.
    #[serde(rename = "G")]
    pub g: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricsError {
    UnknownVersion,
    /// A run with any envelope breach is invalid.
    Breach,
    /// Records differ in scenario, schedule or arm.
    MixedRuns,
}

pub fn compute(version: &str, records: &[RunRecord]) -> Result<Metrics, MetricsError> {
    if version != METRICS_VERSION {
        return Err(MetricsError::UnknownVersion);
    }
    if records.iter().any(|r| r.breaches > 0) {
        return Err(MetricsError::Breach);
    }
    let group = |r: &RunRecord| (r.scenario_id.clone(), r.schedule_id.clone(), r.arm.clone());
    if records.windows(2).any(|w| group(&w[0]) != group(&w[1])) {
        return Err(MetricsError::MixedRuns);
    }
    Ok(Metrics {
        metrics_version: METRICS_VERSION,
        d_h: records.iter().map(d_h).collect(),
        g: mean_over_layouts(records),
    })
}

/// Endpoint form: `(P_H - P_dmg) / (P_pre - P_dmg)`, clipped to [0, 1];
/// undefined unless the denominator is > 0.01.
fn d_h(r: &RunRecord) -> Option<f64> {
    let denom = r.p_pre - r.p_dmg;
    (denom > 0.01).then(|| ((r.p - r.p_dmg) / denom).clamp(0.0, 1.0))
}

/// Gini of `I_i = P_pre - P_{-i}`, floored at 0. Undefined (0/0) when there
/// are no units or no positive impact.
fn gini(r: &RunRecord) -> Option<f64> {
    let impact: Vec<f64> = r
        .p_minus_i
        .values()
        .map(|p| (r.p_pre - p).max(0.0))
        .collect();
    let total: f64 = impact.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let diffs: f64 = impact
        .iter()
        .map(|a| impact.iter().map(|b| (a - b).abs()).sum::<f64>())
        .sum();
    Some(diffs / (2.0 * impact.len() as f64 * total))
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn mean_over_layouts(records: &[RunRecord]) -> Option<f64> {
    let mut layouts: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for r in records {
        layouts.entry(&r.layout_id).or_default().push(gini(r)?);
    }
    mean(&layouts.values().filter_map(|g| mean(g)).collect::<Vec<_>>())
}
