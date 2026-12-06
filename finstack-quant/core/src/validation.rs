//! Generic validation helpers for checking invariants.
//!
//! These helpers are convention-agnostic: they enforce structural invariants
//! (conditions, ordering, finiteness) without encoding market-specific defaults.

/// Require a condition to be true, otherwise return the provided error.
///
/// Use this when a caller needs to preserve a domain-specific error variant
/// rather than collapse a failed predicate into `Error::Validation`.
///
/// # Arguments
///
/// * `condition` - Invariant or validation predicate that must evaluate to
///   `true` for success.
/// * `err` - Domain-specific error converted and returned when `condition` is
///   false.
///
/// # Errors
///
/// Returns `err.into()` when `condition` is false, preserving the supplied
/// error's category and diagnostic information.
#[inline]
pub fn require_or(condition: bool, err: impl Into<crate::Error>) -> crate::Result<()> {
    if condition { Ok(()) } else { Err(err.into()) }
}

/// Require a condition to be true, lazily constructing the error message.
///
/// The closure is never invoked when the condition holds, making this helper
/// appropriate when an error message needs formatting or data collection.
///
/// # Arguments
///
/// * `condition` - Invariant or validation predicate that must evaluate to
///   `true` for success.
/// * `message` - Closure that lazily constructs validation text only when
///   `condition` is false.
///
/// # Errors
///
/// Invokes `message` and returns [`crate::Error::Validation`] with its result
/// when `condition` is false. If `message` panics, that panic propagates.
#[inline]
pub fn require_with(condition: bool, message: impl FnOnce() -> String) -> crate::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(crate::Error::Validation(message()))
    }
}

/// Validate that a floating-point value is finite.
///
/// # Arguments
///
/// * `value` - Floating-point input that must not be NaN or infinite.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is not finite.
#[inline]
pub fn validate_f64_finite(value: f64, context: &str) -> crate::Result<()> {
    require_with(value.is_finite(), || {
        format!("Invalid {context}: must be finite, got {value}")
    })
}

/// Return a floating-point value when finite, otherwise fail with a validation error.
///
/// # Arguments
///
/// * `value` - Floating-point value that must not be NaN or infinite.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is not finite.
#[inline]
pub fn require_finite_f64(value: f64, context: &str) -> crate::Result<f64> {
    validate_f64_finite(value, context)?;
    Ok(value)
}

/// Return a floating-point value when finite, otherwise fail with [`crate::InputError::NonFiniteValue`].
///
/// Use this at input boundaries that classify non-finite inputs via
/// [`crate::NonFiniteKind`] rather than [`crate::Error::Validation`].
///
/// # Arguments
///
/// * `value` - Floating-point input that must not be NaN or infinite.
///
/// # Errors
///
/// Returns [`crate::Error::Input`] wrapping [`crate::InputError::NonFiniteValue`]
/// with the classified [`crate::NonFiniteKind`] when `value` is not finite.
#[inline]
pub fn require_finite_input(value: f64) -> crate::Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(value),
        }
        .into())
    }
}

/// Validate that every floating-point element in a slice is finite.
///
/// # Arguments
///
/// * `values` - Floating-point observations required to be finite.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when any element of `values` is NaN or infinite.
#[inline]
pub fn validate_f64_slice_finite(values: &[f64], context: &str) -> crate::Result<()> {
    require_with(values.iter().all(|v| v.is_finite()), || {
        format!("Invalid {context}: all values must be finite")
    })
}

/// Validate that every floating-point element in a slice is finite, returning
/// [`crate::InputError::NonFiniteValue`] on the first non-finite element.
///
/// # Arguments
///
/// * `values` - Floating-point observations required to be finite.
///
/// # Errors
///
/// Returns [`crate::Error::Input`] wrapping [`crate::InputError::NonFiniteValue`]
/// for the first NaN or infinite element encountered.
#[inline]
pub fn validate_f64_slice_finite_input(values: &[f64]) -> crate::Result<()> {
    for &value in values {
        require_finite_input(value)?;
    }
    Ok(())
}

