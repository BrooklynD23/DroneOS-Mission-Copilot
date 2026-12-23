//! `corridor_scan` against the shared WAVE-09 checks P1..P5 (`common`).

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::{Altitude, AltitudeMode, CorridorScan, Height, MissionSpec};
use droneos_engine::terrain::Terrain;
use proptest::prelude::*;

fn scan(line: Vec<LatLon>, width_m: f64, agl: f64) -> CorridorScan {
    CorridorScan {
        line,
        width_m,
        side_overlap: 0.65,
        front_overlap: 0.75,
        camera: Some(CAM),
        altitude: Altitude::Height(Height {
            mode: AltitudeMode::Agl,
            value_m: agl,
        }),
        gimbal: None,
        trigger: None,
        modifiers: None,
        speed_mps: 10.0,
        terrain_follow: true,
    }
}

/// Polyline from `start` with the given (length, compass bearing) segments, metres.
fn path(start: [f64; 2], segs: &[(f64, f64)]) -> Vec<[f64; 2]> {
    let mut out = vec![start];
    for &(len, deg) in segs {
        let p = out[out.len() - 1];
        let a = deg.to_radians();
        out.push([p[0] + len * a.sin(), p[1] + len * a.cos()]);
    }
    out
}

/// The corridor the operator drew: mitred edges at +- `half` of the line.
fn corridor(line: &[[f64; 2]], half: f64) -> Vec<LatLon> {
    let normal = |i: usize| {
        let (dx, dy) = (line[i + 1][0] - line[i][0], line[i + 1][1] - line[i][1]);
        let l = dx.hypot(dy);
        [-dy / l, dx / l]
    };
    let edge = |d: f64| -> Vec<[f64; 2]> {
        (0..line.len())
            .map(|i| {
                let a = normal(i.saturating_sub(1));
                let b = normal(i.min(line.len() - 2));
                let k = d / (1.0 + a[0] * b[0] + a[1] * b[1]);
                [
                    line[i][0] + k * (a[0] + b[0]),
                    line[i][1] + k * (a[1] + b[1]),
                ]
            })
            .collect()
    };
    let mut pts = edge(half);
    pts.extend(edge(-half).into_iter().rev());
    ring_m(&pts)
}

fn check_all(xy: &[[f64; 2]], width: f64, agl: f64, terrain: Terrain) {
    let spec = MissionSpec::CorridorScan(scan(ring_m(xy), width, agl));
    let i = input(spec, terrain.clone());
    let c = compile_ok(&i);
    let shape = corridor(xy, width / 2.0);
    check_p1(&i);
    check_p2(&i);
    check_p3(&c, &shape, 0.5);
    check_p4(&c, agl, &terrain);
    check_p5(&c, &shape, &terrain);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn p1_to_p5_on_flat_ground(
        l1 in 80.0f64..250.0, l2 in 80.0f64..250.0, b in 0.0f64..360.0,
        turn in -60.0f64..60.0, width in 20.0f64..100.0, agl in 30.0f64..60.0,
    ) {
        let xy = path([20.0, 30.0], &[(l1, b), (l2, b + turn)]);
        check_all(&xy, width, agl, flat());
    }

    #[test]
    fn p1_to_p5_over_the_hill(
        x in 20.0f64..100.0, b in 20.0f64..70.0, turn in -40.0f64..40.0,
        width in 20.0f64..100.0, agl in 20.0f64..50.0,
    ) {
        let xy = path([x, x], &[(110.0, b), (90.0, b + turn)]);
        check_all(&xy, width, agl, hill());
    }
}

#[test]
fn strip_count_follows_width_and_side_overlap() {
    let line = ring_m(&[[0.0, 0.0], [200.0, 0.0]]);
    // footprint across at 30 m = 45 m, spacing 15.75 m, ceil(40 / 15.75) = 3
    let c = compile_ok(&input(
        MissionSpec::CorridorScan(scan(line, 40.0, 30.0)),
        flat(),
    ));
    assert_eq!(c.meta["passes"], 3.0);
    assert!((c.meta["line_spacing_m"] - 15.75).abs() < 1e-9);
    let norths: Vec<f64> = c
        .waypoints
        .iter()
        .map(|w| enu().to_xy(LatLon::new(w.lat, w.lon))[1])
        .collect();
    // boustrophedon: strips parallel to the line, from the left edge rightwards
    for (got, want) in norths.iter().zip([15.75, 15.75, 0.0, 0.0, -15.75, -15.75]) {
        assert!((got - want).abs() < 0.01, "{norths:?}");
    }
    assert_eq!(c.waypoints.len(), 6);
}

#[test]
fn sharp_turns_and_duplicate_points_stay_finite() {
    let xy = [[0.0, 0.0], [200.0, 0.0], [200.0, 0.0], [20.0, 15.0]];
    let c = compile_ok(&input(
        MissionSpec::CorridorScan(scan(ring_m(&xy), 60.0, 30.0)),
        flat(),
    ));
    for w in &c.waypoints {
        let p = enu().to_xy(LatLon::new(w.lat, w.lon));
        assert!(p[0] < 270.0 && p[0] > -70.0 && p[1].abs() < 100.0, "{p:?}");
    }
    assert!(
        c.warnings.iter().any(|w| w.contains("outside")),
        "{:?}",
        c.warnings
    );
}

#[test]
fn rejects_what_it_cannot_fly() {
    let err = |s: CorridorScan| compile(&input(MissionSpec::CorridorScan(s), flat())).unwrap_err();
    let line = |m: f64| ring_m(&[[0.0, 0.0], [m, 0.0]]);
    assert!(err(scan(line(60_000.0), 40.0, 30.0)).contains("50 km"));
    assert!(err(scan(line(0.0), 40.0, 30.0)).contains("line"));
    assert!(err(scan(line(100.0), 1000.0, 2.0)).contains("max_waypoints"));
    let mut s = scan(line(100.0), 40.0, 30.0);
    s.camera = None;
    assert!(err(s).contains("camera"));
}

#[test]
fn a_long_corridor_over_flat_grid_stays_compact() {
    let line = ring_m(&[[0.0, 0.0], [20_000.0, 0.0]]);
    let c = compile_ok(&input(
        MissionSpec::CorridorScan(scan(line, 40.0, 30.0)),
        grid(|_, _| 400.0),
    ));
    assert_eq!(c.pattern_waypoints().len(), 6);
}

#[test]
fn fixed_altitude_over_a_hill_warns_and_options_are_not_dropped_silently() {
    let mut s = scan(ring_m(&[[50.0, 150.0], [250.0, 150.0]]), 40.0, 30.0);
    s.terrain_follow = false;
    s.modifiers = serde_json::from_str(r#"{"partition":{"drones":2}}"#).unwrap();
    s.gimbal = serde_json::from_str(r#"{"pitch_deg":-90,"mode":"fixed"}"#).unwrap();
    let c = compile_ok(&input(MissionSpec::CorridorScan(s), hill()));
    for word in ["fixed altitude", "partition"] {
        assert!(
            c.warnings.iter().any(|w| w.contains(word)),
            "{:?}",
            c.warnings
        );
    }
    assert!(c.pattern_waypoints().iter().all(|w| w.gimbal.is_some()));
}
