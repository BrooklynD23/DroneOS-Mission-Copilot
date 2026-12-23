//! T10.4: obstacle and surface (canopy) clearance. The rule is documented in
//! `src/validate_ext.rs`.

use droneos_engine::geo::{Enu, LatLon};
use droneos_engine::obstacles::Building;
use droneos_engine::terrain::Terrain;
use droneos_engine::validate::{Mission, Waypoint};
use droneos_engine::validate_ext::{
    ObstacleCode, ObstacleInput, ObstacleViolation, check_obstacles,
};

const HOME: LatLon = LatLon::new(47.397742, 8.545594);
const GROUND: f64 = 400.0;

fn ll(east: f64, north: f64) -> LatLon {
    Enu::new(HOME).to_ll([east, north])
}

fn building(id: &str, pts: &[[f64; 2]], height_m: f64) -> Building {
    Building {
        id: id.into(),
        footprint: pts.iter().map(|p| ll(p[0], p[1])).collect(),
        base_m: GROUND,
        height_m,
    }
}

fn rect(id: &str, e: [f64; 2], n: [f64; 2], height_m: f64) -> Building {
    let pts = [[e[0], n[0]], [e[1], n[0]], [e[1], n[1]], [e[0], n[1]]];
    building(id, &pts, height_m)
}

/// Waypoints as (east, north, altitude above home).
fn mission(pts: &[[f64; 3]]) -> Mission {
    Mission {
        mission_id: "m".into(),
        speed_mps: 5.0,
        waypoints: pts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let q = ll(p[0], p[1]);
                Waypoint {
                    id: format!("wp{}", i + 1),
                    lat: q.lat,
                    lon: q.lon,
                    alt_m: p[2],
                    action: "photo".into(),
                    hold_s: 0.0,
                }
            })
            .collect(),
        notes: vec![],
    }
}

/// About 450 m square around home, 5 m cells, `GROUND + height(east, north)`.
fn surface(height: impl Fn(f64, f64) -> f64) -> Terrain {
    let (rows, cols) = (91usize, 91usize);
    let sw = ll(-225.0, -225.0);
    let ne = ll(225.0, 225.0);
    let (dlat, dlon) = ((ne.lat - sw.lat) / 90.0, (ne.lon - sw.lon) / 90.0);
    let heights_m = (0..rows * cols)
        .map(|i| {
            let (e, n) = ((i % cols) as f64 * 5.0, (i / cols) as f64 * 5.0);
            (GROUND + height(e - 225.0, n - 225.0)) as f32
        })
        .collect();
    Terrain::Grid {
        lat0: sw.lat,
        lon0: sw.lon,
        dlat,
        dlon,
        rows,
        cols,
        heights_m,
    }
}

fn input(m: Mission, buildings: Vec<Building>, surface: Option<Terrain>) -> ObstacleInput {
    ObstacleInput {
        mission: m,
        home: HOME,
        terrain: Terrain::Flat { elev_m: GROUND },
        buildings,
        surface,
        min_clearance_m: 5.0,
    }
}

fn run(i: &ObstacleInput) -> Vec<ObstacleViolation> {
    check_obstacles(i).expect("valid input")
}

/// The middle leg (index 1) flies north past a 20 m building, 3 m to its east.
fn beside(alt: f64) -> Vec<ObstacleViolation> {
    let b = rect("b1", [20.0, 30.0], [40.0, 60.0], 20.0);
    let m = mission(&[[33.0, 0.0, alt], [33.0, 100.0, alt]]);
    // the return leg to home crosses the building's side of the map: not under test
    let mut v = run(&input(m, vec![b], None));
    v.retain(|v| v.leg == 1);
    v
}

#[test]
fn leg_beside_a_building_is_flagged_with_its_id() {
    let v = beside(10.0);
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].code, ObstacleCode::ObstacleClearance);
    assert_eq!(v[0].leg, 1);
    assert_eq!(v[0].building_id.as_deref(), Some("b1"));
    assert!((v[0].measured - 3.0).abs() < 1e-3, "{}", v[0].measured);
}

