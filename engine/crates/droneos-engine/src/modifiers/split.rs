//! `split_by_battery`: cut a compiled route into flights (WAVE-09 T09.6).
//!
//! Each flight takes as many waypoints as the validator says one battery can fly,
//! transit included. The next flight starts on the last waypoint of the one
//! before, so the leg between waypoints (where coverage happens) is never lost.

use crate::geo::LatLon;
use crate::mission_v2::{EngineWaypoint, to_validator_mission};
use crate::patterns::Battery;
use crate::transit::{TransitContext, add_transit};
use crate::validate::{Constraints, Site, ViolationCode, validate};
use std::ops::Range;

/// Everything a flight's cost depends on.
#[derive(Clone, Copy, Debug)]
pub struct SplitContext<'a> {
    /// Each flight gets transit from this; a candidate flight is costed with
    /// `transit::add_transit` applied, as it will be flown.
    pub transit: TransitContext<'a>,
    pub battery: Battery,
    pub speed_mps: f64,
    /// Cap on all flights together, transit included.
    pub max_waypoints: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// Index ranges into the route, one per flight, in order. The first starts at
    /// 0, the last ends at `route.len()`; a flight may repeat the end of the one
    /// before to resume there. `range.start` is recorded as `resume_index`.
    pub flights: Vec<Range<usize>>,
    pub warnings: Vec<String>,
}

/// The validator's own verdict on one flight, from home and back. Only its
/// battery rule is read, so the other limits are set out of the way.
fn fits_battery(flight: &[EngineWaypoint], ctx: &SplitContext) -> bool {
    let corner = |lat, lon| LatLon::new(lat, lon);
    let site = Site {
        home: ctx.transit.home,
        constraints: Constraints {
            // the whole world, so no waypoint produces a geofence violation
            geofence: vec![
                corner(-90.0, -180.0),
                corner(-90.0, 180.0),
                corner(90.0, 180.0),
                corner(90.0, -180.0),
            ],
            no_fly: vec![],
            ceiling_m: f64::MAX,
            min_alt_m: f64::MIN,
            max_waypoints: usize::MAX,
            max_leg_m: f64::MAX,
            battery_wh: ctx.battery.battery_wh,
            cruise_power_w: ctx.battery.cruise_power_w,
            reserve_pct: ctx.battery.reserve_pct,
        },
    };
    validate(&to_validator_mission(flight, ctx.speed_mps), &site, None)
        .violations
        .iter()
        .all(|v| v.code != ViolationCode::Battery)
}

/// End of the longest flight that starts at `start`; `start` if not even one
/// waypoint fits.
fn reach(route: &[EngineWaypoint], start: usize, ctx: &SplitContext) -> usize {
    let mut best = start;
    for end in start + 1..=route.len() {
        let part = &route[start..end];
        // Without transit the cost only grows with more waypoints, and transit
        // only adds to it: once this fails, no longer flight can fit. With
        // transit it can dip (a later end may need less climb), so go on.
        if !fits_battery(part, ctx) {
            break;
        }
        if fits_battery(&add_transit(part, &ctx.transit).waypoints, ctx) {
            best = end;
        }
    }
    best
}

/// `route` is the compiler's output, without transit.
///
/// Errors when a waypoint, or a leg between two, cannot be flown on one battery.
pub fn split_by_battery(route: &[EngineWaypoint], ctx: &SplitContext) -> Result<Split, String> {
    let n = route.len();
    let mut flights = Vec::new();
    let mut start = 0;
    loop {
        let end = reach(route, start, ctx);
        if end < n && end < start + 2 {
            let what = if end == start {
                format!("{} cannot be flown", route[start].id)
            } else {
                format!("leg {}->{} cannot be flown", route[start].id, route[end].id)
            };
            return Err(format!(
                "split_by_battery: {what} from home and back on one battery"
            ));
        }
        flights.push(start..end);
        if end == n {
            break;
        }
        start = end - 1;
    }
    // ponytail: the last waypoint of a flight is flown again by the next one, so
    // its photo or hold repeats; per-pattern resume rules would avoid that.
    Ok(Split {
        flights,
        warnings: vec![],
    })
}
