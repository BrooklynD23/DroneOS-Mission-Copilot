use droneos_engine::envelope::{BatteryFloor, BatteryFloorMode, Contingency, Envelope, Zone};
use droneos_engine::geo::{
    Enu, LatLon, haversine_m, point_in_ring, ring_xy, segment_intersects_ring, segment_within_ring,
};
use droneos_engine::mission_v2::{Action, EngineWaypoint};
use droneos_engine::terrain::Terrain;
use droneos_onboard::executive::Rung;
use droneos_onboard::guard::{Guard, GuardInput};
use droneos_onboard::health::Gnss;
use droneos_onboard::replanner::{Request, Segment, check_route, replan};
use droneos_onboard::runtime::Onboard;
use droneos_onboard::terrain_match::{Match, TerrainMatcher};
use droneos_onboard::{Airframe, Command, GnssFix, SensorFrame};
use proptest::prelude::*;

const HOME: LatLon = LatLon::new(47.0, 8.0);

fn ll(e: f64, n: f64) -> LatLon {
    Enu::new(HOME).to_ll([e, n])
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
        agl_band_m: [10.0, 120.0],
        battery_floor: BatteryFloor {
            mode: BatteryFloorMode::DynamicRth,
            margin_pct: 20.0,
        },
        t_link_max_s: 60.0,
        sigma_max_m: 10.0,
        landing_sites: vec![ll(250.0, 0.0)],
        allowed: vec![
            Contingency::Continue,
            Contingency::ContinueDegraded,
            Contingency::SkipSegment,
            Contingency::HoldForLink,
            Contingency::Rth,
            Contingency::LandSite,
            Contingency::LandNow,
        ],
        objective_priority: vec!["a".into(), "b".into()],
    }
}

fn airframe() -> Airframe {
    Airframe {
        battery_wh: 100.0,
        cruise_power_w: 360.0,
        speed_mps: 10.0,
        motors: 4,
    }
}

fn wp(id: &str, e: f64, n: f64) -> EngineWaypoint {
    let p = ll(e, n);
    EngineWaypoint {
        id: id.into(),
        lat: p.lat,
        lon: p.lon,
        alt_amsl_m: 40.0,
        alt_agl_m: 40.0,
        alt_rel_home_m: 40.0,
        action: Action::Photo,
        gimbal: None,
        hold_s: None,
        yaw_deg: None,
    }
}

fn segments() -> Vec<Segment> {
    vec![
        Segment {
            id: "a".into(),
            waypoints: vec![wp("wp1", 100.0, 0.0), wp("wp2", 200.0, 0.0)],
        },
        Segment {
            id: "b".into(),
            waypoints: vec![wp("wp3", 200.0, 400.0), wp("wp4", -400.0, 400.0)],
        },
    ]
}

fn frame(t: f64, e: f64, n: f64) -> SensorFrame {
    SensorFrame {
        t_s: t,
        gnss: Some(GnssFix {
            pos: ll(e, n),
            accuracy_m: 1.0,
        }),
        accel_enu_mps2: [0.0; 3],
        baro_amsl_m: 40.0,
        mag_heading_deg: Some(90.0),
        agl_m: Some(40.0),
        vio_delta_m: Some([0.0, 0.0]),
        neighbours: vec![],
        link_age_s: 0.0,
        battery_pct: 100.0,
        motors_out: 0,
        thrust_frac: 1.0,
    }
}

fn onboard() -> Onboard {
    Onboard::new(envelope(), HOME, Terrain::default(), airframe(), segments()).unwrap()
}

/// Settle at (e, n), then apply `edit` to one more frame.
fn rung_after(e: f64, edit: impl Fn(&mut SensorFrame)) -> Rung {
    let mut o = onboard();
    for t in 0..3 {
        o.step(&frame(f64::from(t), e, 0.0));
    }
    let mut f = frame(3.0, e, 0.0);
    edit(&mut f);
    o.step(&f).rung
}

