//! `double_grid` against the shared WAVE-09 checks P1..P5 (`common`).

mod common;

use common::*;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::{Altitude, DoubleGrid, MissionSpec};
use droneos_engine::terrain::Terrain;
use proptest::prelude::*;

fn spec(area: Vec<LatLon>, gsd_cm: f64, heading_deg: Option<f64>) -> MissionSpec {
    MissionSpec::DoubleGrid(DoubleGrid {
        area,
        camera: Some(CAM),
        altitude: Altitude::gsd(gsd_cm),
        gimbal: None,
        trigger: None,
        modifiers: None,
        front_overlap: 0.75,
        side_overlap: 0.65,
        heading_deg,
        speed_mps: 10.0,
        terrain_follow: true,
        terrain_step_m: 25.0,
        turnaround_m: 0.0,
    })
}

fn check_all(area: Vec<LatLon>, gsd: f64, heading: Option<f64>, terrain: Terrain) {
    let i = input(spec(area.clone(), gsd, heading), terrain.clone());
    let c = compile_ok(&i);
    check_p1(&i);
    check_p2(&i);
    check_p3(&c, &area, 0.01);
    check_p4(&c, c.meta["agl_m"], &terrain);
    check_p5(&c, &area, &terrain);
}

fn square(a: f64, size: f64) -> Vec<LatLon> {
    let b = a + size;
    ring_m(&[[a, a], [b, a], [b, b], [a, b]])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn p1_to_p5_on_flat_ground(
        size in 80.0f64..250.0, gsd in 1.8f64..3.0,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        check_all(square(10.0, size), gsd, heading, flat());
    }

    #[test]
    fn p1_to_p5_over_the_hill(
        x in 10.0f64..80.0, size in 100.0f64..200.0, gsd in 1.7f64..2.0,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        check_all(square(x, size), gsd, heading, hill());
    }
}

/// The second set of passes runs at +90 degrees to the first.
#[test]
fn has_passes_in_both_directions() {
    let c = compile_ok(&input(spec(square(10.0, 150.0), 2.0, Some(90.0)), flat()));
    let e = enu();
    let pts: Vec<[f64; 2]> = c
        .waypoints
        .iter()
        .map(|w| e.to_xy(LatLon::new(w.lat, w.lon)))
        .collect();
    let long = |axis: usize| {
        pts.windows(2)
            .filter(|w| (w[1][axis] - w[0][axis]).abs() > 140.0)
            .count()
    };
    assert!(long(0) > 2 && long(1) > 2, "{} {}", long(0), long(1));
}

#[test]
fn a_concave_area_is_never_left() {
    let u = ring_m(&[
        [20.0, 20.0],
        [260.0, 20.0],
        [260.0, 260.0],
        [180.0, 260.0],
        [180.0, 100.0],
        [100.0, 100.0],
        [100.0, 260.0],
        [20.0, 260.0],
    ]);
    for heading in [None, Some(0.0), Some(33.0)] {
        let c = compile_ok(&input(spec(u.clone(), 2.0, heading), flat()));
        let v = validate_flights(&c, &site(u.clone()), None);
        assert!(v.is_empty(), "{v:#?}");
    }
}
