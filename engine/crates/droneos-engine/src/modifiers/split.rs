//! `split_by_battery`: cut a compiled route into flights (WAVE-09 T09.6).
//! Stub: returns the whole route as one flight and says so.

use crate::mission_v2::EngineWaypoint;
use crate::patterns::Battery;
use crate::transit::TransitContext;
use std::ops::Range;

/// Everything a flight's cost depends on.
#[derive(Clone, Copy, Debug)]
pub struct SplitContext<'a> {
    /// Each flight gets transit from this; use `transit::add_transit` and
    /// `transit::flight_seconds` to cost a candidate flight as it will be flown.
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

/// `route` is the compiler's output, without transit.
pub fn split_by_battery(route: &[EngineWaypoint], _ctx: &SplitContext) -> Result<Split, String> {
    Ok(Split {
        flights: std::iter::once(0..route.len()).collect(),
        warnings: vec!["modifiers.split_by_battery is not implemented yet".into()],
    })
}
