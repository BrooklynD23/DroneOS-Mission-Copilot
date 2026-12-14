//! Python binding (abi3, Python >= 3.12). Build: `maturin develop` or `maturin build`.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

#[pyfunction]
fn compile_mission(input_json: &str) -> PyResult<String> {
    engine::api::compile_json(input_json).map_err(PyValueError::new_err)
}

#[pyfunction]
fn validate_mission(input_json: &str) -> PyResult<String> {
    engine::api::validate_json(input_json).map_err(PyValueError::new_err)
}

#[pymodule]
fn droneos_engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(compile_mission, m)?)?;
    m.add_function(wrap_pyfunction!(validate_mission, m)?)?;
    m.add("__version__", engine::ENGINE_VERSION)?;
    Ok(())
}
