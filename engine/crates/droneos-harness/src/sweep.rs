//! Monte Carlo over scenarios, fault schedules and seeds.

use crate::{Arm, RunRecord, Scenario, run};
use droneos_sim::faults::FaultSchedule;
use rayon::prelude::*;

/// Runs in the `--ci` preset.
const CI_RUNS: usize = 2_000;

#[derive(Clone, Debug)]
pub struct Job {
    pub scenario: Scenario,
    pub schedule: FaultSchedule,
    pub seed: u64,
    pub arm: Arm,
}

pub fn preset_scenarios() -> Vec<Scenario> {
    serde_json::from_str(include_str!("../presets/scenarios.json")).expect("preset scenarios")
}

pub fn preset_schedules() -> Vec<FaultSchedule> {
    serde_json::from_str(include_str!("../presets/schedules.json")).expect("preset schedules")
}

/// Exactly 2,000 runs: every schedule on every scenario, seeds 0 upwards.
pub fn ci_jobs() -> Vec<Job> {
    let (scenarios, schedules) = (preset_scenarios(), preset_schedules());
    (0..CI_RUNS)
        .map(|i| Job {
            schedule: schedules[i % schedules.len()].clone(),
            scenario: scenarios[i / schedules.len() % scenarios.len()].clone(),
            seed: (i / (schedules.len() * scenarios.len())) as u64,
            arm: Arm::Onboard,
        })
        .collect()
}

/// Records in job order, so the output does not depend on thread scheduling.
pub fn sweep(jobs: &[Job]) -> Result<Vec<RunRecord>, String> {
    jobs.par_iter()
        .map(|j| run(&j.scenario, &j.schedule, j.seed, j.arm))
        .collect()
}
