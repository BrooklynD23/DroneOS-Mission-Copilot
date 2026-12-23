//! TIER A SIM behaviour tests (WAVE-14 T14.1).

use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{Constraints, Mission, Site, Waypoint, validate};
use droneos_sim::comms::{Channel, LinkParams, crc32};
use droneos_sim::faults::{FaultEvent, FaultGroup, FaultKind};
use droneos_sim::rng::{Rng, SplitMix64};
use droneos_sim::{DT_S, Frame, Inputs, State, World, sense, step, uwb_range};
use std::sync::Arc;

const HOME: LatLon = LatLon::new(47.0, 8.0);

fn quiet() -> World {
    World::quiet(HOME, Terrain::default())
}

fn fault(group: FaultGroup, kind: FaultKind, t_s: f64, params: serde_json::Value) -> FaultEvent {
    FaultEvent {
        t_s,
        drone_id: "d1".into(),
        group,
        kind,
        params,
        duration_s: None,
    }
}

fn run(mut s: State, rng: &mut Rng, secs: f64, vel_sp: [f64; 3]) -> State {
    for _ in 0..(secs / DT_S).round() as usize {
        s = step(&s, &Inputs { vel_sp }, rng);
    }
    s
}

fn at(world: World, pos: [f64; 3]) -> (State, Rng) {
    let mut rng = Rng::new(7);
    let s = State::new(Arc::new(world), pos, &mut rng);
    (s, rng)
}

#[test]
fn rng_published_vectors() {
    // SplitMix64, seed 1234567 (Rosetta Code "Pseudo-random numbers/Splitmix64").
    let mut sm = SplitMix64::new(1_234_567);
    for want in [
        6_457_827_717_110_365_317_u64,
        3_203_168_211_198_807_973,
        9_817_491_932_198_370_423,
        4_593_380_528_125_082_431,
        16_408_922_859_458_223_821,
    ] {
        assert_eq!(sm.next_u64(), want);
    }
    // xoshiro256**, state {1,2,3,4} (rand_xoshiro reference test, from Blackman and Vigna's C).
    let mut x = Rng::from_state([1, 2, 3, 4]);
    for want in [
        11_520_u64,
        0,
        1_509_978_240,
        1_215_971_899_390_074_240,
        1_216_172_134_540_287_360,
        607_988_272_756_665_600,
        16_172_922_978_634_559_625,
        8_476_171_486_693_032_832,
        10_595_114_339_597_558_777,
        2_904_607_092_377_533_576,
    ] {
        assert_eq!(x.next_u64(), want);
    }
}

#[test]
fn hover_holds_altitude_with_zero_noise() {
    let (s, mut rng) = at(quiet(), [0.0, 0.0, 30.0]);
    let s = run(s, &mut rng, 60.0, [0.0; 3]);
    assert!((s.pos_m()[2] - 30.0).abs() < 0.05, "{:?}", s.pos_m());
}

#[test]
fn energy_matches_validator_battery_model_on_straight_route() {
    let enu = Enu::new(HOME);
    let far = enu.to_ll([600.0, 0.0]);
    let (alt, speed) = (30.0, 8.0);
    let mission = Mission {
        mission_id: "m".into(),
        speed_mps: speed,
        waypoints: vec![Waypoint {
            id: "w1".into(),
            lat: far.lat,
            lon: far.lon,
            alt_m: alt,
            action: "none".into(),
            hold_s: 0.0,
        }],
        notes: vec![],
    };
    let world = quiet();
    let site = Site {
        home: HOME,
        constraints: Constraints {
            geofence: vec![],
            no_fly: vec![],
            ceiling_m: 100.0,
            min_alt_m: 0.0,
            max_waypoints: 10,
            max_leg_m: 10_000.0,
            battery_wh: world.battery.battery_wh,
            cruise_power_w: world.battery.cruise_power_w,
            reserve_pct: 0.0,
        },
    };
    let model_wh = validate(&mission, &site, None).stats.energy_wh;

    let (mut s, mut rng) = at(world, [0.0; 3]);
    // climb, out, back, descend
    for target in [
        [0.0, 0.0, alt],
        [600.0, 0.0, alt],
        [0.0, 0.0, alt],
        [0.0, 0.0, 0.0],
    ] {
        for _ in 0..20_000 {
            let p = s.pos_m();
            let d = [target[0] - p[0], target[1] - p[1], target[2] - p[2]];
            if d.iter().map(|x| x * x).sum::<f64>().sqrt() < 0.5 {
                break;
            }
            let vel_sp = [
                d[0].clamp(-speed, speed),
                d[1].clamp(-speed, speed),
                d[2].clamp(-2.5, 2.5),
            ];
            s = step(&s, &Inputs { vel_sp }, &mut rng);
        }
    }
    let used = s.energy_used_wh();
    assert!(
        (used - model_wh).abs() / model_wh < 0.10,
        "sim {used} vs model {model_wh}"
    );
}

