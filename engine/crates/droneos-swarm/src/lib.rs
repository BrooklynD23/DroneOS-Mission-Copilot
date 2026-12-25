//! TIER A SIM swarm (WAVE-15 T15.2): N drones share one coverage objective.
//! Coverage is split into cells; a CBBA-lite auction over a lossy peer graph
//! reassigns the cells of a drone that stops. Each drone flies its cells in the
//! `droneos-harness` single-drone loop (own onboard runtime and guard).
//! Simulation only. Breaches and separation are judged on the true state.
//!
//! Assumptions and ceilings, none measured:
//! - ponytail: a flying drone's route is not changed; reassigned cells are a
//!   follow-on sortie from home on the energy it has left (no battery swap).
//! - ponytail: a dropout is noticed when its sortie ends, not when the fault
//!   begins, and every drone then knows which cells were left, link or no link.
//! - Claims of passed cells are gossiped on the peer beacons; each drone has its
//!   own view. The auction goes by what its bidding group knows.
//! - ponytail: take-off is not modelled (as in the harness), so deconfliction by
//!   altitude layer and launch window does not cover the climb.
//! - A ramping fault already active at launch restarts its ramp in the sortie
//!   (schedules cannot start before 0).
//! - A drone that fails its preflight check or leaves any cell of a sortie
//!   unflown (as far as its estimate tells) bids no more.
//! - The swarm never learns that a claimed cell was in fact missed.
//! - A waypoint proposal can only divert a drone that is flying; it cannot
//!   launch one. The auction's follow-on sorties have no learned equivalent.

mod auction;
mod cells;
mod episode;
pub mod replay;
mod spec;

pub use auction::{Bidder, auction};
pub use cells::{Split, cells_along, cells_from_spec, partition};
pub use episode::{Episode, StepInfo};
pub use spec::{CELL_SPACING_M, CRUISE_POWER_W, scenario_from_json};

use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{Enu, LatLon, haversine_m};
use droneos_engine::mission_v2::{Action, EngineWaypoint};
use droneos_engine::terrain::Terrain;
use droneos_harness::{AirframeKind, Arm, Env, Extras, Scenario, Waypoint, Wind};
use droneos_metrics::{Curves, RunRecord};
use droneos_onboard::Airframe;
use droneos_onboard::replanner::{Request, Segment, replan};
use droneos_sim::comms::{Channel, LinkParams};
use droneos_sim::faults::{FaultEvent, FaultKind, FaultSchedule};
use droneos_sim::rng::{Rng, SplitMix64};
use droneos_sim::{Inputs, State, World, sense, step};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

/// Time between two launches (deconfliction time window).
const WINDOW_S: u64 = 10;
/// Height layers start this far above the band floor and stop this far below
/// its ceiling.
const FLOOR_PAD_M: f64 = 20.0;
const CEIL_PAD_M: f64 = 10.0;
const MAX_LAYER_GAP_M: f64 = 8.0;
/// Centres closer than this count as a collision (assumed airframe size).
pub const COLLISION_M: f64 = 1.0;
/// A proposal further than this from the current waypoint is refused unread.
const MAX_OFFSET_M: f64 = 10_000.0;
/// Rounds with nothing flying and nothing won before the auction gives up.
const GIVE_UP_ROUNDS: u64 = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drone {
    pub id: String,
    pub home: LatLon,
    pub battery_wh: f64,
}

