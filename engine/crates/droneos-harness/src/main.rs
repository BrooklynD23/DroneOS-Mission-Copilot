//! `droneos-harness sweep`: Monte Carlo CLI (TIER A SIM).

use droneos_harness::{Arm, Job, RunRecord, ci_jobs, preset_schedules, sweep};
use droneos_sim::faults::{FaultGroup, FaultSchedule};
use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "usage: droneos-harness sweep --ci [--arm onboard|px4_default] [--out runs.jsonl]
       droneos-harness sweep --scenario <json> --schedules <json> --seeds 0..N --arm <arm> --out runs.jsonl
       droneos-harness replay --out fault.json";

fn read<T: serde::de::DeserializeOwned>(path: &str) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}

/// Jobs, the schedules they came from and the output path.
type Parsed = (Vec<Job>, Vec<FaultSchedule>, Option<String>);
/// Runs, breaching runs and counts (end states, or breach kinds).
type Tally<'a> = (usize, usize, BTreeMap<&'a str, usize>);

fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut args = args.iter();
    if args.next().map(String::as_str) != Some("sweep") {
        return Err(USAGE.into());
    }
    let mut flags = BTreeMap::new();
    let mut ci = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--ci" => ci = true,
            "--scenario" | "--schedules" | "--seeds" | "--arm" | "--out" => {
                let v = args.next().ok_or_else(|| format!("{a} needs a value"))?;
                flags.insert(a.as_str(), v.clone());
            }
            _ => return Err(format!("unknown argument {a}\n{USAGE}")),
        }
    }
    let arm: Arm = flags.get("--arm").map_or(Ok(Arm::Onboard), |a| {
        serde_json::from_value(a.as_str().into()).map_err(|_| format!("unknown arm {a}"))
    })?;
    let out = flags.get("--out").cloned();
    if ci {
        if ["--scenario", "--schedules", "--seeds"]
            .iter()
            .any(|f| flags.contains_key(f))
        {
            return Err("--ci is a fixed preset".into());
        }
        let jobs = ci_jobs().into_iter().map(|j| Job { arm, ..j }).collect();
        return Ok((jobs, preset_schedules(), out));
    }
    let need = |f: &str| flags.get(f).ok_or_else(|| format!("missing {f}\n{USAGE}"));
    let scenario = read(need("--scenario")?)?;
    let schedules: Vec<FaultSchedule> = read(need("--schedules")?)?;
    let (from, to) = need("--seeds")?
        .split_once("..")
        .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)))
        .filter(|(a, b)| a < b)
        .ok_or("--seeds wants a range such as 0..30")?;
    need("--arm")?;
    need("--out")?;
    let jobs = schedules
        .iter()
        .flat_map(|schedule| {
            let scenario = &scenario;
            (from..to).map(move |seed| Job {
                scenario: Clone::clone(scenario),
                schedule: schedule.clone(),
                seed,
                arm,
            })
        })
        .collect();
    Ok((jobs, schedules, out))
}

fn group(schedules: &[FaultSchedule], id: &str) -> &'static str {
    let events = schedules
        .iter()
        .find(|s| s.id == id)
        .map_or(&[][..], |s| &s.events);
    let Some(first) = events.first() else {
        return "none";
    };
    if events.iter().any(|e| e.group != first.group) {
        return "combined";
    }
    match first.group {
        FaultGroup::Comms => "comms",
        FaultGroup::Gnss => "gnss",
        FaultGroup::Actuator => "actuator",
        FaultGroup::Sensor => "sensor",
        FaultGroup::Power => "power",
    }
}

/// Runs, breaching runs and end states per fault group, then every breaching cell.
fn summary(records: &[RunRecord], schedules: &[FaultSchedule]) {
    let mut groups: BTreeMap<&str, Tally> = BTreeMap::new();
    let mut cells: BTreeMap<(&str, &str), Tally> = BTreeMap::new();
    for r in records {
        let g = groups.entry(group(schedules, &r.schedule_id)).or_default();
        g.0 += 1;
        g.1 += usize::from(r.breaches > 0);
        *g.2.entry(r.end).or_default() += 1;
        let c = cells.entry((&r.schedule_id, &r.scenario_id)).or_default();
        c.0 += 1;
        if r.breaches > 0 {
            c.1 += 1;
            for b in &r.breach_details {
                *c.2.entry(b.kind).or_default() += 1;
            }
        }
    }
    println!("TIER A SIM. Breaches are counted on the true state.");
    for (name, (runs, breached, ends)) in groups {
        println!("group {name:<8} runs {runs:>4}  breaching runs {breached:>4}  ends {ends:?}");
    }
    for ((schedule, scenario), (runs, breached, kinds)) in cells {
        if breached > 0 {
            println!("  breach {schedule} @ {scenario}: {breached}/{runs} runs {kinds:?}");
        }
    }
}

/// `replay --out <file>`: the app's committed fault replay.
fn replay(args: &[String]) -> ExitCode {
    let done = match args {
        [flag, path] if flag == "--out" => droneos_harness::replay::demo_fault_replay()
            .and_then(|r| serde_json::to_string(&r).map_err(|e| e.to_string()))
            .and_then(|text| std::fs::write(path, text + "\n").map_err(|e| format!("{path}: {e}"))),
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("replay") {
        return replay(&args[1..]);
    }
    let done = parse(&args).and_then(|(jobs, schedules, out)| {
        let records = sweep(&jobs)?;
        if let Some(path) = &out {
            let mut file = std::io::BufWriter::new(
                std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?,
            );
            for r in &records {
                let line = serde_json::to_string(r).map_err(|e| e.to_string())?;
                writeln!(file, "{line}").map_err(|e| format!("{path}: {e}"))?;
            }
        }
        summary(&records, &schedules);
        let breached = records.iter().filter(|r| r.breaches > 0).count();
        let gated = records.iter().any(|r| r.arm == Arm::Onboard);
        println!("runs {}  breaching runs {breached}", records.len());
        Ok(gated && breached > 0)
    });
    match done {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => {
            eprintln!("GATE FAILED: the onboard arm breached the envelope");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
