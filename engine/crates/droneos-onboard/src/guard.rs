//! Safety guard: checks every tick and can always force RTH or landing.
//! Depends only on `droneos_engine::geo`, the `Envelope` and the `Command` type;
//! never on the estimator, executive or replanner.
//!
//! Invariant: every position in an emitted command is inside the fence and
//! outside every no-fly zone, and so is the straight leg to it.
//!
//! ponytail: no sigma-sized buffer inside the fence, and a forced RTH is one
//! straight leg (or the caller's legal leg). Upgrade: shrink the fence by k*sigma.

use crate::types::Command;
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{
    LatLon, haversine_m, point_in_ring, ring_xy, segment_intersects_ring, segment_within_ring,
};

const DESCENT_MPS: f64 = 2.5;

#[derive(Clone, Copy, Debug)]
pub struct GuardInput {
    /// Estimated position.
    pub pos: LatLon,
    pub agl_m: f64,
    pub sigma_m: f64,
    pub battery_pct: f64,
    pub link_age_s: f64,
    /// The airframe cannot stay up (e.g. motor out on a quad).
    pub unflyable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Pass,
    Return,
    Land,
}

#[derive(Clone, Debug)]
pub struct Guard {
    env: Envelope,
    home: LatLon,
    pct_per_m: f64,
    pct_per_s: f64,
    /// Forced states latch: they are never released in flight.
    level: Level,
}

impl Guard {
    pub fn new(env: Envelope, home: LatLon, pct_per_m: f64, pct_per_s: f64) -> Self {
        Self {
            env,
            home,
            pct_per_m,
            pct_per_s,
            level: Level::Pass,
        }
    }

    /// Battery percent to fly straight to `to` and descend (no margin).
    pub fn energy_pct(&self, from: LatLon, to: LatLon, agl_m: f64) -> f64 {
        haversine_m(from, to) * self.pct_per_m + agl_m.max(0.0) / DESCENT_MPS * self.pct_per_s
    }

    fn inside(&self, p: LatLon) -> bool {
        p.lat.is_finite()
            && p.lon.is_finite()
            && point_in_ring(p.xy(), &ring_xy(&self.env.hard_fence))
            && !self
                .env
                .no_fly
                .iter()
                .any(|z| point_in_ring(p.xy(), &ring_xy(&z.ring)))
    }

    pub fn leg_legal(&self, a: LatLon, b: LatLon) -> bool {
        self.inside(a)
            && self.inside(b)
            && segment_within_ring(a.xy(), b.xy(), &ring_xy(&self.env.hard_fence))
            && !self
                .env
                .no_fly
                .iter()
                .any(|z| segment_intersects_ring(a.xy(), b.xy(), &ring_xy(&z.ring)))
    }

    /// Nearest approved landing site with a legal straight leg and enough battery.
    pub fn landing_site(&self, pos: LatLon, battery_pct: f64, agl_m: f64) -> Option<LatLon> {
        self.env
            .landing_sites
            .iter()
            .copied()
            .filter(|&s| self.leg_legal(pos, s) && self.energy_pct(pos, s, agl_m) <= battery_pct)
            .min_by(|a, b| haversine_m(pos, *a).total_cmp(&haversine_m(pos, *b)))
    }

    fn clamp_agl(&self, agl: f64) -> f64 {
        let [lo, hi] = self.env.agl_band_m;
        if agl.is_nan() { lo } else { agl.clamp(lo, hi) }
    }

    /// The proposed command if it is safe, else a safe replacement.
    pub fn check(&mut self, i: &GuardInput, proposed: Command) -> Command {
        let home_pct = self.energy_pct(i.pos, self.home, i.agl_m);
        // negated comparisons so that NaN counts as a breach
        let land = i.unflyable || !self.inside(i.pos) || !(i.sigma_m <= self.env.sigma_max_m);
        let back = !(i.link_age_s < self.env.t_link_max_s)
            || !(i.battery_pct > self.env.battery_floor.margin_pct + home_pct);
        self.level = self.level.max(match (land, back) {
            (true, _) => Level::Land,
            (_, true) => Level::Return,
            _ => Level::Pass,
        });
        let safe = self.filter(i.pos, proposed);
        match self.level {
            Level::Pass => safe,
            Level::Land => Command::Land { site: None },
            Level::Return => {
                if matches!(safe, Command::Land { .. }) {
                    return safe;
                }
                if i.battery_pct >= home_pct {
                    if self.leg_legal(i.pos, self.home) {
                        return Command::Rth {
                            to: self.home,
                            agl_m: self.clamp_agl(i.agl_m),
                        };
                    }
                    // a dog-leg home from the replanner: closer, and home from there
                    // ponytail: a route needing two corners lands instead
                    if matches!(safe, Command::Rth { to, .. } if self.leg_legal(to, self.home)
                        && haversine_m(to, self.home) < haversine_m(i.pos, self.home))
                    {
                        return safe;
                    }
                }
                Command::Land {
                    site: self.landing_site(i.pos, i.battery_pct, i.agl_m),
                }
            }
        }
    }

    /// Illegal targets become `Hold`; heights are clamped to the AGL band.
    fn filter(&self, pos: LatLon, c: Command) -> Command {
        match c {
            Command::Setpoint { to, agl_m } if self.leg_legal(pos, to) => Command::Setpoint {
                to,
                agl_m: self.clamp_agl(agl_m),
            },
            Command::Rth { to, agl_m } if self.leg_legal(pos, to) => Command::Rth {
                to,
                agl_m: self.clamp_agl(agl_m),
            },
            Command::Land { site: Some(s) } if self.leg_legal(pos, s) => c,
            Command::Land { site: None } => c,
            _ => Command::Hold,
        }
    }
}
