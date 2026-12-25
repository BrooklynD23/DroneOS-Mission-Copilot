//! One tick: estimate, check health, decide, replan, then let the guard have the
//! last word.

use crate::estimator::Ekf;
use crate::executive::{Conditions, Executive, Rung};
use crate::guard::{Guard, GuardInput};
use crate::health::{self, CHI2_GATE, Gnss, Health, ImuCheck, Link, VioCheck};
use crate::replanner::{Request, Segment, replan};
use crate::terrain_match::{Match, TerrainMatcher};
use crate::types::{Airframe, Command, SensorFrame};
use droneos_engine::envelope::Envelope;
use droneos_engine::geo::{Enu, LatLon, haversine_m};
use droneos_engine::terrain::Terrain;

const REACHED_M: f64 = 5.0;
/// Take-off climbs straight up to this far above the lower edge of the band.
const CLIMB_MARGIN_M: f64 = 5.0;
/// The climb ends this close to that height.
const CLIMB_DONE_M: f64 = 0.5;
/// Estimated position this close to a landing site counts as being there.
const SITE_M: f64 = 10.0;
/// Down: the altimeter reads this low for `GROUND_S` while landing at the site.
const GROUND_AGL_M: f64 = 0.5;
const GROUND_S: f64 = 1.0;
/// Terrain match disagreement that means the fix is false.
const TERRAIN_SPOOF_M: f64 = 15.0;
/// VIO dropouts shorter than this are ridden out.
const VIO_LOSS_S: f64 = 2.0;
/// The filter may reject fixes this long before it must doubt itself.
const REJECT_S: f64 = 0.5;
/// Velocity variance admitted when the accelerometer is condemned, (m/s)^2.
const BAD_IMU_VAR: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub command: Command,
    pub rung: Rung,
    pub health: Health,
    pub position: LatLon,
    pub sigma_m: f64,
    /// Estimated velocity, east, north, up.
    pub velocity_mps: [f64; 3],
    /// What the executive saw when it chose `rung` (for replay evidence).
    pub conditions: Conditions,
    /// Battery percent the guard estimates it takes to fly home from here.
    pub home_pct: f64,
    /// The guard replaced the executive's command or its target. Clamping the
    /// height into the AGL band does not count.
    pub guarded: bool,
}

/// For reporting only: whether two commands differ in more than height.
fn replaced(proposed: Command, flown: Command) -> bool {
    match (proposed, flown) {
        (Command::Setpoint { to: a, .. }, Command::Setpoint { to: b, .. })
        | (Command::Rth { to: a, .. }, Command::Rth { to: b, .. }) => a != b,
        _ => proposed != flown,
    }
}

/// Drop non-finite readings and unusable fixes, so none can poison the filter.
fn sanitize(f: &SensorFrame) -> SensorFrame {
    let finite = |p: LatLon| p.lat.is_finite() && p.lon.is_finite();
    let mut f = f.clone();
    f.gnss = f
        .gnss
        .filter(|g| finite(g.pos) && g.accuracy_m.is_finite() && g.accuracy_m > 0.0);
    f.vio_delta_m = f.vio_delta_m.filter(|d| d.iter().all(|v| v.is_finite()));
    f.agl_m = f.agl_m.filter(|a| a.is_finite());
    f.neighbours
        .retain(|n| finite(n.pos) && n.range_m.is_finite());
    f
}

