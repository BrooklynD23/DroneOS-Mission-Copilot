//! Pinhole camera photogrammetry maths: GSD, footprint, spacing.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub sensor_w_mm: f64,
    pub sensor_h_mm: f64,
    pub focal_mm: f64,
    pub image_w_px: u32,
    pub image_h_px: u32,
}

impl Camera {
    pub fn check(&self) -> Result<(), String> {
        let pos = [self.sensor_w_mm, self.sensor_h_mm, self.focal_mm];
        if pos.iter().any(|v| !(v.is_finite() && *v > 0.0))
            || !(1..=100_000).contains(&self.image_w_px)
            || !(1..=100_000).contains(&self.image_h_px)
        {
            return Err("camera dimensions must be positive, pixels within 1..100000".into());
        }
        Ok(())
    }

    /// Height above ground giving `gsd_cm` centimetres per pixel (nadir).
    pub fn agl_for_gsd(&self, gsd_cm: f64) -> f64 {
        (gsd_cm / 100.0) * self.focal_mm * f64::from(self.image_w_px) / self.sensor_w_mm
    }

    pub fn gsd_cm_at(&self, agl_m: f64) -> f64 {
        100.0 * self.sensor_w_mm * agl_m / (self.focal_mm * f64::from(self.image_w_px))
    }

    /// Ground footprint (across-track, along-track) in metres at `agl_m`,
    /// image width mounted across the flight direction.
    pub fn footprint_m(&self, agl_m: f64) -> (f64, f64) {
        (
            self.sensor_w_mm * agl_m / self.focal_mm,
            self.sensor_h_mm * agl_m / self.focal_mm,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1-inch 20 MP mapping camera (13.2 x 8.8 mm, 8.8 mm lens, 5472 x 3648 px).
    pub const ONE_INCH: Camera = Camera {
        sensor_w_mm: 13.2,
        sensor_h_mm: 8.8,
        focal_mm: 8.8,
        image_w_px: 5472,
        image_h_px: 3648,
    };

    #[test]
    fn gsd_round_trip() {
        let agl = ONE_INCH.agl_for_gsd(2.0);
        assert!((agl - 72.96).abs() < 0.01, "{agl}");
        assert!((ONE_INCH.gsd_cm_at(agl) - 2.0).abs() < 1e-9);
        let (w, h) = ONE_INCH.footprint_m(100.0);
        assert!((w - 150.0).abs() < 1e-9 && (h - 100.0).abs() < 1e-9);
    }
}
