//! Shared named, row-major regression designs and out-of-sample linear predictors.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};

pub(crate) fn design(x: &[f64], n: usize, width: usize, intercept: bool) -> Result<Vec<f64>> {
    if n == 0 || n.checked_mul(width) != Some(x.len()) || x.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "a regression requires complete finite predictor rows".into(),
        ));
    }
    if !intercept {
        return Ok(x.to_vec());
    }
    let mut rows = Vec::with_capacity(n * (width + 1));
    for i in 0..n {
        rows.push(1.0);
        rows.extend_from_slice(&x[i * width..(i + 1) * width]);
    }
    Ok(rows)
}

pub(crate) fn fitted(rows: &[f64], beta: &[f64]) -> Result<Vec<f64>> {
    rows.chunks_exact(beta.len())
        .map(|row| neumaier_sum(row.iter().zip(beta).map(|(x, b)| x * b)))
        .collect()
}

pub(crate) fn predict(
    x: &[f64],
    names: &[String],
    fitted_names: &[String],
    intercept: bool,
    beta: &[f64],
) -> Result<Vec<f64>> {
    check_names(names, intercept)?;
    let offset = usize::from(intercept);
    let k = names.len() + offset;
    if k == 0
        || fitted_names.len() != k
        || fitted_names[offset..] != *names
        || (intercept && fitted_names[0] != "intercept")
    {
        return Err(Error::Validation(
            "predictor names must match the fitted columns in order".into(),
        ));
    }
    if beta.len() != k || beta.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "inconsistent regression coefficients".into(),
        ));
    }
    let n = x.len().checked_div(names.len()).unwrap_or(1);
    check_workspace(n.saturating_mul(k.saturating_add(2)))?;
    let rows = design(x, n, names.len(), intercept)?;
    fitted(&rows, beta)
}