pub struct Onboard {
    env: Envelope,
    home: LatLon,
    enu: Enu,
    terrain: Terrain,
    airframe: Airframe,
    remaining: Vec<Segment>,
    ekf: Option<Ekf>,
    /// Integrated VIO (falls back to the estimated velocity).
    odom: [f64; 2],
    vio: VioCheck,
    imu: ImuCheck,
    /// Time since the last VIO sample, and since the last accepted fix.
    no_vio_s: f64,
    rejected_s: f64,
    matcher: TerrainMatcher,
    health: Health,
    exec: Executive,
    guard: Guard,
    t_s: Option<f64>,
    /// Opt-in (WAVE-21): hold the commanded height on the way home.
    mountain: bool,
    /// The height last commanded, for `mountain`.
    commanded_agl_m: Option<f64>,
    climb: Climb,
    /// Requested landing site, flown to once the route is done.
    landing: Option<LatLon>,
    on_ground_s: f64,
    landed: bool,
    last_pos: LatLon,
    /// Something in the last step forbids taking off.
    no_take_off: bool,
    /// A return or landing has been forced; it is never released.
    latched: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Climb {
    Done,
    /// Take off from wherever the next step finds the drone.
    Due,
    /// Going straight up over this point.
    From(LatLon),
}

impl Onboard {
    pub fn new(
        env: Envelope,
        home: LatLon,
        terrain: Terrain,
        airframe: Airframe,
        segments: Vec<Segment>,
    ) -> Result<Self, String> {
        env.check()?;
        terrain.check()?;
        let guard = Guard::new(
            env.clone(),
            home,
            airframe.pct_per_m(),
            airframe.pct_per_s(),
        );
        Ok(Self {
            env,
            home,
            enu: Enu::new(home),
            terrain,
            airframe,
            remaining: segments,
            ekf: None,
            odom: [0.0; 2],
            vio: VioCheck::default(),
            imu: ImuCheck::default(),
            no_vio_s: 0.0,
            rejected_s: 0.0,
            matcher: TerrainMatcher::default(),
            health: Health::default(),
            exec: Executive::default(),
            guard,
            t_s: None,
            mountain: false,
            commanded_agl_m: None,
            climb: Climb::Done,
            landing: None,
            on_ground_s: 0.0,
            landed: false,
            last_pos: home,
            no_take_off: false,
            latched: false,
        })
    }

    /// Hold the last commanded height above ground on the way home, instead of
    /// the height just measured.
    pub fn with_mountain(mut self, on: bool) -> Self {
        self.mountain = on;
        self
    }

    /// The drone is on the ground: go straight up to 5 m above the lower edge
    /// of the band first; planning starts there.
    pub fn start_on_ground(mut self) -> Self {
        self.climb = Climb::Due;
        self
    }

    /// Land at `site` once the remaining route is flown. The site must be listed
    /// in the approved envelope and the leg to it legal. Every emergency rule
    /// still wins.
    pub fn request_landing(&mut self, site: LatLon) -> Result<(), String> {
        if self.latched {
            return Err("already returning or landing".into());
        }
        if !self.env.landing_sites.contains(&site) {
            return Err("not a landing site of the approved envelope".into());
        }
        let from = self
            .remaining
            .last()
            .and_then(|s| s.waypoints.last())
            .map_or(self.last_pos, |w| LatLon::new(w.lat, w.lon));
        if self.landed || !self.guard.leg_legal(from, site) {
            return Err("no legal leg to the landing site".into());
        }
        self.landing = Some(site);
        Ok(())
    }

    /// Down at the requested site.
    pub fn landed(&self) -> bool {
        self.landed
    }

    /// Fly `segments` from the site landed at. Refused while anything forbids
    /// flying; latched faults and responses stay latched.
    pub fn take_off_again(&mut self, segments: Vec<Segment>) -> Result<(), String> {
        if !self.landed {
            return Err("not landed at an approved site".into());
        }
        if self.no_take_off {
            return Err("an emergency rule forbids taking off".into());
        }
        self.remaining = segments;
        self.landing = None;
        self.landed = false;
        self.on_ground_s = 0.0;
        self.climb = Climb::Due;
        Ok(())
    }

