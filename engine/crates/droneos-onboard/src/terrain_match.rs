//! TERCOM-style correlation of the measured ground profile (baro - altimeter)
//! against the DEM over a sliding window (PLAN-12 §6).

use droneos_engine::geo::Enu;
use droneos_engine::terrain::Terrain;
use std::collections::VecDeque;

const WINDOW: usize = 40;
const MIN_SAMPLES: usize = 15;
const SPACING_M: f64 = 5.0;
const SEARCH_M: f64 = 100.0;
const STEP_M: f64 = 5.0;
const LOW_RELIEF_M: f64 = 3.0;
const MAX_RMS_M: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Match {
    /// Too few samples, a poor fit, or more than one plausible place.
    #[default]
    Insufficient,
    LowRelief,
    /// Metres (east, north) to add to the pushed track.
    Fix {
        offset: [f64; 2],
    },
}

#[derive(Clone, Debug, Default)]
pub struct TerrainMatcher {
    samples: VecDeque<([f64; 2], f64)>,
}

impl TerrainMatcher {
    /// `pos` is in any drift-free-ish ENU frame; kept only every few metres.
    pub fn push(&mut self, pos: [f64; 2], ground_m: f64) -> bool {
        if let Some((last, _)) = self.samples.back()
            && (pos[0] - last[0]).hypot(pos[1] - last[1]) < SPACING_M - 1e-6
        {
            return false;
        }
        self.samples.push_back((pos, ground_m));
        if self.samples.len() > WINDOW {
            self.samples.pop_front();
        }
        true
    }

    pub fn solve(&self, terrain: &Terrain, enu: &Enu) -> Match {
        self.solve_from(terrain, enu, [0.0; 2])
    }

    /// Search around `track + shift`; the offset excludes `shift`.
    pub fn solve_from(&self, terrain: &Terrain, enu: &Enu, shift: [f64; 2]) -> Match {
        let n = self.samples.len() as f64;
        if self.samples.len() < MIN_SAMPLES {
            return Match::Insufficient;
        }
        let mean = self.samples.iter().map(|s| s.1).sum::<f64>() / n;
        let var = self
            .samples
            .iter()
            .map(|s| (s.1 - mean).powi(2))
            .sum::<f64>()
            / n;
        if var.sqrt() < LOW_RELIEF_M {
            return Match::LowRelief;
        }
        let k = (SEARCH_M / STEP_M) as i32;
        let mut scores = Vec::new();
        for i in -k..=k {
            for j in -k..=k {
                let off = [f64::from(i) * STEP_M, f64::from(j) * STEP_M];
                // mean removed, so a baro bias does not matter
                let (mut s, mut s2) = (0.0, 0.0);
                for (p, g) in &self.samples {
                    let at = enu.to_ll([p[0] + shift[0] + off[0], p[1] + shift[1] + off[1]]);
                    let r = g - terrain.elevation(at);
                    s += r;
                    s2 += r * r;
                }
                scores.push(((s2 / n - (s / n).powi(2)).max(0.0).sqrt(), off));
            }
        }
        let Some(&(rms, best)) = scores.iter().min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return Match::Insufficient;
        };
        let rival = scores
            .iter()
            .filter(|(_, o)| (o[0] - best[0]).hypot(o[1] - best[1]) > 4.0 * STEP_M)
            .fold(f64::MAX, |m, s| m.min(s.0));
        if rms > MAX_RMS_M || rival < 1.5 * rms + 0.5 {
            Match::Insufficient
        } else {
            Match::Fix { offset: best }
        }
    }
}