fn motor_out(frame: Frame) -> State {
    let mut w = quiet();
    w.frame = frame;
    w.faults = vec![fault(
        FaultGroup::Actuator,
        FaultKind::MotorOut,
        1.0,
        serde_json::json!({"motor": 0}),
    )];
    let (s, mut rng) = at(w, [0.0, 0.0, 50.0]);
    run(s, &mut rng, 8.0, [0.0; 3])
}

#[test]
fn motor_out_quad_falls_hex_holds() {
    let q = motor_out(Frame::Quad);
    assert!(q.pos_m()[2] < 40.0, "quad {:?}", q.pos_m());
    let h = motor_out(Frame::Hex);
    assert!((h.pos_m()[2] - 50.0).abs() < 1.0, "hex {:?}", h.pos_m());
}

#[test]
fn gnss_outage_gives_no_fixes() {
    let mut w = quiet();
    let mut e = fault(
        FaultGroup::Gnss,
        FaultKind::GnssLoss,
        1.0,
        serde_json::json!({}),
    );
    e.duration_s = Some(2.0);
    w.faults = vec![e];
    let (s, mut rng) = at(w, [0.0, 0.0, 30.0]);
    assert!(sense(&s, &mut rng).gnss.is_some());
    let s = run(s, &mut rng, 2.0, [0.0; 3]);
    assert!(sense(&s, &mut rng).gnss.is_none());
    let s = run(s, &mut rng, 2.0, [0.0; 3]);
    assert!(sense(&s, &mut rng).gnss.is_some());
}

#[test]
fn spoof_ramp_moves_fixes_but_not_truth() {
    let mut w = quiet();
    w.faults = vec![fault(
        FaultGroup::Gnss,
        FaultKind::GnssSpoof,
        0.0,
        serde_json::json!({"offset_e_m": 40.0, "ramp_s": 20.0}),
    )];
    let (s, mut rng) = at(w, [0.0, 0.0, 30.0]);
    let enu = Enu::new(HOME);
    let s = run(s, &mut rng, 10.0, [0.0; 3]);
    let half = enu.to_xy(sense(&s, &mut rng).gnss.unwrap().pos)[0];
    assert!((half - 20.0).abs() < 0.2, "{half}");
    let s = run(s, &mut rng, 20.0, [0.0; 3]);
    let full = enu.to_xy(sense(&s, &mut rng).gnss.unwrap().pos)[0];
    assert!((full - 40.0).abs() < 0.2, "{full}");
    assert!(s.pos_m()[0].abs() < 0.01);
}

#[test]
fn same_seed_identical_trajectory() {
    let fly = |seed| {
        let w = World::noisy(HOME, Terrain::default());
        let mut rng = Rng::new(seed);
        let mut s = State::new(Arc::new(w), [0.0, 0.0, 30.0], &mut rng);
        let mut out = Vec::new();
        for _ in 0..500 {
            s = step(
                &s,
                &Inputs {
                    vel_sp: [3.0, 1.0, 0.0],
                },
                &mut rng,
            );
            out.push((s.pos_m(), format!("{:?}", sense(&s, &mut rng))));
        }
        out
    };
    assert_eq!(fly(42), fly(42));
    assert_ne!(fly(42), fly(43));
}

/// Square grid of 10 m posts, +-600 m around home; `h(east, north)` in metres.
fn grid(h: impl Fn(f64, f64) -> f64) -> Terrain {
    let enu = Enu::new(HOME);
    let n = 121;
    let sw = enu.to_ll([-600.0, -600.0]);
    let one = enu.to_ll([-590.0, -590.0]);
    let mut heights_m = Vec::with_capacity(n * n);
    for r in 0..n {
        for c in 0..n {
            heights_m.push(h(-600.0 + 10.0 * c as f64, -600.0 + 10.0 * r as f64) as f32);
        }
    }
    Terrain::Grid {
        lat0: sw.lat,
        lon0: sw.lon,
        dlat: one.lat - sw.lat,
        dlon: one.lon - sw.lon,
        rows: n,
        cols: n,
        heights_m,
    }
}

#[test]
fn ridge_blocks_link_and_view_restores_it() {
    let ridge = grid(|e, _| if (e - 200.0).abs() <= 20.0 { 80.0 } else { 0.0 });
    let w = World::quiet(HOME, ridge);
    let (s, mut rng) = at(w, [400.0, 0.0, 20.0]);
    let s = run(s, &mut rng, 10.0, [0.0; 3]);
    assert!(sense(&s, &mut rng).heartbeat_age_s > 8.0);
    // climb until the ray clears the ridge
    let s = run(s, &mut rng, 80.0, [0.0, 0.0, 2.5]);
    assert!(sense(&s, &mut rng).heartbeat_age_s < 1.5);
}

#[test]
fn surface_grid_also_shadows() {
    let mut w = quiet();
    w.surface = Some(grid(
        |e, _| if (e - 200.0).abs() <= 20.0 { 80.0 } else { 0.0 },
    ));
    let (s, mut rng) = at(w, [400.0, 0.0, 20.0]);
    let s = run(s, &mut rng, 5.0, [0.0; 3]);
    assert!(sense(&s, &mut rng).heartbeat_age_s > 4.0);
}

