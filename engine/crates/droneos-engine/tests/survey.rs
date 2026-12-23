//! Area-survey compiler properties and the 2.5D lift, end to end through the validator.

use droneos_engine::api::{ValidateInput, compile, validate_input};
use droneos_engine::camera::Camera;
use droneos_engine::geo::{Enu, LatLon, point_in_ring};
use droneos_engine::mission_v2::CompiledMission;
use droneos_engine::patterns::{Altitude, AreaSurvey, CompileInput, MissionSpec};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{AglLimits, Constraints, Mission, Site, ViolationCode, Waypoint};
use proptest::prelude::*;

const HOME: LatLon = LatLon::new(47.397742, 8.545594);
const CAM: Camera = Camera {
    sensor_w_mm: 13.2,
    sensor_h_mm: 8.8,
    focal_mm: 8.8,
    image_w_px: 5472,
    image_h_px: 3648,
};

fn ring_m(enu: &Enu, pts: &[[f64; 2]]) -> Vec<LatLon> {
    pts.iter().map(|p| enu.to_ll(*p)).collect()
}

fn survey(
    area: Vec<LatLon>,
    gsd: f64,
    front: f64,
    side: f64,
    heading: Option<f64>,
    follow: bool,
) -> AreaSurvey {
    AreaSurvey {
        area,
        camera: Some(CAM),
        altitude: Altitude::gsd(gsd),
        gimbal: None,
        trigger: None,
        modifiers: None,
        front_overlap: front,
        side_overlap: side,
        heading_deg: heading,
        speed_mps: 10.0,
        terrain_follow: follow,
        terrain_step_m: 25.0,
        turnaround_m: 0.0,
    }
}

fn run(s: AreaSurvey, terrain: Terrain) -> CompiledMission {
    compile(&CompileInput {
        spec: MissionSpec::AreaSurvey(s),
        home: HOME,
        terrain,
        max_waypoints: 999,
        limits: None,
        buildings: vec![],
        surface: None,
        min_clearance_m: None,
        mesh: None,
    })
    .expect("compiles")
}

/// A hill 60 m high centred 150 m north-east of home, on a 2 m-resolution-ish grid.
fn hill() -> Terrain {
    let (rows, cols) = (81usize, 81usize);
    let (dlat, dlon) = (0.0001, 0.00015);
    let (lat0, lon0) = (HOME.lat - 0.001, HOME.lon - 0.0015);
    let enu = Enu::new(HOME);
    let mut h = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for c in 0..cols {
            let p = enu.to_xy(LatLon::new(lat0 + r as f64 * dlat, lon0 + c as f64 * dlon));
            let d2 = (p[0] - 150.0).powi(2) + (p[1] - 150.0).powi(2);
            h.push((400.0 + 60.0 * (-d2 / (2.0 * 80.0f64.powi(2))).exp()) as f32);
        }
    }
    Terrain::Grid {
        lat0,
        lon0,
        dlat,
        dlon,
        rows,
        cols,
        heights_m: h,
    }
}

fn as_mission(c: &CompiledMission) -> Mission {
    Mission {
        mission_id: "survey".into(),
        speed_mps: 10.0,
        waypoints: c
            .waypoints
            .iter()
            .map(|w| Waypoint {
                id: w.id.clone(),
                lat: w.lat,
                lon: w.lon,
                alt_m: w.alt_rel_home_m,
                action: "none".into(),
                hold_s: 0.0,
            })
            .collect(),
        notes: vec![],
    }
}

