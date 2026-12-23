//! Shared checks for every pattern compiler (WAVE-09 P1..P5). Use it with
//! `mod common;` from `tests/<pattern>.rs`; do not copy these into a test file.
//! "Pattern waypoints" are the compiler's own, without the transit waypoints the
//! pipeline adds (`CompiledMission::pattern_waypoints`).
#![allow(dead_code)] // each test binary uses its own subset

use droneos_engine::api::{ValidateInput, compile, validate_input};
use droneos_engine::camera::Camera;
use droneos_engine::geo::{Enu, LatLon, point_in_ring};
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::patterns::{CompileInput, MissionSpec};
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{AglLimits, Constraints, Site, Violation, ViolationCode};

pub const HOME: LatLon = LatLon::new(47.397742, 8.545594);
pub const CAM: Camera = Camera {
    sensor_w_mm: 13.2,
    sensor_h_mm: 8.8,
    focal_mm: 8.8,
    image_w_px: 5472,
    image_h_px: 3648,
};

/// Local metres (east, north) around `HOME`.
pub fn enu() -> Enu {
    Enu::new(HOME)
}

pub fn ring_m(pts: &[[f64; 2]]) -> Vec<LatLon> {
    pts.iter().map(|p| enu().to_ll(*p)).collect()
}

/// A grid around home (about 220 m x 225 m each way) with `height(east, north)`.
pub fn grid(height: impl Fn(f64, f64) -> f64) -> Terrain {
    let (rows, cols) = (81usize, 81usize);
    let (dlat, dlon) = (0.0001, 0.00015);
    let (lat0, lon0) = (HOME.lat - 0.001, HOME.lon - 0.0015);
    let mut h = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for c in 0..cols {
            let p = enu().to_xy(LatLon::new(lat0 + r as f64 * dlat, lon0 + c as f64 * dlon));
            h.push(height(p[0], p[1]) as f32);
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

/// The fixture hill: 60 m high, 150 m north-east of home, ground at home 400 m.
pub fn hill() -> Terrain {
    grid(|e, n| {
        let d2 = (e - 150.0).powi(2) + (n - 150.0).powi(2);
        400.0 + 60.0 * (-d2 / (2.0 * 80.0f64.powi(2))).exp()
    })
}

pub fn flat() -> Terrain {
    Terrain::Flat { elev_m: 400.0 }
}

pub fn input(spec: MissionSpec, terrain: Terrain) -> CompileInput {
    CompileInput {
        spec,
        home: HOME,
        terrain,
        max_waypoints: 999,
        limits: None,
        buildings: vec![],
        surface: None,
        min_clearance_m: None,
        mesh: None,
    }
}

pub fn compile_ok(i: &CompileInput) -> CompiledMission {
    compile(i).expect("compiles")
}

/// Generous site: nothing but the fence (and terrain) should ever bite.
pub fn site(fence: Vec<LatLon>) -> Site {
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

/// Validate every flight on its own (each starts and ends at home).
pub fn validate_flights(
    c: &CompiledMission,
    site: &Site,
    terrain: Option<(&Terrain, AglLimits)>,
) -> Vec<Violation> {
    c.flight_slices()
        .into_iter()
        .flat_map(|f| {
            validate_input(&ValidateInput {
                mission: to_validator_mission(f, 10.0),
                site: site.clone(),
                terrain: terrain.map(|t| t.0.clone()),
                agl: terrain.map(|t| t.1),
            })
            .expect("validates")
            .violations
        })
        .collect()
}

/// P1: same input, byte-identical JSON.
pub fn check_p1(i: &CompileInput) {
    let a = serde_json::to_string(&compile_ok(i)).unwrap();
    let b = serde_json::to_string(&compile_ok(i)).unwrap();
    assert_eq!(a, b, "P1: compile is not deterministic");
}

/// P2: ids `wp1..wpN`, N <= `max_waypoints`, and one fewer is a clear error.
pub fn check_p2(i: &CompileInput) {
    let c = compile_ok(i);
    let n = c.waypoints.len();
    assert!(n > 0 && n <= i.max_waypoints, "P2: {n} waypoints");
    for (k, w) in c.waypoints.iter().enumerate() {
        assert_eq!(w.id, format!("wp{}", k + 1), "P2: ids");
    }
    let e = compile(&CompileInput {
        max_waypoints: n - 1,
        ..i.clone()
    })
    .expect_err("P2: over max_waypoints must be an error");
    assert!(e.contains("max_waypoints"), "P2: unclear error: {e}");
}

/// P3: every pattern waypoint is inside `shape` (within `tol_m`), or a warning
/// says the route goes "outside" or "beyond" it.
pub fn check_p3(c: &CompiledMission, shape: &[LatLon], tol_m: f64) {
    if c.warnings
        .iter()
        .any(|w| w.contains("outside") || w.contains("beyond"))
    {
        return;
    }
    let ring: Vec<[f64; 2]> = shape.iter().map(|p| enu().to_xy(*p)).collect();
    for w in c.pattern_waypoints() {
        let p = enu().to_xy(LatLon::new(w.lat, w.lon));
        let near = [[0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]]
            .iter()
            .any(|d| point_in_ring([p[0] + d[0] * tol_m, p[1] + d[1] * tol_m], &ring));
        assert!(near, "P3: {} is outside the shape and not flagged", w.id);
    }
}

/// P4: pattern waypoints hold `agl_m` +- 0.01 m above `terrain`, and the 2.5D
/// validator reports no `terrain_clearance` (home legs included).
pub fn check_p4(c: &CompiledMission, agl_m: f64, terrain: &Terrain) {
    for w in c.pattern_waypoints() {
        assert!(
            (w.alt_agl_m - agl_m).abs() <= 0.01,
            "P4: {} {}",
            w.id,
            w.alt_agl_m
        );
        let real = w.alt_amsl_m - terrain.elevation(LatLon::new(w.lat, w.lon));
        assert!(
            (real - agl_m).abs() <= 0.01,
            "P4: {} is {real} m above ground",
            w.id
        );
    }
    let everywhere = ring_m(&[[-9e3, -9e3], [9e3, -9e3], [9e3, 9e3], [-9e3, 9e3]]);
    let limits = AglLimits {
        min_agl_m: 0.8 * agl_m,
        max_agl_m: 500.0,
    };
    let low: Vec<_> = validate_flights(c, &site(everywhere), Some((terrain, limits)))
        .into_iter()
        .filter(|v| v.code == ViolationCode::TerrainClearance)
        .collect();
    assert!(low.is_empty(), "P4: {low:#?}");
}

/// P5: validates clean against a fence 50 m outside the box around the drawn
/// shape and home (home must be inside: the home legs are part of the route).
pub fn check_p5(c: &CompiledMission, shape: &[LatLon], terrain: &Terrain) {
    let pts: Vec<[f64; 2]> = shape
        .iter()
        .chain([&HOME])
        .map(|p| enu().to_xy(*p))
        .collect();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in pts {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] - 50.0);
            hi[k] = hi[k].max(p[k] + 50.0);
        }
    }
    let fence = ring_m(&[
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ]);
    let lowest = c
        .pattern_waypoints()
        .iter()
        .map(|w| w.alt_agl_m)
        .fold(f64::MAX, f64::min);
    let limits = AglLimits {
        min_agl_m: 0.8 * lowest,
        max_agl_m: 120.0_f64.max(lowest),
    };
    let v = validate_flights(c, &site(fence), Some((terrain, limits)));
    assert!(v.is_empty(), "P5: {v:#?}");
}
