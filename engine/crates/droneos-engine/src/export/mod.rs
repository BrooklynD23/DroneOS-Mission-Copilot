//! Exporters (PLAN-11 §8): an approved `CompiledMission` as a QGroundControl
//! `.plan` or a DJI WPML `.kmz`. Pure functions, bytes out.
//!
//! UNVERIFIED: the field names follow the QGroundControl plan format and DJI
//! WPML as written from memory. Neither vendor's documentation was reachable and
//! neither file has been loaded into QGroundControl or a DJI app.
//!
//! Only the mission's own waypoints are written: no take-off, return or landing
//! item is added, because the autopilot's versions of those are not what the
//! validator checked.

mod qgc;
pub mod sha256;
mod wpml;
pub mod zip;

use crate::api::MAX_INPUT_BYTES;
use crate::geo::LatLon;
use crate::mission_v2::{CompiledMission, EngineWaypoint};
use serde::Deserialize;

pub const NOT_FOR_FLIGHT: &str = "Simulation-validated only. Not validated for flight.";

/// The site pack's `regulatory` block.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regulatory {
    pub flight_prohibited: bool,
    pub authority: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub ring: Vec<LatLon>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportInput {
    pub mission: CompiledMission,
    pub home: LatLon,
    pub speed_mps: f64,
    /// Inclusion fence (`.plan` only; the WPML files carry none).
    #[serde(default)]
    pub geofence: Vec<LatLon>,
    #[serde(default)]
    pub no_fly: Vec<Zone>,
    #[serde(default)]
    pub regulatory: Option<Regulatory>,
    /// 0-based flight to export; required when the mission is split.
    #[serde(default)]
    pub flight: Option<usize>,
}

/// What a writer needs: the waypoints of one flight and the labels.
struct Plan<'a> {
    input: &'a ExportInput,
    waypoints: &'a [EngineWaypoint],
    /// Distance trigger: metres, then the first and last waypoint index it
    /// covers (transit waypoints excluded).
    trigger: Option<(f64, usize, usize)>,
    labels: String,
}

/// SHA-256 of the engine's own serialization of the whole approved mission, so
/// the caller's key order and spacing do not matter.
pub fn mission_sha256(mission: &CompiledMission) -> String {
    // strings, numbers and a string-keyed map: serialization cannot fail
    sha256::hex(&serde_json::to_vec(mission).unwrap_or_default())
}

fn coordinate(what: &str, p: LatLon) -> Result<(), String> {
    if (-90.0..=90.0).contains(&p.lat) && (-180.0..=180.0).contains(&p.lon) {
        Ok(())
    } else {
        Err(format!("{what} is not a valid lat/lon"))
    }
}

fn plan(input: &ExportInput) -> Result<Plan<'_>, String> {
    let m = &input.mission;
    if !(1..=999).contains(&m.waypoints.len()) {
        return Err("mission needs 1..999 waypoints".into());
    }
    if !(1.0..=25.0).contains(&input.speed_mps) {
        return Err("speed_mps must be within 1..25".into());
    }
    coordinate("home", input.home)?;
    for w in &m.waypoints {
        coordinate("waypoint", LatLon::new(w.lat, w.lon))?;
    }
    let zones = input.no_fly.iter().flat_map(|z| &z.ring);
    for p in input.geofence.iter().chain(zones) {
        coordinate("fence vertex", *p)?;
    }

    let meta = |k: &str| m.meta.get(k).copied();
    let count = |k: &str| meta(k).map_or(0, |v| v as usize);
    let (waypoints, out, back) = match (&m.flights, input.flight) {
        (None, None | Some(0)) => (
            &m.waypoints[..],
            count("transit_out"),
            count("transit_back"),
        ),
        (None, Some(_)) => return Err("flight is out of range".into()),
        (Some(_), None) => {
            return Err("mission is split: choose a flight (one file per battery)".into());
        }
        (Some(flights), Some(i)) => {
            let f = flights.get(i).ok_or("flight is out of range")?;
            let slice = f
                .first
                .checked_add(f.count)
                .and_then(|end| m.waypoints.get(f.first..end))
                .filter(|s| !s.is_empty())
                .ok_or("flight does not match the waypoints")?;
            (slice, f.transit_out, f.transit_back)
        }
    };
    let trigger = meta("trigger_distance_m")
        .filter(|d| *d > 0.0)
        .zip(waypoints.len().checked_sub(back.saturating_add(1)))
        .filter(|(_, last)| out <= *last)
        .map(|(d, last)| (d, out, last));

    let mut labels = NOT_FOR_FLIGHT.to_string();
    if let Some(r) = input.regulatory.as_ref().filter(|r| r.flight_prohibited) {
        labels += &format!("\nFLIGHT PROHIBITED AT THIS SITE: {}", r.authority);
    }
    labels += &format!("\nCompiledMission SHA-256: {}", mission_sha256(m));
    Ok(Plan {
        input,
        waypoints,
        trigger,
        labels,
    })
}

/// `format`: `"qgc"` (`.plan` JSON) or `"kmz"` (DJI WPML).
pub fn export(input: &ExportInput, format: &str) -> Result<Vec<u8>, String> {
    match format {
        "qgc" => qgc::write(&plan(input)?),
        "kmz" => Ok(wpml::write(&plan(input)?)),
        other => Err(format!("unknown export format: {other}")),
    }
}

pub fn export_json(json: &str, format: &str) -> Result<Vec<u8>, String> {
    if json.len() > MAX_INPUT_BYTES {
        return Err(format!("input is over the {MAX_INPUT_BYTES} byte limit"));
    }
    let input: ExportInput =
        serde_json::from_str(json).map_err(|e| format!("invalid input: {e}"))?;
    export(&input, format)
}
