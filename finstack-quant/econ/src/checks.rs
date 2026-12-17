//! Shared limits, column-name validation, finiteness checks and naming helpers.

use finstack_quant_core::{
    Error, Result,
    math::{MAX_WORKSPACE_BYTES, special_functions::standard_normal_inv_cdf},
};
use std::collections::BTreeSet;

/// Upper bound on element-step work for iterative and lag-heavy econometric estimators.
pub(crate) const MAX_WORK: usize = 1_000_000_000;

pub(crate) fn check_workspace(elements: usize) -> Result<()> {
    if elements > MAX_WORKSPACE_BYTES / size_of::<f64>() {
        return Err(Error::Validation(format!(
            "econometric workspace exceeds {MAX_WORKSPACE_BYTES} bytes"
        )));
    }
    Ok(())
}

pub(crate) fn check_work(work: usize, label: &str) -> Result<()> {
    if work > MAX_WORK {
        return Err(Error::Validation(format!("{label} exceeds the work limit")));
    }
    Ok(())
}

pub(crate) fn check_finite<'a>(values: impl IntoIterator<Item = &'a f64>) -> Result<()> {
    for &value in values {
        if !value.is_finite() {
            return Err(Error::Validation(
                "all numeric inputs must be finite".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn with_intercept_name(names: &[String], intercept: bool) -> Vec<String> {
    let mut out = Vec::with_capacity(names.len() + usize::from(intercept));
    if intercept {
        out.push("intercept".to_owned());
    }
    out.extend(names.iter().cloned());
    out
}

pub(crate) fn max_abs(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0_f64, |best, value| {
        if best.is_nan() || value.is_nan() {
            f64::NAN
        } else {
            best.max(value.abs())
        }
    })
}

pub(crate) fn check_level(level: f64) -> Result<()> {
    if !(level > 0.0 && level < 1.0 && (1.0 - level) * 0.5 < 0.5) {
        return Err(Error::Validation(
            "confidence level must be strictly between zero and one and distinguishable from zero"
                .into(),
        ));
    }
    Ok(())
}

pub(crate) fn normal_critical(level: f64) -> Result<f64> {
    check_level(level)?;
    Ok(-standard_normal_inv_cdf((1.0 - level) * 0.5)?)
}

pub(crate) fn check_names(names: &[String], intercept: bool) -> Result<()> {
    let mut unique = BTreeSet::new();
    if intercept {
        unique.insert("intercept");
    }
    for name in names {
        let trimmed = name.trim();
        if trimmed.is_empty() || !unique.insert(trimmed) {
            return Err(Error::Validation(if intercept {
                format!(
                    "names must be nonempty, unique after trimming, and not \"intercept\" (got {name:?})"
                )
            } else {
                format!("names must be nonempty and unique after trimming (got {name:?})")
            }));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_names_rejects_trimmed_intercept_and_duplicates() {
        assert!(check_names(&[" intercept ".into()], true).is_err());
        assert!(check_names(&["x".into(), " x ".into()], false).is_err());
        assert!(check_names(&["intercept".into()], false).is_ok());
    }

    #[test]
    fn with_intercept_name_prepends_only_when_requested() {
        let base = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(with_intercept_name(&base, true), ["intercept", "a", "b"]);
        assert_eq!(with_intercept_name(&base, false), ["a", "b"]);
    }

    #[test]
    fn check_finite_and_max_abs_handle_nonfinite() {
        assert!(check_finite(&[1.0, -2.5]).is_ok());
        assert!(check_finite(&[1.0, f64::NAN]).is_err());
        assert!(check_finite(&[f64::INFINITY]).is_err());
        assert_eq!(max_abs(&[-3.0, 2.0]), 3.0);
        assert!(max_abs(&[1.0, f64::NAN]).is_nan());
    }
}
