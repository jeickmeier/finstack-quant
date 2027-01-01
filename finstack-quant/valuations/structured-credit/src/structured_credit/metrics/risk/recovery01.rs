//! Recovery01 calculator for StructuredCredit.
//!
//! Computes Recovery01 (recovery rate sensitivity) using finite differences.
//! Recovery01 measures the change in PV for a 1% (0.01) absolute move in
//! recovery rate (equivalently −0.01 in loss severity).
//!
//! Severity vectors are shifted by a common admissible amplitude across all
//! entries (two-sided when both sides fit in `[0, 1]`, or one full admissible
//! side against base when the opposite side crosses a bound), never entrywise
//! clamped or normalized by unweighted averages (Record 21 item 5).

use super::default01::shift_unit_interval_scalar;
use finstack_quant_cashflows::builder::{RecoveryCurve, RecoveryModelSpec};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Standard recovery rate bump: 1% (0.01).
const RECOVERY_BUMP: f64 = 0.01;

/// Build up/down recovery specs and the exact common recovery-rate width.
///
/// An upward recovery shock (`+step` recovery) reduces every severity entry by
/// `step`; a downward recovery shock (`-step` recovery) raises every severity
/// entry by `step`. Both sides are used when every coordinate stays in `[0, 1]`;
/// otherwise one full admissible side is differenced against the unbumped base.
pub(crate) fn bumped_recovery_specs(
    base: &RecoveryModelSpec,
    step: f64,
) -> Result<(RecoveryModelSpec, RecoveryModelSpec, f64)> {
    let (up, down, achieved) = match base.curve() {
        RecoveryCurve::Constant { rate, lag_months } => {
            let (rate_up, rate_down, width) =
                shift_unit_interval_scalar(*rate, step, "Recovery01 constant")?;
            (
                RecoveryModelSpec::constant(rate_up, *lag_months)?,
                RecoveryModelSpec::constant(rate_down, *lag_months)?,
                width,
            )
        }
        RecoveryCurve::Vector {
            severity_by_month,
            lag_months,
        } => {
            if severity_by_month.is_empty() || !step.is_finite() || step <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Recovery01 vector requires non-empty severity_by_month and positive step"
                        .into(),
                ));
            }
            // +recovery = -severity; -recovery = +severity.
            let can_up_recovery = severity_by_month
                .iter()
                .all(|&sev| sev.is_finite() && sev - step >= 0.0);
            let can_down_recovery = severity_by_month
                .iter()
                .all(|&sev| sev.is_finite() && sev + step <= 1.0);
            let (sev_up_rec, sev_down_rec, width) = match (can_up_recovery, can_down_recovery) {
                (true, true) => (
                    severity_by_month.iter().map(|&s| s - step).collect(),
                    severity_by_month.iter().map(|&s| s + step).collect(),
                    2.0 * step,
                ),
                (true, false) => (
                    severity_by_month.iter().map(|&s| s - step).collect(),
                    severity_by_month.clone(),
                    step,
                ),
                (false, true) => (
                    severity_by_month.clone(),
                    severity_by_month.iter().map(|&s| s + step).collect(),
                    step,
                ),
                (false, false) => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Recovery01 vector has no common admissible bump of width {step} within [0, 1]"
                    )));
                }
            };
            (
                RecoveryModelSpec::vector(sev_up_rec, *lag_months)?,
                RecoveryModelSpec::vector(sev_down_rec, *lag_months)?,
                width,
            )
        }
    };
    if !achieved.is_finite() || achieved <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Recovery01 has no representable positive bump width".into(),
        ));
    }
    Ok((up, down, achieved))
}

/// Recovery01 calculator for StructuredCredit.
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let instrument =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let as_of = context.as_of;

        let (recovery_up, recovery_down, achieved_bump) =
            bumped_recovery_specs(&instrument.credit_model.recovery_spec, RECOVERY_BUMP)?;

        let mut inst_up = instrument.clone();
        inst_up.credit_model.recovery_spec = recovery_up;
        let pv_up = super::super::reprice_in_scope(context, &inst_up, as_of)?;

        let mut inst_down = instrument;
        inst_down.credit_model.recovery_spec = recovery_down;
        let pv_down = super::super::reprice_in_scope(context, &inst_down, as_of)?;

        let recovery01 = (pv_up - pv_down) / achieved_bump * 0.01;
        Ok(recovery01)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Record 21 Independent Check #3:
    /// Recovery entries `[0.0, 0.60]` (severities `[1.0, 0.40]`) with
    /// discounted defaulted exposures `[10, 72]` give `0.82` per percentage
    /// point under a common full upward move (not entrywise clamping `1.0267`).
    #[test]
    fn recovery_vector_uses_common_full_admissible_move() {
        let base = RecoveryModelSpec::vector(vec![1.0, 0.40], 0).expect("vector recovery");
        let (up, down, width) = bumped_recovery_specs(&base, 0.01).expect("bumped");
        assert!((width - 0.01).abs() < 1e-15, "width={width}");
        let exposures = [10.0, 72.0];
        let pv = |spec: &RecoveryModelSpec| -> f64 {
            let RecoveryCurve::Vector {
                severity_by_month, ..
            } = spec.curve()
            else {
                panic!("vector");
            };
            exposures
                .iter()
                .zip(severity_by_month)
                .map(|(&exp, &sev)| exp * (1.0 - sev))
                .sum()
        };
        let rec01 = (pv(&up) - pv(&down)) / width * 0.01;
        assert!((rec01 - 0.82).abs() < 1e-12, "rec01={rec01}");
    }
}
