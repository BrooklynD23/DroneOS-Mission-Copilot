//! `droneos-harness` CLI (TIER A SIM): sweeps, the replay and the mountain runs.

use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{Enu, LatLon, haversine_m};
use droneos_engine::terrain::Terrain;
use droneos_harness::{
    AirframeKind, Arm, Env, Extras, Job, RunRecord, Scenario, Waypoint, Wind, ci_jobs,
    preset_schedules, sweep,
};
use droneos_onboard::Airframe;
use droneos_onboard::replanner::{Request, check_route};
use droneos_sim::faults::{FaultGroup, FaultSchedule};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "usage: droneos-harness sweep --ci [--arm onboard|px4_default] [--out runs.jsonl]
       droneos-harness sweep --scenario <json> --schedules <json> --seeds 0..N --arm <arm> --out runs.jsonl
       droneos-harness replay --out fault.json
       droneos-harness mountain --seeds 0..N --wind E,N --route short|long --out flight.json";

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
    let (from, to) = seed_range(need("--seeds")?)?;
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

fn seed_range(text: &str) -> Result<(u64, u64), String> {
    text.split_once("..")
        .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)))
        .filter(|(a, b)| a < b)
        .ok_or_else(|| "--seeds wants a range such as 0..30".into())
}

/// Runs needed before a route may be called flyable.
const MOUNTAIN_RUNS: usize = 30;
/// Assumption: the sim's nominal gusts, on top of the chosen mean wind.
const GUST_SIGMA_MPS: f64 = 1.0;
const GUST_TAU_S: f64 = 5.0;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Mountain {
    #[serde(rename = "note")]
    _note: String,
    home: LatLon,
    envelope: Envelope,
    airframe: AirframeKind,
    battery_wh: f64,
    cruise_power_w: f64,
    speed_mps: f64,
    t_max_s: f64,
    routes: BTreeMap<String, Vec<Waypoint>>,
}

/// The committed Baldy preset on the committed terrain, along `route`.
fn mountain_scenario(route: &str) -> Result<Scenario, String> {
    let mut m: Mountain = serde_json::from_str(include_str!("../presets/baldy.json"))
        .map_err(|e| format!("baldy.json: {e}"))?;
    let terrain: Terrain = serde_json::from_str(include_str!(
        "../../../../public/sites/baldy-south/terrain.json"
    ))
    .map_err(|e| format!("terrain.json: {e}"))?;
    let points = m
        .routes
        .remove(route)
        .ok_or("--route wants short or long")?;
    m.envelope.objective_priority = points.iter().map(|w| w.id.clone()).collect();
    Ok(Scenario {
        id: format!("baldy-{route}"),
        home: m.home,
        terrain,
        envelope: m.envelope,
        airframe: m.airframe,
        battery_wh: m.battery_wh,
        cruise_power_w: m.cruise_power_w,
        speed_mps: m.speed_mps,
        route: points,
        t_max_s: m.t_max_s,
        com_dl_loss_t_s: 10.0,
        faults: None,
    })
}

/// Why a run does not count as flown: empty if it does.
fn faults_of(r: &RunRecord) -> Vec<String> {
    let mut why: Vec<String> = r
        .breach_details
        .iter()
        .map(|b| format!("breach: {}", b.kind))
        .collect();
    why.sort();
    why.dedup();
    if r.p < 1.0 {
        why.push("route not completed".into());
    }
    if r.end != "landed_home" {
        why.push(format!("ended {}", r.end));
    }
    why
}

/// The extra samples written beside a short-route result. They are reported and
/// do not change `flyable`.
const WIDER_SEEDS: (u64, u64) = (0, 200);
const HEADWIND_SEEDS: (u64, u64) = (100, 150);
const HEADWIND_MPS: f64 = 9.0;
/// Seeds tried at each landing point.
const LANDING_SEEDS: u64 = 3;

fn mountain_extras(east: f64, north: f64) -> Extras {
    Extras {
        wind: Some(Wind {
            mean_mps: [east, north, 0.0],
            gust_sigma_mps: GUST_SIGMA_MPS,
            gust_tau_s: GUST_TAU_S,
        }),
        mountain: true,
        start_on_ground: true,
    }
}

fn no_faults() -> FaultSchedule {
    FaultSchedule {
        id: "none".into(),
        held_out: false,
        events: Vec::new(),
    }
}

