//! Shared named, row-major regression designs and out-of-sample linear predictors.
//!
//! Allocate the leading constant only when requested. Prediction checks names before
//! multiplying rows so that an equal-width permutation cannot silently change the model.
//! A constant-only fit takes one empty prediction row.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::scaled_dot};
use std::borrow::Cow;

pub(crate) fn design(x: &[f64], n: usize, width: usize, intercept: bool) -> Result<Cow<'_, [f64]>> {
    let mut storage = Vec::new();
    design_into(x, n, width, intercept, &mut storage)?;
    Ok(if intercept {
        Cow::Owned(storage)
    } else {
        Cow::Borrowed(x)
    })
}

// Bootstrap draws reuse the augmented row storage. Without an intercept
// keep borrowing the predictors in their original row order.
pub(super) fn design_into<'a>(
    x: &'a [f64],
    n: usize,
    width: usize,
    intercept: bool,
    rows: &'a mut Vec<f64>,
) -> Result<&'a [f64]> {
    if n == 0 || n.checked_mul(width) != Some(x.len()) || x.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "a regression requires complete finite predictor rows".into(),
        ));
    }
    if !intercept {
        return Ok(x);
    }
    rows.clear();
    rows.reserve(n * (width + 1));
    for i in 0..n {
        rows.push(1.0);
        rows.extend_from_slice(&x[i * width..(i + 1) * width]);
    }
    Ok(rows)
}

pub(crate) fn fitted(rows: &[f64], beta: &[f64]) -> Result<Vec<f64>> {
    let mut result = Vec::new();
    fitted_into(rows, beta, &mut result)?;
    Ok(result)
}

pub(super) fn fitted_into(rows: &[f64], beta: &[f64], result: &mut Vec<f64>) -> Result<()> {
    if beta.is_empty() || !rows.len().is_multiple_of(beta.len()) {
        return Err(Error::Validation(
            "linear design requires nonempty aligned coefficient rows".into(),
        ));
    }
    result.clear();
    result.reserve(rows.len() / beta.len());
    for row in rows.chunks_exact(beta.len()) {
        result.push(scaled_dot(row, beta)?);
    }
    Ok(())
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
    fn prediction_preserves_cancellation_across_coefficient_units() -> Result<()> {
        // The two equal and opposite contributions exceed f64 individually.
        // Their exact sum vanishes, leaving only the constant.
        let names = ["a".into(), "b".into()];
        let terms = ["intercept".into(), "a".into(), "b".into()];
        let design = PredictionDesign::new(&[f64::MAX, f64::MAX], &names, &terms, true, 1)?;
        assert_eq!(design.predict(&[7., 2., -2.])?, [7.]);
        assert!(design.predict(&[7., 2., 2.]).is_err());
        assert!(design.predict(&[7., 2.]).is_err());
        Ok(())
    }

    #[test]
    fn fitted_value_keeps_the_product_roundoff_after_cancellation() -> Result<()> {
        // Exact binary inputs (1 + 2^-27)(1 - 2^-27) - 1 leave -2^-54.
        let rows = [1.0000000074505806, 1.];
        let beta = [0.9999999925494194, -1.];
        assert_eq!(fitted(&rows, &beta)?, [-5.551115123125783e-17]);
        Ok(())
    }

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
