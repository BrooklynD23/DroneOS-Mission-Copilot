//! Mission executive: the rung ladder of PLAN-12 §4 as an explicit state machine.

use droneos_engine::envelope::Contingency;

/// Ordered: a higher rung is a stronger response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Rung {
    #[default]
    Continue,
    ContinueDegraded,
    SkipSegment,
    HoldForLink,
    Rth,
    LandSite,
    LandNow,
}

impl Rung {
    fn envelope_name(self) -> Contingency {
        match self {
            Self::Continue => Contingency::Continue,
            Self::ContinueDegraded => Contingency::ContinueDegraded,
            Self::SkipSegment => Contingency::SkipSegment,
            Self::HoldForLink => Contingency::HoldForLink,
            Self::Rth => Contingency::Rth,
            Self::LandSite => Contingency::LandSite,
            Self::LandNow => Contingency::LandNow,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Conditions {
    pub unflyable: bool,
    /// Sigma above the limit.
    pub lost: bool,
    /// Sigma close to the limit.
    pub sigma_near: bool,
    pub home_reachable: bool,
    pub site_reachable: bool,
    pub battery_at_floor: bool,
    /// Link silent for `t_link_max_s`.
    pub link_expired: bool,
    pub link_lost: bool,
    /// The independent check on GNSS is gone.
    pub cross_check_lost: bool,
    /// The next waypoint is farther from home than here.
    pub holding_cheaper: bool,
    /// The replanner had to drop segments.
    pub must_skip: bool,
    /// Nothing left to fly, or no valid route.
    pub nothing_left: bool,
    pub degraded: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Executive {
    rung: Rung,
}

impl Executive {
    pub fn step(&mut self, c: &Conditions, allowed: &[Contingency]) -> Rung {
        let mut r = if c.unflyable || c.lost || !(c.home_reachable || c.site_reachable) {
            Rung::LandNow
        } else if !c.home_reachable {
            Rung::LandSite
        } else if c.link_expired
            || c.battery_at_floor
            || c.sigma_near
            || c.cross_check_lost
            || c.nothing_left
        {
            Rung::Rth
        } else if c.link_lost && c.holding_cheaper {
            Rung::HoldForLink
        } else if c.must_skip {
            Rung::SkipSegment
        } else if c.degraded {
            Rung::ContinueDegraded
        } else {
            Rung::Continue
        };
        // optional rungs fall back; safety rungs escalate (land_now is always possible)
        while r != Rung::LandNow && !allowed.contains(&r.envelope_name()) {
            r = match r {
                Rung::Continue => break,
                Rung::ContinueDegraded | Rung::HoldForLink => Rung::Continue,
                Rung::SkipSegment => Rung::Rth,
                Rung::Rth => Rung::LandSite,
                _ => Rung::LandNow,
            };
        }
        // once heading home or down, never resume
        if self.rung >= Rung::Rth {
            r = r.max(self.rung);
        }
        self.rung = r;
        r
    }
}
