//! Checked least squares and affine transitions for the three Nelson–Siegel factors.

use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector, Dyn, linalg::SVD};
use num_rational::BigRational;
use num_traits::{One, Signed};
use serde::{Deserialize, Serialize};

/// One normalized design shared by all response columns. Both the
/// cross-sectional fit and the time-series fit require full column rank.
pub(super) struct Design {
    svd: SVD<f64, Dyn, Dyn>,
    scales: Vec<(i32, f64)>,
}

impl Design {
    pub(super) fn new(mut x: DMatrix<f64>) -> Result<Self> {
        let (rows, cols) = x.shape();
        if rows < cols || x.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "Invalid Diebold-Li regression design".into(),
            ));
        }
        let mut scales = Vec::with_capacity(cols);
        for mut col in x.column_iter_mut() {
            let max = col.amax();
            if max == 0.0 {
                return Err(Error::Validation(
                    "Diebold-Li design is rank deficient".into(),
                ));
            }
            // Keep the exponent separate so the physical norm need not fit.
            let (_, exponent) = libm::frexp(max);
            col.apply(|v| *v = libm::ldexp(*v, -exponent));
            let norm = neumaier_sum(col.iter().map(|v| v * v))?.sqrt();
            col /= norm;
            scales.push((exponent, norm));
        }
        let svd = x
            .try_svd(true, true, 5.0 * f64::EPSILON, 1000)
            .ok_or_else(|| Error::Internal("Diebold-Li SVD did not converge".into()))?;
        let cutoff = f64::EPSILON * rows as f64 * svd.singular_values[0];
        if svd
            .singular_values
            .iter()
            .any(|s| !s.is_finite() || *s <= cutoff)
        {
            return Err(Error::Validation(
                "Diebold-Li design is rank deficient".into(),
            ));
        }
        Ok(Self { svd, scales })
    }

    pub(super) fn solve(&self, mut y: DMatrix<f64>) -> Result<DMatrix<f64>> {
        if y.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "Nonfinite Diebold-Li observations".into(),
            ));
        }
        let mut exponents = Vec::with_capacity(y.ncols());
        for mut col in y.column_iter_mut() {
            let (_, exp) = libm::frexp(col.amax());
            col.apply(|v| *v = libm::ldexp(*v, -exp));
            exponents.push(exp);
        }
        let mut beta = self
            .svd
            .solve(&y, 0.0)
            .map_err(|msg| Error::Internal(format!("Diebold-Li solve failed: {msg}")))?;
        for (mut col, y_exp) in beta.column_iter_mut().zip(exponents) {
            for (b, &(x_exp, norm)) in col.iter_mut().zip(&self.scales) {
                *b = libm::ldexp(*b / norm, y_exp - x_exp);
                if !b.is_finite() {
                    return Err(Error::Internal(
                        "Diebold-Li coefficient is out of range".into(),
                    ));
                }
            }
        }
        Ok(beta)
    }
}

/// A fitted transition is atomic. Its covariance and stationary mean are derived.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub(super) struct Dynamics {
    /// One-step affine intercept in decimal yield units, ordered level, slope, curvature.
    #[schemars(with = "(Vec<f64>, usize, ())")]
    pub(super) intercept: DVector<f64>,
    /// Strictly stable three-by-three transition matrix in factor order.
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    pub(super) phi: DMatrix<f64>,
    /// Lower-triangular innovation root G in decimal yield units, with covariance G Gᵀ.
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    innovation_root: DMatrix<f64>,
}

fn lagged_design(factors: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    let t = factors.nrows();
    if t < 6 {
        return Err(Error::Validation(format!(
            "Need at least 6 factor observations for VAR(1) with positive residual degrees of freedom, got {t}"
        )));
    }
    Ok(DMatrix::from_fn(t - 1, 4, |i, j| {
        if j == 0 { 1.0 } else { factors[(i, j - 1)] }
    }))
}

impl Dynamics {
    pub(super) fn fit(factors: &DMatrix<f64>) -> Result<Self> {
        let x = lagged_design(factors)?;
        let y = factors.rows(1, x.nrows()).into_owned();
        let beta = Design::new(x.clone())?.solve(y.clone())?;
        let df = factors.nrows() - 5;
        let residuals = (y - x * &beta) / (df as f64).sqrt();
        let dynamics = Self {
            intercept: beta.row(0).transpose(),
            phi: beta.rows(1, 3).transpose(),
            innovation_root: covariance_root(residuals)?,
        };
        dynamics.validate()?;
        Ok(dynamics)
    }

