//! Local replanner: drop the least important remaining segments until the rest,
//! plus the way home (the engine's transit), passes the engine validator against
//! the envelope.

use crate::types::Airframe;
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{LatLon, haversine_m};
use droneos_engine::mission_v2::{Action, EngineWaypoint, to_validator_mission};
use droneos_engine::terrain::Terrain;
use droneos_engine::transit::{TransitContext, add_transit};
use droneos_engine::validate::{
    AglLimits, Constraints, NoFlyZone, Site, ViolationCode, flight_time_s, validate,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub id: String,
    pub waypoints: Vec<EngineWaypoint>,
}

pub struct Request<'a> {
    pub envelope: &'a Envelope,
    pub terrain: &'a Terrain,
    pub home: LatLon,
    pub airframe: Airframe,
    pub from: LatLon,
    /// Metres above home ground.
    pub from_alt_rel_m: f64,
    pub battery_pct: f64,
    /// E.g. the time until sigma would exceed its limit.
    pub max_flight_s: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Waypoints still to fly; home follows the last one.
    pub route: Vec<EngineWaypoint>,
    pub skipped: Vec<String>,
}

fn agl(env: &Envelope) -> AglLimits {
    AglLimits {
        min_agl_m: env.agl_band_m[0],
        max_agl_m: env.agl_band_m[1],
    }
}

/// Engine validator verdict for flying `from` -> `route` -> home.
pub fn check_route(r: &Request, route: &[EngineWaypoint]) -> Result<(), String> {
    let ground = r.terrain.elevation(r.from);
    let home_ground = r.terrain.elevation(r.home);
    let start = EngineWaypoint {
        id: "here".into(),
        lat: r.from.lat,
        lon: r.from.lon,
        alt_amsl_m: home_ground + r.from_alt_rel_m,
        alt_agl_m: home_ground + r.from_alt_rel_m - ground,
        alt_rel_home_m: r.from_alt_rel_m,
        action: Action::None,
        gimbal: None,
        hold_s: None,
        yaw_deg: None,
    };
    let mut wps = vec![start];
    wps.extend_from_slice(route);
    let site = Site {
        home: r.home,
        constraints: Constraints {
            geofence: r.envelope.hard_fence.clone(),
            no_fly: r
                .envelope
                .no_fly
                .iter()
                .map(|z| NoFlyZone {
                    id: z.id.clone(),
                    name: z.name.clone(),
                    ring: z.ring.clone(),
                })
                .collect(),
            ceiling_m: f64::MAX,
            min_alt_m: f64::MIN,
            max_waypoints: usize::MAX,
            max_leg_m: f64::MAX,
            // energy is checked below, from here rather than from home
            battery_wh: f64::MAX,
            cruise_power_w: 0.0,
            reserve_pct: 0.0,
        },
    };
    let mission = to_validator_mission(&wps, r.airframe.speed_mps);
    let result = validate(&mission, &site, Some((r.terrain, agl(r.envelope))));
    // leg 0 is the validator's home->here leg, which nobody flies
    if let Some(v) = result
        .violations
        .iter()
        .find(|v| v.leg != Some(0) && v.code != ViolationCode::Battery)
    {
        return Err(v.detail.clone());
    }
    let stops: Vec<LatLon> = wps
        .iter()
        .map(|w| LatLon::new(w.lat, w.lon))
        .chain([r.home])
        .collect();
    let route_m = stops.windows(2).map(|w| haversine_m(w[0], w[1])).sum();
    let top = wps.iter().map(|w| w.alt_rel_home_m).fold(0.0, f64::max);
    let holds = wps.iter().filter_map(|w| w.hold_s).sum();
    let secs = flight_time_s(route_m, top, holds, r.airframe.speed_mps);
    let spare = r.battery_pct - r.envelope.battery_floor.margin_pct;
    if !(secs * r.airframe.pct_per_s() <= spare) {
        return Err("battery".into());
    }
    if r.max_flight_s.is_some_and(|m| secs > m) {
        return Err("time budget".into());
    }
    Ok(())
}

/// `None`: not even the way home passes.
pub fn replan(r: &Request, remaining: &[Segment]) -> Option<Plan> {
    let rank = |id: &str| {
        let p = &r.envelope.objective_priority;
        p.iter().position(|x| x == id).unwrap_or(p.len())
    };
    let mut kept: Vec<&Segment> = remaining.iter().collect();
    let mut skipped = Vec::new();
    loop {
        let mut route: Vec<EngineWaypoint> =
            kept.iter().flat_map(|s| s.waypoints.clone()).collect();
        let ctx = TransitContext {
            home: r.home,
            terrain: r.terrain,
            agl: agl(r.envelope),
            ceiling_m: None,
        };
        let transit = add_transit(&route, &ctx);
        let n = transit.waypoints.len();
        route.extend_from_slice(&transit.waypoints[n - transit.back..]);
        if check_route(r, &route).is_ok() {
            return Some(Plan { route, skipped });
        }
        // lowest priority goes first; among equals, the latest
        let drop = (0..kept.len()).max_by_key(|&i| (rank(&kept[i].id), i))?;
        skipped.push(kept.remove(drop).id.clone());
    }
}
