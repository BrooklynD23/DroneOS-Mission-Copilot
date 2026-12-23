//! `viewpoint_3d` on the synthetic meshes of `engine/fixtures/meshes`.
#![cfg(feature = "mesh")]

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::geo::LatLon;
use droneos_engine::mesh::Mesh;
use droneos_engine::mission_v2::{CompiledMission, to_validator_mission};
use droneos_engine::obstacles::Building;
use droneos_engine::patterns::{CompileInput, MissionSpec};
use droneos_engine::validate_ext::{ObstacleInput, check_obstacles};
use proptest::prelude::*;
use serde_json::json;

fn mesh(name: &str) -> Mesh {
    let path = format!(
        "{}/../../fixtures/meshes/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn spec(standoff: f64, incidence: f64, target: f64) -> MissionSpec {
    serde_json::from_value(json!({"pattern": "viewpoint_3d", "speed_mps": 2,
        "altitude": {"mode": "agl", "value_m": 30}, "mesh_id": "box",
        "standoff_m": standoff, "max_incidence_deg": incidence,
        "target_coverage": target, "camera": CAM}))
    .unwrap()
}

fn job(m: Mesh, standoff: f64) -> CompileInput {
    let mut i = input(spec(standoff, 60.0, 0.9), flat());
    i.mesh = Some(m);
    i
}

/// Distance from `p` to triangle `t`, by dense barycentric sampling.
fn to_tri(p: [f64; 3], t: [[f64; 3]; 3]) -> f64 {
    let n = 60;
    let mut best = f64::MAX;
    for i in 0..=n {
        for j in 0..=(n - i) {
            let (u, v) = (f64::from(i) / f64::from(n), f64::from(j) / f64::from(n));
            let q: Vec<f64> = (0..3)
                .map(|k| t[0][k] + u * (t[1][k] - t[0][k]) + v * (t[2][k] - t[0][k]))
                .collect();
            best = best.min(
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt(),
            );
        }
    }
    best
}

/// No leg, home legs included, comes within `min_m` of the mesh.
fn check_legs(c: &CompiledMission, m: &Mesh, min_m: f64) {
    for flight in c.flight_slices() {
        let mut pts = vec![[0.0, 0.0, 0.0]];
        pts.extend(flight.iter().map(|w| {
            let [e, n] = enu().to_xy(LatLon::new(w.lat, w.lon));
            [e, n, w.alt_rel_home_m]
        }));
        pts.push([0.0, 0.0, 0.0]);
        for leg in pts.windows(2) {
            for s in 0..=40 {
                let f = f64::from(s) / 40.0;
                let p = [0, 1, 2].map(|k| leg[0][k] + f * (leg[1][k] - leg[0][k]));
                for t in &m.triangles {
                    let tri = t.map(|i| m.vertices[i as usize]);
                    let d = to_tri(p, tri);
                    assert!(d >= min_m - 0.05, "{d:.2} m from the mesh at {p:?}");
                }
            }
        }
    }
}

#[test]
fn box_and_gable_reach_the_target_and_no_leg_touches_them() {
    for name in ["box", "gable"] {
        let m = mesh(name);
        let i = job(m.clone(), 8.0);
        check_p1(&i);
        check_p2(&i);
        let c = compile_ok(&i);
        assert!(
            c.meta["coverage_pct"] >= 90.0,
            "{name}: {}",
            c.meta["coverage_pct"]
        );
        for f in 0..m.triangles.len() {
            let pct = c.meta[&format!("face_{f}_pct")];
            assert!((0.0..=100.0).contains(&pct));
        }
        check_legs(&c, &m, 5.0);
        assert!(
            !c.warnings.iter().any(|w| w.starts_with("route breaks ")),
            "{:?}",
            c.warnings
        );
    }
}

#[test]
fn the_route_climbs_over_instead_of_flying_through() {
    // one viewpoint each side of the box forces legs across it
    let m = mesh("box");
    let c = compile_ok(&job(m.clone(), 8.0));
    check_legs(&c, &m, 5.0);
}

#[test]
fn unreachable_faces_are_reported() {
    let mut m = mesh("box");
    // add a floor: it faces down, so it can never be seen
    m.triangles.extend([[0, 2, 1], [0, 3, 2]]);
    let mut i = job(m, 8.0);
    i.spec = spec(8.0, 60.0, 0.99);
    let c = compile_ok(&i);
    assert!(c.meta["coverage_pct"] < 99.0);
    assert!(
        c.warnings.iter().any(|w| w.contains("coverage")),
        "{:?}",
        c.warnings
    );
}

#[test]
fn a_home_leg_through_the_mesh_is_never_silent() {
    // a slab 3 m over home: every way out is closer than the clearance
    let m = Mesh {
        vertices: vec![[-40.0, -40.0, 3.0], [40.0, -40.0, 3.0], [0.0, 40.0, 3.0]],
        triangles: vec![[0, 1, 2]],
    };
    let c = compile_ok(&job(m, 8.0));
    assert!(
        c.warnings
            .iter()
            .any(|w| w.starts_with("route breaks mesh_clearance ")),
        "{:?}",
        c.warnings
    );
    assert!(!c.breaches.is_empty(), "a breach must block, not only warn");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]
    #[test]
    fn any_obstacle_breach_implies_a_warning(
        e in -60.0..60.0f64, n in -180.0..-20.0f64, half in 2.0..20.0f64, height in 2.0..50.0f64,
    ) {
        let mut i = job(mesh("box"), 8.0);
        i.buildings = vec![Building {
            id: "b".into(),
            footprint: ring_m(&[[e - half, n - half], [e + half, n - half],
                                [e + half, n + half], [e - half, n + half]]),
            base_m: 400.0,
            height_m: height,
        }];
        let c = compile_ok(&i);
        for f in c.flight_slices() {
            let found = check_obstacles(&ObstacleInput {
                mission: to_validator_mission(f, 2.0), home: i.home, terrain: i.terrain.clone(),
                buildings: i.buildings.clone(), surface: None, min_clearance_m: 5.0,
            }).unwrap();
            if !found.is_empty() {
                prop_assert!(c.warnings.iter().any(|w| w.starts_with("route breaks obstacle_clearance ")));
            }
        }
    }
}

#[test]
fn bad_input_is_an_error() {
    let m = mesh("box");
    let mut none = job(m.clone(), 8.0);
    none.mesh = None;
    assert!(compile(&none).unwrap_err().contains("mesh"));
    // closer than the minimum clearance
    assert!(
        compile(&job(m.clone(), 4.0))
            .unwrap_err()
            .contains("standoff_m")
    );
    let mut bad = m.clone();
    bad.triangles.push([0, 1, 99]);
    assert!(compile(&job(bad, 8.0)).unwrap_err().contains("mesh"));
    let empty = Mesh {
        vertices: vec![],
        triangles: vec![],
    };
    assert!(compile(&job(empty, 8.0)).unwrap_err().contains("mesh"));
}