#[test]
fn sigma_larger_in_canyon_than_on_plateau() {
    let canyon = grid(|e, _| ((e.abs() - 20.0).max(0.0) * 1.0).min(200.0));
    let fix = |t| {
        let (s, mut rng) = at(World::noisy(HOME, t), [0.0, 0.0, 10.0]);
        sense(&s, &mut rng).gnss
    };
    let open = fix(Terrain::default()).unwrap();
    let deep = fix(canyon).unwrap();
    assert!(
        deep.sigma_m > 1.3 * open.sigma_m,
        "{} {}",
        deep.sigma_m,
        open.sigma_m
    );
    assert!(deep.satellites < open.satellites);
    // a shaft: fewer than 4 satellites, so no fix
    let shaft = grid(|e, n| if e.hypot(n) > 20.0 { 300.0 } else { 0.0 });
    assert!(fix(shaft).is_none());
}

#[test]
fn gilbert_elliott_latency_corruption_and_crc() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    let mut rng = Rng::new(1);
    let clean = LinkParams {
        latency_ms: 100.0,
        ..LinkParams::PERFECT
    };
    let mut c = Channel::new(clean);
    c.send(0.0, b"hello", false, &mut rng);
    assert!(c.receive(0.05).is_empty());
    assert_eq!(c.receive(0.11), vec![b"hello".to_vec()]);

    let mut c = Channel::new(LinkParams {
        ber: 0.05,
        ..LinkParams::PERFECT
    });
    for _ in 0..200 {
        c.send(0.0, &[0u8; 16], false, &mut rng);
    }
    let ok = c.receive(1.0);
    assert!(c.crc_failures() > 150);
    assert!(ok.iter().all(|f| f == &vec![0u8; 16]));

    // bursty loss: bad state drops everything, and forced_bad forces it
    let mut c = Channel::new(LinkParams {
        p_gb: 0.05,
        p_bg: 0.2,
        loss_bad: 1.0,
        ..LinkParams::PERFECT
    });
    for _ in 0..2000 {
        c.send(0.0, b"x", false, &mut rng);
    }
    let got = c.receive(1.0).len();
    assert!((1400..1800).contains(&got), "{got}");
    c.send(2.0, b"x", true, &mut rng);
    assert!(c.receive(3.0).is_empty());
}

#[test]
fn link_loss_fault_ages_the_heartbeat() {
    let mut w = quiet();
    w.faults = vec![fault(
        FaultGroup::Comms,
        FaultKind::LinkLoss,
        2.0,
        serde_json::json!({}),
    )];
    let (s, mut rng) = at(w, [0.0, 0.0, 30.0]);
    let s = run(s, &mut rng, 12.0, [0.0; 3]);
    assert!(sense(&s, &mut rng).heartbeat_age_s > 9.0);
}

#[test]
fn sensor_faults_and_vio_drift() {
    let mut w = World::quiet(HOME, Terrain::default());
    w.noise.vio_drift_frac = 0.02;
    w.faults = vec![
        fault(
            FaultGroup::Sensor,
            FaultKind::Baro,
            1.0,
            serde_json::json!({"mode": "stuck"}),
        ),
        fault(
            FaultGroup::Sensor,
            FaultKind::Camera,
            40.0,
            serde_json::json!({}),
        ),
    ];
    let (s, mut rng) = at(w, [0.0, 0.0, 30.0]);
    let s = run(s, &mut rng, 2.0, [0.0; 3]);
    let s = run(s, &mut rng, 30.0, [5.0, 0.0, 1.0]);
    let m = sense(&s, &mut rng);
    assert!((m.baro_m.unwrap() - 30.0).abs() < 0.2);
    assert!((m.agl_m.unwrap() - s.pos_m()[2]).abs() < 1e-9);
    let vio = m.vio_pos_m.unwrap();
    let err = (vio[0] - s.pos_m()[0]).hypot(vio[1] - s.pos_m()[1]);
    assert!(err > 1.0 && err < 5.0, "{err}");
    let s = run(s, &mut rng, 10.0, [0.0; 3]);
    assert!(sense(&s, &mut rng).vio_pos_m.is_none());
}

#[test]
fn uwb_range_between_drones() {
    let (a, mut rng) = at(quiet(), [0.0, 0.0, 30.0]);
    let (b, _) = at(quiet(), [30.0, 40.0, 30.0]);
    assert!((uwb_range(&a, &b, &mut rng).unwrap() - 50.0).abs() < 1e-9);
    let (far, _) = at(quiet(), [5_000.0, 0.0, 30.0]);
    assert!(uwb_range(&a, &far, &mut rng).is_none());
}

#[test]
fn fault_events_parse_interface_shape_and_check_group() {
    let e: FaultEvent = serde_json::from_str(
        r#"{"t_s":3,"drone_id":"d1","group":"gnss","kind":"spoofing","params":{},"duration_s":null}"#,
    )
    .unwrap();
    assert_eq!(e.kind, FaultKind::GnssSpoof);
    assert!(e.check().is_ok());
    let bad = fault(
        FaultGroup::Power,
        FaultKind::MotorOut,
        0.0,
        serde_json::json!({}),
    );
    assert!(bad.check().is_err());
}