    pub(super) fn validate_restored(&self, factors: &DMatrix<f64>) -> Result<()> {
        self.validate()?;
        Design::new(lagged_design(factors)?)?;
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        if self.intercept.len() != 3
            || self.phi.shape() != (3, 3)
            || self.innovation_root.shape() != (3, 3)
            || self
                .intercept
                .iter()
                .chain(self.innovation_root.iter())
                .any(|v| !v.is_finite())
        {
            return Err(Error::Validation("Diebold-Li requires a finite three-element intercept and 3x3 transition and innovation root".into()));
        }
        for (j, col) in self.innovation_root.column_iter().enumerate() {
            if col.iter().take(j).any(|&v| v != 0.0)
                || col.iter().find(|&&v| v != 0.0).is_some_and(|v| *v < 0.0)
            {
                return Err(Error::Validation("VAR innovation root must be lower triangular with positive leading entries in nonzero columns".into()));
            }
        }
        check_stability(&self.phi)
    }

    pub(super) fn long_run_mean(&self) -> Result<DVector<f64>> {
        let system = DMatrix::identity(3, 3) - &self.phi;
        system
            .lu()
            .solve(&self.intercept)
            .filter(|v| v.iter().all(|x| x.is_finite()))
            .ok_or_else(|| Error::Internal("VAR long-run mean is not representable".into()))
    }

    pub(super) fn covariance(&self) -> Result<DMatrix<f64>> {
        let g = &self.innovation_root;
        let q = g * g.transpose();
        if q.iter().any(|v| !v.is_finite())
            || (0..3).any(|i| q[(i, i)] == 0.0 && g.row(i).iter().any(|&v| v != 0.0))
        {
            return Err(Error::Internal(
                "VAR innovation covariance is out of range".into(),
            ));
        }
        Ok(q)
    }

    // Compose affine blocks by binary powering. Each innovation is independent,
    // so concatenate the propagated and new roots before triangularizing.
    pub(super) fn forecast(
        &self,
        mut mean: DVector<f64>,
        mut horizon: u32,
    ) -> Result<(DVector<f64>, DMatrix<f64>)> {
        let mut root = DMatrix::zeros(3, 3);
        let mut block = self.clone();
        while horizon > 0 {
            if horizon & 1 != 0 {
                mean = &block.intercept + &block.phi * mean;
                root = block.propagate_root(&root)?;
            }
            horizon >>= 1;
            if horizon > 0 {
                block.innovation_root = block.propagate_root(&block.innovation_root)?;
                block.intercept += &block.phi * &block.intercept;
                block.phi = &block.phi * &block.phi;
            }
        }
        if mean.iter().any(|v| !v.is_finite()) {
            return Err(Error::Internal("VAR forecast is out of range".into()));
        }
        Ok((mean, root))
    }

    fn propagate_root(&self, root: &DMatrix<f64>) -> Result<DMatrix<f64>> {
        let mut rows = DMatrix::zeros(6, 3);
        rows.rows_mut(0, 3)
            .copy_from(&(&self.phi * root).transpose());
        rows.rows_mut(3, 3)
            .copy_from(&self.innovation_root.transpose());
        covariance_root(rows)
    }
}

// Factor rowsᵀ rows as Rᵀ R without forming the squares. Scaling each column
// before unpivoted QR preserves small innovations and permits singular roots.
fn covariance_root(mut rows: DMatrix<f64>) -> Result<DMatrix<f64>> {
    if rows.iter().any(|v| !v.is_finite()) {
        return Err(Error::Internal("VAR innovations are out of range".into()));
    }
    let mut exponents = [0; 3];
    for (col_exp, mut col) in exponents.iter_mut().zip(rows.column_iter_mut()) {
        *col_exp = libm::frexp(col.amax()).1;
        col.apply(|v| *v = libm::ldexp(*v, -*col_exp));
    }
    let mut g = rows.qr().r().transpose();
    for mut col in g.column_iter_mut() {
        let sign = col.iter().find(|&&v| v != 0.0).map_or(1.0, |v| v.signum());
        for (v, exp) in col.iter_mut().zip(exponents) {
            *v = if *v == 0.0 {
                0.0
            } else {
                libm::ldexp(*v * sign, exp)
            };
            if !v.is_finite() {
                return Err(Error::Internal(
                    "VAR innovation root is out of range".into(),
                ));
            }
        }
    }
    Ok(g)
}

