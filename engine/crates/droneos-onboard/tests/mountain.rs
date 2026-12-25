//! WAVE-21: the opt-in mission behaviour (height on the way home, take-off,
//! requested landing). Scripted frames; no physics here (see the harness tests).

use droneos_engine::envelope::{BatteryFloor, BatteryFloorMode, Contingency, Envelope, Zone};
use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::mission_v2::{Action, EngineWaypoint};
use droneos_engine::terrain::Terrain;
use droneos_onboard::executive::Rung;
use droneos_onboard::replanner::Segment;
use droneos_onboard::runtime::{Onboard, Output};
use droneos_onboard::{Airframe, Command, GnssFix, SensorFrame};

const HOME: LatLon = LatLon::new(47.0, 8.0);

fn ll(e: f64, n: f64) -> LatLon {
    Enu::new(HOME).to_ll([e, n])
}

fn site() -> LatLon {
    ll(250.0, 0.0)
}

fn envelope() -> Envelope {
    Envelope {
        hard_fence: vec![
            ll(-500.0, -500.0),
            ll(500.0, -500.0),
            ll(500.0, 500.0),
            ll(-500.0, 500.0),
        ],
        no_fly: vec![],
        agl_band_m: [20.0, 120.0],
        battery_floor: BatteryFloor {
            mode: BatteryFloorMode::DynamicRth,
            margin_pct: 20.0,
        },
        t_link_max_s: 60.0,
        sigma_max_m: 10.0,
        landing_sites: vec![site()],
        allowed: vec![
            Contingency::Continue,
            Contingency::ContinueDegraded,
            Contingency::SkipSegment,
            Contingency::HoldForLink,
            Contingency::Rth,
            Contingency::LandSite,
            Contingency::LandNow,
        ],
        objective_priority: vec!["a".into()],
    }
}

fn segment(id: &str, e: f64, n: f64) -> Segment {
    let p = ll(e, n);
    Segment {
        id: id.into(),
        waypoints: vec![EngineWaypoint {
            id: id.into(),
            lat: p.lat,
            lon: p.lon,
            alt_amsl_m: 60.0,
            alt_agl_m: 60.0,
            alt_rel_home_m: 60.0,
            action: Action::Photo,
            gimbal: None,
            hold_s: None,
            yaw_deg: None,
        }],
    }
}

fn onboard_with(env: Envelope, route: Vec<Segment>) -> Onboard {
    let airframe = Airframe {
        battery_wh: 100.0,
        cruise_power_w: 360.0,
        speed_mps: 10.0,
        motors: 4,
    };
    Onboard::new(env, HOME, Terrain::default(), airframe, route).unwrap()
}

fn onboard(route: Vec<Segment>) -> Onboard {
    onboard_with(envelope(), route)
}

/// A drone that is wherever the test puts it, one frame per second.
struct Plant {
    t: f64,
    e: f64,
    n: f64,
    agl: f64,
}

impl Plant {
    fn at(e: f64, agl: f64) -> Self {
        Self {
            t: 0.0,
            e,
            n: 0.0,
            agl,
        }
    }

    fn frame(&self) -> SensorFrame {
        SensorFrame {
            t_s: self.t,
            gnss: Some(GnssFix {
                pos: ll(self.e, self.n),
                accuracy_m: 1.0,
            }),
            accel_enu_mps2: [0.0; 3],
            baro_amsl_m: self.agl,
            mag_heading_deg: Some(90.0),
            agl_m: Some(self.agl),
            vio_delta_m: Some([0.0, 0.0]),
            neighbours: vec![],
            link_age_s: 0.0,
            battery_pct: 100.0,
            motors_out: 0,
            thrust_frac: 1.0,
        }
    }

    fn tick(&mut self, o: &mut Onboard, edit: impl Fn(&mut SensorFrame)) -> Output {
        let mut f = self.frame();
        edit(&mut f);
        self.t += 1.0;
        o.step(&f)
    }

    /// Obey the command, at most 4 m along and 2.5 m up or down per tick (slow
    /// enough for the filter to follow without an accelerometer).
    fn obey(&mut self, c: Command) {
        let enu = Enu::new(HOME);
        let (to, agl) = match c {
            Command::Setpoint { to, agl_m } | Command::Rth { to, agl_m } => (Some(to), agl_m),
            Command::Hold => (None, self.agl),
            Command::Land { site } => {
                let over = site.is_none_or(|s| {
                    let s = enu.to_xy(s);
                    (s[0] - self.e).hypot(s[1] - self.n) < 3.0
                });
                (site, if over { 0.0 } else { self.agl })
            }
        };
        if let Some(to) = to {
            let to = enu.to_xy(to);
            let d = [to[0] - self.e, to[1] - self.n];
            let len = d[0].hypot(d[1]);
            if len > 0.0 {
                let k = len.min(4.0) / len;
                self.e += d[0] * k;
                self.n += d[1] * k;
            }
        }
        self.agl += (agl - self.agl).clamp(-2.5, 2.5);
    }

