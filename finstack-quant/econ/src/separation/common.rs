//! Unit conversion, centering and pooled covariance whitening.
//!
//! All methods use one pooled mean per series. The inverse Cholesky map
//! acts on centered observations. Reversing that map restores the original
//! response units for the impact matrix.
use crate::{check_finite, check_names, check_workspace, scale::Standardized};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cos, sin},
        linalg::symmetric_eigen,
    },
};
use nalgebra::{DMatrix, DVector};

pub(super) type Matrix = DMatrix<f64>;

pub(super) fn invalid(msg: &str) -> Error {
    Error::Validation(msg.to_owned())
}
pub(super) fn failure(msg: &str) -> Error {
    Error::Computation(msg.to_owned())
}

pub(super) fn validate(names: &[String], values: &[f64]) -> Result<(usize, usize)> {
    let k = names.len();
    if !(2..=5).contains(&k) || !values.len().is_multiple_of(k) || values.len() / k < 8 {
        return Err(invalid(
            "structural shocks require 2 to 5 variables and at least 8 complete observations",
        ));
    }
    check_names(names, false)?;
    check_workspace(values.len().saturating_mul(16))?;
    check_finite(values)?;
    Ok((values.len() / k, k))
}

pub(super) fn standardized(values: &[f64], k: usize) -> Result<(Matrix, Vec<f64>, DVector<f64>)> {
    let mut z = Matrix::from_row_slice(values.len() / k, k, values);
    let mut mean = Vec::with_capacity(k);
    let mut scales = DVector::zeros(k);
    for (j, mut column) in z.column_iter_mut().enumerate() {
        let s = Standardized::new(column.as_slice())?;
        mean.push(s.location);
        scales[j] = s.scale;
        column.copy_from_slice(&s.values);
    }
    Ok((z, mean, scales))
}

pub(super) struct Sample {
    pub x: Matrix,
    pub mean: Vec<f64>,
    pub whitening: Matrix,
    pub lower: Matrix,
}

impl Sample {
    pub(super) fn new(values: &[f64], k: usize) -> Result<Self> {
        let (z, mean, scales) = standardized(values, k)?;
        let corr = z.tr_mul(&z) / (z.nrows() as f64);
        let (eigenvalues, _) = symmetric_eigen(corr.as_slice(), k, f64::EPSILON, 1000)?;
        if eigenvalues
            .iter()
            .any(|&v| v <= 64. * f64::EPSILON * k as f64)
        {
            return Err(invalid("structural innovations have singular covariance"));
        }
        let l = corr
            .cholesky()
            .ok_or_else(|| invalid("innovation correlation is not positive definite"))?
            .l();
        let inverse = l
            .clone()
            .try_inverse()
            .ok_or_else(|| failure("unresolved whitening transform"))?;
        let whitening = &inverse * Matrix::from_diagonal(&scales.map(|s| 1. / s));
        let lower = Matrix::from_diagonal(&scales) * l;
        check_finite(whitening.iter().chain(lower.iter()))?;
        let x = z * inverse.transpose();
        Ok(Self {
            x,
            mean,
            whitening,
            lower,
        })
    }

    // Columns of c are the linear forms applied to whitened observations.
    pub(super) fn decompose(&self, c: &Matrix) -> Result<(Matrix, Matrix, Matrix)> {
        let impact = &self.lower
            * c.transpose()
                .try_inverse()
                .ok_or_else(|| failure("singular shock directions"))?;
        let unmixing = c.transpose() * &self.whitening;
        let shocks = &self.x * c;
        check_finite(impact.iter().chain(unmixing.iter()).chain(shocks.iter()))?;
        Ok((impact, unmixing, shocks))
    }
}

pub(super) fn check_lags(lags: &[usize], n: usize) -> Result<()> {
    let mut unique = std::collections::BTreeSet::new();
    if lags.is_empty()
        || lags.len() > n
        || lags
            .iter()
            .any(|&v| v == 0 || v >= n - 1 || !unique.insert(v))
    {
        return Err(invalid(
            "lags must be positive and distinct with at least two usable pairs",
        ));
    }
    Ok(())
}

pub(super) fn rotate(a: &mut Matrix, i: usize, j: usize, angle: f64) {
    let (c, s) = (cos(angle), sin(angle));
    for r in 0..a.nrows() {
        let (x, y) = (a[(r, i)], a[(r, j)]);
        a[(r, i)] = x * c + y * s;
        a[(r, j)] = y * c - x * s;
    }
}