#[test]
fn same_leg_above_the_building_is_clear() {
    assert_eq!(beside(25.0), vec![]); // sqrt(3^2 + 5^2) = 5.8 m
}

#[test]
fn distance_is_three_dimensional_over_the_roof_edge() {
    let v = beside(23.0); // sqrt(3^2 + 3^2)
    assert!((v[0].measured - 18f64.sqrt()).abs() < 1e-3, "{v:?}");
}

#[test]
fn a_very_thin_wall_between_sample_points_is_found() {
    let wall = rect("wall", [50.03, 50.08], [-1.0, 1.0], 40.0);
    let m = mission(&[[0.0, 0.0, 20.0], [100.0, 0.0, 20.0]]);
    let v = run(&input(m, vec![wall], None));
    let hit = v.iter().find(|v| v.leg == 1).expect("leg 1 flagged");
    assert_eq!(hit.measured, 0.0);
}

#[test]
fn a_leg_entirely_inside_a_footprint_is_flagged() {
    let b = rect("big", [50.0, 150.0], [-50.0, 50.0], 30.0);
    let m = mission(&[[80.0, 0.0, 10.0], [120.0, 0.0, 10.0]]);
    let v = run(&input(m, vec![b], None));
    assert!(v.iter().any(|v| v.leg == 1 && v.measured == 0.0), "{v:?}");
}

#[test]
fn the_notch_of_a_concave_footprint_is_open() {
    // U open to the north, notch 20 m wide: the leg runs up its middle
    let u = building(
        "u",
        &[
            [30.0, 20.0],
            [70.0, 20.0],
            [70.0, 60.0],
            [60.0, 60.0],
            [60.0, 30.0],
            [40.0, 30.0],
            [40.0, 60.0],
            [30.0, 60.0],
        ],
        30.0,
    );
    let m = mission(&[[50.0, 80.0, 10.0], [50.0, 40.0, 10.0]]);
    let v = run(&input(m, vec![u], None));
    assert!(v.iter().all(|v| v.leg != 1), "{v:?}");
}