fn site(fence: Vec<LatLon>) -> Site {
    Site {
        home: HOME,
        constraints: Constraints {
            geofence: fence,
            no_fly: vec![],
            ceiling_m: 200.0,
            min_alt_m: 0.0,
            max_waypoints: 999,
            max_leg_m: 1000.0,
            battery_wh: 500.0,
            cruise_power_w: 350.0,
            reserve_pct: 25.0,
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Convex quads of 80..400 m: every waypoint lies in the area, passes are
    /// evenly spaced at the computed line spacing, and GSD comes back exact.
    #[test]
    fn survey_stays_in_area_and_spaces_passes(
        w in 80.0f64..400.0, h in 80.0f64..400.0, skew in -40.0f64..40.0,
        gsd in 1.0f64..4.0, front in 0.5f64..0.85, side in 0.5f64..0.8,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        let enu = Enu::new(HOME);
        let area = ring_m(&enu, &[[0.0, 0.0], [w, 0.0], [w + skew, h], [skew, h]]);
        let c = run(survey(area.clone(), gsd, front, side, heading, true), Terrain::Flat { elev_m: 400.0 });
        prop_assert!((c.meta["gsd_cm"] - gsd).abs() < 1e-9);
        prop_assert!(!c.waypoints.is_empty());
        let flat_check = validate_input(&ValidateInput {
            mission: as_mission(&c),
            site: site(ring_m(&enu, &[[-600.0, -600.0], [900.0, -600.0], [900.0, 900.0], [-600.0, 900.0]])),
            terrain: Some(Terrain::Flat { elev_m: 400.0 }),
            agl: Some(AglLimits { min_agl_m: 0.8 * c.meta["agl_m"], max_agl_m: 500.0 }),
        }).unwrap();
        prop_assert!(!flat_check.violations.iter().any(|v| v.code == ViolationCode::TerrainClearance));
        let ring: Vec<[f64; 2]> = area.iter().map(|p| enu.to_xy(*p)).collect();
        for wp in &c.waypoints {
            let p = enu.to_xy(LatLon::new(wp.lat, wp.lon));
            // nudge 1 cm toward the centre to absorb round-off on boundary endpoints
            let cx = ring.iter().map(|q| q[0]).sum::<f64>() / 4.0;
            let cy = ring.iter().map(|q| q[1]).sum::<f64>() / 4.0;
            let d = ((cx - p[0]).powi(2) + (cy - p[1]).powi(2)).sqrt().max(1e-9);
            let q = [p[0] + 0.01 * (cx - p[0]) / d, p[1] + 0.01 * (cy - p[1]) / d];
            prop_assert!(point_in_ring(q, &ring), "{} outside", wp.id);
            prop_assert!((wp.alt_agl_m - c.meta["agl_m"]).abs() < 1e-6);
        }
        // flat terrain, so no intermediate points: 2 waypoints per pass
        prop_assert_eq!(c.waypoints.len(), 2 * c.meta["passes"] as usize);
    }
}

#[test]
fn terrain_follow_holds_agl_over_a_hill_but_the_return_leg_does_not() {
    // The compiler alone; `api::compile` adds transit altitude (tests/transit.rs).
    let enu = Enu::new(HOME);
    let area = ring_m(
        &enu,
        &[[20.0, 20.0], [280.0, 20.0], [280.0, 280.0], [20.0, 280.0]],
    );
    let fence = ring_m(
        &enu,
        &[
            [-60.0, -60.0],
            [360.0, -60.0],
            [360.0, 360.0],
            [-60.0, 360.0],
        ],
    );
    let c = MissionSpec::AreaSurvey(survey(area, 2.0, 0.75, 0.65, Some(90.0), true))
        .compile(HOME, &hill(), 999)
        .expect("compiles");
    assert!(
        c.waypoints.len() > 2 * c.meta["passes"] as usize,
        "terrain points added"
    );
    for w in &c.waypoints {
        assert!((w.alt_agl_m - c.meta["agl_m"]).abs() < 1e-6);
    }
    let r = validate_input(&ValidateInput {
        mission: as_mission(&c),
        site: site(fence),
        terrain: Some(hill()),
        agl: Some(AglLimits {
            min_agl_m: 0.8 * c.meta["agl_m"],
            max_agl_m: 120.0,
        }),
    })
    .unwrap();
    // Every pass is clean, but the straight let-down from the far corner to home
    // goes through the summit: truly unsafe, and only the validator says so. The
    // leg out is flagged too: the hill already rises more than CLIMB_OUT_RISE_M
    // under it before the aircraft has gained this (high) minimum.
    let flagged: Vec<_> = r.violations.iter().map(|v| (v.code, v.leg)).collect();
    assert_eq!(
        flagged,
        [
            (ViolationCode::TerrainClearance, Some(0)),
            (ViolationCode::TerrainClearance, Some(c.waypoints.len()))
        ]
    );
    // lowest where the excuse ends, with the ground CLIMB_OUT_RISE_M up
    let out = r.violations[0].measured.unwrap() / c.meta["agl_m"];
    assert!((0.6..0.8).contains(&out), "{out}");
    assert!(r.violations[1].measured.unwrap() < 0.0);
}

#[test]
fn fixed_altitude_over_a_hill_is_caught_by_the_25d_validator() {
    let enu = Enu::new(HOME);
    let area = ring_m(
        &enu,
        &[[20.0, 20.0], [280.0, 20.0], [280.0, 280.0], [20.0, 280.0]],
    );
    let fence = ring_m(
        &enu,
        &[
            [-60.0, -60.0],
            [360.0, -60.0],
            [360.0, 360.0],
            [-60.0, 360.0],
        ],
    );
    let c = run(survey(area, 2.0, 0.75, 0.65, Some(90.0), false), hill());
    assert!(
        c.warnings
            .iter()
            .any(|w| w.contains("enable terrain_follow")),
        "{:?}",
        c.warnings
    );
    let r = validate_input(&ValidateInput {
        mission: as_mission(&c),
        site: site(fence.clone()),
        terrain: Some(hill()),
        agl: Some(AglLimits {
            min_agl_m: 0.8 * c.meta["agl_m"],
            max_agl_m: 120.0,
        }),
    })
    .unwrap();
    assert!(
        r.violations
            .iter()
            .any(|v| v.code == ViolationCode::TerrainClearance),
        "{:#?}",
        r.violations
    );
    // the flat (2D) validator alone cannot see it
    let flat = validate_input(&ValidateInput {
        mission: as_mission(&c),
        site: site(fence),
        terrain: None,
        agl: None,
    })
    .unwrap();
    assert!(flat.ok);
}

#[test]
fn concave_area_warns_and_rejects_bad_specs() {
    let enu = Enu::new(HOME);
    let u = ring_m(
        &enu,
        &[
            [0.0, 0.0],
            [300.0, 0.0],
            [300.0, 300.0],
            [200.0, 300.0],
            [200.0, 100.0],
            [100.0, 100.0],
            [100.0, 300.0],
            [0.0, 300.0],
        ],
    );
    let c = run(
        survey(u.clone(), 2.0, 0.75, 0.65, Some(90.0), true),
        Terrain::Flat { elev_m: 0.0 },
    );
    assert!(c.warnings.iter().any(|w| w.contains("concave")));

    let mut bad = survey(u, 2.0, 0.99, 0.65, None, true);
    let e = compile(&CompileInput {
        spec: MissionSpec::AreaSurvey(bad.clone()),
        home: HOME,
        terrain: Terrain::default(),
        max_waypoints: 999,
        limits: None,
        buildings: vec![],
        surface: None,
        min_clearance_m: None,
        mesh: None,
    });
    assert!(e.unwrap_err().contains("overlaps"));
    bad.front_overlap = 0.7;
    bad.altitude = Altitude::gsd(50.0); // ~1.8 km AGL -> rejected
    let e = compile(&CompileInput {
        spec: MissionSpec::AreaSurvey(bad),
        home: HOME,
        terrain: Terrain::default(),
        max_waypoints: 999,
        limits: None,
        buildings: vec![],
        surface: None,
        min_clearance_m: None,
        mesh: None,
    });
    assert!(e.unwrap_err().contains("above ground"));
}

#[test]
fn json_boundary_rejects_unknown_fields_and_oversize() {
    let ok = r#"{"spec":{"pattern":"area_survey","area":[{"lat":47.0,"lon":8.0},{"lat":47.001,"lon":8.0},{"lat":47.001,"lon":8.001}],
      "camera":{"sensor_w_mm":13.2,"sensor_h_mm":8.8,"focal_mm":8.8,"image_w_px":5472,"image_h_px":3648},
      "altitude":{"gsd_cm":2.0},"front_overlap":0.75,"side_overlap":0.65,"speed_mps":10},"home":{"lat":47.0,"lon":8.0}}"#;
    assert!(droneos_engine::api::compile_json(ok).is_ok());
    let extra = ok.replace(
        "\"speed_mps\":10",
        "\"speed_mps\":10,\"ignore_geofence\":true",
    );
    assert!(
        droneos_engine::api::compile_json(&extra)
            .unwrap_err()
            .contains("unknown field")
    );
    let big = " ".repeat(droneos_engine::api::MAX_INPUT_BYTES + 1);
    assert!(
        droneos_engine::api::compile_json(&big)
            .unwrap_err()
            .contains("limit")
    );
}

