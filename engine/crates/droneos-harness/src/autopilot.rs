//! Command -> velocity setpoint, and the PX4-default emulation. Everything here
//! sees only estimates and measurements, never the true state.

use crate::{Extras, SITE_M, Scenario};
use droneos_engine::geo::{Enu, LatLon, haversine_m};
use droneos_engine::terrain::Terrain;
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
/// Mountain: the terrain ahead is sampled this far, at this spacing.
const AHEAD_M: f64 = 50.0;
const SAMPLE_M: f64 = 5.0;
/// Mountain: share of the climb rate that slope x speed may use. Assumption.
const CLIMB_SHARE: f64 = 0.8;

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
    // extras, all off by default
    /// Mean wind it flies in (assumed known), east and north.
    wind: Option<[f64; 2]>,
    /// The map, to slow down on steep ground.
    mountain: Option<Terrain>,
    /// Below this height after a take-off from the ground, only climb.
    climb_first_m: Option<f64>,
    /// The run opted into an extra or a landing: a descent under way is held to
    /// its place. Off otherwise, so that existing records stay as they were.
    opted_in: bool,
}

impl Autopilot {
    pub fn new(scn: &Scenario, extras: &Extras) -> Self {
        Self {
            wind: extras.wind.map(|w| [w.mean_mps[0], w.mean_mps[1]]),
            mountain: extras.mountain.then(|| scn.terrain.clone()),
            climb_first_m: extras.start_on_ground.then_some(scn.envelope.agl_band_m[0]),
            opted_in: *extras != Extras::default(),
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

    pub fn opt_in(&mut self) {
        self.opted_in = true;
    }

    pub fn opted_in(&self) -> bool {
        self.opted_in
    }

    /// A new take-off: the landing that latched is over.
    pub fn take_off(&mut self) {
        self.descending = false;
    }

    /// Steepest rise and steepest fall of the ground, metres per metre, from
    /// `pos` along `dir` (unit).
    fn slopes_ahead(&self, terrain: &Terrain, pos: LatLon, dir: [f64; 2]) -> (f64, f64) {
        let at = self.enu.to_xy(pos);
        let ground =
            |d: f64| terrain.elevation(self.enu.to_ll([at[0] + dir[0] * d, at[1] + dir[1] * d]));
        (0..(AHEAD_M / SAMPLE_M) as usize)
            .map(|k| {
                let d = k as f64 * SAMPLE_M;
                (ground(d + SAMPLE_M) - ground(d)) / SAMPLE_M
            })
            .fold((0.0, 0.0), |(up, down), s| (up.max(s), down.max(-s)))
    }

    /// The speed limits of the extras. Without them `v` is untouched.
    fn limit(&self, mut v: [f64; 3], pos: LatLon, m: &Measurements) -> [f64; 3] {
        let low = |lo: f64| m.agl_m.unwrap_or(self.agl) < lo;
        if !self.descending && self.climb_first_m.is_some_and(low) {
            (v[0], v[1]) = (0.0, 0.0);
        }
        let speed = v[0].hypot(v[1]);
        if let Some(terrain) = &self.mountain
            && speed > 0.0
        {
            let (up, down) = self.slopes_ahead(terrain, pos, [v[0] / speed, v[1] / speed]);
            let steep = up.max(down);
            let mut most = f64::INFINITY;
            // level ground sets no limit
            if steep > 0.0 {
                most = CLIMB_SHARE * VERT_MPS / steep;
            }
            // on rising ground the climb rate must also close any height still
            // missing, before the drone moves on
            if up > 0.0 && !self.descending {
                let missing = (self.agl - m.agl_m.unwrap_or(self.agl)).max(0.0);
                most = most.min((VERT_MPS - missing).max(0.0) / up);
            }
            if speed > most {
                v[0] *= most / speed;
                v[1] *= most / speed;
            }
        }
        if let Some(w) = self.wind {
            [v[0], v[1]] = through_air([v[0], v[1]], w, self.speed);
        }
        v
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

    /// Fly to `to` at the present height, then descend there. In an opted-in run, a
    /// descent under way does not set off for a target farther than `SITE_M` from
    /// the position estimate: it goes straight down instead. A nearer target,
    /// drifting estimate included, is still followed.
    fn land_at(&mut self, pos: LatLon, to: LatLon, m: &Measurements) -> [f64; 3] {
        if self.opted_in && self.descending && haversine_m(pos, to) > SITE_M {
            return self.descend([0.0; 2]);
        }
        let h = self.horizontal(pos, to);
        if self.descending || haversine_m(pos, to) <= LAND_AT_M {
            return self.descend(h);
        }
        let hold = self.agl.clamp(self.band[0], self.band[1]);
        [h[0], h[1], self.climb(m, hold)]
    }

    /// Execute one runtime command from the estimated position.
    pub fn follow(&mut self, c: Command, pos: LatLon, m: &Measurements) -> [f64; 3] {
        let v = self.command(c, pos, m);
        self.limit(v, pos, m)
    }

    fn command(&mut self, c: Command, pos: LatLon, m: &Measurements) -> [f64; 3] {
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
            let v = self.descend([0.0; 2]);
            return self.limit(v, self.home, m);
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
                let v = self.land_at(pos, self.home, m);
                self.limit(v, pos, m)
            }
        }
    }
}

/// The ground velocity nearest to `v` whose speed through air moving at `w` is
/// at most `cruise`: along `v` while some speed on that heading allows it (the
/// drone crabs), else blown off it.
fn through_air(v: [f64; 2], w: [f64; 2], cruise: f64) -> [f64; 2] {
    let air = [v[0] - w[0], v[1] - w[1]];
    let n = air[0].hypot(air[1]);
    if n <= cruise {
        return v;
    }
    let speed = v[0].hypot(v[1]);
    if speed > 0.0 {
        let dir = [v[0] / speed, v[1] / speed];
        let along = dir[0] * w[0] + dir[1] * w[1];
        // largest s with |s dir - w| = cruise
        let disc = along * along - (w[0] * w[0] + w[1] * w[1]) + cruise * cruise;
        if disc >= 0.0 {
            let s = along + disc.sqrt();
            if s >= 0.0 {
                let s = s.min(speed);
                return [dir[0] * s, dir[1] * s];
            }
        }
    }
    [w[0] + air[0] * cruise / n, w[1] + air[1] * cruise / n]
}

#[cfg(test)]
mod tests {
    use super::*;
    use droneos_sim::{World, rng::Rng, sense};
    use std::sync::Arc;

