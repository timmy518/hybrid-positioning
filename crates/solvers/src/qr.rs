use crate::Error;

/// Incremental QR using Givens rotations on the augmented system [A | b].
/// We only retain its upper triangle and the transformed right-hand side.
pub(super) struct Qr<const N: usize> {
    r: [[f64; N]; N],
    y: [f64; N],
}

impl<const N: usize> Qr<N> {
    pub fn new() -> Self {
        Self {
            r: [[0.0; N]; N],
            y: [0.0; N],
        }
    }

    pub fn add(&mut self, mut row: [f64; N], mut rhs: f64) {
        for i in 0..N {
            let d = self.r[i][i].hypot(row[i]);
            if d == 0.0 {
                continue;
            }
            let c = self.r[i][i] / d;
            let s = row[i] / d;
            let rotate = |a: &mut f64, b: &mut f64| {
                (*a, *b) = (c * *a + s * *b, c * *b - s * *a);
            };
            self.r[i][i] = d;
            for (a, b) in self.r[i].iter_mut().zip(&mut row).skip(i + 1) {
                rotate(a, b);
            }
            rotate(&mut self.y[i], &mut rhs);
        }
    }

    fn backsolve(&self, mut x: [f64; N]) -> Result<[f64; N], Error> {
        let scale = self.r.iter().flatten().map(|v| v.abs()).fold(0.0, f64::max);
        for i in (0..N).rev() {
            let d = self.r[i][i];
            if !d.is_finite() || d <= 1e-10 * scale {
                return Err(Error::PoorGeometry);
            }
            let sum: f64 = self.r[i]
                .iter()
                .zip(x)
                .skip(i + 1)
                .map(|(r, x)| r * x)
                .sum();
            x[i] = (x[i] - sum) / d;
            if !x[i].is_finite() {
                return Err(Error::NoConvergence);
            }
        }
        Ok(x)
    }

    pub fn solve(&self) -> Result<[f64; N], Error> {
        self.backsolve(self.y)
    }

    /// Spatial parts of the columns of R^-1. Their outer products sum to
    /// the position covariance block for unit-variance whitened observations.
    pub fn spatial_columns(&self) -> Result<[[f64; 3]; N], Error> {
        let mut cols = [[0.0; 3]; N];
        for (j, col) in cols.iter_mut().enumerate() {
            let mut unit = [0.0; N];
            unit[j] = 1.0;
            col.copy_from_slice(&self.backsolve(unit)?[..3]);
        }
        Ok(cols)
    }
}
