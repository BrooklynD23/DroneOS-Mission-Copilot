//! JSON-in / JSON-out boundary shared by every binding. Errors are plain strings
//! so each binding maps them to its own exception type.
//!
//! ponytail: JSON copies cost ~O(waypoints); fine up to thousands of waypoints.
//! Upgrade path for meshes and swarm batches: typed arrays / zero-copy buffers.

use crate::spec::{CompileInput, CompiledMission, MissionSpec};
use crate::survey::compile_area_survey;
use crate::terrain::Terrain;
use crate::validate::{AglLimits, Mission, Site, ValidationResult, validate};
use serde::Deserialize;

/// Input size cap, mirroring the API's body cap (a DEM crop dominates).
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;

pub fn compile(input: &CompileInput) -> Result<CompiledMission, String> {
    match &input.spec {
        MissionSpec::AreaSurvey(s) => {
            compile_area_survey(s, input.home, &input.terrain, input.max_waypoints)
        }
    }
}

fn parse<'a, T: Deserialize<'a>>(json: &'a str) -> Result<T, String> {
    if json.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "input is {} bytes; limit {MAX_INPUT_BYTES}",
            json.len()
        ));
    }
    serde_json::from_str(json).map_err(|e| format!("invalid input: {e}"))
}

pub fn compile_json(json: &str) -> Result<String, String> {
    let input: CompileInput = parse(json)?;
    let out = compile(&input)?;
    serde_json::to_string(&out).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidateInput {
    pub mission: Mission,
    pub site: Site,
    #[serde(default)]
    pub terrain: Option<Terrain>,
    #[serde(default)]
    pub agl: Option<AglLimits>,
}

pub fn validate_input(input: &ValidateInput) -> Result<ValidationResult, String> {
    let t = match (&input.terrain, input.agl) {
        (Some(t), Some(a)) => {
            t.check()?;
            Some((t, a))
        }
        (None, None) => None,
        _ => return Err("terrain and agl must be given together".into()),
    };
    Ok(validate(&input.mission, &input.site, t))
}

pub fn validate_json(json: &str) -> Result<String, String> {
    let input: ValidateInput = parse(json)?;
    let out = validate_input(&input)?;
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
