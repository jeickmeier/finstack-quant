//! Lag projection by a block Cholesky decomposition of the joint moments.
//!
//! Keep the lag block in regressor order so that coefficients and the residual
//! covariance refer to the same finite-history prediction problem.

use super::common::{Mat, invalid};
use finstack_quant_core::Result;

pub(crate) struct PopulationVar {
    pub(crate) coefficients: Mat,
    pub(crate) covariance: Mat,
    pub(super) root: Mat,
}

// Keep the unscaled joint moment root so that observations can be added
// by QR without subtracting fitted cross products from observed ones.
pub(crate) fn var_projection(covariances: &[Mat], intercept: bool) -> Result<PopulationVar> {
    try_var_projection(covariances, intercept)?
        .ok_or_else(|| invalid("rank-deficient VAR projection"))
}

pub(crate) fn try_var_projection(
    covariances: &[Mat],
    intercept: bool,
) -> Result<Option<PopulationVar>> {
    let k = covariances.first().map_or(0, Mat::nrows);
    if k == 0 || covariances.len() < 2 || covariances.iter().any(|c| c.shape() != (k, k)) {
        return Err(invalid(
            "VAR projection needs square stationary covariance blocks through positive lag order",
        ));
    }
    let first = usize::from(intercept);
    let width = k.saturating_mul(covariances.len()).saturating_add(first);
    crate::check_workspace(width.saturating_pow(2).saturating_mul(6))?;
    crate::check_work(width.saturating_pow(3), "Population VAR projection")?;
    let m = width - k;
    let index = |i: usize| {
        if i >= m {
            (0, i - m)
        } else {
            (1 + (i - first) / k, (i - first) % k)
        }
    };
    let mut joint = Mat::from_fn(width, width, |i, j| {
        if i < first || j < first {
            return f64::from(i == j);
        }
        let (a, u) = index(i);
        let (b, v) = index(j);
        if a <= b {
            covariances[b - a][(u, v)]
        } else {
            covariances[a - b][(v, u)]
        }
    });
    let Some(l) = try_root(joint.clone())? else {
        // Distinguish a singular internal lag projection from an invalid
        // covariance. Never fit a VAR to a modified moment matrix.
        crate::series::state_space::checked_projection(&mut joint)?;
        return Ok(None);
    };
    let root = l.transpose();
    let (coefficients, covariance) = regression(&root, k)?;
    Ok(Some(PopulationVar {
        coefficients,
        covariance,
        root,
    }))
}

pub(super) fn positive_root(matrix: Mat) -> Result<Mat> {
    try_root(matrix)?.ok_or_else(|| invalid("singular structural moment or impact covariance"))
}

fn try_root(matrix: Mat) -> Result<Option<Mat>> {
    crate::check_finite(matrix.iter())?;
    let scales = matrix.diagonal();
    let tol = 64. * f64::EPSILON * scales.len() as f64;
    for (i, &diagonal) in scales.iter().enumerate() {
        if diagonal < 0. {
            return Err(invalid("moment matrix has a negative diagonal"));
        }
        for j in 0..i {
            let local_scale = diagonal.sqrt() * scales[j].sqrt();
            if (matrix[(i, j)] - matrix[(j, i)]).abs() > tol * local_scale {
                return Err(invalid("a symmetric moment matrix is required"));
            }
        }
    }
    let Some(factor) = matrix.cholesky() else {
        return Ok(None);
    };
    let l = factor.l();
    if l.diagonal()
        .iter()
        .zip(scales.iter())
        .any(|(&x, &s)| !x.is_finite() || x <= tol.sqrt() * s.sqrt())
    {
        return Ok(None);
    }
    Ok(Some(l))
}

pub(super) fn regression(root: &Mat, k: usize) -> Result<(Mat, Mat)> {
    let m = root.ncols() - k;
    let beta = root
        .view((0, 0), (m, m))
        .solve_upper_triangular(&root.view((0, m), (m, k)))
        .ok_or_else(|| invalid("rank-deficient VAR regressor moments"))?;
    let residual = root.view((m, m), (k, k));
    let covariance = residual.tr_mul(&residual);
    crate::check_finite(beta.iter().chain(covariance.iter()))?;
    Ok((beta, covariance))
}