#[test]
fn scripted_frames_reach_every_rung() {
    assert_eq!(rung_after(50.0, |_| {}), Rung::Continue);
    assert_eq!(
        rung_after(50.0, |f| f.thrust_frac = 0.7),
        Rung::ContinueDegraded
    );
    // enough to get home and finish "a", not "b"
    assert_eq!(
        rung_after(50.0, |f| f.battery_pct = 30.0),
        Rung::SkipSegment
    );
    assert_eq!(rung_after(50.0, |f| f.link_age_s = 15.0), Rung::HoldForLink);
    assert_eq!(rung_after(50.0, |f| f.link_age_s = 60.0), Rung::Rth);
    // 300 m out: home needs ~3 %, the site at 250 m needs less than we have
    assert_eq!(rung_after(300.0, |f| f.battery_pct = 3.0), Rung::LandSite);
    assert_eq!(rung_after(50.0, |f| f.motors_out = 1), Rung::LandNow);
}

#[test]
fn guard_forces_rth_at_t_link_max() {
    let mut g = Guard::new(envelope(), HOME, 0.01, 0.1);
    let at = ll(50.0, 0.0);
    let go = Command::Setpoint {
        to: ll(100.0, 0.0),
        agl_m: 40.0,
    };
    let mut input = GuardInput {
        pos: at,
        agl_m: 40.0,
        sigma_m: 1.0,
        battery_pct: 90.0,
        link_age_s: 59.9,
        unflyable: false,
    };
    assert_eq!(g.check(&input, go), go);
    input.link_age_s = 60.0;
    assert_eq!(
        g.check(&input, go),
        Command::Rth {
            to: HOME,
            agl_m: 40.0
        }
    );
}

/// 3 km square DEM with two unequal hills, or flat.
fn dem(height: f64) -> Terrain {
    let (n, step) = (301usize, 10.0);
    let sw = ll(-1500.0, -1500.0);
    let ne = ll(1500.0, 1500.0);
    let heights_m = (0..n * n)
        .map(|i| {
            let (e, no) = (
                (i % n) as f64 * step - 1500.0,
                (i / n) as f64 * step - 1500.0,
            );
            let hill = |ce: f64, cn: f64, r: f64| {
                (-((e - ce).powi(2) + (no - cn).powi(2)) / (r * r)).exp()
            };
            (height * (hill(150.0, 60.0, 130.0) + 0.6 * hill(-90.0, -80.0, 70.0))) as f32
        })
        .collect();
    Terrain::Grid {
        lat0: sw.lat,
        lon0: sw.lon,
        dlat: (ne.lat - sw.lat) / (n - 1) as f64,
        dlon: (ne.lon - sw.lon) / (n - 1) as f64,
        rows: n,
        cols: n,
        heights_m,
    }
}

fn matched(t: &Terrain, offset: [f64; 2]) -> Match {
    let mut m = TerrainMatcher::default();
    let mut out = Match::Insufficient;
    for i in 0..40 {
        let (e, n) = (-200.0 + 10.0 * f64::from(i), 20.0);
        let ground = t.elevation(ll(e, n));
        // the dead-reckoned position is wrong by `offset`
        m.push([e + offset[0], n + offset[1]], ground);
        out = m.solve(t, &Enu::new(HOME));
    }
    out
}

#[test]
fn terrain_match_converges_on_the_hill_and_reports_low_relief_on_flat() {
    let Match::Fix { offset } = matched(&dem(80.0), [35.0, -25.0]) else {
        panic!("no fix")
    };
    assert!(
        (offset[0] + 35.0).abs() <= 5.0 && (offset[1] - 25.0).abs() <= 5.0,
        "{offset:?}"
    );
    assert_eq!(matched(&dem(0.0), [35.0, -25.0]), Match::LowRelief);
}

#[test]
fn spoof_ramp_is_detected_in_bounded_time_on_the_hill() {
    let terrain = dem(80.0);
    let mut o = Onboard::new(envelope(), HOME, terrain.clone(), airframe(), segments()).unwrap();
    for t in 0..90 {
        let e = -300.0 + 5.0 * f64::from(t);
        let ground = terrain.elevation(ll(e, 0.0));
        let ramp = (f64::from(t) - 30.0).max(0.0); // 1 m/s northward from t = 30
        let mut f = frame(f64::from(t), e, ramp);
        f.baro_amsl_m = 120.0;
        f.agl_m = Some(120.0 - ground);
        f.vio_delta_m = Some([if t == 0 { 0.0 } else { 5.0 }, 0.0]);
        let spoofed = o.step(&f).health.gnss == Gnss::Spoofed;
        assert!(!(spoofed && t <= 30), "false alarm at {t}");
        if spoofed {
            assert!(t <= 60, "late: {t}");
            return;
        }
    }
    panic!("never detected");
}

