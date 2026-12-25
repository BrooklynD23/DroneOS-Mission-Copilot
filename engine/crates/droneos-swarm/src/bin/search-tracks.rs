//! `search-tracks`: the flight tracks of a search, by a team and by one drone
//! (WAVE-24, TIER A SIM). One `tracks/0.1` file per seed and arm, and one
//! sidecar, `tracks-settings.json`: per run its checksum, the wind it was flown
//! in and the drones refused at preflight. The output folder must be empty.

use droneos_engine::export::sha256;
use droneos_engine::geo::LatLon;
use droneos_engine::terrain::Terrain;
use droneos_harness::Wind;
use droneos_sim::World;
use droneos_swarm::{SearchArm, scenario_from_json, tracks};
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str =
    "usage: search-tracks --scenario <json> --terrain <json> --seeds A..B [--wind E,N] --out <dir>";
/// Gusts around the given mean wind: the sim's own assumption.
const GUST_SIGMA_MPS: f64 = 1.0;
const GUST_TAU_S: f64 = 5.0;

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn seeds(text: &str) -> Option<Range<u64>> {
    let (a, b) = text.split_once("..")?;
    let range = a.parse().ok()?..b.parse().ok()?;
    (!range.is_empty()).then_some(range)
}

fn wind(text: &str) -> Option<Wind> {
    let (e, n) = text.split_once(',')?;
    Some(Wind {
        mean_mps: [e.parse().ok()?, n.parse().ok()?, 0.0],
        gust_sigma_mps: GUST_SIGMA_MPS,
        gust_tau_s: GUST_TAU_S,
    })
}

fn search(args: &[String]) -> Result<(), String> {
    let (mut scenario, mut terrain, mut range, mut air, mut out) = (None, None, None, None, None);
    for pair in args.chunks(2) {
        let [flag, value] = pair else {
            return Err(USAGE.into());
        };
        match flag.as_str() {
            "--scenario" => scenario = Some(value),
            "--terrain" => terrain = Some(value),
            "--seeds" => range = Some(seeds(value).ok_or(USAGE)?),
            "--wind" => air = Some(wind(value).ok_or(USAGE)?),
            "--out" => out = Some(value),
            _ => return Err(USAGE.into()),
        }
    }
    let (Some(scenario), Some(terrain), Some(range), Some(out)) = (scenario, terrain, range, out)
    else {
        return Err(USAGE.into());
    };
    let terrain: Terrain = serde_json::from_str(&read(terrain)?).map_err(|e| e.to_string())?;
    let s = scenario_from_json(&read(scenario)?, Some(terrain))?;
    std::fs::create_dir_all(out).map_err(|e| format!("{out}: {e}"))?;
    if std::fs::read_dir(out)
        .map_err(|e| format!("{out}: {e}"))?
        .next()
        .is_some()
    {
        return Err(format!(
            "{out}: not empty; old runs would mix with new ones"
        ));
    }
    let write = |name: &str, text: &str| {
        let path = Path::new(out).join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    // without --wind the sim flies in its own assumed wind: write that down
    let flown = air.unwrap_or_else(|| World::noisy(LatLon::new(0.0, 0.0), Terrain::default()).wind);
    let wind = json!({
        "source": if air.is_some() { "--wind" } else { "sim default" },
        "mean_mps": flown.mean_mps,
        "gust_sigma_mps": flown.gust_sigma_mps,
        "gust_tau_s": flown.gust_tau_s,
    });
    let runs: Vec<Vec<(String, Value)>> = range
        .into_par_iter()
        .map(|seed| {
            [
                (SearchArm::Team, "team"),
                (SearchArm::OneDrone, "one_drone"),
            ]
            .into_iter()
            .map(|(arm, label)| {
                let run = tracks(&s, seed, arm, air)?;
                let text = serde_json::to_string(&run).map_err(|e| e.to_string())? + "\n";
                let name = format!("{}-{seed}-{label}.json", s.id);
                write(&name, &text)?;
                let about = json!({
                    "sha256": sha256::hex(text.as_bytes()),
                    "wind": wind,
                    "refused": run.refused,
                });
                Ok((name, about))
            })
            .collect::<Result<Vec<_>, String>>()
        })
        .collect::<Result<_, String>>()?;
    let runs: BTreeMap<String, Value> = runs.into_iter().flatten().collect();
    let side = json!({ "runs": runs }).to_string() + "\n";
    write("tracks-settings.json", &side)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match search(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