    /// Fly honestly (position and VIO agree) until `done`, at most `n` ticks.
    fn fly(
        &mut self,
        o: &mut Onboard,
        n: usize,
        mut done: impl FnMut(&Output, &Onboard) -> bool,
    ) -> Output {
        let mut last = [self.e, self.n];
        let mut vel = [0.0; 2];
        for _ in 0..n {
            let moved = [self.e - last[0], self.n - last[1]];
            let accel = [moved[0] - vel[0], moved[1] - vel[1]];
            (last, vel) = ([self.e, self.n], moved);
            let out = self.tick(o, |f| {
                f.vio_delta_m = Some(moved);
                f.accel_enu_mps2 = [accel[0], accel[1], 0.0];
            });
            if done(&out, o) {
                return out;
            }
            self.obey(out.command);
        }
        panic!("not reached: e {} n {} agl {}", self.e, self.n, self.agl);
    }
}

#[test]
fn without_the_opt_in_a_start_on_the_ground_gives_up_at_once() {
    let mut o = onboard(vec![segment("a", 200.0, 0.0)]);
    let out = Plant::at(0.0, 0.0).tick(&mut o, |_| {});
    assert_eq!(out.rung, Rung::Rth);
}

#[test]
fn start_on_ground_goes_straight_up_before_planning() {
    let mut o = onboard(vec![segment("a", 200.0, 0.0)]).start_on_ground();
    let mut p = Plant::at(0.0, 0.0);
    let out = p.tick(&mut o, |_| {});
    assert_eq!(out.rung, Rung::Continue);
    let Command::Setpoint { to, agl_m } = out.command else {
        panic!("{:?}", out.command)
    };
    assert_eq!(agl_m, 25.0);
    assert!(
        droneos_engine::geo::haversine_m(to, HOME) < 1.0,
        "not straight up"
    );
    let out = p.fly(
        &mut o,
        30,
        |out, _| matches!(out.command, Command::Setpoint { agl_m, .. } if agl_m == 60.0),
    );
    assert!(
        p.agl >= 24.0 && p.e.abs() < 1.0,
        "left early: {} {}",
        p.agl,
        p.e
    );
    assert_eq!(out.rung, Rung::Continue);
}

#[test]
fn a_dead_link_or_a_low_battery_on_the_ground_does_not_take_off() {
    let dead: fn(&mut SensorFrame) = |f| f.link_age_s = 60.0;
    let empty: fn(&mut SensorFrame) = |f| f.battery_pct = 10.0;
    for edit in [dead, empty] {
        let mut o = onboard(vec![segment("a", 200.0, 0.0)]).start_on_ground();
        let out = Plant::at(0.0, 0.0).tick(&mut o, edit);
        assert!(out.rung >= Rung::Rth);
        assert!(
            !matches!(out.command, Command::Setpoint { .. }),
            "{:?}",
            out.command
        );
    }
}

#[test]
fn with_mountain_the_way_home_holds_the_commanded_height() {
    for (on, want) in [(true, 60.0), (false, 90.0)] {
        let mut o = onboard(vec![segment("a", 200.0, 0.0)]).with_mountain(on);
        let mut p = Plant::at(50.0, 60.0);
        p.tick(&mut o, |_| {});
        // the ground has fallen away: 90 m measured, and the link expires
        p.agl = 90.0;
        let out = p.tick(&mut o, |f| f.link_age_s = 60.0);
        let Command::Rth { agl_m, .. } = out.command else {
            panic!("{:?}", out.command)
        };
        assert_eq!(agl_m, want, "mountain {on}");
    }
}

#[test]
fn a_site_that_is_not_approved_or_has_no_legal_leg_is_refused() {
    let mut o = onboard(vec![segment("a", 200.0, 0.0)]);
    assert!(o.request_landing(ll(100.0, 100.0)).is_err());
    assert!(o.request_landing(HOME).is_err(), "home is not listed here");
    assert!(o.request_landing(site()).is_ok());

    let mut env = envelope();
    env.no_fly = vec![Zone {
        id: "z".into(),
        name: "z".into(),
        ring: vec![
            ll(220.0, -20.0),
            ll(230.0, -20.0),
            ll(230.0, 20.0),
            ll(220.0, 20.0),
        ],
    }];
    let mut o = onboard_with(env, vec![segment("a", 200.0, 0.0)]);
    assert!(o.request_landing(site()).is_err());
}

