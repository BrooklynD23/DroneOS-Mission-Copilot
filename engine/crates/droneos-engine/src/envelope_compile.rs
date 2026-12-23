//! The default contingency envelope (PLAN-12 §4, WAVE-14 T14.3) for a compiled
//! route and the site it is flown on. The operator approves it with the route.
//!
//! The defaults below are design assumptions, not measured or regulatory values.

use crate::envelope::{BatteryFloor, BatteryFloorMode, Contingency, Envelope, Zone};
use crate::geo::{LatLon, haversine_m, point_in_ring, ring_xy};
use crate::mission_v2::CompiledMission;
use crate::patterns::{Battery, Limits};
use crate::validate::flight_time_s;
use serde::{Deserialize, Serialize};

/// Assumption: longest time without ground link.
pub const DEFAULT_T_LINK_MAX_S: f64 = 60.0;
/// Assumption: largest horizontal position uncertainty (1 sigma).
pub const DEFAULT_SIGMA_MAX_M: f64 = 10.0;
/// Assumption: battery margin when the caller gives no battery limits.
pub const DEFAULT_MARGIN_PCT: f64 = 20.0;

/// What the envelope takes from the site. Without it there is no fence to
/// approve, so `compile` then returns no envelope.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeSite {
    pub geofence: Vec<LatLon>,
    pub no_fly: Vec<Zone>,
    /// `[min, max]` height above ground.
    pub agl_band_m: [f64; 2],
    /// Pre-approved landing points. Empty: home.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landing_sites: Vec<LatLon>,
}

pub fn default_envelope(
    mission: &CompiledMission,
    site: &EnvelopeSite,
    home: LatLon,
    limits: Option<&Limits>,
) -> Result<Envelope, String> {
    let fence = ring_xy(&site.geofence);
    let approved = |p: &LatLon| {
        point_in_ring(p.xy(), &fence)
            && !site
                .no_fly
                .iter()
                .any(|z| point_in_ring(p.xy(), &ring_xy(&z.ring)))
    };
    let mut landing_sites = match site.landing_sites.as_slice() {
        [] => vec![home],
        given => given.to_vec(),
    };
    landing_sites.retain(approved);

    // A segment is named by the objective waypoint that ends it. A split route
    // flies its resume point twice; it is one objective.
    let mut route = mission.pattern_waypoints();
    route.dedup_by(|a, b| (a.lat, a.lon, a.alt_amsl_m) == (b.lat, b.lon, b.alt_amsl_m));

    let envelope = Envelope {
        hard_fence: site.geofence.clone(),
        no_fly: site.no_fly.clone(),
        agl_band_m: site.agl_band_m,
        battery_floor: BatteryFloor {
            mode: BatteryFloorMode::DynamicRth,
            margin_pct: limits
                .and_then(|l| l.battery)
                .map_or(DEFAULT_MARGIN_PCT, |b| b.reserve_pct),
        },
        t_link_max_s: DEFAULT_T_LINK_MAX_S,
        sigma_max_m: DEFAULT_SIGMA_MAX_M,
        landing_sites,
        allowed: vec![
            Contingency::Continue,
            Contingency::ContinueDegraded,
            Contingency::SkipSegment,
            Contingency::HoldForLink,
            Contingency::Rth,
            Contingency::LandSite,
            Contingency::LandNow,
        ],
        objective_priority: route.iter().map(|w| w.id.clone()).collect(),
    };
    envelope.check()?;
    Ok(envelope)
}

/// The dynamic floor at a point: the margin plus the energy to fly from there
/// to home or the nearest landing site, by the validator's battery model.
///
/// ponytail: a straight line, no detour round no-fly zones or terrain, and the
/// model's full climb and descent although the aircraft is already up. The
/// onboard replanner must use the length of its validated return path instead.
pub fn battery_floor_wh(
    envelope: &Envelope,
    home: LatLon,
    from: LatLon,
    alt_rel_home_m: f64,
    battery: &Battery,
    speed_mps: f64,
) -> f64 {
    let dist = envelope
        .landing_sites
        .iter()
        .map(|p| haversine_m(from, *p))
        .fold(haversine_m(from, home), f64::min);
    let time_s = flight_time_s(dist, alt_rel_home_m.abs(), 0.0, speed_mps);
    time_s / 3600.0 * battery.cruise_power_w
        + envelope.battery_floor.margin_pct / 100.0 * battery.battery_wh
}
