//! The INTERFACE-01 §5 `SwarmScenario` JSON turned into a [`SwarmScenario`].
//! What §5 does not carry is an assumption here, not a measurement.

use crate::{Drone, Split, SwarmScenario, cells_from_spec};
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::MissionSpec;
use droneos_engine::terrain::Terrain;
use droneos_harness::AirframeKind;
use droneos_harness::policy_arm::{ACTION_LEN, OBS_FIELDS};
use droneos_sim::comms::LinkParams;
use serde::Deserialize;
use serde_json::Value;

/// Assumption: distance between coverage cells along the pattern.
pub const CELL_SPACING_M: f64 = 50.0;
/// Assumption: cruise power of either airframe.
pub const CRUISE_POWER_W: f64 = 350.0;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Json {
    id: String,
    version: String,
    #[serde(default)]
    site_pack_id: Option<String>,
    #[serde(default)]
    synthetic: Option<Synthetic>,
    drones: Vec<JsonDrone>,
    objective: Objective,
    comms: Comms,
    envelope: Envelope,
    obs_spec: ObsSpec,
    action_spec: ActionSpec,
    budget: Budget,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Synthetic {
    #[serde(rename = "seed")]
    _seed: u64,
    #[serde(rename = "size_m")]
    _size_m: f64,
    relief_m: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonDrone {
    id: String,
    airframe: AirframeKind,
    battery_wh: f64,
    home: LatLon,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Objective {
    pattern: String,
    spec: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Comms {
    model: String,
    p_gb: f64,
    p_bg: f64,
    loss_good: f64,
    loss_bad: f64,
    latency_ms: f64,
    range_m: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObsSpec {
    fields: Vec<String>,
    length: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionSpec {
    kind: String,
    length: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Budget {
    t_max_s: f64,
}

/// `terrain` is needed for a `site_pack_id` scenario (the pack's
/// `terrain.json`) or a synthetic one with relief; flat synthetic ground is
/// at 0 m without it.
pub fn scenario_from_json(json: &str, terrain: Option<Terrain>) -> Result<SwarmScenario, String> {
    let fail = |why: String| format!("invalid scenario: {why}");
    let j: Json = serde_json::from_str(json).map_err(|e| fail(e.to_string()))?;
    let terrain = match (terrain, &j.site_pack_id, &j.synthetic) {
        (_, Some(_), Some(_)) | (_, None, None) => {
            return Err(fail("one of site_pack_id and synthetic".into()));
        }
        (Some(t), _, _) => t,
        (None, None, Some(s)) if s.relief_m == 0.0 => Terrain::default(),
        _ => return Err(fail("pass the terrain of this site".into())),
    };
    terrain.check().map_err(fail)?;
    if j.id.is_empty() || j.version.is_empty() {
        return Err(fail("id and version must not be empty".into()));
    }
    let Some(first) = j.drones.first() else {
        return Err(fail("no drones".into()));
    };
    let (home, airframe) = (first.home, first.airframe);
    let mut ids = std::collections::BTreeSet::new();
    if !j
        .drones
        .iter()
        .all(|d| !d.id.is_empty() && ids.insert(&d.id))
    {
        return Err(fail("every drone id must be unique and not empty".into()));
    }
    // negated so that NaN is refused too
    if j.drones
        .iter()
        .any(|d| !(d.home.lat.abs() <= 90.0 && d.home.lon.abs() <= 180.0))
    {
        return Err(fail("a drone home is not a latitude and longitude".into()));
    }
    // ponytail: one airframe per swarm; per-drone frames when an experiment mixes them
    if j.drones.iter().any(|d| d.airframe != airframe) {
        return Err(fail("all drones must share one airframe".into()));
    }
    if j.drones
        .iter()
        .any(|d| !(d.battery_wh.is_finite() && d.battery_wh > 0.0))
    {
        return Err(fail("battery_wh must be positive".into()));
    }
    if j.obs_spec.length != OBS_FIELDS.len() || j.obs_spec.fields != OBS_FIELDS {
        return Err(fail(format!("obs_spec must list {OBS_FIELDS:?}")));
    }
    if j.action_spec.kind != "waypoint_proposal" || j.action_spec.length != ACTION_LEN {
        return Err(fail(format!(
            "action_spec must be a waypoint_proposal of length {ACTION_LEN}"
        )));
    }
    if j.comms.model != "gilbert_elliott" {
        return Err(fail("comms model must be gilbert_elliott".into()));
    }
    if j.objective.spec["pattern"].as_str() != Some(j.objective.pattern.as_str()) {
        return Err(fail("pattern must equal spec.pattern".into()));
    }
    let speed_mps = j.objective.spec["speed_mps"]
        .as_f64()
        .ok_or_else(|| fail("spec.speed_mps is missing".into()))?;
    let spec: MissionSpec =
        serde_json::from_value(j.objective.spec).map_err(|e| fail(e.to_string()))?;
    let cells = cells_from_spec(&spec, home, &terrain, CELL_SPACING_M).map_err(fail)?;
    Ok(SwarmScenario {
        id: j.id,
        drones: j
            .drones
            .into_iter()
            .map(|d| Drone {
                id: d.id,
                home: d.home,
                battery_wh: d.battery_wh,
            })
            .collect(),
        terrain,
        envelope: j.envelope,
        airframe,
        cruise_power_w: CRUISE_POWER_W,
        speed_mps,
        cells,
        split: Split::Strips,
        comms: LinkParams {
            p_gb: j.comms.p_gb,
            p_bg: j.comms.p_bg,
            loss_good: j.comms.loss_good,
            loss_bad: j.comms.loss_bad,
            latency_ms: j.comms.latency_ms,
            jitter_ms: 0.0,
            ber: 0.0,
            range_m: j.comms.range_m,
        },
        t_max_s: j.budget.t_max_s,
    })
}