    /// Fuse one frame; returns horizontal position, height above home and sigma.
    fn estimate(&mut self, f: &SensorFrame) -> ([f64; 2], f64, f64) {
        // `f` is already sanitized, except baro, accel and time
        let t_s = Some(f.t_s).filter(|t| t.is_finite()).or(self.t_s);
        let dt = self.t_s.zip(t_s).map_or(0.0, |(a, b)| (b - a).max(0.0));
        self.t_s = t_s;
        let baro = Some(f.baro_amsl_m).filter(|b| b.is_finite());
        let up = baro.map(|b| b - self.terrain.elevation(self.home));
        let first = self.ekf.is_none();
        let ekf = self.ekf.get_or_insert_with(|| {
            let (xy, var) = f.gnss.map_or(([0.0; 2], 25.0), |g| {
                (self.enu.to_xy(g.pos), g.accuracy_m.powi(2))
            });
            Ekf::new([xy[0], xy[1], up.unwrap_or(0.0)], var)
        });
        let accel = f
            .accel_enu_mps2
            .map(|a| if a.is_finite() { a } else { 0.0 });
        if !self.health.imu_bad && self.imu.disagrees(dt, [accel[0], accel[1]], f.vio_delta_m) {
            self.health.imu_bad = true;
            ekf.drop_accel();
            // velocity built on the bad readings is worthless
            ekf.inflate(BAD_IMU_VAR);
        }
        ekf.predict(dt, if self.health.imu_bad { [0.0; 3] } else { accel });
        if let Some(up) = up {
            ekf.update(2, up, 1.0);
        }
        let step = match f.vio_delta_m {
            Some(d) => {
                if dt > 0.0 {
                    ekf.update(3, d[0] / dt, 0.09);
                    ekf.update(4, d[1] / dt, 0.09);
                }
                d
            }
            None => [ekf.x[3] * dt, ekf.x[4] * dt],
        };
        self.odom = [self.odom[0] + step[0], self.odom[1] + step[1]];

        self.vio
            .advance(self.odom, if f.vio_delta_m.is_none() { dt } else { 0.0 });
        self.no_vio_s = if f.vio_delta_m.is_some() {
            0.0
        } else {
            self.no_vio_s + dt
        };
        // latched: whatever a spoofer did while unwatched cannot be ruled out later
        self.health.cross_check_lost |= self.vio.anchored() && self.no_vio_s >= VIO_LOSS_S;

        // terrain match, searched around the current estimate
        if let (Some(agl), Some(baro)) = (f.agl_m, baro)
            && self.matcher.push(self.odom, baro - agl)
        {
            let shift = [ekf.x[0] - self.odom[0], ekf.x[1] - self.odom[1]];
            self.health.terrain = self.matcher.solve_from(&self.terrain, &self.enu, shift);
        }

        let spoofed = self.health.gnss == Gnss::Spoofed;
        self.health.gnss = match f.gnss {
            _ if spoofed => Gnss::Spoofed,
            None => {
                self.vio.clear();
                Gnss::Lost
            }
            Some(g) => {
                let z = self.enu.to_xy(g.pos);
                let r = g.accuracy_m.powi(2).max(0.25);
                let limit = (4.0 * g.accuracy_m).max(8.0);
                let by_neighbour = f.neighbours.iter().any(|n| {
                    let at = self.enu.to_xy(n.pos);
                    ((z[0] - at[0]).hypot(z[1] - at[1]) - n.range_m).abs() > limit
                });
                let by_vio = f
                    .vio_delta_m
                    .and_then(|_| self.vio.check(t_s?, z, self.odom, g.accuracy_m));
                let by_terrain = matches!(self.health.terrain, Match::Fix { offset }
                    if offset[0].hypot(offset[1]) > TERRAIN_SPOOF_M.max(limit));
                if by_neighbour || by_vio.is_some() || by_terrain {
                    if let Some(p) = by_vio {
                        ekf.reset_horizontal(p, 4.0 * r);
                    }
                    Gnss::Spoofed
                } else if !first && ekf.chi2(0, z[0], r) + ekf.chi2(1, z[1], r) > CHI2_GATE {
                    // rejected for too long: the filter is as suspect as the fix
                    self.rejected_s += dt;
                    if self.rejected_s > REJECT_S {
                        // with no VIO nothing says which of GNSS and the
                        // accelerometer is wrong, so stop trusting the latter
                        if f.vio_delta_m.is_none() && !self.health.imu_bad {
                            self.health.imu_bad = true;
                            ekf.drop_accel();
                        }
                        // grows sigma towards the size of the disagreement
                        let miss = (z[0] - ekf.x[0]).powi(2) + (z[1] - ekf.x[1]).powi(2);
                        ekf.inflate(miss * dt);
                    }
                    Gnss::Degraded
                } else {
                    self.rejected_s = 0.0;
                    ekf.update(0, z[0], r);
                    ekf.update(1, z[1], r);
                    if g.accuracy_m > self.env.sigma_max_m / 2.0 {
                        Gnss::Degraded
                    } else {
                        if f.vio_delta_m.is_some() {
                            self.vio.anchor(z, self.odom);
                        }
                        Gnss::Good
                    }
                }
            }
        };
        if self.health.gnss != Gnss::Good {
            for n in &f.neighbours {
                ekf.update_range(self.enu.to_xy(n.pos), n.range_m, 4.0);
            }
            if let Match::Fix { offset } = self.health.terrain {
                ekf.update(0, ekf.x[0] + offset[0], 25.0);
                ekf.update(1, ekf.x[1] + offset[1], 25.0);
                // a fix is used once
                self.health.terrain = Match::Insufficient;
            }
        }
        ([ekf.x[0], ekf.x[1]], ekf.x[2], ekf.sigma_m())
    }

