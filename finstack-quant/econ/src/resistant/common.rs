//! Shared design checks and independent-row score covariance.
//!
//! The derivative and score slices have one entry per design row. Column scaling
//! improves conditioning and is undone before returning coefficient uncertainty.
use crate::{check_finite, check_names, check_work, check_workspace, regression};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;
use std::borrow::Cow;

pub(super) fn design<'a>(
    x: &'a [f64],
    y: &[f64],
    names: &[String],
    intercept: bool,
    steps: usize,
) -> Result<Cow<'a, [f64]>> {
    check_names(names, intercept)?;
    check_finite(y)?;
    let k = names.len() + usize::from(intercept);
    let n = y.len();
    if k == 0 || n <= k {
        return Err(Error::Validation(
            "regression requires more observations than terms and at least one term".into(),
        ));
    }
    check_work(
        n.saturating_mul(k).saturating_mul(k).saturating_mul(steps),
        "regression inference",
    )?;
    check_workspace(n.saturating_mul(k).saturating_mul(32))?;
    regression::design(x, n, names.len(), intercept)
}

pub(super) fn controls(tolerance: f64, limit: usize) -> Result<()> {
    if !(tolerance > 0. && tolerance < 1.) || limit == 0 {
        return Err(Error::Validation(
            "reweighting requires a tolerance in (0,1) and a positive iteration limit".into(),
        ));
    }
    Ok(())
}

pub(super) struct Sandwich {
    pub(super) covariance: Vec<Vec<f64>>,
    pub(super) errors: Vec<f64>,
}

// H = X' diag(derivative) X. Form H^-1 X' diag(score) by solving all
// right hand sides together. Scale columns before forming cross-products.
pub(super) fn sandwich(rows: &[f64], derivative: &[f64], score: &[f64]) -> Result<Sandwich> {
    check_finite(derivative.iter().chain(score))?;
    let n = score.len();
    let k = rows.len() / n;
    let mut z = DMatrix::from_row_slice(n, k, rows);
    let mut scales = Vec::with_capacity(k);
    for mut col in z.column_iter_mut() {
        let scale = col.amax();
        if scale <= 0. {
            return Err(Error::Validation("empty score design column".into()));
        }
        col /= scale;
        scales.push(scale);
    }
    let mut rhs = z.transpose();
    for (mut col, d) in rhs.column_iter_mut().zip(derivative) {
        col *= *d;
    }
    let bread = &rhs * &z;
    let factor = bread.cholesky().ok_or_else(|| {
        Error::Validation("score derivative is singular or not positive definite".into())
    })?;
    for (mut col, s) in z.row_iter_mut().zip(score) {
        col *= *s;
    }
    let mut influence = factor.solve(&z.transpose());
    for (mut row, scale) in influence.row_iter_mut().zip(scales) {
        row /= scale;
    }
    let matrix = &influence * influence.transpose();
    if !matrix.iter().all(|v| v.is_finite()) {
        return Err(Error::Computation("nonfinite sandwich covariance".into()));
    }
    Ok(Sandwich {
        covariance: matrix
            .row_iter()
            .map(|r| r.iter().copied().collect())
            .collect(),
        errors: matrix.diagonal().iter().map(|d| d.sqrt()).collect(),
    })
}