#[test]
fn neighbour_ranges_expose_a_jump() {
    let mut o = onboard();
    let mut f = frame(0.0, 0.0, 0.0);
    o.step(&f);
    f = frame(1.0, 40.0, 0.0);
    f.vio_delta_m = None;
    f.neighbours = vec![droneos_onboard::NeighbourRange {
        pos: ll(100.0, 0.0),
        range_m: 100.0,
    }];
    assert_eq!(o.step(&f).health.gnss, Gnss::Spoofed);
}

fn legal(env: &Envelope, p: LatLon) -> bool {
    point_in_ring(p.xy(), &ring_xy(&env.hard_fence))
        && !env
            .no_fly
            .iter()
            .any(|z| point_in_ring(p.xy(), &ring_xy(&z.ring)))
}

/// Concave (U-shaped) fence with a no-fly square.
fn awkward() -> Envelope {
    let mut e = envelope();
    e.hard_fence = [
        (-300.0, -100.0),
        (300.0, -100.0),
        (300.0, 300.0),
        (100.0, 300.0),
        (100.0, 50.0),
        (-100.0, 50.0),
        (-100.0, 300.0),
        (-300.0, 300.0),
    ]
    .map(|(x, y)| ll(x, y))
    .to_vec();
    e.no_fly = vec![Zone {
        id: "z".into(),
        name: "z".into(),
        ring: vec![
            ll(100.0, -60.0),
            ll(160.0, -60.0),
            ll(160.0, 0.0),
            ll(100.0, 0.0),
        ],
    }];
    e.landing_sites = vec![ll(200.0, 200.0), ll(900.0, 900.0), ll(-200.0, 0.0)];
    e
}

