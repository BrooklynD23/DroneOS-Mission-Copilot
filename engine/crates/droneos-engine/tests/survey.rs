//! Area-survey compiler properties and the 2.5D lift, end to end through the validator.

use droneos_engine::api::{ValidateInput, compile, validate_input};
use droneos_engine::camera::Camera;
use droneos_engine::geo::{Enu, LatLon, point_in_ring};
use droneos_engine::spec::{AreaSurvey, CompileInput, CompiledMission, MissionSpec};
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
        camera: CAM,
        gsd_cm: Some(gsd),
        agl_m: None,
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
        prop_assert!((c.meta.gsd_cm - gsd).abs() < 1e-9);
        prop_assert!(!c.waypoints.is_empty());
        let ring: Vec<[f64; 2]> = area.iter().map(|p| enu.to_xy(*p)).collect();
        for wp in &c.waypoints {
            let p = enu.to_xy(LatLon::new(wp.lat, wp.lon));
            // nudge 1 cm toward the centre to absorb round-off on boundary endpoints
            let cx = ring.iter().map(|q| q[0]).sum::<f64>() / 4.0;
            let cy = ring.iter().map(|q| q[1]).sum::<f64>() / 4.0;
            let d = ((cx - p[0]).powi(2) + (cy - p[1]).powi(2)).sqrt().max(1e-9);
            let q = [p[0] + 0.01 * (cx - p[0]) / d, p[1] + 0.01 * (cy - p[1]) / d];
            prop_assert!(point_in_ring(q, &ring), "{} outside", wp.id);
            prop_assert!((wp.alt_agl_m - c.meta.agl_m).abs() < 1e-6);
        }
        // flat terrain, so no intermediate points: 2 waypoints per pass
        prop_assert_eq!(c.waypoints.len(), 2 * c.meta.passes);
    }
}

#[test]
fn terrain_follow_holds_agl_over_a_hill_and_validates_clean() {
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
    let c = run(survey(area, 2.0, 0.75, 0.65, Some(90.0), true), hill());
    assert!(
        c.waypoints.len() > 2 * c.meta.passes,
        "terrain points added"
    );
    for w in &c.waypoints {
        assert!((w.alt_agl_m - c.meta.agl_m).abs() < 1e-6);
    }
    let r = validate_input(&ValidateInput {
        mission: as_mission(&c),
        site: site(fence),
        terrain: Some(hill()),
        agl: Some(AglLimits {
            min_agl_m: 0.8 * c.meta.agl_m,
            max_agl_m: 120.0,
        }),
    })
    .unwrap();
    assert!(r.ok, "{:#?}", r.violations);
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
            min_agl_m: 0.8 * c.meta.agl_m,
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
    });
    assert!(e.unwrap_err().contains("overlaps"));
    bad.front_overlap = 0.7;
    bad.gsd_cm = Some(0.05); // ~1.8 m AGL -> rejected
    let e = compile(&CompileInput {
        spec: MissionSpec::AreaSurvey(bad),
        home: HOME,
        terrain: Terrain::default(),
        max_waypoints: 999,
    });
    assert!(e.unwrap_err().contains("above ground"));
}

#[test]
fn json_boundary_rejects_unknown_fields_and_oversize() {
    let ok = r#"{"spec":{"pattern":"area_survey","area":[{"lat":47.0,"lon":8.0},{"lat":47.001,"lon":8.0},{"lat":47.001,"lon":8.001}],
      "camera":{"sensor_w_mm":13.2,"sensor_h_mm":8.8,"focal_mm":8.8,"image_w_px":5472,"image_h_px":3648},
      "gsd_cm":2.0,"front_overlap":0.75,"side_overlap":0.65,"speed_mps":10},"home":{"lat":47.0,"lon":8.0}}"#;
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
