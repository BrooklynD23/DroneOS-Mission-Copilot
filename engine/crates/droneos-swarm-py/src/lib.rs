//! Python wheel `droneos_swarm` (INTERFACE-01 §3). TIER A SIM; simulation only.
//! Policies run outside: an action is a waypoint proposal that the validator
//! and the guard may refuse. No training code lives here.

use droneos_engine::terrain::Terrain;
use droneos_harness::policy_arm::{ACTION_LEN, OBS_FIELDS};
use droneos_sim::faults::FaultSchedule;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyDict, PyList};
use rayon::prelude::*;
use std::collections::HashMap;
use swarm::{Episode, StepInfo};

fn dumps(value: &Bound<'_, PyAny>) -> PyResult<String> {
    value
        .py()
        .import("json")?
        .call_method1("dumps", (value,))?
        .extract()
}

fn parse<T: serde::de::DeserializeOwned>(value: &Bound<'_, PyAny>, what: &str) -> PyResult<T> {
    serde_json::from_str(&dumps(value)?)
        .map_err(|e| PyValueError::new_err(format!("invalid {what}: {e}")))
}

/// A numpy float32 array over our own bytes (no numpy crate).
fn array<'py>(py: Python<'py>, values: &[f32]) -> PyResult<Bound<'py, PyAny>> {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
    py.import("numpy")?
        .call_method1("frombuffer", (PyByteArray::new(py, &bytes), "float32"))
}

fn observations<'py>(py: Python<'py>, e: &Episode) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    for (id, obs) in e.drone_ids().zip(e.obs()) {
        out.set_item(id, array(py, &obs)?)?;
    }
    Ok(out)
}

type Actions = Vec<Option<[f64; ACTION_LEN]>>;

/// Per drone, in scenario order, and the number of unusable entries: an unknown
/// drone, or anything but `ACTION_LEN` finite numbers.
fn actions_of(e: &Episode, actions: &Bound<'_, PyDict>) -> (Actions, u32) {
    let index: HashMap<&str, usize> = e.drone_ids().zip(0..).collect();
    let mut out = vec![None; index.len()];
    let mut invalid = 0;
    for (key, value) in actions.iter() {
        let drone = key.extract::<String>().ok();
        let slot = drone.and_then(|id| index.get(id.as_str()).copied());
        let numbers: Option<Vec<f64>> = value.extract().ok();
        let action: Option<[f64; ACTION_LEN]> = numbers
            .and_then(|v| v.try_into().ok())
            .filter(|a: &[f64; ACTION_LEN]| a.iter().all(|v| v.is_finite()));
        match (slot, action) {
            (Some(i), Some(a)) => out[i] = Some(a),
            _ => invalid += 1,
        }
    }
    (out, invalid)
}

fn info_dict<'py>(py: Python<'py>, e: &Episode, step: StepInfo) -> PyResult<Bound<'py, PyDict>> {
    let info = PyDict::new(py);
    info.set_item("proposals_accepted", step.accepted)?;
    info.set_item("proposals_rejected", step.rejected)?;
    info.set_item("invalid_actions", step.invalid)?;
    // whole episode so far
    info.set_item("breaches", e.breaches())?;
    info.set_item("collisions", e.collisions())?;
    Ok(info)
}

fn record_of<'py>(py: Python<'py>, e: &Episode, arm: Option<&str>) -> PyResult<Bound<'py, PyAny>> {
    let record = py.detach(|| e.record(arm)).map_err(PyValueError::new_err)?;
    let json = serde_json::to_string(&record).map_err(|e| PyValueError::new_err(e.to_string()))?;
    py.import("json")?.call_method1("loads", (json,))
}

fn episode(
    scenario: &Bound<'_, PyAny>,
    seed: u64,
    faults: Option<&Bound<'_, PyAny>>,
    recovery: &str,
    layout_id: &str,
    terrain: Option<&Bound<'_, PyAny>>,
) -> PyResult<Episode> {
    let terrain: Option<Terrain> = terrain.map(|t| parse(t, "terrain")).transpose()?;
    let scenario =
        swarm::scenario_from_json(&dumps(scenario)?, terrain).map_err(PyValueError::new_err)?;
    let faults = match faults {
        Some(f) => parse(f, "fault schedule")?,
        None => FaultSchedule {
            id: "none".into(),
            held_out: false,
            events: Vec::new(),
        },
    };
    let recovery = match recovery {
        "none" => false,
        "cbba" => true,
        other => {
            return Err(PyValueError::new_err(format!(
                "recovery must be \"none\" or \"cbba\", not {other:?}"
            )));
        }
    };
    Episode::new(scenario, faults, seed, layout_id, recovery).map_err(PyValueError::new_err)
}

/// One swarm episode. `scenario` is an INTERFACE-01 §5 SwarmScenario dict,
/// `faults` a FaultSchedule dict, `recovery` "none" (the policy's job) or "cbba"
/// (the baseline auction).
#[pyclass]
struct SwarmEnv {
    episode: Episode,
}

