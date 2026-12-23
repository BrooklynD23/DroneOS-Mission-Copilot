//! Position/velocity EKF in a local ENU frame (up = metres above home ground).
//! Scalar sequential updates; range measurements are the nonlinear part.

const N: usize = 6;
/// Acceleration noise density, (m/s^2)^2 s.
const Q_ACCEL: f64 = 0.25;
/// Same, when there is no usable accelerometer and velocity is unmodelled.
const Q_NO_ACCEL: f64 = 9.0;

#[derive(Clone, Debug)]
pub struct Ekf {
    /// e, n, u, ve, vn, vu
    pub x: [f64; N],
    p: [[f64; N]; N],
    q_accel: f64,
}

impl Ekf {
    pub fn new(pos: [f64; 3], pos_var: f64) -> Self {
        let mut p = [[0.0; N]; N];
        for (i, row) in p.iter_mut().enumerate() {
            row[i] = if i < 3 { pos_var } else { 25.0 };
        }
        Self {
            x: [pos[0], pos[1], pos[2], 0.0, 0.0, 0.0],
            p,
            q_accel: Q_ACCEL,
        }
    }

    pub fn predict(&mut self, dt: f64, accel: [f64; 3]) {
        for (k, a) in accel.iter().enumerate() {
            self.x[k] += self.x[k + 3] * dt + 0.5 * a * dt * dt;
            self.x[k + 3] += a * dt;
        }
        // P = F P F' with F = [I, dt I; 0, I]
        for k in 0..3 {
            for j in 0..N {
                self.p[k][j] += dt * self.p[k + 3][j];
            }
        }
        for k in 0..3 {
            for row in &mut self.p {
                row[k] += dt * row[k + 3];
            }
        }
        for k in 0..3 {
            self.p[k + 3][k + 3] += self.q_accel * dt;
        }
    }

    /// Stop trusting the accelerometer input (pass zero from now on).
    pub fn drop_accel(&mut self) {
        self.q_accel = Q_NO_ACCEL;
    }

    /// Admit an error the model does not explain: `var` more on the horizontal
    /// position and velocity.
    pub fn inflate(&mut self, var: f64) {
        for k in [0, 1, 3, 4] {
            self.p[k][k] += var;
        }
    }

    /// Squared innovation over its variance (chi-square, 1 dof).
    pub fn chi2(&self, i: usize, z: f64, r: f64) -> f64 {
        (z - self.x[i]).powi(2) / (self.p[i][i] + r)
    }

    fn update_h(&mut self, h: [f64; N], innovation: f64, r: f64) {
        let ph: [f64; N] = std::array::from_fn(|i| (0..N).map(|j| self.p[i][j] * h[j]).sum());
        let s: f64 = r + h.iter().zip(&ph).map(|(a, b)| a * b).sum::<f64>();
        for i in 0..N {
            self.x[i] += ph[i] / s * innovation;
            for j in 0..N {
                self.p[i][j] -= ph[i] * ph[j] / s;
            }
        }
    }

    /// Direct measurement of state `i`.
    pub fn update(&mut self, i: usize, z: f64, r: f64) {
        let mut h = [0.0; N];
        h[i] = 1.0;
        self.update_h(h, z - self.x[i], r);
    }

    /// Horizontal range to a known point.
    pub fn update_range(&mut self, at: [f64; 2], range: f64, r: f64) {
        let (de, dn) = (self.x[0] - at[0], self.x[1] - at[1]);
        let d = de.hypot(dn);
        if d > 1.0 {
            self.update_h([de / d, dn / d, 0.0, 0.0, 0.0, 0.0], range - d, r);
        }
    }

    /// Replace the horizontal position (after rejecting a poisoned source).
    pub fn reset_horizontal(&mut self, pos: [f64; 2], var: f64) {
        for (k, z) in pos.into_iter().enumerate() {
            self.x[k] = z;
            for j in 0..N {
                self.p[k][j] = 0.0;
                self.p[j][k] = 0.0;
            }
            self.p[k][k] = var;
        }
    }

    /// Horizontal 1 sigma (worse axis).
    pub fn sigma_m(&self) -> f64 {
        self.p[0][0].max(self.p[1][1]).sqrt()
    }
}