#[test]
fn the_route_is_flown_first_then_the_site_then_home_again() {
    let mut o = onboard(vec![segment("a", 150.0, 0.0), segment("b", 250.0, 0.0)])
        .start_on_ground()
        .with_mountain(true);
    o.request_landing(site()).unwrap();
    assert!(o.take_off_again(vec![]).is_err(), "not landed");
    let mut p = Plant::at(0.0, 0.0);
    let mut seen_a = false;
    let first = p.tick(&mut o, |_| {});
    assert!(matches!(first.command, Command::Setpoint { .. }));
    let landed = p.fly(&mut o, 200, |out, o| {
        seen_a |= matches!(out.command, Command::Setpoint { to, .. } if to == ll(150.0, 0.0));
        assert!(
            out.rung < Rung::HoldForLink,
            "{:?} {:?}",
            out.rung,
            out.conditions
        );
        o.landed()
    });
    assert!(seen_a, "the route was skipped");
    assert_eq!(landed.command, Command::Land { site: Some(site()) });
    assert_eq!(p.agl, 0.0);

    o.take_off_again(vec![]).unwrap();
    assert!(!o.landed());
    let out = p.tick(&mut o, |_| {});
    let Command::Setpoint { to, agl_m } = out.command else {
        panic!("no climb: {:?}", out.command)
    };
    assert!(droneos_engine::geo::haversine_m(to, site()) < 5.0);
    assert_eq!(agl_m, 25.0);
    // the climb, then home, then down
    p.fly(&mut o, 200, |out, _| {
        matches!(out.command, Command::Rth { .. })
    });
}

#[test]
fn a_dead_link_on_the_ground_at_a_site_stays_down() {
    let mut o = onboard(vec![segment("a", 250.0, 0.0)]).start_on_ground();
    o.request_landing(site()).unwrap();
    let mut p = Plant::at(0.0, 0.0);
    p.fly(&mut o, 200, |_, o| o.landed());
    let out = p.tick(&mut o, |f| f.link_age_s = 60.0);
    assert_eq!(out.command, Command::Land { site: Some(site()) });
    assert!(o.take_off_again(vec![]).is_err());
    // once heading home or down, never resume
    p.tick(&mut o, |_| {});
    assert!(o.take_off_again(vec![]).is_err());
}

#[test]
fn every_emergency_overrides_a_requested_landing() {
    let approach = || {
        let mut o = onboard(vec![]);
        o.request_landing(site()).unwrap();
        let mut p = Plant::at(100.0, 60.0);
        let mut out = p.tick(&mut o, |_| {});
        for _ in 0..2 {
            out = p.tick(&mut o, |_| {});
        }
        assert_eq!(out.command, Command::Land { site: Some(site()) });
        (o, p)
    };
    let overrides: [fn(&mut SensorFrame); 4] = [
        |f| f.link_age_s = 60.0,
        // the guard alone sees an unreadable link age
        |f| f.link_age_s = f64::NAN,
        |f| f.battery_pct = 21.0,
        |f| f.motors_out = 1,
    ];
    for (i, edit) in overrides.into_iter().enumerate() {
        let (mut o, mut p) = approach();
        let out = p.tick(&mut o, edit);
        assert_ne!(
            out.command,
            Command::Land { site: Some(site()) },
            "case {i}"
        );
    }
    // lost position: no GNSS and no VIO until the uncertainty is over the limit
    let (mut o, mut p) = approach();
    let mut out = p.tick(&mut o, |_| {});
    for _ in 0..600 {
        out = p.tick(&mut o, |f| {
            f.gnss = None;
            f.vio_delta_m = None;
        });
        if out.sigma_m > 10.0 {
            break;
        }
    }
    assert_eq!(out.command, Command::Land { site: None }, "{}", out.sigma_m);
    // a link that is merely silent, with the site farther from home: hold
    let (mut o, mut p) = approach();
    let out = p.tick(&mut o, |f| f.link_age_s = 15.0);
    assert_eq!(out.command, Command::Hold);
}

#[test]
fn a_route_that_cannot_be_flown_means_home_not_the_site() {
    let mut o = onboard(vec![segment("a", -450.0, 450.0)]);
    o.request_landing(site()).unwrap();
    let mut p = Plant::at(100.0, 60.0);
    p.tick(&mut o, |_| {});
    // enough to get home, not to fly the segment first
    let out = p.tick(&mut o, |f| f.battery_pct = 29.0);
    assert_eq!(out.rung, Rung::Rth, "{:?}", out.conditions);
}