/// Seeds `from..to` flown along the whole route.
fn fly(scn: &Scenario, extras: Extras, (from, to): (u64, u64)) -> Result<Vec<RunRecord>, String> {
    (from..to)
        .into_par_iter()
        .map(|seed| {
            let mut env = Env::with_extras(scn, &no_faults(), seed, Arm::Onboard, extras)?;
            while !env.done() {
                env.step(None);
            }
            Ok(env.record())
        })
        .collect()
}

/// Completed runs, breaching runs and why the others do not count.
fn tally(records: &[RunRecord]) -> (usize, usize, Vec<String>) {
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for r in records {
        for why in faults_of(r) {
            *reasons.entry(why).or_default() += 1;
        }
    }
    let runs = records.len();
    (
        records.iter().filter(|r| faults_of(r).is_empty()).count(),
        records.iter().filter(|r| r.breaches > 0).count(),
        reasons
            .into_iter()
            .map(|(why, n)| format!("{why} in {n} of {runs} runs"))
            .collect(),
    )
}

fn sample(
    scn: &Scenario,
    east: f64,
    north: f64,
    seeds: (u64, u64),
) -> Result<serde_json::Value, String> {
    let records = fly(scn, mountain_extras(east, north), seeds)?;
    let (completed, breaching_runs, reasons) = tally(&records);
    Ok(serde_json::json!({
        "seeds": [seeds.0, seeds.1],
        "wind_mps": { "east": east, "north": north, "gust_sigma": GUST_SIGMA_MPS },
        "runs": records.len(),
        "completed": completed,
        "share_completed": completed as f64 / records.len() as f64,
        "breaching_runs": breaching_runs,
        "reasons": reasons,
    }))
}

/// One run: out to point `n`, land there, take off, come home the same way.
/// Returns (landed there, home again), neither with a breach.
fn landing_run(scn: &Scenario, n: usize, seed: u64, wind: Extras) -> Result<(bool, bool), String> {
    let mut s = scn.clone();
    s.route.truncate(n);
    s.envelope.objective_priority = s.route.iter().map(|w| w.id.clone()).collect();
    let site = LatLon::new(s.route[n - 1].lat, s.route[n - 1].lon);
    s.envelope.landing_sites.push(site);
    let mut env = Env::with_extras(&s, &no_faults(), seed, Arm::Onboard, wind)?;
    env.request_landing(site)?;
    while !env.done() && !env.landed() {
        env.step(None);
    }
    if !env.landed() || env.record().breaches > 0 {
        return Ok((false, false));
    }
    let back: Vec<Waypoint> = s.route[..n - 1].iter().rev().cloned().collect();
    if env.take_off_again(&back).is_err() {
        return Ok((true, false));
    }
    while !env.done() {
        env.step(None);
    }
    let r = env.record();
    Ok((true, r.breaches == 0 && r.end == "landed_home"))
}

/// Whether the replanner accepts the straight way home from `at`.
fn way_home(scn: &Scenario, at: LatLon) -> Result<(), String> {
    let t = &scn.terrain;
    let above = scn.envelope.agl_band_m[0] + 5.0;
    check_route(
        &Request {
            envelope: &scn.envelope,
            terrain: t,
            home: scn.home,
            airframe: Airframe {
                battery_wh: scn.battery_wh,
                cruise_power_w: scn.cruise_power_w,
                speed_mps: scn.speed_mps,
                motors: 4,
            },
            from: at,
            from_alt_rel_m: t.elevation(at) + above - t.elevation(scn.home),
            battery_pct: 100.0,
            max_flight_s: None,
        },
        &[],
    )
}

