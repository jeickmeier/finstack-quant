//! Observed underlying fixings shared by the seasoned equity instruments
//! (autocallable, cliquet, equity TRS).
//!
//! Each instrument stores its recorded levels as `(date, level)` pairs in a
//! `past_fixings` field; these helpers look a date up and validate the levels.

use finstack_quant_core::dates::Date;

/// Observed level recorded for `date`, if any.
///
/// # Arguments
///
/// * `fixings` - Recorded `(date, level)` pairs, levels in the underlying's price units.
/// * `date` - Observation, reset or period-start date to look up (exact match).
///
/// # Errors
///
/// Returns a validation error when `date` appears more than once in `fixings`.
pub(crate) fn fixing_on(
    fixings: &[(Date, f64)],
    date: Date,
) -> finstack_quant_core::Result<Option<f64>> {
    let mut found: Option<f64> = None;
    for &(d, v) in fixings {
        if d == date {
            if found.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "duplicate past_fixings entry for date {date}"
                )));
            }
            found = Some(v);
        }
    }
    Ok(found)
}

/// Reject any recorded level that is not finite and strictly positive, or any
/// duplicate observation date.
///
/// # Arguments
///
/// * `label` - Instrument label that prefixes the error message (for example `Autocallable`).
/// * `fixings` - Recorded `(date, level)` pairs to check.
///
/// # Errors
///
/// Returns a validation error naming the first offending date and level, or the
/// first duplicated date.
pub(crate) fn validate_positive_fixings(
    label: &dyn std::fmt::Display,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::Result<()> {
    let mut seen = std::collections::HashSet::with_capacity(fixings.len());
    for (d, v) in fixings {
        if !seen.insert(*d) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{label} past_fixings contains duplicate entry for date {d}"
            )));
        }
        if !v.is_finite() || *v <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{label} past_fixings[{d}] = {v} must be finite and positive"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn fixing_on_and_validate_reject_duplicate_dates() {
        let d1 = date!(2025 - 01 - 10);
        let d2 = date!(2025 - 02 - 10);
        let unique = [(d1, 100.0), (d2, 105.0)];
        assert_eq!(fixing_on(&unique, d1).expect("unique"), Some(100.0));
        assert_eq!(
            fixing_on(&unique, date!(2025 - 03 - 10)).expect("absent"),
            None
        );
        validate_positive_fixings(&"Test", &unique).expect("valid unique fixings");

        let dup = [(d1, 100.0), (d2, 105.0), (d1, 101.0)];
        let err = fixing_on(&dup, d1).expect_err("duplicate date must fail lookup");
        assert!(err.to_string().contains("duplicate"), "{err}");
        let err = validate_positive_fixings(&"Test", &dup)
            .expect_err("duplicate date must fail validation");
        assert!(err.to_string().contains("duplicate"), "{err}");
    }
}