/// Validate that a floating-point value is finite and strictly positive.
///
/// # Arguments
///
/// * `value` - Floating-point input that must be greater than zero.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is non-finite or not
/// strictly positive.
#[inline]
pub fn validate_f64_positive(value: f64, context: &str) -> crate::Result<()> {
    require_with(value.is_finite() && value > 0.0, || {
        format!("Invalid {context}: must be finite and positive, got {value}")
    })
}

/// Validate that a floating-point value is finite and non-negative.
///
/// # Arguments
///
/// * `value` - Floating-point input that must be greater than or equal to zero.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is non-finite or negative.
#[inline]
pub fn validate_f64_non_negative(value: f64, context: &str) -> crate::Result<()> {
    require_with(value.is_finite() && value >= 0.0, || {
        format!("Invalid {context}: must be finite and non-negative, got {value}")
    })
}

/// Validate that a floating-point value is finite and lies in the closed unit interval `[0, 1]`.
///
/// Use this for probabilities, proportions, or recovery rates in models that
/// permit `R = 1.0` (for example CVA or Merton Monte Carlo). For ISDA/CDS
/// protection-leg recovery rates where `R = 1.0` is degenerate, use
/// [`validate_recovery_rate`].
///
/// # Arguments
///
/// * `value` - Floating-point proportion represented as a decimal fraction.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is non-finite or outside
/// the closed unit interval `[0, 1]`.
#[inline]
pub fn validate_f64_unit_interval(value: f64, context: &str) -> crate::Result<()> {
    require_with(value.is_finite() && (0.0..=1.0).contains(&value), || {
        format!("Invalid {context}: must be finite and in [0, 1], got {value}")
    })
}

/// Validate that a floating-point value is finite and lies in the open unit interval `(0, 1)`.
///
/// Use this for EWMA decay factors, open-interval quantile probabilities, or
/// confidence levels that allow any probability strictly between `0` and `1`.
/// For one-sided loss-tail confidence levels restricted to `(0.5, 1)`, use
/// [`validate_tail_confidence`].
///
/// # Arguments
///
/// * `value` - Floating-point value required to satisfy `0.0 < value < 1.0`.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is non-finite or outside `(0, 1)`.
#[inline]
pub fn validate_f64_open_unit_interval(value: f64, context: &str) -> crate::Result<()> {
    require_with(value.is_finite() && value > 0.0 && value < 1.0, || {
        format!("Invalid {context}: must be finite and in (0, 1), got {value}")
    })
}

/// Validate that a one-sided tail confidence level is finite and lies in `(0.5, 1)`.
///
/// Use this for one-sided VaR and expected-shortfall confidence levels (such
/// as `0.95` or `0.99`) where values at or below `0.5` do not describe a loss
/// tail. For general probabilities in `(0, 1)`, use
/// [`validate_f64_open_unit_interval`].
///
/// # Arguments
///
/// * `confidence` - One-sided tail confidence level as a decimal fraction in `(0.5, 1)`.
/// * `context` - Field or calculation label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `confidence` is non-finite or outside `(0.5, 1)`.
#[inline]
pub fn validate_tail_confidence(confidence: f64, context: &str) -> crate::Result<()> {
    require_with(
        confidence.is_finite() && confidence > 0.5 && confidence < 1.0,
        || {
            format!(
                "Invalid {context}: must be finite and in the open interval (0.5, 1), got {confidence}"
            )
        },
    )
}

/// Validate that a text field contains at least one non-whitespace character.
///
/// # Arguments
///
/// * `value` - Text whose trimmed representation must not be empty.
/// * `context` - Field or registry label included in validation diagnostics.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `value` is empty or whitespace.
#[inline]
pub fn validate_non_blank(value: &str, context: &str) -> crate::Result<()> {
    require_with(!value.trim().is_empty(), || {
        format!("Invalid {context}: must not be blank")
    })
}