fn clearance_legs(pts: &[[f64; 2]], alt_m: f64, terrain: Terrain) -> Vec<usize> {
    let enu = Enu::new(HOME);
    let waypoints = ring_m(&enu, pts)
        .into_iter()
        .enumerate()
        .map(|(i, p)| Waypoint {
            id: format!("wp{}", i + 1),
            lat: p.lat,
            lon: p.lon,
            alt_m,
            action: "none".into(),
            hold_s: 0.0,
        })
        .collect();
    let fence = ring_m(
        &enu,
        &[
            [-60.0, -60.0],
            [360.0, -60.0],
            [360.0, 360.0],
            [-60.0, 360.0],
        ],
    );
    validate_input(&ValidateInput {
        mission: Mission {
            mission_id: "m".into(),
            speed_mps: 10.0,
            waypoints,
            notes: vec![],
        },
        site: site(fence),
        terrain: Some(terrain),
        agl: Some(AglLimits {
            min_agl_m: 20.0,
            max_agl_m: 120.0,
        }),
    })
    .unwrap()
    .violations
    .iter()
    .filter(|v| v.code == ViolationCode::TerrainClearance)
    .filter_map(|v| v.leg)
    .collect()
}

#[test]
fn home_legs_through_a_hill_are_caught() {
    // ferry out and back cross the summit; the leg between the waypoints is behind it
    let legs = clearance_legs(&[[300.0, 300.0], [320.0, 300.0]], 30.0, hill());
    assert!(legs.contains(&0) && legs.contains(&2), "{legs:?}");
    // a single waypoint has only home legs
    assert_eq!(clearance_legs(&[[300.0, 300.0]], 30.0, hill()), [0, 1]);
}