// A Cayley transform maps the unit disk to the left half-plane. Apply the
// cubic Routh–Hurwitz test exactly to the represented binary64 coefficients,
// including complex roots one rounding unit from the boundary.
fn check_stability(phi: &DMatrix<f64>) -> Result<()> {
    let exact = |i, j| {
        BigRational::from_float(phi[(i, j)])
            .ok_or_else(|| Error::Validation("VAR transition must be finite".into()))
    };
    let (a, b, c) = (exact(0, 0)?, exact(0, 1)?, exact(0, 2)?);
    let (d, e, f) = (exact(1, 0)?, exact(1, 1)?, exact(1, 2)?);
    let (g, h, i) = (exact(2, 0)?, exact(2, 1)?, exact(2, 2)?);
    let trace = &a + &e + &i;
    let minors = &a * &e - &b * &d + &a * &i - &c * &g + &e * &i - &f * &h;
    let det = a * (&e * &i - &f * &h) - b * (&d * i - f * &g) + c * (d * h - e * g);
    let one = BigRational::one();
    let three = &one + &one + &one;
    let q0 = &one - &trace + &minors - &det;
    let q1 = &three - &trace - &minors + &three * &det;
    let q2 = &three + &trace - &minors - &three * &det;
    let q3 = one + trace + minors + det;
    if [&q0, &q1, &q2, &q3].into_iter().all(|q| q.is_positive()) && q2 * q1 > q3 * q0 {
        Ok(())
    } else {
        Err(Error::Validation(
            "VAR transition must be strictly stable (spectral radius below one)".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_rows_leave_one_residual_degree_of_freedom() {
        // Exact regression fixture from MODELS-ANALYTIC-27.
        let factors = DMatrix::from_row_slice(
            6,
            3,
            &[
                1., 0., 1., 0., 1., 1., 1., 1., -1., 0., -1., 1., -1., -1., -1., 0., 0., -1.,
            ],
        );
        assert!(Dynamics::fit(&factors.rows(0, 5).into_owned()).is_err());
        assert!(Dynamics::fit(&DMatrix::from_element(6, 3, 0.01)).is_err());
        let fit = Dynamics::fit(&factors).unwrap();
        assert!((&fit.intercept - DVector::from_vec(vec![0.1, 0., -0.4])).norm() < 1e-13);
        let expected = DMatrix::from_row_slice(3, 3, &[0.4, 1., 0.4, 1., 2.5, 1., 0.4, 1., 0.4]);
        assert!((fit.covariance().unwrap() - expected).norm() < 1e-13);
    }

    #[test]
    fn represented_transition_must_be_strictly_stable() {
        for root in [-1.0, 1.0, 1.2] {
            let phi = DMatrix::from_diagonal(&DVector::from_vec(vec![root, 0.5, 0.2]));
            assert!(check_stability(&phi).is_err());
        }
        let mut phi = DMatrix::from_row_slice(3, 3, &[0.8, -0.6, 0., 0.6, 0.8, 0., 0., 0., 0.2]);
        assert!(check_stability(&phi).is_err());
        phi[(0, 0)] = 0.8_f64.next_down();
        phi[(1, 1)] = 0.8_f64.next_down();
        assert!(check_stability(&phi).is_ok());
    }

    #[test]
    fn affine_powers_match_forecast_means_and_covariance_roots() {
        let dynamics = Dynamics {
            intercept: DVector::from_vec(vec![0.01, -0.002, 0.001]),
            phi: DMatrix::from_row_slice(3, 3, &[0.5, 0.25, 0., 0., -0.25, 0.125, 0., 0., 0.75]),
            innovation_root: DMatrix::from_column_slice(
                3,
                3,
                &[0.001, -0.002, 0.001, 0., 0., 0., 0., 0., 0.],
            ),
        };
        dynamics.validate().unwrap();
        let last = DVector::from_vec(vec![0.02, 0.01, -0.004]);
        // NumPy matrix powers and Cholesky of the finite-horizon covariance.
        // Horizons one and two have singular covariances with known triangular
        // impulse columns. Compare the returned root directly in yield units.
        let controls = super::super::fixture_rows::<12>(include_str!("fixtures/var_roots.csv"));
        assert_eq!(controls.len(), 17);
        for (h, reference) in (1..=17).zip(controls) {
            let (actual, root) = dynamics.forecast(last.clone(), h).unwrap();
            let expected_mean = DVector::from_row_slice(&reference[..3]);
            let expected_root = DMatrix::from_row_slice(3, 3, &reference[3..]);
            assert!((actual - expected_mean).norm() < 1e-15, "mean at {h}");
            assert!(
                (root - expected_root).norm() < 1e-16,
                "covariance root at {h}"
            );
        }
    }

    #[test]
    fn unrepresentable_stationary_mean_does_not_block_a_finite_forecast() {
        let dynamics = Dynamics {
            intercept: DVector::from_vec(vec![f64::MAX, 0., 0.]),
            phi: DMatrix::from_diagonal(&DVector::from_vec(vec![0.5, 0.5, 0.5])),
            innovation_root: DMatrix::zeros(3, 3),
        };
        dynamics.validate().unwrap();
        assert!(dynamics.long_run_mean().is_err());
        let (mean, root) = dynamics.forecast(DVector::zeros(3), 1).unwrap();
        assert_eq!(mean, dynamics.intercept);
        assert_eq!(root, DMatrix::zeros(3, 3));
    }
}
