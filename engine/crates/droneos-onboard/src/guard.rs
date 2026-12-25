//! Safety guard: checks every tick and can always force RTH or landing.
//! Depends only on `droneos_engine` (geo, terrain, `Envelope`) and the `Command`
//! type; never on the estimator, executive or replanner.
//!
//! Invariant: every position in an emitted command is inside the fence and
//! outside every no-fly zone, and so is the straight leg to it.
//!
//! External waypoint proposals get a stricter test (`proposal_clear`): margins
//! for stopping distance and position uncertainty.
//!
//! ponytail: that invariant has no buffer for the runtime's own commands, and a
//! forced RTH is one straight leg (or the caller's legal leg). Upgrade: shrink
//! the fence by k*sigma for those too.

use crate::types::Command;
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{
    Enu, LatLon, haversine_m, point_in_ring, ring_xy, segment_intersects_ring, segment_within_ring,
    segments_intersect,
};
use droneos_engine::terrain::Terrain;

/// Assumption: climb and descent rate limit of the autopilot.
const DESCENT_MPS: f64 = 2.5;
/// Assumption: deceleration the airframe can count on, horizontal or vertical.
/// Deliberately well under what a small multirotor's tilt limit allows.
const BRAKE_MPS2: f64 = 3.0;
/// Assumption: time before a new setpoint takes effect (control, attitude and
/// velocity loops), and the time constant of height holding over sloping ground.
const REACT_S: f64 = 1.0;
/// Assumption: position uncertainty covered, in sigmas.
const SIGMA_K: f64 = 3.0;
/// Spacing of the terrain samples used to find the slope under a leg.
const SLOPE_STEP_M: f64 = 5.0;

/// Distance covered before coming to rest from `v_mps`.
fn stop_m(v_mps: f64) -> f64 {
    v_mps * REACT_S + v_mps * v_mps / (2.0 * BRAKE_MPS2)
}

fn point_segment_m(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    let f = if len2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - f * d[0]).hypot(p[1] - a[1] - f * d[1])
}

/// Distance between the triangle `t` and the boundary of `ring`; 0 if they
/// cross or either holds a vertex of the other (`fence`: `t` must be inside).
fn triangle_clearance_m(t: &[[f64; 2]; 3], ring: &[[f64; 2]], fence: bool) -> f64 {
    let mut least = f64::INFINITY;
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        if point_in_ring(a, ring) != fence {
            return 0.0;
        }
        for j in 0..ring.len() {
            let (c, d) = (ring[j], ring[(j + 1) % ring.len()]);
            if segments_intersect(a, b, c, d) || point_in_ring(c, t) {
                return 0.0;
            }
            least = least
                .min(point_segment_m(a, c, d))
                .min(point_segment_m(c, a, b));
        }
    }
    least
}

/// What the drone knows about itself when a waypoint proposal arrives.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    /// Estimated position.
    pub pos: LatLon,
    /// Estimated velocity, east, north, up.
    pub vel_mps: [f64; 3],
    pub sigma_m: f64,
    /// Fastest horizontal speed the autopilot will command.
    pub speed_mps: f64,
}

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

    /// May an external waypoint `to` at `agl_m` replace the mission setpoint?
    ///
    /// The target must keep a vertical margin inside the AGL band, and the leg
    /// to it a horizontal one from the fence and every no-fly zone. So that
    /// dropping the proposal at any point of the leg is also safe, the whole
    /// triangle (here, target, `r`) must be clear for every place `r` the
    /// drone may be sent next (`resume`, home, landing sites).
    ///
    /// ponytail: conservative; a target behind a no-fly zone as seen from any
    /// of those places is refused. Upgrade: plan the way back round the zone.
    pub fn proposal_clear(
        &self,
        m: &Motion,
        to: LatLon,
        agl_m: f64,
        terrain: &Terrain,
        resume: &[LatLon],
    ) -> bool {
        let finite = [to.lat, to.lon, agl_m, m.pos.lat, m.pos.lon, m.sigma_m]
            .iter()
            .chain(&m.vel_mps)
            .all(|v| v.is_finite());
        if !finite {
            return false;
        }
        let speed = m.speed_mps.max(m.vel_mps[0].hypot(m.vel_mps[1]));
        let buffer = stop_m(speed) + SIGMA_K * m.sigma_m;

        let enu = Enu::new(self.home);
        let (a, b) = (enu.to_xy(m.pos), enu.to_xy(to));
        let metric =
            |ring: &[LatLon]| -> Vec<[f64; 2]> { ring.iter().map(|&p| enu.to_xy(p)).collect() };
        let fence = metric(&self.env.hard_fence);
        let zones: Vec<Vec<[f64; 2]>> = self.env.no_fly.iter().map(|z| metric(&z.ring)).collect();
        let clearance = |t: [[f64; 2]; 3]| {
            zones
                .iter()
                .map(|z| triangle_clearance_m(&t, z, false))
                .fold(triangle_clearance_m(&t, &fence, true), f64::min)
        };
        if !(clearance([a, b, b]) >= buffer) {
            return false;
        }
        let back = resume
            .iter()
            .chain(&self.env.landing_sites)
            .chain([&self.home])
            .filter(|&&r| self.inside(r))
            .all(|&r| {
                let r = enu.to_xy(r);
                // an approved place may itself be nearer a boundary than that
                let need = buffer.min(clearance([r, r, r]));
                let got = clearance([a, b, r]);
                got > 0.0 && got >= need
            });
        if !back {
            return false;
        }

        // Height is held over the ground below: steep ground adds a lag, and
        // past the climb rate it cannot be followed at all. Sampled to where the
        // drone could coast beyond the target.
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let dir = if len > 0.0 {
            [(b[0] - a[0]) / len, (b[1] - a[1]) / len]
        } else {
            [0.0; 2]
        };
        let ground = |d: f64| terrain.elevation(enu.to_ll([a[0] + dir[0] * d, a[1] + dir[1] * d]));
        let steps = ((len + buffer) / SLOPE_STEP_M).ceil() as usize;
        let slope = (0..steps)
            .map(|k| {
                let d = k as f64 * SLOPE_STEP_M;
                (ground(d + SLOPE_STEP_M) - ground(d)).abs() / SLOPE_STEP_M
            })
            .fold(0.0, f64::max);
        let margin = stop_m(DESCENT_MPS.max(m.vel_mps[2].abs())) + slope * speed * REACT_S;
        let [lo, hi] = self.env.agl_band_m;
        slope * speed < DESCENT_MPS && agl_m >= lo + margin && agl_m <= hi - margin
    }

    /// The strongest response forced so far, this input included.
    fn level_for(&self, i: &GuardInput) -> Level {
        let home_pct = self.energy_pct(i.pos, self.home, i.agl_m);
        // negated comparisons so that NaN counts as a breach
        let land = i.unflyable || !self.inside(i.pos) || !(i.sigma_m <= self.env.sigma_max_m);
        let back = !(i.link_age_s < self.env.t_link_max_s)
            || !(i.battery_pct > self.env.battery_floor.margin_pct + home_pct);
        self.level.max(match (land, back) {
            (true, _) => Level::Land,
            (_, true) => Level::Return,
            _ => Level::Pass,
        })
    }

    /// Whether `check` would force a return or a landing on this input.
    pub fn would_force(&self, i: &GuardInput) -> bool {
        self.level_for(i) != Level::Pass
    }

    /// The proposed command if it is safe, else a safe replacement.
    pub fn check(&mut self, i: &GuardInput, proposed: Command) -> Command {
        let home_pct = self.energy_pct(i.pos, self.home, i.agl_m);
        self.level = self.level_for(i);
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
