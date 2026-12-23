//! Python binding (abi3, Python >= 3.12). Build: `maturin develop` or `maturin build`.

use harness::{Arm, Env, Scenario};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::collections::HashMap;

#[pyfunction]
fn compile_mission(input_json: &str) -> PyResult<String> {
    engine::api::compile_json(input_json).map_err(PyValueError::new_err)
}

#[pyfunction]
fn validate_mission(input_json: &str) -> PyResult<String> {
    engine::api::validate_json(input_json).map_err(PyValueError::new_err)
}

/// Single-drone closed loop (TIER A SIM, INTERFACE-01 §3), onboard arm. One
/// step is one second. The observation of drone "d1" is `[east_m, north_m,
/// agl_m, sigma_m, battery_pct, link_age_s, coverage, rung]`, position from
/// the runtime's estimate. An action is a waypoint proposal `[east_m, north_m,
/// agl_m]`, flown only if the validator and the guard pass it. Faults come from
/// the optional `faults` schedule of the scenario.
#[pyclass]
struct SimEnv {
    scenario: Scenario,
    seed: u64,
    env: Env,
}

type Obs = HashMap<&'static str, Vec<f32>>;

fn new_env(scenario: &Scenario, seed: u64) -> PyResult<Env> {
    let faults = scenario.faults.clone().unwrap_or_else(|| {
        harness::preset_schedules()
            .into_iter()
            .find(|s| s.id == "none")
            .expect("preset \"none\"")
    });
    Env::new(scenario, &faults, seed, Arm::Onboard).map_err(PyValueError::new_err)
}

fn obs_of(env: &Env) -> Obs {
    HashMap::from([("d1", env.observe().to_vec())])
}

#[pymethods]
impl SimEnv {
    #[new]
    fn new(scenario: &Bound<'_, PyDict>, seed: u64) -> PyResult<Self> {
        let json: String = scenario
            .py()
            .import("json")?
            .call_method1("dumps", (scenario,))?
            .extract()?;
        let scenario: Scenario = serde_json::from_str(&json)
            .map_err(|e| PyValueError::new_err(format!("invalid scenario: {e}")))?;
        let env = new_env(&scenario, seed)?;
        Ok(Self {
            scenario,
            seed,
            env,
        })
    }

    fn reset(&mut self) -> PyResult<Obs> {
        self.env = new_env(&self.scenario, self.seed)?;
        Ok(obs_of(&self.env))
    }

    /// `(obs, reward, done, info)`; reward is the coverage gained.
    fn step<'py>(
        &mut self,
        py: Python<'py>,
        actions: HashMap<String, [f64; 3]>,
    ) -> PyResult<(Obs, f64, bool, Bound<'py, PyDict>)> {
        if let Some(other) = actions.keys().find(|k| *k != "d1") {
            return Err(PyValueError::new_err(format!("unknown drone {other:?}")));
        }
        let out = self.env.step(actions.get("d1").copied());
        let info = PyDict::new(py);
        info.set_item("proposal_accepted", out.accepted)?;
        Ok((obs_of(&self.env), out.reward, out.done, info))
    }

    /// The run so far as a RunRecord dict.
    fn record<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let json = serde_json::to_string(&self.env.record())
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        py.import("json")?.call_method1("loads", (json,))
    }
}

#[pymodule]
fn droneos_engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(compile_mission, m)?)?;
    m.add_function(wrap_pyfunction!(validate_mission, m)?)?;
    m.add_class::<SimEnv>()?;
    m.add("__version__", engine::ENGINE_VERSION)?;
    Ok(())
}
