//! `line_follow` against the shared WAVE-09 checks P1..P5 (`common`).

mod common;

use common::*;
use droneos_engine::api::compile;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::{Altitude, AltitudeMode, Height, LineFollow, MissionSpec};
use droneos_engine::terrain::Terrain;
use proptest::prelude::*;

fn follow(line: Vec<LatLon>, offset_m: f64, height: f64) -> LineFollow {
    LineFollow {
        line,
        offset_m,
        height_above_line_m: height,
        camera: None,
        altitude: Altitude::Height(Height {
            mode: AltitudeMode::Agl,
            value_m: height,
        }),
        gimbal: None,
        trigger: None,
        modifiers: None,
        speed_mps: 5.0,
        terrain_follow: true,
    }
}

fn path(start: [f64; 2], segs: &[(f64, f64)]) -> Vec<[f64; 2]> {
    let mut out = vec![start];
    for &(len, deg) in segs {
        let p = out[out.len() - 1];
        let a = deg.to_radians();
        out.push([p[0] + len * a.sin(), p[1] + len * a.cos()]);
    }
    out
}

/// Band of +- `half` metres around the drawn line, mitred.
fn band(line: &[[f64; 2]], half: f64) -> Vec<LatLon> {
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

fn check_all(xy: &[[f64; 2]], offset: f64, height: f64, terrain: Terrain) {
    let spec = MissionSpec::LineFollow(follow(ring_m(xy), offset, height));
    let i = input(spec, terrain.clone());
    let c = compile_ok(&i);
    let shape = band(xy, offset.abs().max(1.0));
    check_p1(&i);
    check_p2(&i);
    check_p3(&c, &shape, 0.5);
    check_p4(&c, height, &terrain);
    check_p5(&c, &shape, &terrain);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn p1_to_p5_on_flat_ground(
        l1 in 80.0f64..300.0, l2 in 80.0f64..300.0, b in 0.0f64..360.0,
        turn in -60.0f64..60.0, offset in -30.0f64..30.0, height in 10.0f64..60.0,
    ) {
        check_all(&path([20.0, 30.0], &[(l1, b), (l2, b + turn)]), offset, height, flat());
    }

    #[test]
    fn p1_to_p5_over_the_hill(
        x in 20.0f64..100.0, b in 20.0f64..70.0, turn in -40.0f64..40.0,
        offset in -30.0f64..30.0, height in 10.0f64..50.0,
    ) {
        check_all(&path([x, x], &[(110.0, b), (90.0, b + turn)]), offset, height, hill());
    }
}

#[test]
fn positive_offset_is_right_of_travel() {
    let line = ring_m(&[[0.0, 0.0], [200.0, 0.0]]);
    let c = compile_ok(&input(
        MissionSpec::LineFollow(follow(line, 5.0, 15.0)),
        flat(),
    ));
    assert_eq!(c.waypoints.len(), 2);
    for w in &c.waypoints {
        let p = enu().to_xy(LatLon::new(w.lat, w.lon));
        assert!((p[1] + 5.0).abs() < 0.01, "{p:?}"); // heading east, right is south
        assert!((w.alt_agl_m - 15.0).abs() < 1e-9);
    }
}

#[test]
fn height_above_line_wins_over_altitude_and_says_so() {
    let mut s = follow(ring_m(&[[0.0, 0.0], [200.0, 0.0]]), 0.0, 15.0);
    s.altitude = Altitude::Height(Height {
        mode: AltitudeMode::Agl,
        value_m: 30.0,
    });
    let c = compile_ok(&input(MissionSpec::LineFollow(s), flat()));
    assert_eq!(c.meta["agl_m"], 15.0);
    assert!(c.warnings.iter().any(|w| w.contains("height_above_line_m")));
}

#[test]
fn too_long_is_rejected() {
    let s = follow(ring_m(&[[0.0, 0.0], [60_000.0, 0.0]]), 0.0, 15.0);
    let e = compile(&input(MissionSpec::LineFollow(s), flat())).unwrap_err();
    assert!(e.contains("50 km"), "{e}");
}
