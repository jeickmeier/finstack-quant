//! Population autocovariances and truncation separately from recursive identification.
//!
//! Compare finite-lag responses with exact policy responses under the same structural
//! impact before interpreting the effect of a recursive shock ordering.

use super::{
    ResponseProjection,
    system::{Matrix, System},
};
use crate::{
    check_finite,
    structural::{dynamics::flat, matching::try_var_projection},
};
use finstack_quant_core::Result;

fn propagate(beta: &Matrix, impact: &Matrix, horizon: usize) -> Vec<f64> {
    let m = impact.nrows();
    let lags = beta.nrows() / m;
    let mut irfs = vec![impact.clone()];
    for t in 1..horizon {
        let mut next = Matrix::zeros(m, impact.ncols());
        for lag in 1..=lags.min(t) {
            next += beta.rows((lag - 1) * m, m).transpose() * &irfs[t - lag];
        }
        irfs.push(next);
    }
    irfs.iter().flat_map(flat).collect()
}

pub(super) fn project(
    model: &System,
    lags: usize,
    horizon: usize,
    exact: &[f64],
) -> Result<Option<ResponseProjection>> {
    if model.c.nrows() == 0 {
        return Ok(None);
    }
    let p = model.covariance()?;
    let moments =
        &model.c * &p * model.c.transpose() + &model.d * model.d.transpose() + &model.noise;
    let mut covariances = vec![moments];
    let mut cross = &model.a * p * model.c.transpose() + &model.b * model.d.transpose();
    for _ in 0..lags {
        covariances.push(&model.c * &cross);
        cross = &model.a * cross;
    }
    let Some(fit) = try_var_projection(&covariances, false)? else {
        return Ok(None);
    };
    let responses = propagate(&fit.coefficients, &model.d, horizon);
    let Some(root) = fit.covariance.clone().cholesky() else {
        return Ok(None);
    };
    let recursive = propagate(&fit.coefficients, &root.l(), horizon);
    let truncation: Vec<_> = responses.iter().zip(exact).map(|(a, b)| a - b).collect();
    check_finite(recursive.iter().chain(&responses).chain(&truncation))?;
    Ok(Some(ResponseProjection {
        coefficients: flat(&fit.coefficients),
        covariance: flat(&fit.covariance),
        responses,
        truncation,
        recursive,
    }))
}