/// Validate the source label and source version attached to registry records.
///
/// # Arguments
///
/// * `label` - Human-readable record kind used in validation diagnostics.
/// * `source` - Non-blank provenance name for the record.
/// * `source_version` - Non-blank version or publication date for `source`.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when either metadata value is blank.
pub fn validate_source_metadata(
    label: &str,
    source: &str,
    source_version: &str,
) -> crate::Result<()> {
    require_with(!source.trim().is_empty(), || {
        format!("Invalid {label} source: must not be blank")
    })?;
    require_with(!source_version.trim().is_empty(), || {
        format!("Invalid {label} source version: must not be blank")
    })
}

/// Validate non-empty, non-blank, globally unique alias lists.
///
/// # Arguments
///
/// * `registry` - Human-readable registry name used in validation diagnostics.
/// * `kind` - Record kind whose aliases are being validated.
/// * `records` - Alias slices, one per registry record; aliases are compared
///   after trimming surrounding whitespace.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when a record has no aliases, an alias
/// is blank, or the same trimmed alias occurs more than once.
pub fn validate_unique_ids<'a>(
    registry: &str,
    kind: &str,
    records: impl Iterator<Item = &'a [String]>,
) -> crate::Result<()> {
    let mut seen = crate::FxHashSet::<&'a str>::default();
    for ids in records {
        require_with(!ids.is_empty(), || {
            format!("{registry} contains {kind} without an id")
        })?;
        for id in ids {
            let trimmed = id.trim();
            require_with(!trimmed.is_empty(), || {
                format!("{registry} contains blank {kind} id")
            })?;
            require_with(seen.insert(trimmed), || {
                format!("{registry} contains duplicate {kind} id '{trimmed}'")
            })?;
        }
    }
    Ok(())
}

/// Validate `end > start` for a date range.
///
/// # Arguments
///
/// * `start` - Range start date.
/// * `end` - Range end date, which must be strictly after `start`.
/// * `context` - Name of the range used in the error message.
///
/// # Errors
///
/// Returns `Error::Validation` when `end <= start`.
#[inline]
pub fn validate_date_range_strict(
    start: crate::dates::Date,
    end: crate::dates::Date,
    context: &str,
) -> crate::Result<()> {
    require_with(end > start, || {
        format!("Invalid {context} date range: end ({end}) must be after start ({start})")
    })
}

/// Validate `end >= start` for a date range.
///
/// # Arguments
///
/// * `start` - Range start date.
/// * `end` - Range end date, which must not be before `start`.
/// * `context` - Name of the range used in the error message.
///
/// # Errors
///
/// Returns `Error::Validation` when `end < start`.
#[inline]
pub fn validate_date_range_non_strict(
    start: crate::dates::Date,
    end: crate::dates::Date,
    context: &str,
) -> crate::Result<()> {
    require_with(end >= start, || {
        format!("{context} start date ({start}) must not be after end date ({end})")
    })
}

/// Validate that a monetary amount exceeds a threshold.
///
/// # Arguments
///
/// * `money` - Amount to check.
/// * `min` - Exclusive lower bound in the amount's own currency units.
/// * `context` - Name of the amount used in the error message.
///
/// # Errors
///
/// Returns `Error::Validation` when `money.amount() <= min`.
#[inline]
pub fn validate_money_gt(money: crate::money::Money, min: f64, context: &str) -> crate::Result<()> {
    require_with(money.amount() > min, || {
        format!("Invalid {context}: amount must be > {min}")
    })
}

/// Validate that a monetary amount carries the expected currency.
///
/// # Arguments
///
/// * `money` - Amount to check.
/// * `expected` - Currency the amount must be denominated in.
/// * `context` - Name of the amount used in the error message.
///
/// # Errors
///
/// Returns `Error::Validation` when the currencies differ.
#[inline]
pub fn validate_money_currency(
    money: crate::money::Money,
    expected: crate::currency::Currency,
    context: &str,
) -> crate::Result<()> {
    require_with(money.currency() == expected, || {
        format!(
            "Invalid {context}: currency ({}) must match expected ({expected})",
            money.currency()
        )
    })
}