fn command() -> impl Strategy<Value = Command> {
    let p = (-800.0..800.0, -800.0..800.0).prop_map(|(x, y)| ll(x, y));
    prop_oneof![
        (p.clone(), -50.0..300.0).prop_map(|(to, agl_m)| Command::Setpoint { to, agl_m }),
        Just(Command::Hold),
        (p.clone(), -50.0..300.0).prop_map(|(to, agl_m)| Command::Rth { to, agl_m }),
        p.prop_map(|s| Command::Land { site: Some(s) }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn guard_never_commands_outside_the_fence(
        script in prop::collection::vec(
            ((-500.0..500.0f64, -300.0..500.0f64), 0.0..15.0f64, 0.0..100.0f64, 0.0..90.0f64, prop::bool::weighted(0.05), command()),
            1..30,
        ),
    ) {
        let env = awkward();
        let fence = ring_xy(&env.hard_fence);
        let mut g = Guard::new(env.clone(), HOME, 0.01, 0.1);
        for ((e, n), sigma_m, battery_pct, link_age_s, unflyable, cmd) in script {
            let pos = ll(e, n);
            let input = GuardInput { pos, agl_m: 40.0, sigma_m, battery_pct, link_age_s, unflyable };
            // NaN / inf in every guard input and in the proposed target
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let nowhere = LatLon::new(bad, bad);
                for i in [
                    GuardInput { pos: nowhere, ..input },
                    GuardInput { agl_m: bad, sigma_m: bad, ..input },
                    GuardInput { battery_pct: bad, link_age_s: bad, ..input },
                ] {
                    for c in [cmd, Command::Setpoint { to: nowhere, agl_m: bad }] {
                        match Guard::new(env.clone(), HOME, 0.01, 0.1).check(&i, c) {
                            Command::Setpoint { to, agl_m } | Command::Rth { to, agl_m } => {
                                prop_assert!(legal(&env, i.pos) && legal(&env, to));
                                prop_assert!((10.0..=120.0).contains(&agl_m));
                            }
                            Command::Land { site: Some(to) } => prop_assert!(legal(&env, to)),
                            Command::Land { site: None } | Command::Hold => {}
                        }
                    }
                }
            }
            // the latched guard, and a fresh one so early latches do not hide cases
            for out in [g.check(&input, cmd), Guard::new(env.clone(), HOME, 0.01, 0.1).check(&input, cmd)] {
            let target = match out {
                Command::Setpoint { to, .. } | Command::Rth { to, .. } => Some(to),
                Command::Land { site } => site,
                Command::Hold => None,
            };
            if let Some(to) = target {
                prop_assert!(legal(&env, pos) && legal(&env, to), "{out:?} from {pos:?}");
                prop_assert!(segment_within_ring(pos.xy(), to.xy(), &fence), "{out:?}");
                for z in &env.no_fly {
                    prop_assert!(!segment_intersects_ring(pos.xy(), to.xy(), &ring_xy(&z.ring)));
                }
            }
            if let Command::Setpoint { agl_m, .. } | Command::Rth { agl_m, .. } = out {
                prop_assert!((10.0..=120.0).contains(&agl_m));
            }
            }
        }
    }
}

/// Overwrite one sensor value with `bad`.
fn poison(f: &mut SensorFrame, field: usize, bad: f64) {
    let fix = f.gnss.unwrap();
    let neighbour = |pos, range_m| vec![droneos_onboard::NeighbourRange { pos, range_m }];
    match field {
        0 => {
            f.gnss = Some(GnssFix {
                pos: LatLon::new(bad, fix.pos.lon),
                ..fix
            })
        }
        1 => {
            f.gnss = Some(GnssFix {
                pos: LatLon::new(fix.pos.lat, bad),
                ..fix
            })
        }
        2 => {
            f.gnss = Some(GnssFix {
                accuracy_m: bad,
                ..fix
            })
        }
        3 => {
            f.gnss = Some(GnssFix {
                accuracy_m: 0.0,
                ..fix
            })
        }
        4 => {
            f.gnss = Some(GnssFix {
                accuracy_m: -1.0,
                ..fix
            })
        }
        5 => f.baro_amsl_m = bad,
        6 => f.accel_enu_mps2 = [bad; 3],
        7 => f.vio_delta_m = Some([bad, 0.0]),
        8 => f.agl_m = Some(bad),
        9 => f.neighbours = neighbour(LatLon::new(bad, bad), 10.0),
        10 => f.neighbours = neighbour(HOME, bad),
        _ => f.t_s = bad,
    }
}

proptest! {
    #[test]
    fn non_finite_sensors_never_poison_the_estimate(
        bad in prop::sample::select(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY]),
        script in prop::collection::vec(0usize..12, 1..12),
    ) {
        let env = awkward();
        let mut o = Onboard::new(env.clone(), HOME, Terrain::default(), airframe(), segments()).unwrap();
        let mut t = 0.0;
        let clean = |t| frame(t, 20.0, -20.0);
        o.step(&clean(t));
        for field in script.into_iter().map(Some).chain([None, None, None]) {
            t += 1.0;
            let mut f = clean(t);
            if let Some(field) = field {
                poison(&mut f, field, bad);
            }
            let out = o.step(&f);
            prop_assert!(out.sigma_m.is_finite(), "sigma after {field:?} {bad}");
            prop_assert!(haversine_m(out.position, ll(20.0, -20.0)) < 5.0, "{:?}", out.position);
            if let Command::Setpoint { to, .. } | Command::Rth { to, .. } = out.command {
                prop_assert!(legal(&env, to));
            }
        }
    }
}

proptest! {
    #[test]
    fn replanner_never_emits_a_route_the_validator_rejects(
        points in prop::collection::vec((-400.0..400.0f64, -200.0..400.0f64), 1..8),
        from in (-250.0..250.0f64, -90.0..40.0f64),
        battery in 0.0..100.0f64,
    ) {
        let env = awkward();
        let remaining: Vec<Segment> = points.iter().enumerate()
            .map(|(i, &(e, n))| Segment { id: format!("s{i}"), waypoints: vec![wp(&format!("wp{i}"), e, n)] })
            .collect();
        let terrain = Terrain::default();
        let req = Request {
            envelope: &env, terrain: &terrain, home: HOME, airframe: airframe(),
            from: ll(from.0, from.1), from_alt_rel_m: 40.0, battery_pct: battery, max_flight_s: None,
        };
        if let Some(plan) = replan(&req, &remaining) {
            prop_assert_eq!(check_route(&req, &plan.route), Ok(()));
        }
    }
}

#[test]
fn replanner_drops_the_lowest_priority_segment_first() {
    let env = envelope();
    let terrain = Terrain::default();
    let req = Request {
        envelope: &env,
        terrain: &terrain,
        home: HOME,
        airframe: airframe(),
        from: HOME,
        from_alt_rel_m: 40.0,
        battery_pct: 30.0,
        max_flight_s: None,
    };
    let plan = replan(&req, &segments()).unwrap();
    assert_eq!(plan.skipped, vec!["b".to_string()]);
}

