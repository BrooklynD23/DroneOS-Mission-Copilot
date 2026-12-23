//! `swarm-replay --out <file>`: the app's committed swarm replay (TIER A SIM).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match &args[..] {
        [flag, path] if flag == "--out" => droneos_swarm::replay::demo_replay()
            .and_then(|r| serde_json::to_string(&r).map_err(|e| e.to_string()))
            .and_then(|text| std::fs::write(path, text + "\n").map_err(|e| format!("{path}: {e}"))),
        _ => Err("usage: swarm-replay --out swarm.json".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