/// Validate that an FX pair has distinct base and quote currencies.
///
/// # Arguments
///
/// * `base` - Base currency of the pair.
/// * `quote` - Quote currency of the pair, which must differ from `base`.
/// * `instrument_name` - Instrument name used in the error message.
///
/// # Errors
///
/// Returns `Error::Validation` when `base == quote`.
#[inline]
pub fn validate_distinct_currencies(
    base: crate::currency::Currency,
    quote: crate::currency::Currency,
    instrument_name: &str,
) -> crate::Result<()> {
    require_with(base != quote, || {
        format!(
            "{instrument_name} base_currency ({base}) must differ from quote_currency ({quote})"
        )
    })
}

/// Validate that a recovery rate is a finite value in `[0, 1)`.
///
/// `R = 1.0` is rejected because LGD `1 - R = 0` makes a protection-leg
/// integrand vanish identically, which breaks hazard-curve bootstrapping and
/// produces meaningless tranche pricing; the ISDA standard convention also
/// reserves `R < 1`. For models that allow `R = 1.0` (such as CVA or Merton
/// Monte Carlo), use [`validate_f64_unit_interval`] instead.
///
/// # Arguments
///
/// * `recovery_rate` - Recovery as a decimal fraction of notional.
///
/// # Errors
///
/// Returns `Error::Validation` when the rate is non-finite or outside `[0, 1)`.
#[inline]
pub fn validate_recovery_rate(recovery_rate: f64) -> crate::Result<()> {
    require_with(
        recovery_rate.is_finite() && (0.0..1.0).contains(&recovery_rate),
        || {
            format!(
                "Recovery rate must be a finite value in [0.0, 1.0), got {recovery_rate}. \
                 R = 1.0 implies zero LGD, which makes protection legs degenerate."
            )
        },
    )
}