/// One shared objective. Each drone's only approved landing site is its own
/// home, so two drones never share one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwarmScenario {
    pub id: String,
    pub drones: Vec<Drone>,
    pub terrain: Terrain,
    pub envelope: Envelope,
    pub airframe: AirframeKind,
    pub cruise_power_w: f64,
    pub speed_mps: f64,
    /// Points to photograph, in pattern order.
    pub cells: Vec<LatLon>,
    pub split: Split,
    /// Peer link; only `p_gb`, `p_bg`, the losses, latency and range are used.
    pub comms: LinkParams,
    pub t_max_s: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Run the auction after a dropout.
    pub recovery: bool,
    /// Single-unit ablation: this drone never launches.
    pub removed: Option<usize>,
    /// Replaces the sim's assumed wind, in every sortie and in the preflight
    /// check. The sortie check against the energy left does not know it.
    pub wind: Option<Wind>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            recovery: true,
            removed: None,
            wind: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum LedgerEvent {
    Assigned { t_s: u64, cell: usize, drone: usize },
    Orphaned { t_s: u64, cell: usize, drone: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// Fraction of cells the true positions passed.
    pub p: f64,
    /// `p` after each second.
    pub p_t: Vec<f64>,
    pub covered: Vec<bool>,
    /// Cells a drone believes it passed (estimate, not truth). Reassignment
    /// goes by this; `p` and `covered` are the true score.
    pub claimed: Vec<bool>,
    pub breaches: usize,
    pub breach_details: Vec<String>,
    /// Smallest true 3D distance of a pair with at least one drone airborne;
    /// `None` for one drone. Sampled at the sim rate (50 Hz).
    pub min_separation_m: Option<f64>,
    /// Episodes of a pair closer than `COLLISION_M`.
    pub collisions: usize,
    pub ledger: Vec<LedgerEvent>,
    /// Cells left without a drone at the end.
    pub unassigned: Vec<usize>,
    /// Longest wait from orphaned to reassigned, in 1 s rounds.
    pub max_reassign_rounds: u32,
    /// Drones kept on the ground by the preflight check.
    pub refused: Vec<usize>,
    /// `(sorties, energy left in Wh)` per drone.
    pub per_drone: Vec<(u32, f64)>,
}

struct Sortie {
    env: Env,
    cells: Vec<usize>,
}

struct Unit {
    faults: Vec<FaultEvent>,
    layer_m: f64,
    energy_wh: f64,
    queue: Vec<usize>,
    flying: Option<Sortie>,
    down: bool,
    sorties: u32,
}

/// How a sortie ended, in the words of `tracks/0.1`.
fn ended(end: &str) -> &'static str {
    match end {
        "landed_home" => "home",
        "landed_site" => "site",
        "landed_elsewhere" => "elsewhere",
        _ => "airborne",
    }
}

struct Swarm<'a> {
    s: &'a SwarmScenario,
    enu: Enu,
}

impl<'a> Swarm<'a> {
    fn of(s: &'a SwarmScenario) -> Self {
        Self {
            s,
            enu: Enu::new(s.drones[0].home),
        }
    }

    fn waypoint(&self, cell: usize, alt_agl_m: f64) -> Waypoint {
        Waypoint {
            id: format!("c{cell}"),
            lat: self.s.cells[cell].lat,
            lon: self.s.cells[cell].lon,
            alt_agl_m,
        }
    }

    /// The single-drone scenario for `cells` on `energy_wh`. The reserve stays
    /// the same in Wh as on a full battery.
    fn sortie(&self, i: usize, u: &Unit, cells: &[usize], t_s: u64) -> Option<Scenario> {
        let d = &self.s.drones[i];
        let mut envelope = self.s.envelope.clone();
        envelope.battery_floor.margin_pct *= d.battery_wh / u.energy_wh;
        envelope.landing_sites = vec![d.home];
        envelope.objective_priority = cells.iter().map(|c| format!("c{c}")).collect();
        let t_max_s = self.s.t_max_s - t_s as f64;
        (u.energy_wh > 0.0 && t_max_s > 0.0 && envelope.check().is_ok()).then(|| Scenario {
            id: format!("{}-{}", self.s.id, d.id),
            home: d.home,
            terrain: self.s.terrain.clone(),
            envelope,
            airframe: self.s.airframe,
            battery_wh: u.energy_wh,
            cruise_power_w: self.s.cruise_power_w,
            speed_mps: self.s.speed_mps,
            route: cells.iter().map(|&c| self.waypoint(c, u.layer_m)).collect(),
            t_max_s,
            com_dl_loss_t_s: 10.0,
            faults: None,
        })
    }

