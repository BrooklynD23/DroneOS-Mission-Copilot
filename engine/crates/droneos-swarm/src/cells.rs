//! Coverage cells and their first split.

use droneos_engine::geo::{Enu, LatLon, haversine_m};
use droneos_engine::patterns::{MAX_WAYPOINTS, MissionSpec};
use droneos_engine::terrain::Terrain;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    /// Runs of consecutive cells (survey strips).
    Strips,
    /// Angular sectors about a search datum.
    /// ponytail: stands in for a Voronoi split; homes clustered together would
    /// give thin, far-reaching Voronoi cells.
    Sectors { datum: LatLon },
}

/// Points every `spacing_m` at most along a route, ends and corners included.
pub fn cells_along(route: &[LatLon], spacing_m: f64) -> Vec<LatLon> {
    let mut cells: Vec<LatLon> = route.first().copied().into_iter().collect();
    for w in route.windows(2) {
        let (a, b) = (w[0], w[1]);
        let steps = (haversine_m(a, b) / spacing_m).ceil() as usize;
        cells.extend((1..=steps).map(|k| {
            let f = k as f64 / steps as f64;
            LatLon::new(a.lat + (b.lat - a.lat) * f, a.lon + (b.lon - a.lon) * f)
        }));
    }
    cells
}

/// Cells of any coverage pattern the engine compiles.
pub fn cells_from_spec(
    spec: &MissionSpec,
    home: LatLon,
    terrain: &Terrain,
    spacing_m: f64,
) -> Result<Vec<LatLon>, String> {
    let route: Vec<LatLon> = spec
        .compile(home, terrain, MAX_WAYPOINTS)?
        .waypoints
        .iter()
        .map(|w| LatLon::new(w.lat, w.lon))
        .collect();
    Ok(cells_along(&route, spacing_m))
}

/// Cell indices per drone, in proportion to remaining energy.
pub fn partition(cells: &[LatLon], energies: &[f64], split: Split) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..cells.len()).collect();
    if let Split::Sectors { datum } = split {
        let enu = Enu::new(datum);
        let angle = |i: usize| {
            let p = enu.to_xy(cells[i]);
            p[0].atan2(p[1])
        };
        order.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
    }
    let total: f64 = energies.iter().sum();
    let (mut sum, mut from) = (0.0, 0);
    energies
        .iter()
        .map(|e| {
            sum += e;
            let to = (cells.len() as f64 * sum / total).round() as usize;
            let mut part = order[from..to].to_vec();
            from = to;
            part.sort_unstable();
            part
        })
        .collect()
}