#[test]
fn guard_refuses_a_return_leg_that_does_not_lead_home() {
    // right arm of the U: the straight leg home cuts the notch
    let input = GuardInput {
        pos: ll(200.0, 200.0),
        agl_m: 40.0,
        sigma_m: 1.0,
        battery_pct: 90.0,
        link_age_s: 60.0,
        unflyable: false,
    };
    let check = |x, y| {
        let to = ll(x, y);
        let out =
            Guard::new(awkward(), HOME, 0.01, 0.1).check(&input, Command::Rth { to, agl_m: 40.0 });
        (out, to)
    };
    // farther from home, and home is not reachable from there either
    let (out, _) = check(250.0, 280.0);
    assert!(matches!(out, Command::Land { .. }), "{out:?}");
    // a real dog-leg: closer, with a legal leg home
    let (out, to) = check(150.0, 20.0);
    assert_eq!(out, Command::Rth { to, agl_m: 40.0 });
}

#[test]
fn slow_spoof_is_caught_against_the_anchor() {
    let mut o = onboard();
    let mut detected = None;
    let mut last = HOME;
    for t in 0..1500 {
        // truth stays at the origin; GNSS walks north at 0.3 m/s
        let out = o.step(&frame(f64::from(t), 0.0, 0.3 * f64::from(t)));
        if out.health.gnss == Gnss::Spoofed {
            detected.get_or_insert(t);
        }
        last = out.position;
    }
    assert!(detected.is_some_and(|t| t <= 40), "{detected:?}");
    assert!(
        haversine_m(last, HOME) < 12.0,
        "{}",
        haversine_m(last, HOME)
    );
}

/// Deterministic standard normal noise.
struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let r = (-2.0 * (1.0 - self.uniform()).ln()).sqrt();
        r * (std::f64::consts::TAU * self.uniform()).cos()
    }
}

/// Assumed error model, not measured: VIO with 1 % scale error, 0.5 deg heading
/// error and 2 cm noise per step; GNSS with 1 m white noise plus a wandering
/// bias of about 1 m, reporting 1.5 m.
#[test]
fn realistic_vio_drift_and_gnss_noise_raise_no_alarm() {
    for seed in 0..10 {
        // hover, then a long circuit
        for speed in [0.0, 5.0] {
            let mut o = onboard();
            let mut rng = Noise(seed);
            let (mut truth, mut bias) = ([0.0f64; 2], [0.0f64; 2]);
            for t in 0..1500u32 {
                let a = f64::from(t) * std::f64::consts::TAU / 200.0;
                let step = if t == 0 {
                    [0.0; 2]
                } else {
                    [speed * a.cos(), speed * a.sin()]
                };
                truth = [truth[0] + step[0], truth[1] + step[1]];
                for b in &mut bias {
                    *b = 0.99 * *b + 0.14 * rng.normal();
                }
                let mut f = frame(
                    f64::from(t),
                    truth[0] + bias[0] + rng.normal(),
                    truth[1] + bias[1] + rng.normal(),
                );
                f.gnss = f.gnss.map(|g| GnssFix {
                    accuracy_m: 1.5,
                    ..g
                });
                let (sin, cos) = 0.5f64.to_radians().sin_cos();
                f.vio_delta_m = Some([
                    1.01 * (cos * step[0] - sin * step[1]) + 0.02 * rng.normal(),
                    1.01 * (sin * step[0] + cos * step[1]) + 0.02 * rng.normal(),
                ]);
                let gnss = o.step(&f).health.gnss;
                assert_ne!(gnss, Gnss::Spoofed, "seed {seed}, speed {speed}, t {t}");
            }
        }
    }
}

/// Fly east at 5 m/s with GNSS out for t in 30..90; from t = 90 it is `north_m` off.
fn after_outage(north_m: f64, vio_out: bool) -> Vec<Gnss> {
    let mut o = onboard();
    (0..150u32)
        .map(|t| {
            let out = (30..90).contains(&t);
            let off = if t >= 90 { north_m } else { 0.0 };
            let mut f = frame(f64::from(t), 5.0 * f64::from(t) - 300.0, off);
            f.vio_delta_m = Some([if t == 0 { 0.0 } else { 5.0 }, 0.0]);
            if out {
                f.gnss = None;
                if vio_out {
                    f.vio_delta_m = None;
                }
            }
            o.step(&f).health.gnss
        })
        .collect()
}

