//! Shared balanced-panel checks, orientation, and measurement algebra.
//!
//! Measurement rows run from oldest to newest. Internal matrix storage is
//! column-major, so flatten in observation order before calling estimators
//! that expect contiguous series values at each date.
use super::model::FactorPanelData;
use crate::{PcaSpec, check_finite, check_names, check_work, check_workspace, pca};
use finstack_quant_core::{
    Error, Result,
    math::linalg::{BoundedSvd, SvdOptions},
};
use nalgebra::{DMatrix, DVector};

pub(super) type Mat = DMatrix<f64>;
pub(super) type Vector = DVector<f64>;

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.to_owned())
}
pub(super) fn failed() -> Error {
    Error::Computation("unresolved or singular factor system".into())
}
pub(super) fn finite(value: f64) -> Result<f64> {
    crate::ensure_finite_computation(value, "factor arithmetic outside finite range")
}
pub(super) fn matrix(rows: &[Vec<f64>]) -> Mat {
    Mat::from_fn(rows.len(), rows[0].len(), |t, j| rows[t][j])
}
pub(super) fn row_major(m: &Mat) -> Vec<f64> {
    m.transpose().as_slice().to_vec()
}
pub(super) fn columns(k: usize) -> Vec<String> {
    (1..=k).map(|i| format!("factor_{i}")).collect()
}

pub(super) fn panel(data: &FactorPanelData) -> Result<Mat> {
    let t = data.values.len();
    let n = data.names.len();
    if data.rank == 0 || data.rank >= n.min(t) || data.values.iter().any(|row| row.len() != n) {
        return Err(invalid(
            "need a rectangular panel and positive rank below both dimensions",
        ));
    }
    check_names(&data.names, false)?;
    check_finite(data.values.iter().flatten())?;
    check_workspace(n.saturating_mul(t).saturating_mul(24))?;
    check_work(
        n.saturating_mul(t).saturating_mul(t.min(n)),
        "factor decomposition",
    )?;
    Ok(matrix(&data.values))
}

pub(super) fn controls(quantiles: &[f64], iterations: usize, tol: f64) -> Result<()> {
    if iterations == 0
        || !(0. < tol && tol < 1.)
        || quantiles.is_empty()
        || quantiles.iter().any(|&q| !(q > 0. && q < 1.))
        || quantiles.windows(2).any(|a| a[0] >= a[1])
    {
        return Err(invalid(
            "expected positive iterations, tolerance in (0,1) and increasing interior probabilities",
        ));
    }
    Ok(())
}

pub(super) fn principal(x: &Mat, rank: usize) -> Result<Mat> {
    let fit = pca(
        &row_major(x),
        &PcaSpec {
            names: columns(x.ncols()),
            standardize: false,
            components: Some(rank),
            threshold: None,
        },
    )?;
    Ok(matrix(&fit.scores))
}

pub(super) fn normalized(common: &Mat, rank: usize) -> Result<(Mat, Mat)> {
    check_finite(common.iter())?;
    let svd = BoundedSvd::compute(common.clone(), SvdOptions::thin())?;
    let d = svd.singular_values();
    if d[rank - 1] <= d[0] * 64. * f64::EPSILON * common.nrows().max(common.ncols()) as f64 {
        return Err(invalid("estimated common component has insufficient rank"));
    }
    let mut factors = svd.u().ok_or_else(failed)?.columns(0, rank).into_owned();
    let mut loadings = svd.v_t().ok_or_else(failed)?.rows(0, rank).transpose();
    let root = (common.nrows() as f64).sqrt();
    for (j, &sigma) in d.iter().take(rank).enumerate() {
        let v = loadings.column(j);
        let sign = v[v.iamax()].signum();
        factors.column_mut(j).scale_mut(root * sign);
        loadings.column_mut(j).scale_mut(sigma * sign / root);
    }
    check_finite(loadings.iter())?;
    Ok((factors, loadings))
}

pub(super) fn with_constant(x: &Mat) -> Mat {
    let mut result = Mat::from_element(x.nrows(), x.ncols() + 1, 1.);
    result.columns_mut(1, x.ncols()).copy_from(x);
    result
}

pub(super) fn crossings(previous: &[Vec<f64>], current: &[Vec<f64>]) -> usize {
    previous
        .iter()
        .flatten()
        .zip(current.iter().flatten())
        .filter(|(a, b)| **a > **b + 1e-8 * (1. + a.abs() + b.abs()))
        .count()
}
