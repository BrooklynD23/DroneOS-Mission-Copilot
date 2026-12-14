//! WASM binding. Build: `cargo build -p droneos-engine-wasm --target wasm32-unknown-unknown --profile wasm`
//! then `wasm-bindgen --target web|nodejs` (wasm-pack is not used; see RESEARCH-04 §A).

use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_name = compileMission)]
pub fn compile_mission(input_json: &str) -> Result<String, JsError> {
    droneos_engine::api::compile_json(input_json).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen(js_name = validateMission)]
pub fn validate_mission(input_json: &str) -> Result<String, JsError> {
    droneos_engine::api::validate_json(input_json).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen(js_name = engineVersion)]
pub fn engine_version() -> String {
    droneos_engine::ENGINE_VERSION.to_string()
}
