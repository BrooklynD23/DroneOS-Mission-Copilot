//! Terrain shadowing (D22): line of sight and the GNSS horizon mask.

use crate::World;

/// Horizon azimuth bins (10 degrees each, clockwise from north).
pub(crate) const AZ_BINS: usize = 36;
pub(crate) type Horizon = [f64; AZ_BINS];

/// Assumption: ray-march step and how far terrain can mask the sky.
const RAY_STEP_M: f64 = 10.0;
const HORIZON_RANGE_M: f64 = 1_000.0;
/// Assumption: a fixed generic constellation as (azimuth, elevation) in degrees.
/// Not a real almanac; it does not move during a run.
const SATELLITES: [(f64, f64); 12] = [
    (10.0, 70.0),
    (100.0, 55.0),
    (190.0, 80.0),
    (280.0, 50.0),
    (45.0, 35.0),
    (135.0, 25.0),
    (225.0, 40.0),
    (315.0, 30.0),
    (70.0, 15.0),
    (160.0, 12.0),
    (250.0, 18.0),
    (340.0, 20.0),
];
/// Assumption: receiver elevation cut-off above the local horizon (degrees).
const CUTOFF_DEG: f64 = 5.0;

/// Is the straight ray between two local ENU points blocked by ground or surface?
pub(crate) fn blocked(w: &World, a: [f64; 3], b: [f64; 3]) -> bool {
    if w.featureless() {
        return false;
    }
    let dist = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = (dist / RAY_STEP_M).ceil() as usize;
    (1..n).any(|i| {
        let f = i as f64 / n as f64;
        let p: [f64; 3] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f);
        w.ground_m(p[0], p[1]) > p[2]
    })
}

/// Elevation angle (degrees, >= 0) of the skyline by azimuth, seen from `pos`.
pub(crate) fn horizon(w: &World, pos: [f64; 3]) -> Horizon {
    if w.featureless() {
        return [0.0; AZ_BINS];
    }
    std::array::from_fn(|i| {
        let (s, c) = (i as f64 * 360.0 / AZ_BINS as f64).to_radians().sin_cos();
        (1..=(HORIZON_RANGE_M / RAY_STEP_M) as usize)
            .map(|k| {
                let d = k as f64 * RAY_STEP_M;
                (w.ground_m(pos[0] + d * s, pos[1] + d * c) - pos[2]).atan2(d)
            })
            .fold(0.0, f64::max)
            .to_degrees()
    })
}

/// (visible satellites, masked solid-angle fraction of the upper hemisphere).
pub(crate) fn sky_view(h: &Horizon) -> (u8, f64) {
    let visible = SATELLITES
        .iter()
        .filter(|(az, el)| {
            let bin = (az / 360.0 * AZ_BINS as f64).round() as usize % AZ_BINS;
            *el > h[bin] + CUTOFF_DEG
        })
        .count() as u8;
    let masked = h.iter().map(|e| e.to_radians().sin()).sum::<f64>() / AZ_BINS as f64;
    (visible, masked)
}
