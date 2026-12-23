//! TIER A SIM. Policy-in-the-loop evaluation (WAVE-16 T16.3): the `learned:`
//! arm. A [`droneos_policy`] file proposes waypoints; the episode flies them
//! through the same validator and guard as any other proposal. Nothing is
//! trained here.
//!
//! The observation and action contract (INTERFACE-01 §3):
//! - one [`OBS_LEN`] float vector per drone, fields [`OBS_FIELDS`];
//! - the action is `[d_east_m, d_north_m]` from the drone's current mission
//!   waypoint; `[0, 0]` means "continue" (no proposal). Height is not an action:
//!   each drone keeps its deconfliction layer.

use droneos_metrics::RunRecord;
use droneos_policy::Policy;
use std::io::Read;

/// Estimates and shared claims only, never the true state.
pub const OBS_FIELDS: [&str; 13] = [
    "east_m",
    "north_m",
    "agl_m",
    "sigma_m",
    "battery_pct",
    "link_age_s",
    "flying",
    "target_de_m",
    "target_dn_m",
    "orphan_de_m",
    "orphan_dn_m",
    "orphan_frac",
    "claimed_frac",
];
pub const OBS_LEN: usize = OBS_FIELDS.len();
pub const ACTION_LEN: usize = 2;

/// A run the policy can drive, one decision per second.
pub trait Episode {
    /// One vector of [`OBS_LEN`] per drone.
    fn observations(&self) -> Vec<Vec<f32>>;
    /// The drones each drone can hear (used by `gnn` policies).
    fn neighbours(&self) -> Vec<Vec<usize>>;
    /// One proposal (or none) per drone.
    fn advance(&mut self, actions: &[Option<[f64; ACTION_LEN]>]) -> Result<(), String>;
    fn done(&self) -> bool;
    /// The finished run, labelled `arm`.
    fn finish(&self, arm: &str) -> Result<RunRecord, String>;
}

#[derive(Debug)]
pub struct PolicyArm {
    policy: Policy,
}

impl PolicyArm {
    /// `arm` is `learned:<path>`. `held_out`: every held-out schedule id of the
    /// experiment; a policy whose provenance lists one is refused, as is a file
    /// whose checksum fails.
    pub fn parse(arm: &str, held_out: &[&str]) -> Result<Self, String> {
        let path = arm
            .strip_prefix("learned:")
            .ok_or_else(|| format!("arm {arm:?} is not \"learned:<path>\""))?;
        let fail = |why: String| format!("policy {path}: {why}");
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| {
                // one byte over the cap, so the loader can refuse it
                f.take(droneos_policy::MAX_FILE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|e| fail(e.to_string()))?;
        let policy = Policy::load(&bytes, held_out).map_err(|e| fail(e.to_string()))?;
        if policy.input_len() != OBS_LEN {
            return Err(fail(format!(
                "takes {} inputs, the observation has {OBS_LEN}",
                policy.input_len()
            )));
        }
        if policy.output_len() != ACTION_LEN {
            return Err(fail(format!(
                "gives {} outputs, the action has {ACTION_LEN}",
                policy.output_len()
            )));
        }
        Ok(Self { policy })
    }

    /// The RunRecord arm: the digest of the policy weights.
    pub fn arm(&self) -> String {
        format!("learned:{}", self.policy.sha256())
    }

    pub fn run(&self, episode: &mut impl Episode) -> Result<RunRecord, String> {
        while !episode.done() {
            let proposals = self
                .policy
                .propose(&episode.observations(), &episode.neighbours())
                .map_err(|e| format!("policy {}: {e}", self.policy.sha256()))?;
            let actions: Vec<_> = proposals
                .iter()
                .map(|p| {
                    let a = [f64::from(p.values[0]), f64::from(p.values[1])];
                    (a != [0.0; ACTION_LEN]).then_some(a)
                })
                .collect();
            episode.advance(&actions)?;
        }
        episode.finish(&self.arm())
    }
}
