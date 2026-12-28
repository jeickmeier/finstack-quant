//! Shared numeric evaluation, ratio validity, headroom, and springing trigger helpers.

use super::types::{BoundKind, CovenantSpec, CovenantType, ThresholdTest};
use super::value::{
    ComparisonRounding, CovenantOutcome, CovenantValue, HeadroomOverflow, IndeterminatePolicy,
    IndeterminateReason, ThresholdSource, normalize_f64_zero,
};
use finstack_quant_core::{Error, Result};

pub(crate) struct SpecEvaluation {
    pub(crate) outcome: CovenantOutcome,
    pub(crate) actual_value: Option<CovenantValue>,
    pub(crate) threshold: Option<CovenantValue>,
    pub(crate) threshold_source: Option<ThresholdSource>,
    pub(crate) headroom: Option<f64>,
    pub(crate) headroom_raw: Option<CovenantValue>,
    pub(crate) headroom_overflow: Option<HeadroomOverflow>,
    pub(crate) indeterminate_reason: Option<IndeterminateReason>,
    pub(crate) detail: Option<String>,
}

/// Separate absolute and relative headroom with explicit overflow classification.
///
/// Signed absolute distance is `threshold - value` for `AtMost` and
/// `value - threshold` for `AtLeast`, in the metric's own units and precision.
/// Relative headroom divides that distance by `|threshold|` in binary64 and is
/// `None` when `threshold == 0`.
pub(crate) fn headroom_for(
    bound: Option<BoundKind>,
    value: CovenantValue,
    threshold: CovenantValue,
) -> Result<(Option<f64>, Option<CovenantValue>, Option<HeadroomOverflow>)> {
    let Some(bound) = bound else {
        return Ok((None, None, None));
    };
    let diff = match bound {
        BoundKind::AtMost => threshold.checked_sub_same_domain(&value)?,
        BoundKind::AtLeast => value.checked_sub_same_domain(&threshold)?,
    };
    let Some(diff) = diff else {
        return Ok((None, None, Some(HeadroomOverflow::AbsoluteAndRelative)));
    };
    if threshold.is_zero() {
        return Ok((None, Some(diff), None));
    }
    let diff_f64 = diff.to_f64_checked()?;
    let thr_abs = threshold.to_f64_checked()?.abs();
    let rel = diff_f64 / thr_abs;
    if rel.is_finite() {
        Ok((Some(normalize_f64_zero(rel)), Some(diff), None))
    } else {
        Ok((None, Some(diff), Some(HeadroomOverflow::RelativeOnly)))
    }
}

/// Whether an inclusive springing trigger condition is met.
pub(crate) fn springing_condition_met(value: CovenantValue, test: ThresholdTest) -> Result<bool> {
    value.validate()?;
    let ordering = value.compare_same_domain(&test.value())?;
    Ok(match test {
        ThresholdTest::Maximum(_) => ordering.is_le(),
        ThresholdTest::Minimum(_) => ordering.is_ge(),
    })
}

/// Validate that a read metric value is finite.
pub(crate) fn validate_metric(name: &str, value: CovenantValue) -> Result<()> {
    value
        .validate()
        .map_err(|_| Error::Validation(format!("metric '{name}' must be finite")))
}

/// Check built-in ratio domain validity without sentinel NaN smuggling.
pub(crate) fn check_ratio_validity(
    covenant_type: &CovenantType,
    value: CovenantValue,
    denominator: Option<CovenantValue>,
) -> Option<IndeterminateReason> {
    let non_pos_denom = denominator.is_some_and(|d| !d.is_positive());
    let neg_gross = covenant_type.is_gross_leverage() && value.is_negative();
    match (neg_gross, non_pos_denom) {
        (true, true) => Some(IndeterminateReason::NegativeGrossLeverageAndNonPositiveDenominator),
        (true, false) => Some(IndeterminateReason::NegativeGrossLeverage),
        (false, true) => Some(IndeterminateReason::NonPositiveDenominator),
        (false, false) => None,
    }
}

/// Return whether `value` complies with `threshold` under `bound` (inclusive).
pub(crate) fn satisfies_bound(
    bound: BoundKind,
    value: CovenantValue,
    threshold: CovenantValue,
) -> Result<bool> {
    let ordering = value.compare_same_domain(&threshold)?;
    Ok(match bound {
        BoundKind::AtMost => ordering.is_le(),
        BoundKind::AtLeast => ordering.is_ge(),
    })
}

/// Apply optional comparison rounding to a value/threshold pair, normalizing zeros when unrounded.
pub(crate) fn apply_comparison_rounding(
    value: CovenantValue,
    threshold: CovenantValue,
    rounding: Option<ComparisonRounding>,
) -> Result<(CovenantValue, CovenantValue)> {
    match rounding {
        Some(rounding) => Ok((rounding.apply(value)?, rounding.apply(threshold)?)),
        None => Ok((value.normalize_zero(), threshold.normalize_zero())),
    }
}

/// Evaluate a numeric covenant observation against its resolved threshold.
pub(crate) fn evaluate_numeric(
    spec: &CovenantSpec,
    raw_value: CovenantValue,
    denominator: Option<CovenantValue>,
    threshold: CovenantValue,
    threshold_source: ThresholdSource,
) -> Result<SpecEvaluation> {
    let cov_type = &spec.covenant.covenant_type;
    let bound = cov_type.bound_kind().ok_or_else(|| {
        Error::Validation(format!("covenant '{}' is not numeric", spec.covenant.label))
    })?;
    if !raw_value.same_domain(&threshold) {
        return Err(Error::Validation(format!(
            "covenant '{}' observation domain/currency does not match threshold",
            spec.covenant.label
        )));
    }
    if let Some(reason) = check_ratio_validity(cov_type, raw_value, denominator) {
        let (outcome, detail) = match spec.covenant.indeterminate_policy {
            IndeterminatePolicy::Indeterminate => (
                CovenantOutcome::Indeterminate,
                format!("Indeterminate ratio ({reason:?})"),
            ),
            IndeterminatePolicy::ContractualBreach => (
                CovenantOutcome::Breached,
                format!(
                    "Indeterminate ratio ({reason:?}); treated as breach by agreement election"
                ),
            ),
        };
        return Ok(SpecEvaluation {
            outcome,
            actual_value: None,
            threshold: Some(threshold),
            threshold_source: Some(threshold_source),
            headroom: None,
            headroom_raw: None,
            headroom_overflow: None,
            indeterminate_reason: Some(reason),
            detail: Some(detail),
        });
    }

    let (cmp_value, cmp_threshold) =
        apply_comparison_rounding(raw_value, threshold, spec.covenant.comparison_rounding)?;
    let passed = satisfies_bound(bound, cmp_value, cmp_threshold)?;
    let (headroom, headroom_raw, headroom_overflow) =
        headroom_for(Some(bound), cmp_value, cmp_threshold)?;
    let detail = match headroom_overflow {
        Some(HeadroomOverflow::AbsoluteAndRelative) => {
            Some("Headroom arithmetic overflowed".to_string())
        }
        Some(HeadroomOverflow::RelativeOnly) => {
            Some("Relative headroom overflowed; absolute headroom retained".to_string())
        }
        None => None,
    };

    Ok(SpecEvaluation {
        outcome: if passed {
            CovenantOutcome::Passed
        } else {
            CovenantOutcome::Breached
        },
        actual_value: Some(raw_value.normalize_zero()),
        threshold: Some(threshold.normalize_zero()),
        threshold_source: Some(threshold_source),
        headroom,
        headroom_raw,
        headroom_overflow,
        indeterminate_reason: None,
        detail,
    })
}