/// Land-and-return at every outbound point. `possible` is about the far point.
fn landing_mission(scn: &Scenario, extras: Extras) -> Result<serde_json::Value, String> {
    let from_home = |w: &Waypoint| haversine_m(scn.home, LatLon::new(w.lat, w.lon));
    let far = (0..scn.route.len())
        .max_by(|&a, &b| from_home(&scn.route[a]).total_cmp(&from_home(&scn.route[b])))
        .ok_or("route is empty")?;
    let mut points = Vec::new();
    let mut possible = false;
    let mut reason = String::new();
    for i in 0..=far {
        let w = &scn.route[i];
        let runs = (0..LANDING_SEEDS)
            .into_par_iter()
            .map(|seed| landing_run(scn, i + 1, seed, extras))
            .collect::<Result<Vec<_>, String>>()?;
        let landed = runs.iter().filter(|r| r.0).count();
        let home = runs.iter().filter(|r| r.1).count();
        points.push(serde_json::json!({
            "point": w.id,
            "distance_m": from_home(w).round(),
            "runs": runs.len(),
            "landed_there": landed,
            "came_home_after": home,
        }));
        if i == far {
            possible = home == runs.len();
            if !possible {
                reason = format!(
                    "at {} ({:.0} m): landed there in {landed} and came home after in {home} of {} runs",
                    w.id,
                    from_home(w),
                    runs.len()
                );
                if let Err(e) = way_home(scn, LatLon::new(w.lat, w.lon)) {
                    reason += &format!("; the straight way home from there is refused: {e}");
                }
            }
        }
    }
    Ok(serde_json::json!({
        "possible": possible,
        "tested_points": points,
        "reason": reason,
    }))
}

/// Fly the mountain `seeds` times and write whether it was flyable. A route that
/// is not is a result, not an error.
fn mountain(args: &[String]) -> Result<(), String> {
    let mut flags = BTreeMap::new();
    for pair in args.chunks(2) {
        match pair {
            [f, v] if ["--seeds", "--wind", "--route", "--out"].contains(&f.as_str()) => {
                flags.insert(f.as_str(), v.as_str());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let need = |f: &str| {
        flags
            .get(f)
            .copied()
            .ok_or_else(|| format!("missing {f}\n{USAGE}"))
    };
    let (from, to) = seed_range(need("--seeds")?)?;
    let [east, north] = need("--wind")?
        .split(',')
        .map(|v| v.trim().parse::<f64>())
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .and_then(|v| <[f64; 2]>::try_from(v).ok())
        .ok_or("--wind wants E,N in m/s, such as 0,0")?;
    let route = need("--route")?;
    let out = need("--out")?;
    let scn = mountain_scenario(route)?;
    let extras = mountain_extras(east, north);
    let records = fly(&scn, extras, (from, to))?;
    let runs = records.len();
    let (completed, breached, mut reasons) = tally(&records);
    if runs < MOUNTAIN_RUNS {
        reasons.push(format!("only {runs} runs; {MOUNTAIN_RUNS} are needed"));
    }
    let flyable = runs >= MOUNTAIN_RUNS && completed == runs;
    let mut report = serde_json::json!({
        "label": "TIER A SIM",
        "simulated": true,
        "scenario_id": scn.id,
        "route": route,
        "seeds": [from, to],
        "wind_mps": { "east": east, "north": north, "gust_sigma": GUST_SIGMA_MPS },
        "flyable": flyable,
        "runs": runs,
        "completed": completed,
        "breaching_runs": breached,
        "reasons": reasons,
        "limits": [
            "Simulation only; no constant of the drone model is measured.",
            "The guard's and the planner's energy sums ignore wind and assume cruise speed, while the drone slows on steep ground.",
            "The autopilot is told the mean wind exactly.",
            "The altimeter and the terrain map are bare earth: no trees or rocks.",
            "flyable speaks for its own seeds and wind only: see wider_sample and headwind_sample (short route)."
        ],
        "records": records,
    });
    if route == "short" {
        // along the outbound leg, towards home
        let [e, n] = Enu::new(scn.home).to_xy(
            scn.route
                .iter()
                .map(|w| LatLon::new(w.lat, w.lon))
                .max_by(|a, b| haversine_m(scn.home, *a).total_cmp(&haversine_m(scn.home, *b)))
                .unwrap_or(scn.home),
        );
        let k = -HEADWIND_MPS / e.hypot(n);
        report["wider_sample"] = sample(&scn, east, north, WIDER_SEEDS)?;
        report["headwind_sample"] = sample(&scn, k * e, k * n, HEADWIND_SEEDS)?;
        report["landing_mission"] = landing_mission(&scn, extras)?;
    }
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(out, text + "\n").map_err(|e| format!("{out}: {e}"))?;
    println!(
        "TIER A SIM {}: flyable {flyable}; completed {completed}/{runs}, breaching runs {breached}",
        scn.id
    );
    for r in report["reasons"].as_array().into_iter().flatten() {
        println!("  {}", r.as_str().unwrap_or_default());
    }
    Ok(())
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
    if args.first().map(String::as_str) == Some("mountain") {
        return match mountain(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(2)
            }
        };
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
