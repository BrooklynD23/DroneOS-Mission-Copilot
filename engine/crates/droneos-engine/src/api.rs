//! JSON-in / JSON-out boundary shared by every binding. Errors are plain strings
//! so each binding maps them to its own exception type.
//!
//! ponytail: JSON copies cost ~O(waypoints); fine up to thousands of waypoints.
//! Upgrade path for meshes and swarm batches: typed arrays / zero-copy buffers.

use crate::envelope_compile::{EnvelopeSite, default_envelope};
use crate::mission_v2::CompiledMission;
use crate::patterns::{CompileInput, DEFAULT_MIN_CLEARANCE_M, MAX_BUILDINGS, in_range, point};
use crate::pipeline;
use crate::terrain::Terrain;
use crate::validate::{AglLimits, Mission, Site, ValidationResult, validate};
use crate::validate_ext::{ObstacleInput, check_obstacles, check_site};
use serde::Deserialize;

/// Input size cap: room for a site pack's `terrain.json` and `surface.json`
/// (2 MB each, capped by the pack writer) plus about 4 MB of buildings.
pub const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;

pub fn compile(input: &CompileInput) -> Result<CompiledMission, String> {
    point("home", input.home)?;
    input.terrain.check()?;
    in_range("buildings length", input.buildings.len(), 0, MAX_BUILDINGS)?;
    // some compilers read the buildings, so check them first
    let clearance = input.min_clearance_m.unwrap_or(DEFAULT_MIN_CLEARANCE_M);
    in_range("min_clearance_m", clearance, 0.1, 100.0)?;
    check_site(&input.buildings, input.surface.as_ref(), clearance)?;
    let route = input.spec.compile_in(input)?;
    pipeline::finish(input, route)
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

/// `CompileInput` JSON, plus an optional `envelope_site` (`EnvelopeSite`): with
/// it the output carries the default contingency envelope.
pub fn compile_json(json: &str) -> Result<String, String> {
    let invalid = |e: serde_json::Error| format!("invalid input: {e}");
    let mut value: serde_json::Value = parse(json)?;
    let site = value
        .as_object_mut()
        .and_then(|o| o.remove("envelope_site"))
        .map(EnvelopeSite::deserialize)
        .transpose()
        .map_err(invalid)?;
    let input = CompileInput::deserialize(value).map_err(invalid)?;
    let mut out = compile(&input)?;
    if let Some(site) = site {
        out.envelope = Some(default_envelope(
            &out,
            &site,
            input.home,
            input.limits.as_ref(),
        )?);
    }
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

/// `ObstacleInput` JSON in, a JSON array of `ObstacleViolation` out.
pub fn check_obstacles_json(json: &str) -> Result<String, String> {
    let input: ObstacleInput = parse(json)?;
    let out = check_obstacles(&input)?;
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