    fn autopilot(extras: Extras) -> (Autopilot, Scenario) {
        let scn = crate::preset_scenarios().remove(0);
        (Autopilot::new(&scn, &extras), scn)
    }

    fn at_height(scn: &Scenario, agl: f64) -> Measurements {
        let world = Arc::new(World::quiet(scn.home, scn.terrain.clone()));
        let mut rng = Rng::new(0);
        sense(
            &droneos_sim::State::new(world, [0.0, 0.0, agl], &mut rng),
            &mut rng,
        )
    }

    #[test]
    fn after_a_ground_start_nothing_moves_sideways_below_the_band() {
        let on = Extras {
            start_on_ground: true,
            ..Extras::default()
        };
        let enu = |s: &Scenario| Enu::new(s.home).to_ll([100.0, 0.0]);
        for (extras, moves) in [(on, false), (Extras::default(), true)] {
            let (mut a, scn) = autopilot(extras);
            let go = Command::Rth {
                to: enu(&scn),
                agl_m: 40.0,
            };
            let low = a.follow(go, scn.home, &at_height(&scn, 2.0));
            assert_eq!(low[0].hypot(low[1]) > 1.0, moves, "{low:?}");
            assert!(low[2] > 0.0);
            let high = a.follow(go, scn.home, &at_height(&scn, 40.0));
            assert!(high[0] > 1.0, "{high:?}");
        }
    }

    #[test]
    fn a_descent_under_way_does_not_set_off_sideways() {
        let (mut a, scn) = autopilot(Extras {
            start_on_ground: true,
            ..Extras::default()
        });
        let m = at_height(&scn, 40.0);
        let away = Enu::new(scn.home).to_ll([200.0, 0.0]);
        let landing = |s| Command::Land { site: Some(s) };
        assert_eq!(a.follow(landing(away), away, &m)[2], -VERT_MPS);
        let others = [
            Command::Rth {
                to: scn.home,
                agl_m: 40.0,
            },
            landing(scn.home),
            Command::Land { site: None },
            Command::Hold,
            Command::Setpoint {
                to: scn.home,
                agl_m: 40.0,
            },
        ];
        for c in others {
            assert_eq!(a.follow(c, away, &m), [0.0, 0.0, -VERT_MPS], "{c:?}");
        }
        // still correcting onto the place it is landing at
        let near = Enu::new(scn.home).to_ll([205.0, 0.0]);
        assert!(a.follow(landing(away), near, &m)[0] < -1.0);

        // without an opt-in the old motion is kept, and with it the old records
        let (mut a, _) = autopilot(Extras::default());
        a.follow(landing(away), away, &m);
        assert!(a.follow(landing(scn.home), away, &m)[0] < -1.0);
    }
}
