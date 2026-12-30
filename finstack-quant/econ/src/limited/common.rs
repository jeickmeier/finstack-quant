//! Shared design and scale conversions for limited-outcome likelihoods.
//!
//! The solver works on centered, standardized slopes with a leading constant.
//! Original-unit reporting must transform both the coefficient vector and
//! its covariance, including the change in the intercept from centering.

use crate::{
    check_finite, check_names, check_work, check_workspace, optimize::MAX_PARAMETERS,
    scale::Standardized,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::rows_of,
        stats::{DesignOptions, PreparedDesign},
    },
};
use nalgebra::{DMatrix, DVector};

const LOG_SQRT_2PI: f64 = 0.918_938_533_204_672_7;

pub(super) fn log_phi(z: f64) -> f64 {
    -0.5 * z * z - LOG_SQRT_2PI
}

pub(super) fn budget(n: usize, p: usize) -> Result<()> {
    if p > MAX_PARAMETERS || n < 2 {
        return Err(Error::Validation(
            "limited regressions require at least two rows and at most 32 parameters".into(),
        ));
    }
    check_workspace(n.saturating_mul(12 * p))?;
    check_work(n.saturating_mul(p * p * 300), "limited regression")
}

// Each optimization uses centered, unit-variance columns. The first column
// represents the implicit constant. Restore coefficients and their covariance
// together, so the intercept also receives the centering correction.
pub(super) struct Design {
    pub(super) rows: Vec<Vec<f64>>,
    pub(super) transform: DMatrix<f64>,
}

impl Design {
    pub(super) fn new(x: &[Vec<f64>], names: &[String], n: usize) -> Result<Self> {
        check_names(names, true)?;
        let k = names.len() + 1;
        if x.len() != n || n <= k || x.iter().any(|r| r.len() != names.len()) {
            return Err(Error::Validation("provide one row per observation, one column per slope, and more rows than coefficients".into()));
        }
        let mut rows = vec![vec![1.; k]; n];
        let mut transform = DMatrix::identity(k, k);
        for j in 1..k {
            let values: Vec<_> = x.iter().map(|r| r[j - 1]).collect();
            let std = Standardized::new(&values)?;
            for (row, v) in rows.iter_mut().zip(std.values) {
                row[j] = v;
            }
            transform[(0, j)] = -std.location / std.scale;
            transform[(j, j)] = 1. / std.scale;
        }
        check_finite(transform.iter())?;
        // Validate rank with the same thin SVD and column policy as OLS.
        let flat: Vec<_> = rows.iter().flatten().copied().collect();
        PreparedDesign::new(&flat, n, k, None, DesignOptions::core_ols(false))?;
        Ok(Self { rows, transform })
    }

    pub(super) fn coefficients(
        &self,
        point: &[f64],
        scale: f64,
        location: f64,
    ) -> Result<Vec<f64>> {
        let k = self.transform.nrows();
        let mut beta = (&self.transform * DVector::from_column_slice(&point[..k])) * scale;
        beta[0] += location;
        check_finite(beta.iter())?;
        Ok(beta.as_slice().to_vec())
    }

    pub(super) fn covariance(
        &self,
        inverse: &DMatrix<f64>,
        start: usize,
        scale: f64,
    ) -> Result<Vec<Vec<f64>>> {
        let k = self.transform.nrows();
        let t = &self.transform * scale;
        let v = &t * inverse.view((start, start), (k, k)) * t.transpose();
        check_finite(v.iter())?;
        Ok(rows_of(&v))
    }
}

pub(super) fn inverse_information(m: DMatrix<f64>) -> Result<DMatrix<f64>> {
    check_finite(m.iter())?;
    let inverse = m
        .cholesky()
        .ok_or_else(|| Error::Computation("information matrix is not positive definite".into()))?
        .inverse();
    check_finite(inverse.iter())?;
    Ok(inverse)
}

// Central differences of the negative log likelihood on unconstrained
// coordinates. Invert before extracting any coefficient block, retaining
// uncertainty from the fitted scale and correlation.
pub(super) fn observed(
    point: &[f64],
    objective: impl Fn(&[f64]) -> Result<f64>,
) -> Result<DMatrix<f64>> {
    let k = point.len();
    let value = objective(point)?;
    let h: Vec<_> = point
        .iter()
        .map(|x| x.abs().max(1.) * f64::EPSILON.sqrt().sqrt())
        .collect();
    let mut info = DMatrix::zeros(k, k);
    let mut probe = point.to_vec();
    for i in 0..k {
        for j in 0..=i {
            let mut eval = |a: f64, b: f64| {
                probe[i] += h[i] * a;
                probe[j] += h[j] * b;
                let result = objective(&probe);
                probe[i] = point[i];
                probe[j] = point[j];
                result
            };
            let v = if i == j {
                (eval(1., 0.)? - 2. * value + eval(-1., 0.)?) / (h[i] * h[i])
            } else {
                (eval(1., 1.)? - eval(1., -1.)? - eval(-1., 1.)? + eval(-1., -1.)?)
                    / (4. * h[i] * h[j])
            };
            info[(i, j)] = v;
            info[(j, i)] = v;
        }
    }
    inverse_information(info)
}