#[pymethods]
impl SwarmEnv {
    #[new]
    #[pyo3(signature = (scenario, seed, *, faults=None, recovery="none", layout_id="l0", terrain=None))]
    fn new(
        scenario: &Bound<'_, PyAny>,
        seed: u64,
        faults: Option<&Bound<'_, PyAny>>,
        recovery: &str,
        layout_id: &str,
        terrain: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self {
            episode: episode(scenario, seed, faults, recovery, layout_id, terrain)?,
        })
    }

    fn reset<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.episode.reset().map_err(PyValueError::new_err)?;
        observations(py, &self.episode)
    }

    /// `(obs, reward, done, info)`; reward is the gain in true coverage.
    /// `actions[drone_id] = [d_east_m, d_north_m]` from the current waypoint.
    fn step<'py>(
        &mut self,
        py: Python<'py>,
        actions: &Bound<'py, PyDict>,
    ) -> PyResult<(Bound<'py, PyDict>, f64, bool, Bound<'py, PyDict>)> {
        let (actions, invalid) = actions_of(&self.episode, actions);
        let e = &mut self.episode;
        let mut step = py
            .detach(|| e.step(&actions))
            .map_err(PyValueError::new_err)?;
        step.invalid += invalid;
        Ok((
            observations(py, &self.episode)?,
            step.reward,
            step.done,
            info_dict(py, &self.episode, step)?,
        ))
    }

    /// The finished episode as a RunRecord dict. `policy_sha256` names the arm
    /// of a pinned policy that drove it.
    #[pyo3(signature = (*, policy_sha256=None))]
    fn record<'py>(
        &self,
        py: Python<'py>,
        policy_sha256: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let arm = policy_sha256
            .map(|sha| {
                let hex =
                    sha.len() == 64 && sha.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
                hex.then(|| format!("learned:{sha}"))
                    .ok_or_else(|| PyValueError::new_err("policy_sha256 is not a sha256"))
            })
            .transpose()?;
        record_of(py, &self.episode, arm.as_deref())
    }
}

/// Many episodes stepped in Rust threads. A finished one stays finished.
#[pyclass]
struct SwarmEnvBatch {
    episodes: Vec<Episode>,
}

fn same_len(n: usize, got: usize, what: &str) -> PyResult<()> {
    if n == got {
        Ok(())
    } else {
        Err(PyValueError::new_err(format!(
            "{got} {what} for {n} scenarios"
        )))
    }
}

#[pymethods]
impl SwarmEnvBatch {
    #[new]
    #[pyo3(signature = (
        scenarios, seeds, *, faults=None, recovery="none", layout_ids=None, terrain=None
    ))]
    fn new(
        scenarios: Vec<Bound<'_, PyAny>>,
        seeds: Vec<u64>,
        faults: Option<Vec<Bound<'_, PyAny>>>,
        recovery: &str,
        layout_ids: Option<Vec<String>>,
        terrain: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        same_len(scenarios.len(), seeds.len(), "seeds")?;
        if let Some(f) = &faults {
            same_len(scenarios.len(), f.len(), "fault schedules")?;
        }
        if let Some(l) = &layout_ids {
            same_len(scenarios.len(), l.len(), "layout ids")?;
        }
        let episodes = scenarios
            .iter()
            .zip(seeds)
            .enumerate()
            .map(|(i, (s, seed))| {
                let f = faults.as_ref().map(|f| &f[i]);
                let layout = layout_ids.as_ref().map_or("l0", |l| l[i].as_str());
                episode(s, seed, f, recovery, layout, terrain)
            })
            .collect::<PyResult<_>>()?;
        Ok(Self { episodes })
    }

    fn reset<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        for e in &mut self.episodes {
            e.reset().map_err(PyValueError::new_err)?;
        }
        let obs: PyResult<Vec<_>> = self.episodes.iter().map(|e| observations(py, e)).collect();
        PyList::new(py, obs?)
    }

    /// `(obs list, rewards float32, dones bool, info list)`, one action dict
    /// per environment.
    #[allow(clippy::type_complexity)]
    fn step<'py>(
        &mut self,
        py: Python<'py>,
        actions: Vec<Bound<'py, PyDict>>,
    ) -> PyResult<(
        Bound<'py, PyList>,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        Bound<'py, PyList>,
    )> {
        same_len(self.episodes.len(), actions.len(), "action dicts")?;
        let parsed: Vec<(Actions, u32)> = self
            .episodes
            .iter()
            .zip(&actions)
            .map(|(e, a)| actions_of(e, a))
            .collect();
        let episodes = &mut self.episodes;
        let steps: Result<Vec<StepInfo>, String> = py.detach(|| {
            episodes
                .par_iter_mut()
                .zip(&parsed)
                .map(|(e, (a, invalid))| {
                    e.step(a).map(|mut s| {
                        s.invalid += invalid;
                        s
                    })
                })
                .collect()
        });
        let steps = steps.map_err(PyValueError::new_err)?;
        let obs: PyResult<Vec<_>> = self.episodes.iter().map(|e| observations(py, e)).collect();
        let rewards: Vec<f32> = steps.iter().map(|s| s.reward as f32).collect();
        let dones = py.import("numpy")?.call_method1(
            "array",
            (steps.iter().map(|s| s.done).collect::<Vec<_>>(), "bool"),
        )?;
        let infos: PyResult<Vec<_>> = self
            .episodes
            .iter()
            .zip(&steps)
            .map(|(e, &s)| info_dict(py, e, s))
            .collect();
        Ok((
            PyList::new(py, obs?)?,
            array(py, &rewards)?,
            dones,
            PyList::new(py, infos?)?,
        ))
    }

    /// The RunRecord of finished environment `index`.
    fn record<'py>(&self, py: Python<'py>, index: usize) -> PyResult<Bound<'py, PyAny>> {
        let e = self
            .episodes
            .get(index)
            .ok_or_else(|| PyValueError::new_err("no such environment"))?;
        record_of(py, e, None)
    }
}

#[pymodule]
fn droneos_swarm(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<SwarmEnv>()?;
    m.add_class::<SwarmEnvBatch>()?;
    m.add("OBS_FIELDS", OBS_FIELDS.to_vec())?;
    m.add("ACTION_LENGTH", ACTION_LEN)?;
    m.add("INTERFACE_VERSION", droneos_metrics::INTERFACE_VERSION)?;
    m.add("__version__", droneos_engine::ENGINE_VERSION)?;
    Ok(())
}