/// Validate that dates are strictly increasing.
///
/// # Arguments
///
/// * `values` - Dates in the order they were supplied.
/// * `context` - Name of the sequence used in the error message.
///
/// # Errors
///
/// Returns `Error::Validation` when any date is not strictly after its predecessor.
#[inline]
pub fn validate_sorted_strict(values: &[crate::dates::Date], context: &str) -> crate::Result<()> {
    for pair in values.windows(2) {
        if pair[0] >= pair[1] {
            return Err(crate::Error::Validation(format!(
                "{context} must be sorted in ascending order"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Error, InputError};

    #[test]
    fn require_with_returns_validation_error_when_condition_is_false() {
        assert!(require_with(true, || unreachable!("message is never built")).is_ok());

        let err = require_with(false, || "missing invariant".to_string())
            .expect_err("false condition should fail");
        assert!(matches!(err, Error::Validation(message) if message == "missing invariant"));
    }

    #[test]
    fn require_or_preserves_caller_supplied_error() {
        assert!(require_or(true, InputError::NegativeValue).is_ok());

        let err =
            require_or(false, InputError::NegativeValue).expect_err("false condition should fail");
        assert!(matches!(err, Error::Input(InputError::NegativeValue)));
    }

    #[test]
    fn require_with_is_lazy_on_success_and_builds_message_on_failure() {
        assert!(require_with(true, || panic!("message closure must not run")).is_ok());

        let err =
            require_with(false, || "lazy failure".to_string()).expect_err("false should fail");
        assert!(matches!(err, Error::Validation(message) if message == "lazy failure"));
    }

    #[test]
    fn unique_ids_reject_trimmed_duplicates() {
        let records = [vec!["primary".to_string()], vec![" primary ".to_string()]];
        let err = validate_unique_ids("test registry", "record", records.iter().map(Vec::as_slice))
            .expect_err("trimmed aliases must be unique");
        assert!(matches!(err, Error::Validation(message) if message.contains("duplicate")));
    }

    #[test]
    fn validate_date_range_strict_accepts_valid_order() {
        let start = crate::dates::Date::from_calendar_date(2024, time::Month::January, 1)
            .expect("valid date");
        let end = crate::dates::Date::from_calendar_date(2024, time::Month::February, 1)
            .expect("valid date");
        assert!(validate_date_range_strict(start, end, "test").is_ok());
    }

    #[test]
    fn validate_date_range_strict_rejects_equal_or_reverse() {
        let start = crate::dates::Date::from_calendar_date(2024, time::Month::January, 1)
            .expect("valid date");
        assert!(validate_date_range_strict(start, start, "test").is_err());
    }

    #[test]
    fn validate_date_range_non_strict_accepts_equal() {
        let start = crate::dates::Date::from_calendar_date(2024, time::Month::January, 1)
            .expect("valid date");
        assert!(validate_date_range_non_strict(start, start, "test").is_ok());
    }

    #[test]
    fn validate_money_checks_gt_and_currency() {
        let money = crate::money::Money::from((1_i64, crate::currency::Currency::USD));
        assert!(validate_money_gt(money, 0.0, "test").is_ok());
        assert!(validate_money_gt(money, 2.0, "test").is_err());
        assert!(validate_money_currency(money, crate::currency::Currency::USD, "test").is_ok());
        assert!(validate_money_currency(money, crate::currency::Currency::EUR, "test").is_err());
        assert!(
            validate_distinct_currencies(
                crate::currency::Currency::EUR,
                crate::currency::Currency::USD,
                "pair"
            )
            .is_ok()
        );
        assert!(
            validate_distinct_currencies(
                crate::currency::Currency::USD,
                crate::currency::Currency::USD,
                "pair"
            )
            .is_err()
        );
    }

    #[test]
    fn validate_recovery_rate_rejects_one_and_non_finite() {
        assert!(validate_recovery_rate(0.4).is_ok());
        assert!(validate_recovery_rate(1.0).is_err());
        assert!(validate_recovery_rate(f64::NAN).is_err());
    }

    #[test]
    fn validate_open_unit_and_tail_confidence_enforce_distinct_bounds() {
        assert!(validate_f64_open_unit_interval(0.25, "p").is_ok());
        assert!(validate_f64_open_unit_interval(0.5, "p").is_ok());
        assert!(validate_f64_open_unit_interval(0.0, "p").is_err());
        assert!(validate_f64_open_unit_interval(1.0, "p").is_err());
        assert!(validate_f64_open_unit_interval(f64::NAN, "p").is_err());

        assert!(validate_tail_confidence(0.95, "confidence").is_ok());
        assert!(validate_tail_confidence(0.5, "confidence").is_err());
        assert!(validate_tail_confidence(0.25, "confidence").is_err());
        assert!(validate_tail_confidence(1.0, "confidence").is_err());
        assert!(validate_tail_confidence(f64::INFINITY, "confidence").is_err());
    }

    #[test]
    fn require_finite_helpers_preserve_error_categories() {
        assert_eq!(require_finite_f64(2.5, "x").expect("finite"), 2.5);
        assert!(matches!(
            require_finite_f64(f64::NAN, "x"),
            Err(Error::Validation(_))
        ));

        assert_eq!(require_finite_input(-1.0).expect("finite"), -1.0);
        assert!(matches!(
            require_finite_input(f64::NEG_INFINITY),
            Err(Error::Input(InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::NegInfinity
            }))
        ));

        assert!(validate_f64_slice_finite(&[1.0, -2.0], "series").is_ok());
        assert!(matches!(
            validate_f64_slice_finite(&[1.0, f64::INFINITY], "series"),
            Err(Error::Validation(_))
        ));

        assert!(validate_f64_slice_finite_input(&[1.0, -2.0]).is_ok());
        assert!(matches!(
            validate_f64_slice_finite_input(&[1.0, f64::NAN]),
            Err(Error::Input(InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::NaN
            }))
        ));
    }

    #[test]
    fn validate_sorted_strict_rejects_unsorted() {
        let d1 = crate::dates::Date::from_calendar_date(2024, time::Month::January, 1)
            .expect("valid date");
        let d2 = crate::dates::Date::from_calendar_date(2024, time::Month::February, 1)
            .expect("valid date");
        let d3 = crate::dates::Date::from_calendar_date(2024, time::Month::January, 15)
            .expect("valid date");
        assert!(validate_sorted_strict(&[d1, d2, d3], "dates").is_err());
        assert!(validate_sorted_strict(&[d1, d3, d2], "dates").is_ok());
    }
}
