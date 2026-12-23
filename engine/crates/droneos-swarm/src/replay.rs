//! One TIER A SIM swarm run written out for the app's replay (WAVE-18): true
//! tracks once a second, when each cell was passed, and the ownership ledger.

use crate::{LedgerEvent, Options, Sim, SwarmScenario, scenario_from_json};
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{Enu, LatLon};
use droneos_sim::faults::{FaultEvent, FaultSchedule};
use serde::{Deserialize, Serialize};

const SCENARIOS: &str = include_str!("../../../../public/experiments/e4/baseline/scenarios.json");
const SCHEDULES: &str = include_str!("../../../../public/experiments/e4/baseline/schedules.json");
const RECORDS: &str = include_str!("../../../../public/experiments/e4/baseline/records.jsonl");

#[derive(Debug, Serialize)]
pub struct Drone {
    pub id: String,
    pub home: LatLon,
}

/// Once a second. `alt_m` is height above the first drone's home ground.
#[derive(Debug, Serialize)]
pub struct Point {
    pub t_s: f64,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: f64,
    pub flying: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerEvent {
    Assigned,
    Orphaned,
}

#[derive(Debug, Serialize)]
pub struct Ledger {
    pub t_s: f64,
    pub cell: usize,
    pub drone_id: String,
    pub event: OwnerEvent,
}

#[derive(Debug, Serialize)]
pub struct SwarmReplay {
    pub label: &'static str,
    pub kind: &'static str,
    pub engine_version: &'static str,
    pub interface_version: &'static str,
    pub scenario_id: String,
    pub schedule_id: String,
    pub layout_id: String,
    pub seed: u64,
    pub arm: &'static str,
    pub envelope: Envelope,
    pub drones: Vec<Drone>,
    pub cells: Vec<LatLon>,
    pub faults: Vec<FaultEvent>,
    pub duration_s: f64,
    /// One track per drone, in `drones` order.
    pub tracks: Vec<Vec<Point>>,
    /// Per cell: when the true position first passed it.
    pub covered_t_s: Vec<Option<f64>>,
    pub ledger: Vec<Ledger>,
    #[serde(rename = "P")]
    pub p: f64,
    /// `P` of the stored baseline record with the same seed.
    pub baseline_record_p: f64,
    pub breaches: usize,
    pub collisions: usize,
}

fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}

fn swarm_replay(
    s: &SwarmScenario,
    faults: &FaultSchedule,
    seed: u64,
    layout_id: &str,
    baseline_record_p: f64,
) -> Result<SwarmReplay, String> {
    let mut sim = Sim::new(s, faults, seed, Options::default())?;
    let enu = Enu::new(s.drones[0].home);
    let point = |t_s: f64, p: [f64; 3], flying: bool| {
        let ll = enu.to_ll([p[0], p[1]]);
        Point {
            t_s,
            lat: round(ll.lat, 7),
            lon: round(ll.lon, 7),
            alt_m: round(p[2], 2),
            flying,
        }
    };
    let mut tracks: Vec<Vec<Point>> = sim
        .positions
        .iter()
        .map(|&p| vec![point(0.0, p, false)])
        .collect();
    let mut covered_t_s: Vec<Option<f64>> = vec![None; s.cells.len()];
    while !sim.finished {
        sim.tick(&[])?;
        let t = sim.t as f64;
        for (i, track) in tracks.iter_mut().enumerate() {
            let flying = sim.units[i].flying.is_some();
            track.push(point(t, sim.positions[i], flying));
        }
        for (at, &covered) in covered_t_s.iter_mut().zip(&sim.covered) {
            if covered && at.is_none() {
                *at = Some(t);
            }
        }
    }
    let out = sim.outcome();
    let entry = |t_s: u64, cell: usize, drone: usize, event| Ledger {
        t_s: t_s as f64,
        cell,
        drone_id: s.drones[drone].id.clone(),
        event,
    };
    Ok(SwarmReplay {
        label: droneos_sim::LABEL,
        kind: "swarm",
        engine_version: droneos_engine::ENGINE_VERSION,
        interface_version: droneos_metrics::INTERFACE_VERSION,
        scenario_id: s.id.clone(),
        schedule_id: faults.id.clone(),
        layout_id: layout_id.into(),
        seed,
        arm: "baseline",
        envelope: s.envelope.clone(),
        drones: s
            .drones
            .iter()
            .map(|d| Drone {
                id: d.id.clone(),
                home: d.home,
            })
            .collect(),
        cells: s.cells.clone(),
        faults: faults.events.clone(),
        duration_s: sim.t as f64,
        tracks,
        covered_t_s,
        ledger: out
            .ledger
            .iter()
            .map(|e| match *e {
                LedgerEvent::Assigned { t_s, cell, drone } => {
                    entry(t_s, cell, drone, OwnerEvent::Assigned)
                }
                LedgerEvent::Orphaned { t_s, cell, drone } => {
                    entry(t_s, cell, drone, OwnerEvent::Orphaned)
                }
            })
            .collect(),
        p: round(out.p, 9),
        baseline_record_p,
        breaches: out.breaches,
        collisions: out.collisions,
    })
}

#[derive(Deserialize)]
struct Layout {
    layout_id: String,
    scenario: serde_json::Value,
}

#[derive(Deserialize)]
struct Record {
    schedule_id: String,
    layout_id: String,
    seed: u64,
    #[serde(rename = "P")]
    p: f64,
}

/// The committed app replay: the first stored E4 baseline run of this schedule
/// and start layout.
pub fn demo_replay() -> Result<SwarmReplay, String> {
    let (schedule_id, layout_id) = ("motor_out", "box");
    let fail = |e: serde_json::Error| e.to_string();
    let record = RECORDS
        .lines()
        .map(|l| serde_json::from_str::<Record>(l).map_err(fail))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .find(|r| r.schedule_id == schedule_id && r.layout_id == layout_id)
        .ok_or("no such baseline record")?;
    let layout = serde_json::from_str::<Vec<Layout>>(SCENARIOS)
        .map_err(fail)?
        .into_iter()
        .find(|l| l.layout_id == layout_id)
        .ok_or("no such layout")?;
    let faults = serde_json::from_str::<Vec<FaultSchedule>>(SCHEDULES)
        .map_err(fail)?
        .into_iter()
        .find(|s| s.id == schedule_id)
        .ok_or("no such schedule")?;
    let scenario = scenario_from_json(&layout.scenario.to_string(), None)?;
    swarm_replay(&scenario, &faults, record.seed, layout_id, record.p)
}
