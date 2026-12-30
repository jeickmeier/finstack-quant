//! Shared limits, column-name validation, finiteness checks and naming helpers.
//!
//! Estimate storage and arithmetic separately, using saturating operations on
//! dimensions before allocation. Reject invalid input at the boundary and use
//! computation errors when finite inputs lead to an unrepresentable result.

use finstack_quant_core::{
    Error, Result,
    math::{MAX_WORKSPACE_BYTES, special_functions::standard_normal_inv_cdf},
};
use std::collections::BTreeSet;

/// Upper bound on element-step work for iterative and lag-heavy econometric estimators.
pub(crate) const MAX_WORK: usize = 1_000_000_000;

/// Compare the estimated peak storage in `f64` slots to Core's byte budget.
pub(crate) fn check_workspace(elements: usize) -> Result<()> {
    if elements > MAX_WORKSPACE_BYTES / size_of::<f64>() {
        return Err(Error::Validation(format!(
            "econometric workspace exceeds {MAX_WORKSPACE_BYTES} bytes"
        )));
    }
    Ok(())
}

/// Bound element-steps across the entire labelled operation, including replicates.
pub(crate) fn check_work(work: usize, label: &str) -> Result<()> {
    if work > MAX_WORK {
        return Err(Error::Validation(format!("{label} exceeds the work limit")));
    }
    Ok(())
}

/// Classify Core's internal numerical failures as computation errors with
/// estimator context. Pass through validation and other error categories.
pub(crate) fn map_core_numeric(context: &'static str, error: Error) -> Error {
    match error {
        Error::Internal(message) => Error::Computation(format!("{context}: {message}")),
        other => other,
    }
}

/// Reject overflow or undefined arithmetic while preserving the operation's context.
pub(crate) fn ensure_finite_computation(value: f64, msg: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Computation(msg.to_string()))
    }
}

/// Reject a nonfinite input. Missing observations must be represented explicitly.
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

/// Prepends `"intercept"` when `intercept` is true, preserving each supplied
/// name verbatim (untrimmed) to match caller-supplied column lookups.
pub(crate) fn with_intercept_name(names: &[String], intercept: bool) -> Vec<String> {
    let mut out = Vec::with_capacity(names.len() + usize::from(intercept));
    if intercept {
        out.push("intercept".to_owned());
    }
    out.extend(names.iter().cloned());
    out
}

/// Largest magnitude, propagating NaNs even when another entry is infinite.
/// The empty slice has magnitude zero.
pub(crate) fn max_abs(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0_f64, |best, value| {
        if best.is_nan() || value.is_nan() {
            f64::NAN
        } else {
            best.max(value.abs())
        }
    })
}

/// Require fractional coverage whose lower tail is distinguishable from one half.
pub(crate) fn check_level(level: f64) -> Result<()> {
    if !(level > 0.0 && level < 1.0 && (1.0 - level) * 0.5 < 0.5) {
        return Err(Error::Validation(
            "confidence level must be strictly between zero and one and distinguishable from zero"
                .into(),
        ));
    }
    Ok(())
}

/// Positive normal critical value for the central interval of the given coverage.
pub(crate) fn normal_critical(level: f64) -> Result<f64> {
    check_level(level)?;
    Ok(-standard_normal_inv_cdf((1.0 - level) * 0.5)?)
}

/// Reject empty or duplicate names after trimming, reserving `"intercept"`
/// only when the design adds that column. Storage retains the original spelling.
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
        assert_eq!(ensure_finite_computation(2.5, "overflow").unwrap(), 2.5);
        assert!(matches!(
            ensure_finite_computation(f64::INFINITY, "overflow"),
            Err(Error::Computation(msg)) if msg == "overflow"
        ));
        assert!(matches!(
            ensure_finite_computation(f64::NAN, "nan"),
            Err(Error::Computation(msg)) if msg == "nan"
        ));
        assert_eq!(max_abs(&[-3.0, 2.0]), 3.0);
        assert!(max_abs(&[1.0, f64::NAN]).is_nan());
    }

    #[test]
    fn check_workspace_and_check_work_enforce_exact_limits() {
        let max_elements = MAX_WORKSPACE_BYTES / size_of::<f64>();
        assert!(check_workspace(0).is_ok());
        assert!(check_workspace(1).is_ok());
        assert!(check_workspace(max_elements).is_ok());
        assert!(matches!(
            check_workspace(max_elements + 1),
            Err(Error::Validation(_))
        ));
        assert!(matches!(
            check_workspace(usize::MAX),
            Err(Error::Validation(_))
        ));

        assert!(check_work(0, "test op").is_ok());
        assert!(check_work(MAX_WORK, "test op").is_ok());
        assert!(matches!(
            check_work(MAX_WORK + 1, "test op"),
            Err(Error::Validation(msg)) if msg.contains("test op")
        ));
        assert!(matches!(
            check_work(usize::MAX, "test op"),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn check_level_and_normal_critical_validate_boundaries_and_quantiles() {
        for valid in [0.05, 0.5, 0.95, 1.0 - f64::EPSILON] {
            assert!(check_level(valid).is_ok(), "level {valid}");
        }
        for invalid in [
            0.0,
            -0.1,
            1e-20, // (1.0 - level) * 0.5 rounds to 0.5
            1.0 - f64::EPSILON / 4.0,
            1.0,
            1.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert!(
                matches!(check_level(invalid), Err(Error::Validation(_))),
                "expected Validation error for level {invalid}"
            );
            assert!(
                matches!(normal_critical(invalid), Err(Error::Validation(_))),
                "expected Validation error for normal_critical({invalid})"
            );
        }
        // Independent 80-digit Python Decimal normal CDF bisection references.
        for (level, expected) in [
            (0.90, 1.644_853_626_951_472_6),
            (0.95, 1.959_963_984_540_054_3),
            (0.99, 2.575_829_303_548_901),
        ] {
            let z = normal_critical(level).expect("valid confidence level");
            assert!((z - expected).abs() < 1e-14, "{level}: {z} vs {expected}");
        }
    }
}
