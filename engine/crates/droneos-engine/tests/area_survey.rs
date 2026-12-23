//! `area_survey` against the shared WAVE-09 checks P1..P5 (`common`).

mod common;

use common::*;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::{Altitude, AreaSurvey, MissionSpec};
use droneos_engine::terrain::Terrain;
use proptest::prelude::*;

fn survey(area: Vec<LatLon>, gsd_cm: f64, heading_deg: Option<f64>) -> MissionSpec {
    MissionSpec::AreaSurvey(AreaSurvey {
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
    let i = input(survey(area.clone(), gsd, heading), terrain.clone());
    let c = compile_ok(&i);
    check_p1(&i);
    check_p2(&i);
    check_p3(&c, &area, 0.01);
    check_p4(&c, c.meta["agl_m"], &terrain);
    check_p5(&c, &area, &terrain);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn p1_to_p5_on_flat_ground(
        w in 80.0f64..300.0, h in 80.0f64..300.0, gsd in 1.5f64..3.0,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        let area = ring_m(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
        check_all(area, gsd, heading, flat());
    }

    #[test]
    fn p1_to_p5_over_the_hill(
        x in 10.0f64..80.0, size in 100.0f64..220.0, gsd in 1.5f64..2.0,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        let y = x + size;
        let area = ring_m(&[[x, x], [y, x], [y, y], [x, y]]);
        check_all(area, gsd, heading, hill());
    }

    #[test]
    fn u_shapes_keep_every_leg_inside_the_area(
        arm in 40.0f64..90.0, notch in 30.0f64..90.0, depth in 60.0f64..150.0,
        gsd in 1.5f64..3.0, heading in proptest::option::of(0.0f64..180.0),
    ) {
        let area = u_shape(arm, notch, depth);
        check_inside(&survey(area.clone(), gsd, heading), &area);
        check_all(area, gsd, heading, flat());
    }
}

/// A U open to the north, clear of home.
fn u_shape(arm: f64, notch: f64, depth: f64) -> Vec<LatLon> {
    let (x0, y0) = (30.0, 30.0);
    let (x1, x2, x3) = (x0 + arm, x0 + arm + notch, x0 + 2.0 * arm + notch);
    let (yn, top) = (y0 + 60.0, y0 + 60.0 + depth);
    ring_m(&[
        [x0, y0],
        [x3, y0],
        [x3, top],
        [x2, top],
        [x2, yn],
        [x1, yn],
        [x1, top],
        [x0, top],
    ])
}

/// No geofence violation with the area itself as the fence.
fn check_inside(spec: &MissionSpec, area: &[LatLon]) {
    let c = compile_ok(&input(spec.clone(), flat()));
    let v = validate_flights(&c, &site(area.to_vec()), None);
    assert!(v.is_empty(), "{v:#?}");
}

/// The spike's U: transits across the notch used to leave the area.
#[test]
fn the_spike_u_has_no_geofence_violations() {
    let u = ring_m(&[
        [20.0, 20.0],
        [320.0, 20.0],
        [320.0, 320.0],
        [220.0, 320.0],
        [220.0, 120.0],
        [120.0, 120.0],
        [120.0, 320.0],
        [20.0, 320.0],
    ]);
    for heading in [None, Some(0.0), Some(90.0), Some(37.0)] {
        check_inside(&survey(u.clone(), 2.0, heading), &u);
    }
    let c = compile_ok(&input(survey(u, 2.0, Some(90.0)), flat()));
    assert_eq!(c.meta["cells"], 3.0);
    assert!(c.warnings.iter().any(|w| w.contains("concave")));
}

/// A reflex side that no critical vertex splits: the turn itself must detour.
#[test]
fn ragged_shapes_stay_inside() {
    let star = ring_m(&[
        [30.0, 30.0],
        [130.0, 90.0],
        [230.0, 30.0],
        [170.0, 130.0],
        [230.0, 230.0],
        [130.0, 170.0],
        [30.0, 230.0],
        [90.0, 130.0],
    ]);
    for k in 0..12 {
        check_inside(&survey(star.clone(), 1.5, Some(15.0 * f64::from(k))), &star);
    }
}

/// Regression: the turn from one pass to the next must be sampled against the
/// terrain, or a long turn sags under the minimum.
#[test]
fn slanted_passes_over_the_hill() {
    let (a, b) = (76.358_280_494_974_57, 208.733_731_195_944_22);
    let area = ring_m(&[[a, a], [b, a], [b, b], [a, b]]);
    check_all(
        area,
        1.669_908_132_585_354_6,
        Some(165.694_759_205_154_16),
        hill(),
    );
}