#[test]
fn honest_fix_returning_from_an_outage_is_not_flagged() {
    for vio_out in [false, true] {
        assert!(!after_outage(0.0, vio_out).contains(&Gnss::Spoofed));
    }
}

#[test]
fn spoofed_fix_returning_from_an_outage_cannot_reanchor() {
    let seen = after_outage(60.0, false);
    assert!(
        seen[90..].iter().all(|&g| g == Gnss::Spoofed),
        "{:?}",
        &seen[90..]
    );
}

/// Honest GNSS with 1.5 m white noise at 10 Hz (the sim's assumed level), perfect
/// VIO: single outlier pairs must not latch "Spoofed".
#[test]
fn white_gnss_noise_at_10_hz_never_latches_spoofed() {
    for seed in 0..20 {
        let mut o = onboard();
        let mut rng = Noise(seed);
        for t in 0..3000u32 {
            let mut f = frame(f64::from(t) * 0.1, 1.5 * rng.normal(), 1.5 * rng.normal());
            f.gnss = f.gnss.map(|g| GnssFix {
                accuracy_m: 1.5,
                ..g
            });
            let gnss = o.step(&f).health.gnss;
            assert_ne!(gnss, Gnss::Spoofed, "seed {seed}, t {t}");
        }
    }
}

/// Fly east at 5 m/s at 10 Hz; `edit` breaks sensors. Returns the last output
/// and the worst horizontal estimate error.
fn eastbound(edit: impl Fn(f64, &mut SensorFrame)) -> (droneos_onboard::runtime::Output, f64) {
    let mut o = onboard();
    let (mut worst, mut last) = (0.0f64, None);
    for i in 0..600u32 {
        let t = f64::from(i) * 0.1;
        let e = -150.0 + 5.0 * t;
        let mut f = frame(t, e, -100.0);
        f.vio_delta_m = Some([if i == 0 { 0.0 } else { 0.5 }, 0.0]);
        edit(t, &mut f);
        let out = o.step(&f);
        worst = worst.max(haversine_m(out.position, ll(e, -100.0)));
        last = Some(out);
    }
    (last.unwrap(), worst)
}

fn accel_ramp(t: f64, f: &mut SensorFrame) {
    f.accel_enu_mps2 = [0.5 * (t - 10.0).max(0.0); 3];
}

#[test]
fn drifting_accelerometer_is_excluded_and_the_estimate_holds() {
    let (out, worst) = eastbound(accel_ramp);
    assert!(out.health.imu_bad);
    assert!(worst < 8.0, "{worst}");
    assert_eq!(out.health.gnss, Gnss::Good);
}

#[test]
fn healthy_accelerometer_is_kept() {
    assert!(!eastbound(|_, _| {}).0.health.imu_bad);
}

#[test]
fn drifting_accelerometer_without_vio_cannot_stay_confident_and_wrong() {
    let mut o = onboard();
    for i in 0..600u32 {
        let t = f64::from(i) * 0.1;
        let mut f = frame(t, 0.0, -100.0);
        f.vio_delta_m = None;
        accel_ramp(t, &mut f);
        let out = o.step(&f);
        let err = haversine_m(out.position, ll(0.0, -100.0));
        assert!(
            err < 10.0 || out.sigma_m > 8.0,
            "t {t}: error {err}, sigma {}",
            out.sigma_m
        );
    }
}

#[test]
fn losing_vio_loses_the_gnss_cross_check_and_returns_home() {
    let (out, _) = eastbound(|t, f| {
        if t >= 20.0 {
            f.vio_delta_m = None;
        }
    });
    assert!(out.health.cross_check_lost);
    assert!(out.rung >= Rung::Rth, "{:?}", out.rung);
    // a short dropout is ridden out, and a flight that never had VIO is unchanged
    for (from, to) in [(20.0, 21.0), (0.0, 100.0)] {
        let (out, _) = eastbound(|t, f| {
            if (from..to).contains(&t) {
                f.vio_delta_m = None;
            }
        });
        assert!(!out.health.cross_check_lost);
    }
}