#[test]
fn legs_from_and_to_home_are_checked_against_buildings() {
    let b = rect("b", [20.0, 30.0], [-2.0, 2.0], 30.0);
    let v = run(&input(mission(&[[60.0, 0.0, 20.0]]), vec![b], None));
    assert_eq!(v.iter().map(|v| v.leg).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn canopy_is_flagged_by_surface_clearance_only() {
    let canopy = surface(|e, _| if e > 40.0 { 35.0 } else { 0.0 });
    let b = rect("b", [100.0, 110.0], [100.0, 110.0], 20.0);
    let m = mission(&[
        [0.0, 0.0, 45.0],
        [60.0, 0.0, 30.0],
        [60.0, 50.0, 30.0],
        [0.0, 0.0, 45.0],
    ]);
    let v = run(&input(m, vec![b], Some(canopy)));
    assert!(!v.is_empty());
    assert!(v.iter().all(|v| v.code == ObstacleCode::SurfaceClearance));
    let mid = v.iter().find(|v| v.leg == 2).expect("leg 2");
    assert!((mid.measured + 5.0).abs() < 1e-6, "{mid:?}");
}

#[test]
fn a_single_post_spike_between_10_m_samples_is_found() {
    let spike = surface(|e, n| if e == 55.0 && n == 0.0 { 28.0 } else { 0.0 });
    let m = mission(&[[20.0, 0.0, 30.0], [90.0, 0.0, 30.0]]);
    let mut v = run(&input(m, vec![], Some(spike)));
    v.retain(|v| v.leg == 1); // the leg back to home passes the same post
    assert_eq!(v.len(), 1, "{v:?}");
    assert!((v[0].measured - 2.0).abs() < 1e-3, "{v:?}");
}

#[test]
fn take_off_and_landing_over_open_ground_are_excused() {
    let open = surface(|_, _| 0.0);
    let m = mission(&[[0.0, 0.0, 30.0], [80.0, 0.0, 30.0]]);
    assert_eq!(run(&input(m, vec![], Some(open))), vec![]);
    // slanted climb, and a little grass at home
    let grass = surface(|_, _| 0.4);
    let m = mission(&[[80.0, 0.0, 30.0]]);
    assert_eq!(run(&input(m, vec![], Some(grass))), vec![]);
}

#[test]
fn a_low_skim_from_home_is_not_excused() {
    let open = surface(|_, _| 0.0);
    // gradient 4/200 = 0.02, below the 0.05 climb-out gradient
    let m = mission(&[[200.0, 0.0, 4.0], [200.0, 0.0, 30.0]]);
    let v = run(&input(m, vec![], Some(open)));
    assert!(v.iter().any(|v| v.leg == 0), "{v:?}");
}

#[test]
fn climbing_into_a_tree_near_home_is_not_excused_either_way() {
    let tree = surface(|e, n| if e == 10.0 && n == 0.0 { 12.0 } else { 0.0 });
    let m = mission(&[[40.0, 0.0, 30.0]]);
    let v = run(&input(m, vec![], Some(tree)));
    assert_eq!(v.iter().map(|v| v.leg).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn home_under_canopy_is_flagged() {
    let canopy = surface(|_, _| 10.0);
    let m = mission(&[[0.0, 0.0, 30.0]]);
    let v = run(&input(m, vec![], Some(canopy)));
    assert_eq!(v.len(), 2, "{v:?}");
}

#[test]
fn a_waypoint_below_the_clearance_is_never_excused() {
    let open = surface(|_, _| 0.0);
    let v = run(&input(mission(&[[0.0, 0.0, 3.0]]), vec![], Some(open)));
    assert_eq!(v.len(), 2);
    assert!((v[0].measured - 3.0).abs() < 1e-6, "{v:?}");
}

#[test]
fn empty_mission_and_bad_input() {
    let b = rect("b", [-1.0, 1.0], [-1.0, 1.0], 10.0);
    assert_eq!(run(&input(mission(&[]), vec![b.clone()], None)), vec![]);
    let mut i = input(mission(&[]), vec![b.clone()], None);
    i.min_clearance_m = 0.0;
    assert!(check_obstacles(&i).is_err());
    let mut i = input(mission(&[]), vec![b.clone()], None);
    i.buildings[0].footprint.truncate(2);
    assert!(check_obstacles(&i).is_err());
    let mut i = input(mission(&[]), vec![b], None);
    i.buildings[0].height_m = f64::NAN;
    assert!(check_obstacles(&i).is_err());
}

/// Run by `sim/tests/test_obstacles.py`: reads a JSON list of `ObstacleInput`
/// from `OBSTACLE_CASES`, writes the verdicts to `OBSTACLE_OUT`.
#[test]
fn dump_cases_for_the_oracle() {
    let (Ok(cases), Ok(out)) = (
        std::env::var("OBSTACLE_CASES"),
        std::env::var("OBSTACLE_OUT"),
    ) else {
        return;
    };
    let cases: Vec<ObstacleInput> =
        serde_json::from_str(&std::fs::read_to_string(cases).unwrap()).unwrap();
    let results: Vec<_> = cases.iter().map(run).collect();
    std::fs::write(out, serde_json::to_string(&results).unwrap()).unwrap();
}

#[test]
fn a_footprint_traced_twice_is_still_solid() {
    use droneos_engine::geo::{Enu, LatLon};
    use droneos_engine::obstacles::{Building, PrismIndex};
    let enu = Enu::new(LatLon::new(47.0, 8.0));
    let square = [[-50.0, 20.0], [50.0, 20.0], [50.0, 120.0], [-50.0, 120.0]];
    let twice = [Building {
        id: "b".into(),
        footprint: square
            .iter()
            .chain(&square)
            .map(|&p| enu.to_ll(p))
            .collect(),
        base_m: 0.0,
        height_m: 10.0,
    }];
    // wholly over the roof, 2 m above it and far from every wall
    let hits = PrismIndex::new(&twice, &enu).within([0.0, 60.0, 12.0], [0.0, 80.0, 12.0], 5.0);
    assert_eq!(hits.len(), 1, "a leg 2 m over the roof was missed");
}