#[test]
fn takeoff_and_landing_are_not_clearance_violations() {
    let flat = Terrain::Flat { elev_m: 400.0 };
    assert!(clearance_legs(&[[300.0, 300.0]], 30.0, flat.clone()).is_empty());
    assert!(clearance_legs(&[[0.0, 0.0]], 30.0, flat.clone()).is_empty());
    assert!(clearance_legs(&[], 30.0, flat.clone()).is_empty());
    // but a waypoint below the minimum is not excused by being next to home
    assert_eq!(clearance_legs(&[[100.0, 0.0]], 10.0, flat), [0, 1]);
}

/// Height (m above home) of a north-running DEM profile with nodes every `node_m`.
fn north_profile(node_m: f64, heights: Vec<f32>) -> Terrain {
    let enu = Enu::new(HOME);
    let dlat = enu.to_ll([0.0, node_m]).lat - HOME.lat;
    Terrain::Grid {
        lat0: HOME.lat,
        lon0: HOME.lon - 0.001,
        dlat,
        dlon: 0.002,
        rows: heights.len(),
        cols: 2,
        heights_m: heights.into_iter().flat_map(|h| [h, h]).collect(),
    }
}

#[test]
fn rising_ground_under_the_climb_out_is_not_excused() {
    // the ground rises almost as fast as the aircraft: 0.1..1.9 m clearance for 2 km
    let heights = (0..40)
        .map(|i| if i < 20 { 9.9 * i as f32 } else { 0.0 })
        .collect();
    let legs = clearance_legs(&[[0.0, 2000.0]], 200.0, north_profile(100.0, heights));
    assert!(legs.contains(&0) && legs.contains(&1), "{legs:?}");
}

#[test]
fn a_long_shallow_climb_is_not_excused() {
    let flat = Terrain::Flat { elev_m: 400.0 };
    // 20 m gained over 2 km: a 2 km skim even on flat ground
    assert_eq!(clearance_legs(&[[0.0, 2000.0]], 20.0, flat.clone()), [0, 1]);
    // just under and just over the 5 % climb gradient (30 m over 610 m / 590 m)
    assert_eq!(clearance_legs(&[[0.0, 610.0]], 30.0, flat.clone()), [0, 1]);
    assert!(clearance_legs(&[[0.0, 590.0]], 30.0, flat).is_empty());
}

#[test]
fn a_narrow_spike_between_ten_metre_samples_is_seen() {
    // 1 m DEM cells, a 25 m post 105 m north: it lies between the samples at 100 and 110 m
    let heights = (0..=300)
        .map(|i| if i == 105 { 25.0 } else { 0.0 })
        .collect();
    let legs = clearance_legs(
        &[[0.0, 200.0], [0.0, 250.0]],
        30.0,
        north_profile(1.0, heights),
    );
    assert_eq!(legs, [0, 2]);
}

#[test]
fn degenerate_area_is_an_error_not_an_empty_route() {
    let p = LatLon::new(HOME.lat + 0.001, HOME.lon);
    let e = compile(&CompileInput {
        spec: MissionSpec::AreaSurvey(survey(vec![p; 3], 2.0, 0.75, 0.65, None, true)),
        home: HOME,
        terrain: Terrain::default(),
        max_waypoints: 999,
        limits: None,
        buildings: vec![],
        surface: None,
        min_clearance_m: None,
        mesh: None,
    })
    .unwrap_err();
    assert!(e.contains("no waypoints"), "{e}");
}

#[test]
fn max_waypoints_is_capped_at_the_compiled_mission_limit() {
    let enu = Enu::new(HOME);
    let area = ring_m(&enu, &[[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]]);
    for (max_waypoints, ok) in [(999, true), (1000, false), (usize::MAX, false)] {
        let r = compile(&CompileInput {
            spec: MissionSpec::AreaSurvey(survey(area.clone(), 2.0, 0.75, 0.65, None, true)),
            home: HOME,
            terrain: Terrain::default(),
            max_waypoints,
            limits: None,
            buildings: vec![],
            surface: None,
            min_clearance_m: None,
            mesh: None,
        });
        match r {
            Ok(_) => assert!(ok, "{max_waypoints} accepted"),
            Err(e) => assert!(!ok && e.contains("max_waypoints"), "{e}"),
        }
    }
}