#[test]
fn a_motor_failure_on_the_ground_still_reads_as_land_where_you_are() {
    let mut o = onboard(vec![]).start_on_ground();
    o.request_landing(site()).unwrap();
    let mut p = Plant::at(0.0, 0.0);
    p.fly(&mut o, 200, |_, o| o.landed());
    let out = p.tick(&mut o, |f| f.motors_out = 1);
    assert_eq!(out.command, Command::Land { site: None });
}

/// Landed at the site after a take-off from home.
fn down_at_the_site() -> (Onboard, Plant) {
    let mut o = onboard(vec![]).start_on_ground();
    o.request_landing(site()).unwrap();
    let mut p = Plant::at(0.0, 0.0);
    p.fly(&mut o, 200, |_, o| o.landed());
    (o, p)
}

#[test]
fn no_take_off_with_a_bad_position_imu_or_thrust() {
    // an accelerometer that reports motion the camera does not see
    let (mut o, mut p) = down_at_the_site();
    let mut bad = false;
    for _ in 0..5 {
        bad |= p
            .tick(&mut o, |f| f.accel_enu_mps2 = [6.0, 0.0, 0.0])
            .health
            .imu_bad;
    }
    assert!(bad);
    // latched: a clean reading afterwards changes nothing
    p.tick(&mut o, |_| {});
    assert!(o.take_off_again(vec![]).is_err(), "bad IMU");

    let (mut o, mut p) = down_at_the_site();
    p.tick(&mut o, |f| f.thrust_frac = 0.7);
    assert!(o.take_off_again(vec![]).is_err(), "degraded thrust");

    let (mut o, mut p) = down_at_the_site();
    p.tick(&mut o, |f| f.gnss = None);
    assert!(o.take_off_again(vec![]).is_err(), "lost position");
    // a fix that is back is enough again
    p.tick(&mut o, |_| {});
    assert!(o.take_off_again(vec![]).is_ok());

    let (mut o, mut p) = down_at_the_site();
    let out = p.tick(&mut o, |f| {
        f.gnss = Some(GnssFix {
            pos: ll(250.0, 80.0),
            accuracy_m: 1.0,
        });
    });
    assert_eq!(out.health.gnss, droneos_onboard::health::Gnss::Spoofed);
    p.tick(&mut o, |_| {});
    assert!(o.take_off_again(vec![]).is_err(), "spoofed");
}

#[test]
fn a_return_forced_just_after_take_off_climbs_before_it_moves_sideways() {
    let low: fn(&mut SensorFrame) = |f| f.battery_pct = 21.0;
    let dead: fn(&mut SensorFrame) = |f| f.link_age_s = 60.0;
    for edit in [low, dead] {
        let (mut o, mut p) = down_at_the_site();
        o.take_off_again(vec![]).unwrap();
        p.tick(&mut o, |_| {});
        p.obey(Command::Setpoint {
            to: site(),
            agl_m: 25.0,
        });
        let out = p.tick(&mut o, edit);
        let Command::Setpoint { to, agl_m } = out.command else {
            panic!("moved off from {} m: {:?}", p.agl, out.command)
        };
        assert!(droneos_engine::geo::haversine_m(to, site()) < 5.0);
        assert_eq!(agl_m, 25.0);
        // high enough, it goes
        p.agl = 25.0;
        let out = p.tick(&mut o, edit);
        assert!(
            matches!(out.command, Command::Rth { .. }),
            "{:?}",
            out.command
        );
    }
}

#[test]
fn request_landing_is_an_error_once_a_return_is_latched() {
    let mut o = onboard(vec![segment("a", 200.0, 0.0)]);
    let mut p = Plant::at(50.0, 60.0);
    p.tick(&mut o, |_| {});
    p.tick(&mut o, |f| f.link_age_s = 60.0);
    p.tick(&mut o, |_| {});
    assert!(o.request_landing(site()).is_err());
}

#[test]
fn a_guard_that_forces_return_on_its_own_gets_no_landing_proposal() {
    // past the site, so holding is not cheaper; an unreadable link age is a
    // breach to the guard and not yet to the executive
    let mut o = onboard(vec![]);
    o.request_landing(site()).unwrap();
    let mut p = Plant::at(350.0, 60.0);
    for _ in 0..3 {
        p.tick(&mut o, |_| {});
    }
    let out = p.tick(&mut o, |f| f.link_age_s = f64::NAN);
    assert!(out.rung < Rung::HoldForLink, "{:?}", out.rung);
    assert!(
        matches!(out.command, Command::Rth { .. }),
        "{:?}",
        out.command
    );
}