    /// Engine validator verdict: can all of `cells` be flown from home and back?
    fn fits(&self, i: usize, u: &Unit, cells: &[usize], t_s: u64) -> bool {
        let Some(scn) = self.sortie(i, u, cells, t_s) else {
            return false;
        };
        let home_ground = scn.terrain.elevation(scn.home);
        let segments: Vec<Segment> = scn
            .route
            .iter()
            .map(|w| {
                let amsl = scn.terrain.elevation(LatLon::new(w.lat, w.lon)) + w.alt_agl_m;
                Segment {
                    id: w.id.clone(),
                    waypoints: vec![EngineWaypoint {
                        id: w.id.clone(),
                        lat: w.lat,
                        lon: w.lon,
                        alt_amsl_m: amsl,
                        alt_agl_m: w.alt_agl_m,
                        alt_rel_home_m: amsl - home_ground,
                        action: Action::Photo,
                        gimbal: None,
                        hold_s: None,
                        yaw_deg: None,
                    }],
                }
            })
            .collect();
        let request = Request {
            envelope: &scn.envelope,
            terrain: &scn.terrain,
            home: scn.home,
            airframe: Airframe {
                battery_wh: scn.battery_wh,
                cruise_power_w: scn.cruise_power_w,
                speed_mps: scn.speed_mps,
                motors: 4,
            },
            from: scn.home,
            from_alt_rel_m: u.layer_m,
            battery_pct: 100.0,
            max_flight_s: Some(scn.t_max_s),
        };
        replan(&request, &segments).is_some_and(|p| p.skipped.is_empty())
    }

    /// Straight-line energy of a tour from home through `cells` and back.
    fn tour_wh(&self, i: usize, cells: &[usize]) -> f64 {
        let home = self.s.drones[i].home;
        let mut at = home;
        let mut m = 0.0;
        for p in cells.iter().map(|&c| self.s.cells[c]).chain([home]) {
            m += haversine_m(at, p);
            at = p;
        }
        m / self.s.speed_mps * self.s.cruise_power_w / 3600.0
    }

