//! A swarm run driven from outside, one second at a time (INTERFACE-01 §3).
//! Actions are waypoint proposals that go through the harness validator and
//! guard; the matched runs of the RunRecord are flown without them.

use crate::{Options, Sim, SwarmScenario, assemble, per_drone};
use droneos_engine::geo::{Enu, LatLon};
use droneos_harness::policy_arm::{self, ACTION_LEN, OBS_LEN};
use droneos_metrics::RunRecord;
use droneos_sim::faults::FaultSchedule;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepInfo {
    /// Gain in true coverage.
    pub reward: f64,
    pub done: bool,
    pub accepted: u32,
    /// Refused by validator or guard, or for a drone that cannot take it.
    pub rejected: u32,
    /// Not a usable action (non-finite).
    pub invalid: u32,
}

pub struct Episode {
    sim: Sim,
    layout_id: String,
    /// Some drone was given a proposal.
    driven: bool,
    /// Per drone: proposals `[accepted, rejected]`.
    counts: Vec<[u32; 2]>,
}

impl Episode {
    /// `recovery`: run the CBBA-lite auction, as the baseline arm does. A
    /// learned arm runs without it.
    pub fn new(
        s: SwarmScenario,
        faults: FaultSchedule,
        seed: u64,
        layout_id: &str,
        recovery: bool,
    ) -> Result<Self, String> {
        for e in &faults.events {
            e.check()?;
        }
        let options = Options {
            recovery,
            removed: None,
            wind: None,
        };
        Ok(Self {
            counts: vec![[0; 2]; s.drones.len()],
            sim: Sim::new(&s, &faults, seed, options)?,
            layout_id: layout_id.into(),
            driven: false,
        })
    }

    /// Back to the start, same seed and faults.
    pub fn reset(&mut self) -> Result<(), String> {
        self.sim = Sim::new(
            &self.sim.s,
            &self.sim.faults,
            self.sim.seed,
            self.sim.options,
        )?;
        self.counts.fill([0; 2]);
        self.driven = false;
        Ok(())
    }

    pub fn drone_ids(&self) -> impl Iterator<Item = &str> {
        self.sim.s.drones.iter().map(|d| d.id.as_str())
    }

    pub fn done(&self) -> bool {
        self.sim.finished
    }

    pub fn breaches(&self) -> usize {
        self.sim.breaches
    }

    pub fn collisions(&self) -> usize {
        self.sim.collisions
    }

    /// `actions[i]` is drone `i`'s `[d_east_m, d_north_m]` from its current
    /// waypoint; `None` and `[0, 0]` mean continue.
    pub fn step(&mut self, actions: &[Option<[f64; ACTION_LEN]>]) -> Result<StepInfo, String> {
        let mut info = StepInfo::default();
        let proposals: Vec<_> = actions
            .iter()
            .take(self.counts.len())
            .map(|a| match a {
                Some(a) if !a.iter().all(|v| v.is_finite()) => {
                    info.invalid += 1;
                    None
                }
                a => a.filter(|a| *a != [0.0; ACTION_LEN]),
            })
            .collect();
        if self.done() {
            info.done = true;
            return Ok(info);
        }
        let before = self.coverage();
        let verdicts = self.sim.tick(&proposals)?;
        for (v, count) in verdicts.iter().zip(&mut self.counts) {
            if let Some(accepted) = *v {
                self.driven = true;
                count[usize::from(!accepted)] += 1;
                info.accepted += u32::from(accepted);
                info.rejected += u32::from(!accepted);
            }
        }
        info.reward = self.coverage() - before;
        info.done = self.done();
        Ok(info)
    }

    fn coverage(&self) -> f64 {
        let c = &self.sim.covered;
        c.iter().filter(|&&c| c).count() as f64 / c.len() as f64
    }

    /// One vector per drone, fields `droneos_harness::policy_arm::OBS_FIELDS`.
    pub fn obs(&self) -> Vec<[f32; OBS_LEN]> {
        let sim = &self.sim;
        let s = &sim.s;
        let enu = Enu::new(s.drones[0].home);
        let frac = |n: usize| n as f64 / s.cells.len() as f64;
        sim.units
            .iter()
            .zip(&s.drones)
            .zip(&sim.views)
            .map(|((u, d), view)| {
                let claimed = view.iter().filter(|&&c| c).count();
                // cells without a drone that this one knows no claim for
                let open: Vec<[f64; 2]> = sim
                    .orphans
                    .iter()
                    .filter(|o| !view[o.0])
                    .map(|o| enu.to_xy(s.cells[o.0]))
                    .collect();
                let t = u.flying.as_ref().map(|f| f.env.telemetry());
                let position: LatLon = t.map_or(d.home, |t| t.position);
                let at = enu.to_xy(position);
                let rel = |to: [f64; 2]| [to[0] - at[0], to[1] - at[1]];
                let target = t
                    .and_then(|t| t.target)
                    .map_or([0.0; 2], |p| rel(enu.to_xy(p)));
                let orphan = open
                    .iter()
                    .map(|&c| rel(c))
                    .min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])))
                    .unwrap_or([0.0; 2]);
                let energy = u.energy_wh * t.map_or(100.0, |t| t.battery_pct);
                [
                    at[0],
                    at[1],
                    t.map_or(0.0, |t| t.agl_m),
                    t.map_or(0.0, |t| t.sigma_m),
                    energy / d.battery_wh,
                    t.map_or(0.0, |t| t.link_age_s),
                    f64::from(u8::from(t.is_some())),
                    target[0],
                    target[1],
                    orphan[0],
                    orphan[1],
                    frac(open.len()),
                    frac(claimed),
                ]
                .map(|v| v as f32)
            })
            .collect()
    }

    /// The finished episode as an INTERFACE-01 §5 RunRecord. `arm: None` names
    /// it `baseline` (auction on, never driven) or `external` (anything else).
    pub fn record(&self, arm: Option<&str>) -> Result<RunRecord, String> {
        if !self.done() {
            return Err("the episode is not done".into());
        }
        let sim = &self.sim;
        if arm.is_some() && sim.options.recovery {
            return Err("a policy label needs recovery \"none\": the auction ran here".into());
        }
        let plain = sim.options.recovery && !self.driven;
        let arm = arm.unwrap_or(if plain { "baseline" } else { "external" });
        let rec = sim.outcome();
        let mut drones = per_drone(&sim.s, &rec);
        if arm != "baseline" {
            for ((d, &[accepted, rejected]), &collisions) in drones
                .iter_mut()
                .zip(&self.counts)
                .zip(&sim.drone_collisions)
            {
                d["proposals_accepted"] = accepted.into();
                d["proposals_rejected"] = rejected.into();
                d["collisions"] = collisions.into();
            }
        }
        assemble(
            &sim.s,
            &sim.faults,
            sim.seed,
            &self.layout_id,
            arm,
            &rec,
            drones,
        )
    }
}

impl policy_arm::Episode for Episode {
    fn observations(&self) -> Vec<Vec<f32>> {
        self.obs().iter().map(|o| o.to_vec()).collect()
    }

    fn neighbours(&self) -> Vec<Vec<usize>> {
        self.sim
            .links
            .iter()
            .map(|row| (0..row.len()).filter(|&j| row[j]).collect())
            .collect()
    }

    fn advance(&mut self, actions: &[Option<[f64; ACTION_LEN]>]) -> Result<(), String> {
        self.step(actions).map(drop)
    }

    fn done(&self) -> bool {
        Episode::done(self)
    }

    fn finish(&self, arm: &str) -> Result<RunRecord, String> {
        self.record(Some(arm))
    }
}
