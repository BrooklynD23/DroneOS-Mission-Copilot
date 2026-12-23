//! Command -> velocity setpoint, and the PX4-default emulation. Everything here
//! sees only estimates and measurements, never the true state.

use crate::Scenario;
use droneos_engine::geo::{Enu, LatLon, haversine_m};
use droneos_onboard::Command;
use droneos_sim::Measurements;

/// Start descending this close to the landing point.
const LAND_AT_M: f64 = 3.0;
/// Waypoint acceptance radius of the baseline.
const ACCEPT_M: f64 = 4.0;
/// PX4 position-loss delay before the failsafe. Assumption: 1 s.
const POS_LOSS_S: f64 = 1.0;
/// Height the baseline returns at. Assumption.
const RTH_AGL_M: f64 = 40.0;
const VERT_MPS: f64 = 2.5;

pub struct Autopilot {
    enu: Enu,
    home: LatLon,
    speed: f64,
    band: [f64; 2],
    route: Vec<(LatLon, f64)>,
    dl_loss_s: f64,
    /// Last height to hold when the altimeter is silent.
    agl: f64,
    /// Latched: a started landing is never abandoned.
    descending: bool,
    // baseline state
    next: usize,
    returning: bool,
    fix: Option<(LatLon, f64)>,
}

impl Autopilot {
    pub fn new(scn: &Scenario) -> Self {
        Self {
            enu: Enu::new(scn.home),
            home: scn.home,
            speed: scn.speed_mps,
            band: scn.envelope.agl_band_m,
            route: scn
                .route
                .iter()
                .map(|w| (LatLon::new(w.lat, w.lon), w.alt_agl_m))
                .collect(),
            dl_loss_s: scn.com_dl_loss_t_s,
            agl: scn.route.first().map_or(RTH_AGL_M, |w| w.alt_agl_m),
            descending: false,
            next: 0,
            returning: false,
            fix: None,
        }
    }

    pub fn descending(&self) -> bool {
        self.descending
    }

    fn horizontal(&self, from: LatLon, to: LatLon) -> [f64; 2] {
        let (a, b) = (self.enu.to_xy(from), self.enu.to_xy(to));
        let d = [b[0] - a[0], b[1] - a[1]];
        let n = d[0].hypot(d[1]);
        let v = (0.8 * n).min(self.speed);
        if n > 0.0 {
            [d[0] / n * v, d[1] / n * v]
        } else {
            [0.0; 2]
        }
    }

    fn climb(&self, m: &Measurements, target: f64) -> f64 {
        let agl = m.agl_m.unwrap_or(self.agl);
        (target - agl).clamp(-VERT_MPS, VERT_MPS)
    }

    fn descend(&mut self, horizontal: [f64; 2]) -> [f64; 3] {
        self.descending = true;
        [horizontal[0], horizontal[1], -VERT_MPS]
    }

    /// Fly to `to` at the present height, then descend there.
    fn land_at(&mut self, pos: LatLon, to: LatLon, m: &Measurements) -> [f64; 3] {
        let h = self.horizontal(pos, to);
        if self.descending || haversine_m(pos, to) <= LAND_AT_M {
            return self.descend(h);
        }
        let hold = self.agl.clamp(self.band[0], self.band[1]);
        [h[0], h[1], self.climb(m, hold)]
    }

    /// Execute one runtime command from the estimated position.
    pub fn follow(&mut self, c: Command, pos: LatLon, m: &Measurements) -> [f64; 3] {
        let v = match c {
            Command::Setpoint { to, agl_m } => {
                self.agl = agl_m;
                let h = self.horizontal(pos, to);
                [h[0], h[1], self.climb(m, agl_m)]
            }
            Command::Hold => [0.0, 0.0, self.climb(m, self.agl)],
            Command::Rth { to, agl_m } => {
                self.agl = agl_m;
                if haversine_m(to, self.home) < 1.0 {
                    return self.land_at(pos, self.home, m);
                }
                let h = self.horizontal(pos, to);
                [h[0], h[1], self.climb(m, agl_m)]
            }
            Command::Land { site: Some(s) } => return self.land_at(pos, s, m),
            Command::Land { site: None } => return self.descend([0.0; 2]),
        };
        if self.descending {
            // still landing: keep going down where we are
            return [0.0, 0.0, -VERT_MPS];
        }
        v
    }

    /// Fly the plan on raw GNSS; return home on link loss (`NAV_DLL_ACT`),
    /// descend on position loss. No fence, replanning or health monitoring.
    pub fn px4_default(&mut self, m: &Measurements, t_s: f64) -> [f64; 3] {
        if let Some(g) = m.gnss {
            self.fix = Some((g.pos, t_s));
        }
        let fresh = self.fix.filter(|(_, at)| t_s - at <= POS_LOSS_S);
        let Some((pos, _)) = fresh else {
            return self.descend([0.0; 2]);
        };
        self.returning |= m.heartbeat_age_s >= self.dl_loss_s;
        while let Some(&(to, _)) = self.route.get(self.next) {
            if haversine_m(pos, to) > ACCEPT_M {
                break;
            }
            self.next += 1;
        }
        match self.route.get(self.next) {
            Some(&(to, agl_m)) if !self.returning && !self.descending => {
                self.follow(Command::Setpoint { to, agl_m }, pos, m)
            }
            _ => {
                self.agl = self.agl.max(RTH_AGL_M);
                self.land_at(pos, self.home, m)
            }
        }
    }
}
