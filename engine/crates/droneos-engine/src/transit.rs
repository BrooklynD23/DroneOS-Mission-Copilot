//! Transit altitude: when a straight leg from or to home would break terrain
//! clearance, climb above home, cross level, and descend. Applied once per
//! flight by `pipeline`, never by a pattern. Legs between waypoints are the
//! compilers' business.
//!
//! Only bare-earth terrain is climbed over. Buildings and the canopy surface are
//! not avoided; `pipeline` warns when a leg comes too close to them.

use crate::geo::{LatLon, haversine_m};
use crate::mission_v2::{Action, EngineWaypoint};
use crate::terrain::Terrain;
use crate::validate::{AglLimits, flight_time_s, ground_range, home_leg_breaches};

/// Added to the required clearance so rounding never lands a hair below it.
const MARGIN_M: f64 = 0.5;

/// What transit needs to know about the site.
#[derive(Clone, Copy, Debug)]
pub struct TransitContext<'a> {
    pub home: LatLon,
    pub terrain: &'a Terrain,
    pub agl: AglLimits,
    pub ceiling_m: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Transited {
    /// The flight with its transit waypoints; ids are not yet renumbered.
    pub waypoints: Vec<EngineWaypoint>,
    /// Transit waypoints added at the start and at the end.
    pub out: usize,
    pub back: usize,
    pub warnings: Vec<String>,
}

pub fn add_transit(flight: &[EngineWaypoint], ctx: &TransitContext) -> Transited {
    let mut warnings = Vec::new();
    let mut end = |w: Option<&EngineWaypoint>, landing| {
        w.map_or_else(Vec::new, |w| home_leg(w, ctx, landing, &mut warnings))
    };
    let out = end(flight.first(), false);
    let mut back = end(flight.last(), true);
    back.reverse();
    let (n_out, n_back) = (out.len(), back.len());
    Transited {
        waypoints: out.into_iter().chain(flight.to_vec()).chain(back).collect(),
        out: n_out,
        back: n_back,
        warnings,
    }
}

/// Transit points for the home leg ending at `w`, ordered from home.
fn home_leg(
    w: &EngineWaypoint,
    ctx: &TransitContext,
    landing: bool,
    warnings: &mut Vec<String>,
) -> Vec<EngineWaypoint> {
    let (t, home, lim) = (ctx.terrain, ctx.home, ctx.agl);
    let p = LatLon::new(w.lat, w.lon);
    if !home_leg_breaches(t, lim, home, p, w.alt_rel_home_m, landing) {
        return Vec::new();
    }
    let leg = if landing {
        format!("{}->home", w.id)
    } else {
        format!("home->{}", w.id)
    };
    let home_ground = t.elevation(home);
    if home_ground + w.alt_rel_home_m - t.elevation(p) < lim.min_agl_m - 1e-6 {
        warnings.push(format!(
            "{} is below the minimum {} m above ground; transit cannot fix leg {leg}",
            w.id, lim.min_agl_m
        ));
        return Vec::new();
    }
    let (lo, hi) = ground_range(t, home, p);
    let safe = hi - home_ground + lim.min_agl_m + MARGIN_M;
    let fits = |alt: f64| {
        ctx.ceiling_m.is_none_or(|c| alt <= c) && home_ground + alt - lo <= lim.max_agl_m
    };
    // Prefer crossing at the waypoint's own altitude when that is high enough.
    let Some(alt) = [safe.max(w.alt_rel_home_m), safe]
        .into_iter()
        .find(|a| fits(*a))
    else {
        let ceiling = ctx
            .ceiling_m
            .map_or_else(String::new, |c| format!(", ceiling {c} m"));
        warnings.push(format!(
            "no transit height for leg {leg}: it needs {safe:.1} m above home, over the limits (max {} m above ground{ceiling})",
            lim.max_agl_m
        ));
        return Vec::new();
    };
    let at = |ll: LatLon| EngineWaypoint {
        id: String::new(),
        lat: ll.lat,
        lon: ll.lon,
        alt_amsl_m: home_ground + alt,
        alt_agl_m: home_ground + alt - t.elevation(ll),
        alt_rel_home_m: alt,
        action: Action::None,
        gimbal: None,
        hold_s: None,
        yaw_deg: None,
    };
    let mut pts = vec![at(home)];
    if (alt - w.alt_rel_home_m).abs() > 0.01 {
        pts.push(at(p));
    }
    pts
}

/// The validator's battery-model time for one flight, home and back.
pub fn flight_seconds(home: LatLon, flight: &[EngineWaypoint], speed_mps: f64) -> f64 {
    let stops: Vec<LatLon> = std::iter::once(home)
        .chain(flight.iter().map(|w| LatLon::new(w.lat, w.lon)))
        .chain(std::iter::once(home))
        .collect();
    let route_m = stops.windows(2).map(|w| haversine_m(w[0], w[1])).sum();
    let max_alt = flight.iter().map(|w| w.alt_rel_home_m).fold(0.0, f64::max);
    let hold_s = flight.iter().filter_map(|w| w.hold_s).sum();
    flight_time_s(route_m, max_alt, hold_s, speed_mps)
}
