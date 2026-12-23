//! Terrain model: the "flatten map to 3D" lift. A 2D drawing becomes 2.5D by
//! sampling ground elevation (metres above mean sea level) under every point.

use crate::geo::LatLon;
use serde::{Deserialize, Serialize};

/// Ground elevation source. `Grid` is a regular lat/lon raster, e.g. a crop of
/// Copernicus GLO-30 or USGS 3DEP prepared offline (PLAN-11 §5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Terrain {
    /// Constant ground elevation (flat site, or no DEM available).
    Flat { elev_m: f64 },
    /// Row-major heights; row 0 is the southern edge at `lat0`, column 0 the western edge at `lon0`.
    Grid {
        lat0: f64,
        lon0: f64,
        dlat: f64,
        dlon: f64,
        rows: usize,
        cols: usize,
        heights_m: Vec<f32>,
    },
}

impl Default for Terrain {
    fn default() -> Self {
        Terrain::Flat { elev_m: 0.0 }
    }
}

impl Terrain {
    pub fn check(&self) -> Result<(), String> {
        match self {
            Terrain::Flat { elev_m } if elev_m.is_finite() => Ok(()),
            Terrain::Flat { .. } => Err("terrain elev_m must be finite".into()),
            Terrain::Grid {
                dlat,
                dlon,
                rows,
                cols,
                heights_m,
                ..
            } => {
                if *rows < 2 || *cols < 2 {
                    return Err("terrain grid needs at least 2x2 cells".into());
                }
                if rows.checked_mul(*cols) != Some(heights_m.len()) {
                    return Err(format!(
                        "terrain grid has {} heights, expected {rows}x{cols}",
                        heights_m.len()
                    ));
                }
                if !(*dlat > 0.0 && *dlon > 0.0) {
                    return Err("terrain dlat and dlon must be positive".into());
                }
                if heights_m.iter().any(|h| !h.is_finite()) {
                    return Err("terrain heights must be finite (fill voids offline)".into());
                }
                Ok(())
            }
        }
    }

    pub fn is_flat(&self) -> bool {
        matches!(self, Terrain::Flat { .. })
    }

    /// Fractions of the straight lat/lon segment `a`->`b` where it crosses a grid
    /// line. Between two of them the ground is one quadratic in the fraction. At
    /// most `rows + cols` values, whatever the segment length.
    pub fn grid_crossings(&self, a: LatLon, b: LatLon) -> Vec<f64> {
        let Terrain::Grid {
            lat0,
            lon0,
            dlat,
            dlon,
            rows,
            cols,
            ..
        } = self
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (from, to, n) in [
            ((a.lat - lat0) / dlat, (b.lat - lat0) / dlat, *rows),
            ((a.lon - lon0) / dlon, (b.lon - lon0) / dlon, *cols),
        ] {
            // `as usize` saturates, so lines before the grid start at 0
            let lo = from.min(to).ceil().max(0.0) as usize;
            let hi = from.max(to).floor().min((n - 1) as f64);
            if from != to && hi >= lo as f64 {
                out.extend((lo..=hi as usize).map(|k| (k as f64 - from) / (to - from)));
            }
        }
        out
    }

    /// Ground elevation at `p`, bilinear between grid posts, clamped at the edges.
    pub fn elevation(&self, p: LatLon) -> f64 {
        match self {
            Terrain::Flat { elev_m } => *elev_m,
            Terrain::Grid {
                lat0,
                lon0,
                dlat,
                dlon,
                rows,
                cols,
                heights_m,
            } => {
                let fr = ((p.lat - lat0) / dlat).clamp(0.0, (*rows - 1) as f64);
                let fc = ((p.lon - lon0) / dlon).clamp(0.0, (*cols - 1) as f64);
                let (r0, c0) = (fr.floor() as usize, fc.floor() as usize);
                let (r1, c1) = ((r0 + 1).min(rows - 1), (c0 + 1).min(cols - 1));
                let (tr, tc) = (fr - r0 as f64, fc - c0 as f64);
                let h = |r: usize, c: usize| f64::from(heights_m[r * cols + c]);
                let south = h(r0, c0) * (1.0 - tc) + h(r0, c1) * tc;
                let north = h(r1, c0) * (1.0 - tc) + h(r1, c1) * tc;
                south * (1.0 - tr) + north * tr
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Terrain {
        // 3x3 grid; height = 10 * column (rises to the east)
        Terrain::Grid {
            lat0: 47.0,
            lon0: 8.0,
            dlat: 0.001,
            dlon: 0.001,
            rows: 3,
            cols: 3,
            heights_m: vec![0.0, 10.0, 20.0, 0.0, 10.0, 20.0, 0.0, 10.0, 20.0],
        }
    }

    #[test]
    fn bilinear_and_clamp() {
        let t = ramp();
        assert!(t.check().is_ok());
        assert!((t.elevation(LatLon::new(47.001, 8.0005)) - 5.0).abs() < 1e-9);
        assert!((t.elevation(LatLon::new(47.0015, 8.0015)) - 15.0).abs() < 1e-9);
        assert_eq!(t.elevation(LatLon::new(46.0, 7.0)), 0.0);
        assert_eq!(t.elevation(LatLon::new(48.0, 9.0)), 20.0);
    }

    #[test]
    fn rejects_bad_grids() {
        let bad = Terrain::Grid {
            lat0: 0.0,
            lon0: 0.0,
            dlat: 0.001,
            dlon: 0.001,
            rows: 2,
            cols: 2,
            heights_m: vec![1.0, 2.0, 3.0],
        };
        assert!(bad.check().is_err());
        assert!(Terrain::Flat { elev_m: f64::NAN }.check().is_err());
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn oversized_grid_is_rejected_without_overflow() {
        let t = Terrain::Grid {
            lat0: 0.0,
            lon0: 0.0,
            dlat: 1.0,
            dlon: 1.0,
            rows: usize::MAX,
            cols: 2,
            heights_m: vec![],
        };
        assert!(t.check().is_err());
    }
}
