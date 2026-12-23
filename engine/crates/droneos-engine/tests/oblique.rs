//! `oblique` against the shared WAVE-09 checks P1..P5 (`common`).

mod common;

use common::*;
use droneos_engine::geo::LatLon;
use droneos_engine::patterns::{Altitude, MissionSpec, Oblique};
use droneos_engine::terrain::Terrain;
use proptest::prelude::*;

fn spec(area: Vec<LatLon>, gsd_cm: f64, tilt_deg: f64, heading_deg: Option<f64>) -> MissionSpec {
    MissionSpec::Oblique(Oblique {
        area,
        camera: Some(CAM),
        altitude: Altitude::gsd(gsd_cm),
        gimbal: None,
        trigger: None,
        modifiers: None,
        front_overlap: 0.7,
        side_overlap: 0.6,
        heading_deg,
        speed_mps: 10.0,
        terrain_follow: true,
        terrain_step_m: 25.0,
        turnaround_m: 0.0,
        tilt_deg,
        directions: 4,
    })
}

fn square(a: f64, size: f64) -> Vec<LatLon> {
    let b = a + size;
    ring_m(&[[a, a], [b, a], [b, b], [a, b]])
}

/// Heights and tilts keep the camera shift under P5's 50 m margin.
fn check_all(area: Vec<LatLon>, gsd: f64, tilt: f64, heading: Option<f64>, terrain: Terrain) {
    let i = input(spec(area.clone(), gsd, tilt, heading), terrain.clone());
    let c = compile_ok(&i);
    assert!(c.meta["shift_m"] < 50.0);
    check_p1(&i);
    check_p2(&i);
    check_p3(&c, &area, 0.01);
    check_p4(&c, c.meta["agl_m"], &terrain);
    check_p5(&c, &area, &terrain);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn p1_to_p5_on_flat_ground(
        size in 60.0f64..130.0, gsd in 1.4f64..1.8, tilt in 20.0f64..45.0,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        check_all(square(20.0, size), gsd, tilt, heading, flat());
    }

    #[test]
    fn p1_to_p5_over_the_hill(
        x in 20.0f64..80.0, size in 70.0f64..130.0, tilt in 20.0f64..45.0,
        heading in proptest::option::of(0.0f64..180.0),
    ) {
        check_all(square(x, size), 1.6, tilt, heading, hill());
    }
}

#[test]
fn gimbal_pitch_matches_tilt_and_the_grids_are_shifted() {
    let area = square(20.0, 100.0);
    for tilt in [20.0, 30.0, 45.0, 60.0] {
        let c = compile_ok(&input(spec(area.clone(), 1.5, tilt, Some(90.0)), flat()));
        let h = c.meta["agl_m"];
        // height from the GSD at the slant range of the image centre
        let slant = h / tilt.to_radians().cos();
        assert!((CAM.gsd_cm_at(slant) - 1.5).abs() < 1e-9);
        assert!((c.meta["gsd_cm"] - 1.5).abs() < 1e-9);
        assert!((c.meta["shift_m"] - h * tilt.to_radians().tan()).abs() < 1e-9);
        let own = c.pattern_waypoints();
        let first = c.meta["look_1_first_wp"] as usize - 1;
        for (i, w) in own.iter().enumerate() {
            let pitch = w.gimbal.expect("gimbal").pitch_deg;
            let want = if i < first { -90.0 } else { tilt - 90.0 };
            assert!((pitch - want).abs() < 1e-9, "{} {pitch}", w.id);
        }
        // look 1 faces east (90 deg): its camera positions sit west of the area
        let yaws = [1, 2, 3, 4].map(|k| c.meta[&format!("look_{k}_yaw_deg")]);
        assert_eq!(yaws, [90.0, 180.0, 270.0, 0.0]);
        let second = c.meta["look_2_first_wp"] as usize - 1;
        let west = own[first..second]
            .iter()
            .map(|w| enu().to_xy(LatLon::new(w.lat, w.lon))[0])
            .fold(f64::MAX, f64::min);
        assert!((west - (20.0 - c.meta["shift_m"])).abs() < 0.2, "{west}");
    }
}

#[test]
fn needs_agl_or_gsd_and_reports_too_many_waypoints() {
    let mut i = input(spec(square(20.0, 100.0), 1.5, 45.0, None), flat());
    i.max_waypoints = 20;
    let e = droneos_engine::api::compile(&i).unwrap_err();
    assert!(e.contains("max_waypoints"), "{e}");
}