    pub fn step(&mut self, f: &SensorFrame) -> Output {
        let f = &sanitize(f);
        let before_s = self.t_s;
        let (xy, up, sigma) = self.estimate(f);
        let dt = before_s
            .zip(self.t_s)
            .map_or(0.0, |(a, b)| (b - a).max(0.0));
        let pos = self.enu.to_ll(xy);
        (self.health.unflyable, self.health.thrust_degraded) =
            health::thrust(f, self.airframe.motors);
        self.health.link = health::link(f.link_age_s);
        let agl = f.agl_m.unwrap_or_else(|| {
            up + self.terrain.elevation(self.home) - self.terrain.elevation(pos)
        });

        if let Some(s) = self.remaining.first_mut() {
            if s.waypoints
                .first()
                .is_some_and(|w| haversine_m(pos, LatLon::new(w.lat, w.lon)) <= REACHED_M)
            {
                s.waypoints.remove(0);
            }
            if s.waypoints.is_empty() {
                self.remaining.remove(0);
            }
        }
        self.last_pos = pos;
        let climb_agl_m = self.env.agl_band_m[0] + CLIMB_MARGIN_M;
        if self.climb == Climb::Due {
            self.climb = Climb::From(pos);
        }
        if agl >= climb_agl_m - CLIMB_DONE_M {
            self.climb = Climb::Done;
        }
        // the requested landing is next once the route is done
        let landing = self.landing.filter(|_| self.remaining.is_empty());
        let at_site = landing.is_some_and(|s| haversine_m(pos, s) <= SITE_M);
        // Taking off and touching down are below the band, where no plan is
        // valid: judge the way on from the top of the climb.
        let plan_up = if self.climb != Climb::Done || at_site {
            up.max(self.terrain.elevation(pos) + climb_agl_m - self.terrain.elevation(self.home))
        } else {
            up
        };
        // ponytail: replans every tick; cache on condition changes if 50 Hz is too slow
        let plan = replan(
            &Request {
                envelope: &self.env,
                terrain: &self.terrain,
                home: self.home,
                airframe: self.airframe,
                from: pos,
                from_alt_rel_m: plan_up,
                battery_pct: f.battery_pct,
                max_flight_s: None,
            },
            &self.remaining,
        );
        let kept: Vec<&Segment> = self
            .remaining
            .iter()
            .filter(|s| plan.as_ref().is_some_and(|p| !p.skipped.contains(&s.id)))
            .collect();
        let next = plan.as_ref().and_then(|p| p.route.first());
        // where the mission goes next
        let ahead = landing.or(next.map(|w| LatLon::new(w.lat, w.lon)));
        let home_pct = self.guard.energy_pct(pos, self.home, agl);
        let site = self.guard.landing_site(pos, f.battery_pct, agl);
        let conditions = Conditions {
            unflyable: self.health.unflyable,
            lost: !(sigma <= self.env.sigma_max_m),
            sigma_near: sigma > 0.8 * self.env.sigma_max_m,
            home_reachable: f.battery_pct >= home_pct,
            site_reachable: site.is_some(),
            battery_at_floor: f.battery_pct <= self.env.battery_floor.margin_pct + home_pct,
            link_expired: f.link_age_s >= self.env.t_link_max_s,
            link_lost: self.health.link == Link::Lost,
            cross_check_lost: self.health.cross_check_lost,
            holding_cheaper: ahead
                .is_some_and(|to| haversine_m(self.home, to) > haversine_m(self.home, pos)),
            must_skip: plan.as_ref().is_some_and(|p| !p.skipped.is_empty()),
            // a requested landing is still to be flown; while touching down at
            // the site no way home from this height passes, so none is asked
            nothing_left: !at_site && (plan.is_none() || kept.is_empty() && landing.is_none()),
            degraded: self.health.gnss != Gnss::Good
                || self.health.thrust_degraded
                || self.health.imu_bad
                || self.health.link == Link::Intermittent,
        };
        let rung = self.exec.step(&conditions, &self.env.allowed);
        let fly = next.map(|w| (LatLon::new(w.lat, w.lon), w.alt_agl_m));
        let proposed = match rung {
            Rung::Continue | Rung::ContinueDegraded | Rung::SkipSegment => {
                // ponytail: `Command` has no speed, so "slower" is left to the autopilot
                fly.map_or(Command::Hold, |(to, agl_m)| Command::Setpoint { to, agl_m })
            }
            Rung::HoldForLink => Command::Hold,
            Rung::Rth => {
                // the first leg of the validated way home
                let home = replan(
                    &Request {
                        envelope: &self.env,
                        terrain: &self.terrain,
                        home: self.home,
                        airframe: self.airframe,
                        from: pos,
                        from_alt_rel_m: plan_up,
                        battery_pct: f.battery_pct + self.env.battery_floor.margin_pct,
                        max_flight_s: None,
                    },
                    &[],
                );
                let to = home
                    .and_then(|p| p.route.first().map(|w| LatLon::new(w.lat, w.lon)))
                    .filter(|&to| haversine_m(pos, to) > REACHED_M)
                    .unwrap_or(self.home);
                Command::Rth { to, agl_m: agl }
            }
            Rung::LandSite => Command::Land { site },
            Rung::LandNow => Command::Land { site: None },
        };
        if rung == Rung::SkipSegment
            && let Some(p) = &plan
        {
            self.remaining.retain(|s| !p.skipped.contains(&s.id));
        }
        let input = GuardInput {
            pos,
            agl_m: agl,
            sigma_m: sigma,
            battery_pct: f.battery_pct,
            link_age_s: f.link_age_s,
            unflyable: self.health.unflyable,
        };
        // the guard passes any legal landing through while returning, so a
        // requested one is only proposed when it forces nothing
        let forced = self.guard.would_force(&input);
        let mission = matches!(
            rung,
            Rung::Continue | Rung::ContinueDegraded | Rung::SkipSegment
        );
        let proposed = match (self.climb, landing) {
            // straight up first; at home, a return is a landing where it stands
            (Climb::From(at), _)
                if mission || (rung == Rung::Rth && haversine_m(pos, self.home) > SITE_M) =>
            {
                Command::Setpoint {
                    to: at,
                    agl_m: climb_agl_m,
                }
            }
            (_, Some(site)) if mission && !forced => Command::Land { site: Some(site) },
            _ => proposed,
        };
        let mut command = self.guard.check(&input, proposed);
        // a return forced just after take-off still climbs before it sets off
        if let Climb::From(at) = self.climb
            && haversine_m(pos, self.home) > SITE_M
            && match command {
                Command::Rth { .. } => true,
                Command::Land { site: Some(s) } => haversine_m(pos, s) > SITE_M,
                _ => false,
            }
        {
            command = Command::Setpoint {
                to: at,
                agl_m: climb_agl_m,
            };
        }
        if self.mountain
            && let Command::Rth { agl_m, .. } = &mut command
            && let Some(held) = self.commanded_agl_m
        {
            let [lo, hi] = self.env.agl_band_m;
            *agl_m = held.clamp(lo, hi);
        }
        // down at the site, nothing lifts it until told to take off
        if self.landed && command != (Command::Land { site: None }) {
            command = Command::Land { site: self.landing };
        }
        if let Command::Setpoint { agl_m, .. } = command {
            self.commanded_agl_m = Some(agl_m);
        }
        let touching = self.landing.is_some_and(|s| {
            command == Command::Land { site: Some(s) } && haversine_m(pos, s) <= SITE_M
        }) && f.agl_m.is_some_and(|a| a <= GROUND_AGL_M);
        self.on_ground_s = if touching { self.on_ground_s + dt } else { 0.0 };
        self.landed |= self.on_ground_s >= GROUND_S;
        self.latched |= forced || rung >= Rung::Rth;
        self.no_take_off = forced
            || matches!(self.health.gnss, Gnss::Lost | Gnss::Spoofed)
            || self.health.imu_bad
            || self.health.thrust_degraded
            || conditions.unflyable
            || conditions.lost
            || conditions.sigma_near
            || !conditions.home_reachable
            || conditions.battery_at_floor
            || conditions.link_expired
            || conditions.link_lost
            || conditions.cross_check_lost
            || rung >= Rung::HoldForLink;
        Output {
            conditions,
            home_pct,
            guarded: replaced(proposed, command),
            command,
            rung,
            health: self.health,
            position: pos,
            sigma_m: sigma,
            velocity_mps: self
                .ekf
                .as_ref()
                .map_or([0.0; 3], |e| [e.x[3], e.x[4], e.x[5]]),
        }
    }
}