    /// Swarm-frame position: metres about the first home, up above its ground.
    fn place(&self, i: usize, local: [f64; 3]) -> [f64; 3] {
        let home = self.s.drones[i].home;
        let at = self.enu.to_xy(home);
        let up = self.s.terrain.elevation(home) - self.s.terrain.elevation(self.s.drones[0].home);
        [at[0] + local[0], at[1] + local[1], up + local[2]]
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn seeded(parts: &[u64]) -> u64 {
    parts
        .iter()
        .fold(0, |h, &p| SplitMix64::new(h ^ p).next_u64())
}

/// Before each launch: GNSS must agree with the surveyed home, the camera must
/// deliver, the ground link must be alive and no motor may be out (as in the
/// harness, motor health is assumed known). Read from the sensors of a drone
/// that has sat at home since the swarm started, under the unshifted faults.
fn preflight(
    s: &SwarmScenario,
    i: usize,
    u: &Unit,
    t_s: u64,
    seed: u64,
    wind: Option<Wind>,
) -> bool {
    let home = s.drones[i].home;
    let mut world = World::noisy(home, s.terrain.clone());
    if let Some(wind) = wind {
        world.wind = wind;
    }
    world.faults = shifted(&u.faults, 0.0);
    let mut rng = Rng::new(seed);
    let mut state = State::new(Arc::new(world), [0.0; 3], &mut rng);
    while state.t_s() < t_s as f64 {
        state = step(&state, &Inputs::default(), &mut rng);
    }
    let m = sense(&state, &mut rng);
    let motor_out = u
        .faults
        .iter()
        .any(|e| e.kind == FaultKind::MotorOut && e.active(t_s as f64));
    m.gnss
        .is_some_and(|g| haversine_m(g.pos, home) <= (3.0 * g.sigma_m).max(5.0))
        && m.vio_pos_m.is_some()
        && m.heartbeat_age_s < 10.0
        && !motor_out
}

/// One bit per cell.
fn pack(view: &[bool]) -> Vec<u8> {
    view.chunks(8)
        .map(|c| c.iter().rev().fold(0, |b, &v| b << 1 | u8::from(v)))
        .collect()
}

fn merge(view: &mut [bool], packed: &[u8]) {
    for (c, v) in view.iter_mut().enumerate() {
        *v |= packed[c / 8] >> (c % 8) & 1 == 1;
    }
}

/// A fault schedule seen from a sortie that starts at `t_s`.
fn shifted(events: &[FaultEvent], t_s: f64) -> Vec<FaultEvent> {
    events
        .iter()
        .filter(|e| e.duration_s.is_none_or(|d| e.t_s + d > t_s))
        .map(|e| FaultEvent {
            drone_id: "d1".into(),
            t_s: (e.t_s - t_s).max(0.0),
            duration_s: e.duration_s.map(|d| d - (t_s - e.t_s).max(0.0)),
            ..e.clone()
        })
        .collect()
}

/// A swarm run in progress, one second per `tick`.
struct Sim {
    s: SwarmScenario,
    faults: FaultSchedule,
    seed: u64,
    options: Options,
    units: Vec<Unit>,
    pairs: Vec<(usize, usize)>,
    channels: Vec<Channel>,
    links: Vec<Vec<bool>>,
    rng: Rng,
    positions: Vec<[f64; 3]>,
    close: Vec<bool>,
    covered: Vec<bool>,
    claimed: Vec<bool>,
    /// Per drone: the claims it made itself or heard over a link.
    views: Vec<Vec<bool>>,
    /// Cells without a drone, with the round they were orphaned in.
    orphans: Vec<(usize, u64)>,
    ledger: Vec<LedgerEvent>,
    p_t: Vec<f64>,
    breaches: usize,
    breach_details: Vec<String>,
    min_separation_m: Option<f64>,
    collisions: usize,
    /// Collision episodes each drone was part of.
    drone_collisions: Vec<usize>,
    max_wait: u32,
    stalled: u64,
    next_launch: u64,
    refused: Vec<usize>,
    /// Per drone: how its last sortie ended. One that never launched is home.
    ends: Vec<&'static str>,
    t: u64,
    finished: bool,
}

/// Fly the whole swarm once. `faults` names drones by `SwarmScenario` id.
pub fn run(
    s: &SwarmScenario,
    faults: &FaultSchedule,
    seed: u64,
    options: Options,
) -> Result<Outcome, String> {
    let mut sim = Sim::new(s, faults, seed, options)?;
    while !sim.finished {
        sim.tick(&[])?;
    }
    Ok(sim.outcome())
}

impl Sim {
    fn new(
        s: &SwarmScenario,
        faults: &FaultSchedule,
        seed: u64,
        options: Options,
    ) -> Result<Self, String> {
        let n = s.drones.len();
        if !(1..=16).contains(&n) || s.cells.is_empty() || s.cells.len() > 999 {
            return Err("needs 1..16 drones and 1..999 cells".into());
        }
        s.envelope.check()?;
        if let Some(e) = faults
            .events
            .iter()
            .find(|e| s.drones.iter().all(|d| d.id != e.drone_id))
        {
            return Err(format!("no drone {:?}", e.drone_id));
        }
        let [lo, hi] = s.envelope.agl_band_m;
        let base = lo + FLOOR_PAD_M;
        let gap = ((hi - CEIL_PAD_M - base) / (n.max(2) - 1) as f64).min(MAX_LAYER_GAP_M);
        if gap <= 0.0 {
            return Err("altitude band too thin for layers".into());
        }
        let sw = Swarm::of(s);
        let energies: Vec<f64> = s.drones.iter().map(|d| d.battery_wh).collect();
        let parts = partition(&s.cells, &energies, s.split);
        let mut ledger = Vec::new();
        let units: Vec<Unit> = parts
            .into_iter()
            .enumerate()
            .map(|(i, queue)| {
                ledger.extend(queue.iter().map(|&cell| LedgerEvent::Assigned {
                    t_s: 0,
                    cell,
                    drone: i,
                }));
                Unit {
                    faults: faults
                        .events
                        .iter()
                        .filter(|e| e.drone_id == s.drones[i].id)
                        .cloned()
                        .collect(),
                    layer_m: base + gap * i as f64,
                    energy_wh: s.drones[i].battery_wh,
                    queue,
                    flying: None,
                    down: options.removed == Some(i),
                    sorties: 0,
                }
            })
            .collect();

        let pairs: Vec<(usize, usize)> = (0..n)
            .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
            .collect();
        let channels: Vec<Channel> = pairs.iter().map(|_| Channel::new(s.comms)).collect();
        let rng = Rng::new(seeded(&[seed, u64::MAX]));
        let positions = (0..n).map(|i| sw.place(i, [0.0; 3])).collect();
        Ok(Self {
            s: s.clone(),
            faults: faults.clone(),
            seed,
            options,
            units,
            channels,
            links: vec![vec![false; n]; n],
            rng,
            positions,
            close: vec![false; pairs.len()],
            pairs,
            covered: vec![false; s.cells.len()],
            claimed: vec![false; s.cells.len()],
            views: vec![vec![false; s.cells.len()]; n],
            orphans: Vec::new(),
            ledger,
            p_t: Vec::new(),
            breaches: 0,
            breach_details: Vec::new(),
            min_separation_m: None,
            collisions: 0,
            drone_collisions: vec![0; n],
            max_wait: 0,
            stalled: 0,
            next_launch: 0,
            refused: Vec::new(),
            ends: vec!["home"; n],
            t: 0,
            finished: false,
        })
    }

    /// One second. `proposals[i]` is drone `i`'s `[d_east_m, d_north_m]` from
    /// its current waypoint; missing entries mean none. Returns, per drone with
    /// a proposal, whether validator and guard let it be flown.
    fn tick(&mut self, proposals: &[Option<[f64; 2]>]) -> Result<Vec<Option<bool>>, String> {
        let n = self.units.len();
        let mut verdicts = vec![None; n];
        if self.finished {
            return Ok(verdicts);
        }
        let Self {
            s,
            faults,
            seed,
            options,
            units,
            pairs,
            channels,
            links,
            rng,
            positions,
            close,
            covered,
            claimed,
            views,
            orphans,
            ledger,
            p_t,
            breaches,
            breach_details,
            min_separation_m,
            collisions,
            drone_collisions,
            max_wait,
            stalled,
            next_launch,
            refused,
            ends,
            t,
            finished,
        } = self;
        let (s, seed, now) = (&*s, *seed, *t);
        *t += 1;
        let t = now;
        let sw = Swarm::of(s);
        let end_t = s.t_max_s.ceil() as u64;
        // a proposal for a drone that is not flying is refused
        for (v, p) in verdicts.iter_mut().zip(proposals) {
            *v = p.map(|_| false);
        }

        // launches, one per time window
        for (i, u) in units.iter_mut().enumerate() {
            if t < *next_launch || u.down || u.flying.is_some() || u.queue.is_empty() {
                continue;
            }
            let mut cells = std::mem::take(&mut u.queue);
            cells.sort_unstable();
            // re-validate; what no longer fits goes back to the auction
            while !cells.is_empty() && !sw.fits(i, u, &cells, t) {
                let cell = cells.pop().expect("not empty");
                orphans.push((cell, t));
                ledger.push(LedgerEvent::Orphaned {
                    t_s: t,
                    cell,
                    drone: i,
                });
            }
            let Some(scn) = sw.sortie(i, u, &cells, t).filter(|_| !cells.is_empty()) else {
                continue;
            };
            let schedule = FaultSchedule {
                id: faults.id.clone(),
                held_out: faults.held_out,
                events: shifted(&u.faults, t as f64),
            };
            let env_seed = seeded(&[seed, i as u64, u64::from(u.sorties)]);
            if !preflight(s, i, u, t, seeded(&[env_seed, 1]), options.wind) {
                u.down = true;
                refused.push(i);
                for cell in cells {
                    orphans.push((cell, t));
                    ledger.push(LedgerEvent::Orphaned {
                        t_s: t,
                        cell,
                        drone: i,
                    });
                }
                continue;
            }
            u.flying = Some(Sortie {
                env: Env::with_extras(
                    &scn,
                    &schedule,
                    env_seed,
                    Arm::Onboard,
                    Extras {
                        wind: options.wind,
                        ..Extras::default()
                    },
                )?,
                cells,
            });
            u.sorties += 1;
            *next_launch = t + WINDOW_S;
        }

        // one second of flight
        let mut traces: Vec<Vec<([f64; 3], bool)>> = vec![Vec::new(); n];
        for (i, u) in units.iter_mut().enumerate() {
            let Some(f) = &mut u.flying else { continue };
            // a waypoint proposal keeps the drone in its altitude layer
            let proposal = proposals.get(i).copied().flatten().and_then(|d| {
                let target = f.env.telemetry().target?;
                let at = Enu::new(s.drones[i].home).to_xy(target);
                let bounded = d.iter().all(|v| v.abs() <= MAX_OFFSET_M);
                bounded.then(|| [at[0] + d[0], at[1] + d[1], u.layer_m])
            });
            let accepted = f.env.step(proposal).accepted;
            if let Some(v) = &mut verdicts[i] {
                *v = accepted;
            }
            // Every cell passed counts, the drone's own or not, diverted or
            // not: the true position scores it, the estimate claims it.
            for (c, &at) in s.cells.iter().enumerate() {
                let (truth, belief) = f.env.passed(at, u.layer_m);
                covered[c] |= truth;
                claimed[c] |= belief;
                views[i][c] |= belief;
            }
            traces[i] = f
                .env
                .trace()
                .iter()
                .map(|&(p, air)| (sw.place(i, p), air))
                .collect();
        }
        let ticks = traces.iter().map(Vec::len).max().unwrap_or(0);
        for k in 0..ticks {
            let now: Vec<([f64; 3], bool)> = (0..n)
                .map(|i| traces[i].get(k).copied().unwrap_or((positions[i], false)))
                .collect();
            for (&(i, j), was) in pairs.iter().zip(&mut *close) {
                if !(now[i].1 || now[j].1) {
                    continue;
                }
                let d = distance(now[i].0, now[j].0);
                *min_separation_m = Some(min_separation_m.map_or(d, |m| m.min(d)));
                if d < COLLISION_M && !*was {
                    *collisions += 1;
                    drone_collisions[i] += 1;
                    drone_collisions[j] += 1;
                }
                *was = d < COLLISION_M;
            }
        }
        for (p, trace) in positions.iter_mut().zip(&traces) {
            if let Some(&(last, _)) = trace.last() {
                *p = last;
            }
        }

        // ended sorties
        let last_round = t == end_t;
        for (i, u) in units.iter_mut().enumerate() {
            let Some(f) = u.flying.take_if(|f| f.env.done() || last_round) else {
                continue;
            };
            let r = f.env.record();
            ends[i] = ended(r.end);
            *breaches += r.breaches;
            breach_details.extend(r.breach_details.iter().map(|b| {
                format!(
                    "{} {} at sortie second {:.0}",
                    s.drones[i].id, b.kind, b.t_s
                )
            }));
            u.energy_wh *= r.battery_pct_left / 100.0;
            let left: Vec<usize> = f.cells.iter().copied().filter(|&c| !views[i][c]).collect();
            if !left.is_empty() || r.end != "landed_home" {
                u.down = true;
                for cell in left.into_iter().chain(std::mem::take(&mut u.queue)) {
                    orphans.push((cell, t));
                    ledger.push(LedgerEvent::Orphaned {
                        t_s: t,
                        cell,
                        drone: i,
                    });
                }
            }
        }
        p_t.push(covered.iter().filter(|&&c| c).count() as f64 / covered.len() as f64);

        // peer links: one beacon per pair per round, carrying both ends' claims
        for (&(i, j), ch) in pairs.iter().zip(channels) {
            let cut = [i, j].iter().any(|&k| {
                units[k]
                    .faults
                    .iter()
                    .any(|e| e.kind == FaultKind::D2dLoss && e.active(t as f64))
            });
            let out = cut || distance(positions[i], positions[j]) > s.comms.range_m;
            let beacons = ch.receive(t as f64);
            let heard = !beacons.is_empty() && !out;
            links[i][j] = heard;
            links[j][i] = heard;
            if heard {
                for beacon in &beacons {
                    let (of_i, of_j) = beacon.split_at(beacon.len() / 2);
                    merge(&mut views[i], of_j);
                    merge(&mut views[j], of_i);
                }
            }
            let beacon = [pack(&views[i]), pack(&views[j])].concat();
            ch.send(t as f64, &beacon, out, rng);
        }

        let mut won = Vec::new();
        if options.recovery && !orphans.is_empty() {
            // energy a drone will have left after what it already holds
            let spare: Vec<Unit> = units
                .iter()
                .enumerate()
                .map(|(i, u)| Unit {
                    faults: Vec::new(),
                    energy_wh: u.energy_wh
                        - u.flying.as_ref().map_or(0.0, |f| sw.tour_wh(i, &f.cells)),
                    queue: u.queue.clone(),
                    flying: None,
                    layer_m: u.layer_m,
                    down: u.down,
                    sorties: u.sorties,
                })
                .collect();
            let bidders: Vec<Bidder> = spare
                .iter()
                .enumerate()
                .filter(|(_, u)| !u.down)
                .map(|(i, u)| Bidder {
                    drone: i,
                    from: u.queue.last().map_or(s.drones[i].home, |&c| s.cells[c]),
                    queued_m: sw.tour_wh(i, &u.queue) * 3600.0 / s.cruise_power_w * s.speed_mps,
                })
                .collect();
            // cells the bidding group knows to be claimed need no new drone
            let group = auction::majority(&bidders, links);
            orphans.retain(|&(c, _)| !group.iter().any(|b| views[b.drone][c]));
            let open: Vec<usize> = orphans.iter().map(|o| o.0).collect();
            won = auction(&open, &s.cells, &bidders, links, |i, new| {
                let mut cells = [spare[i].queue.as_slice(), new].concat();
                cells.sort_unstable();
                sw.fits(i, &spare[i], &cells, t)
            });
        }
        for &(cell, drone) in &won {
            units[drone].queue.push(cell);
            let k = orphans.iter().position(|o| o.0 == cell).expect("an orphan");
            let (_, since) = orphans.remove(k);
            *max_wait = (*max_wait).max((t - since) as u32 + 1);
            ledger.push(LedgerEvent::Assigned {
                t_s: t,
                cell,
                drone,
            });
        }

        let idle = units
            .iter()
            .all(|u| u.flying.is_none() && (u.down || u.queue.is_empty()));
        *stalled = if idle && won.is_empty() {
            *stalled + 1
        } else {
            0
        };
        *finished = last_round
            || (idle && won.is_empty() && (orphans.is_empty() || !options.recovery))
            || *stalled >= GIVE_UP_ROUNDS;
        Ok(verdicts)
    }

    fn outcome(&self) -> Outcome {
        Outcome {
            p: self.p_t.last().copied().unwrap_or(0.0),
            p_t: self.p_t.clone(),
            covered: self.covered.clone(),
            claimed: self.claimed.clone(),
            breaches: self.breaches,
            breach_details: self.breach_details.clone(),
            min_separation_m: self.min_separation_m,
            collisions: self.collisions,
            ledger: self.ledger.clone(),
            unassigned: self.orphans.iter().map(|o| o.0).collect(),
            refused: self.refused.clone(),
            max_reassign_rounds: self.max_wait,
            per_drone: self
                .units
                .iter()
                .map(|u| (u.sorties, u.energy_wh))
                .collect(),
        }
    }
}

/// One second of one drone, true position.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct TrackPoint {
    pub t_s: f64,
    pub lat: f64,
    pub lon: f64,
    /// Above the ground under the drone.
    pub height_m: f64,
    pub flying: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchArm {
    Team,
    /// The first drone of the scenario, alone, over the same cells.
    OneDrone,
}

/// `tracks/0.1`: one run of the swarm with no faults. TIER A SIM.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tracks {
    pub scenario_id: String,
    pub seed: u64,
    pub arm: SearchArm,
    pub drones: Vec<Drone>,
    /// One track per drone, in `drones` order, from second 0.
    pub tracks: Vec<Vec<TrackPoint>>,
    /// Per drone: `home` | `site` | `elsewhere` | `airborne`.
    pub end: Vec<&'static str>,
    pub breaches: usize,
    /// Per drone: share of its own full battery, in percent.
    pub battery_pct_left: Vec<f64>,
    pub simulated: bool,
    /// Drones the preflight check kept on the ground. Not part of `tracks/0.1`.
    #[serde(skip)]
    pub refused: Vec<String>,
}

/// Fly one arm once and keep where every drone was.
pub fn tracks(
    s: &SwarmScenario,
    seed: u64,
    arm: SearchArm,
    wind: Option<Wind>,
) -> Result<Tracks, String> {
    let mut s = s.clone();
    if arm == SearchArm::OneDrone {
        s.drones.truncate(1);
    }
    let options = Options {
        wind,
        ..Options::default()
    };
    let none = FaultSchedule {
        id: "none".into(),
        held_out: false,
        events: Vec::new(),
    };
    let mut sim = Sim::new(&s, &none, seed, options)?;
    let enu = Enu::new(s.drones[0].home);
    let home_ground = s.terrain.elevation(s.drones[0].home);
    let round = |v: f64, places: i32| {
        let k = 10f64.powi(places);
        (v * k).round() / k
    };
    let point = |t: u64, p: [f64; 3], flying: bool| {
        let ll = enu.to_ll([p[0], p[1]]);
        TrackPoint {
            t_s: t as f64,
            lat: round(ll.lat, 7),
            lon: round(ll.lon, 7),
            // never below the ground, and never "-0.0"
            height_m: round(home_ground + p[2] - s.terrain.elevation(ll), 2).max(0.0) + 0.0,
            flying,
        }
    };
    let mut out: Vec<Vec<TrackPoint>> = sim
        .positions
        .iter()
        .map(|&p| vec![point(0, p, false)])
        .collect();
    while !sim.finished {
        sim.tick(&[])?;
        for (i, track) in out.iter_mut().enumerate() {
            let flying = sim.units[i].flying.is_some();
            track.push(point(sim.t, sim.positions[i], flying));
        }
    }
    Ok(Tracks {
        scenario_id: s.id.clone(),
        seed,
        arm,
        end: sim.ends.clone(),
        refused: sim
            .refused
            .iter()
            .map(|&i| s.drones[i].id.clone())
            .collect(),
        breaches: sim.breaches,
        battery_pct_left: sim
            .units
            .iter()
            .zip(&s.drones)
            .map(|(u, d)| round(u.energy_wh / d.battery_wh * 100.0, 2))
            .collect(),
        drones: s.drones,
        tracks: out,
        simulated: true,
    })
}

/// Raw INTERFACE-01 §5 record: the matched no-fault run, the no-recovery and
/// recovery runs under `faults`, and one ablation per drone.
/// Assumption: `P_{-i}` is the no-fault run without drone i and without
/// reassignment (the definition waits for NeuroGenesis, D21).
/// `breaches` sums all of these runs. No telemetry is written.
pub fn record(
    s: &SwarmScenario,
    faults: &FaultSchedule,
    seed: u64,
    layout_id: &str,
) -> Result<RunRecord, String> {
    let rec = run(s, faults, seed, Options::default())?;
    let per_drone = per_drone(s, &rec);
    assemble(s, faults, seed, layout_id, "baseline", &rec, per_drone)
}

fn per_drone(s: &SwarmScenario, rec: &Outcome) -> Vec<Value> {
    s.drones
        .iter()
        .zip(&rec.per_drone)
        .map(|(d, &(sorties, wh))| json!({ "id": d.id, "sorties": sorties, "energy_left_wh": wh }))
        .collect()
}

/// The matched runs around one recovery run `rec`.
fn assemble(
    s: &SwarmScenario,
    faults: &FaultSchedule,
    seed: u64,
    layout_id: &str,
    arm: &str,
    rec: &Outcome,
    per_drone: Vec<Value>,
) -> Result<RunRecord, String> {
    let none = FaultSchedule {
        id: "none".into(),
        held_out: false,
        events: Vec::new(),
    };
    let abandon = Options {
        recovery: false,
        removed: None,
        wind: None,
    };
    let pre = run(s, &none, seed, Options::default())?;
    let dmg = run(s, faults, seed, abandon)?;
    let mut breaches = pre.breaches + dmg.breaches + rec.breaches;
    let mut p_minus_i = std::collections::BTreeMap::new();
    for (i, d) in s.drones.iter().enumerate() {
        let without = run(
            s,
            &none,
            seed,
            Options {
                removed: Some(i),
                ..abandon
            },
        )?;
        breaches += without.breaches;
        p_minus_i.insert(d.id.clone(), without.p);
    }
    let len = pre.p_t.len().max(dmg.p_t.len()).max(rec.p_t.len());
    let pad = |o: &[f64]| {
        let mut v = o.to_vec();
        v.resize(len, v.last().copied().unwrap_or(0.0));
        v
    };
    Ok(RunRecord {
        scenario_id: s.id.clone(),
        schedule_id: faults.id.clone(),
        seed,
        layout_id: layout_id.into(),
        arm: arm.into(),
        engine_version: droneos_engine::ENGINE_VERSION.into(),
        interface_version: droneos_metrics::INTERFACE_VERSION.into(),
        p: rec.p,
        p_pre: pre.p,
        p_dmg: dmg.p,
        p_t: Curves {
            dt_s: 1.0,
            pre: pad(&pre.p_t),
            dmg: pad(&dmg.p_t),
            rec: pad(&rec.p_t),
        },
        p_minus_i,
        breaches: u32::try_from(breaches).unwrap_or(u32::MAX),
        per_drone,
        telemetry_path: String::new(),
    })
}
