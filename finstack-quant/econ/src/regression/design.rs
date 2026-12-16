//! Shared named, row-major regression designs and out-of-sample linear predictors.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use std::borrow::Cow;

pub(crate) fn design(x: &[f64], n: usize, width: usize, intercept: bool) -> Result<Cow<'_, [f64]>> {
    if n == 0 || n.checked_mul(width) != Some(x.len()) || x.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "a regression requires complete finite predictor rows".into(),
        ));
    }
    if !intercept {
        return Ok(Cow::Borrowed(x));
    }
    let mut rows = Vec::with_capacity(n * (width + 1));
    for i in 0..n {
        rows.push(1.0);
        rows.extend_from_slice(&x[i * width..(i + 1) * width]);
    }
    Ok(Cow::Owned(rows))
}

pub(crate) fn fitted(rows: &[f64], beta: &[f64]) -> Result<Vec<f64>> {
    if beta.is_empty() || !rows.len().is_multiple_of(beta.len()) {
        return Err(Error::Validation(
            "linear design requires nonempty aligned coefficient rows".into(),
        ));
    }
    rows.chunks_exact(beta.len())
        .map(|row| neumaier_sum(row.iter().zip(beta).map(|(x, b)| x * b)))
        .collect()
}

// A saved model may carry several coefficient vectors on the same design.
pub(super) struct PredictionDesign<'a> {
    rows: Cow<'a, [f64]>,
    terms: usize,
}

impl<'a> PredictionDesign<'a> {
    pub(super) fn new(
        x: &'a [f64],
        names: &[String],
        fitted_names: &[String],
        intercept: bool,
        outputs: usize,
    ) -> Result<Self> {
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
        let n = x.len().checked_div(names.len()).unwrap_or(1);
        check_workspace(n.saturating_mul(k.saturating_add(outputs).saturating_add(1)))?;
        Ok(Self {
            rows: design(x, n, names.len(), intercept)?,
            terms: k,
        })
    }

    pub(super) fn predict(&self, beta: &[f64]) -> Result<Vec<f64>> {
        if beta.len() != self.terms || beta.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "inconsistent regression coefficients".into(),
            ));
        }
        fitted(&self.rows, beta)
    }
}

pub(crate) fn predict(
    x: &[f64],
    names: &[String],
    fitted_names: &[String],
    intercept: bool,
    beta: &[f64],
) -> Result<Vec<f64>> {
    PredictionDesign::new(x, names, fitted_names, intercept, 1)?.predict(beta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prediction_borrows_rows_unless_a_constant_must_be_inserted() -> Result<()> {
        let x = [1., 2.];
        let names = ["x".into()];
        let raw = PredictionDesign::new(&x, &names, &names, false, 3)?;
        assert!(matches!(raw.rows, Cow::Borrowed(_)));
        assert!(PredictionDesign::new(&x, &names, &names, false, usize::MAX).is_err());
        let fitted_names = ["intercept".into(), "x".into()];
        let augmented = PredictionDesign::new(&x, &names, &fitted_names, true, 3)?;
        assert_eq!(augmented.rows.as_ref(), &[1., 1., 1., 2.]);
        assert_eq!(augmented.predict(&[1., 2.])?, vec![3., 5.]);
        assert_eq!(augmented.predict(&[2., 1.])?, vec![3., 4.]);
        assert!(fitted(&[], &[]).is_err());
        assert!(fitted(&[1.0, 2.0, 3.0], &[1.0, 2.0]).is_err());
        Ok(())
    }
}
