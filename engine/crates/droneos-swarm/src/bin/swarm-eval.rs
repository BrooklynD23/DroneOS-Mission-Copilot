//! Policy-in-the-loop evaluation (TIER A SIM, WAVE-16 T16.3): the `learned:`
//! arm on exactly the scenarios, schedules, layouts and seeds of a stored
//! baseline set, so the RunRecords pair up. No training.
//!
//! It lives here because the swarm loop does; the arm itself is
//! `droneos_harness::policy_arm`.

use droneos_harness::policy_arm::PolicyArm;
use droneos_metrics::RunRecord;
use droneos_sim::faults::FaultSchedule;
use droneos_swarm::{Episode, scenario_from_json};
use rayon::prelude::*;
use serde::Deserialize;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str =
    "usage: swarm-eval --arm learned:<policy.json> --baseline <dir> --out runs.jsonl
  <dir> holds scenarios.json, schedules.json and records.jsonl (flat terrain only)";

/// The E4 held-out list, refused in provenance whatever set is being run.
const E4_SCHEDULES: &str =
    include_str!("../../../../../public/experiments/e4/baseline/schedules.json");

#[derive(Deserialize)]
struct Layout {
    layout_id: String,
    scenario: serde_json::Value,
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn json<T: serde::de::DeserializeOwned>(what: &str, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("{what}: {e}"))
}

/// Returns the number of records with a breach.
fn evaluate(arm: &str, dir: &Path, out: &str) -> Result<usize, String> {
    let layouts: Vec<Layout> = json("scenarios.json", &read(&dir.join("scenarios.json"))?)?;
    let schedules: Vec<FaultSchedule> =
        json("schedules.json", &read(&dir.join("schedules.json"))?)?;
    let e4: Vec<FaultSchedule> = json("E4 schedules", E4_SCHEDULES)?;
    let held_out: Vec<&str> = schedules
        .iter()
        .chain(&e4)
        .filter(|s| s.held_out)
        .map(|s| s.id.as_str())
        .collect();
    let policy = PolicyArm::parse(arm, &held_out)?;
    let baseline = read(&dir.join("records.jsonl"))?
        .lines()
        .map(|l| json("records.jsonl", l))
        .collect::<Result<Vec<RunRecord>, _>>()?;

    let records = baseline
        .par_iter()
        .map(|b| {
            let schedule = schedules
                .iter()
                .find(|s| s.id == b.schedule_id)
                .ok_or_else(|| format!("no schedule {:?}", b.schedule_id))?;
            let layout = layouts
                .iter()
                .find(|l| l.layout_id == b.layout_id && l.scenario["id"] == b.scenario_id.as_str())
                .ok_or_else(|| format!("no scenario {:?}/{:?}", b.scenario_id, b.layout_id))?;
            let scenario = scenario_from_json(&layout.scenario.to_string(), None)?;
            let mut episode =
                Episode::new(scenario, schedule.clone(), b.seed, &b.layout_id, false)?;
            policy.run(&mut episode)
        })
        .collect::<Result<Vec<_>, String>>()?;

    let mut text = String::new();
    for r in &records {
        text += &serde_json::to_string(r).map_err(|e| e.to_string())?;
        text.push('\n');
    }
    std::fs::write(out, text).map_err(|e| format!("{out}: {e}"))?;
    let breached = records.iter().filter(|r| r.breaches > 0).count();
    println!(
        "TIER A SIM. {} runs of {}, {breached} with breaches",
        records.len(),
        policy.arm()
    );
    Ok(breached)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--arm", arm, "--baseline", dir, "--out", out] => evaluate(arm, Path::new(dir), out),
        _ => Err(USAGE.into()),
    };
    match parsed {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => {
            eprintln!("the policy arm breached the envelope; those runs are invalid");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
