//! Recovery01 calculator for StructuredCredit.
//!
//! Computes Recovery01 (recovery rate sensitivity) using finite differences.
//! Recovery01 measures the change in PV for a 1% (100bp) change in recovery rate.

use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Standard recovery rate bump: 1% (0.01)
const RECOVERY_BUMP: f64 = 0.01;

/// Recovery01 calculator for StructuredCredit.
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let instrument =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let as_of = context.as_of;

        use finstack_quant_cashflows::builder::RecoveryModelSpec;

        // Get current recovery spec and create bumped versions; a severity
        // vector by month of default is bumped entry by entry.
        let base = &instrument.credit_model.recovery_spec;
        let bumped = |delta: f64| match base.curve() {
            finstack_quant_cashflows::builder::RecoveryCurve::Constant { rate, lag_months } => {
                RecoveryModelSpec::constant((rate + delta).clamp(0.0, 1.0), *lag_months)
            }
            finstack_quant_cashflows::builder::RecoveryCurve::Vector {
                severity_by_month,
                lag_months,
            } => RecoveryModelSpec::vector(
                severity_by_month
                    .iter()
                    .map(|severity| (severity - delta).clamp(0.0, 1.0))
                    .collect(),
                *lag_months,
            ),
        };
        let recovery_up = bumped(RECOVERY_BUMP)?;
        let recovery_down = bumped(-RECOVERY_BUMP)?;

        let achieved_bump = effective_recovery(&recovery_up, &instrument.credit_model.default_spec)
            - effective_recovery(&recovery_down, &instrument.credit_model.default_spec);

        let mut inst_up = instrument.clone();
        inst_up.credit_model.recovery_spec = recovery_up;
        let pv_up = super::super::reprice_in_scope(context, &inst_up, as_of)?;

        let mut inst_down = instrument;
        inst_down.credit_model.recovery_spec = recovery_down;
        let pv_down = super::super::reprice_in_scope(context, &inst_down, as_of)?;

        // RECOVERY01 = slope × 1% — dollars per 1% (0.01) recovery move,
        // matching the documented convention AND the CDS-side Recovery01
        // producers (`slope * RECOVERY_BUMP`); the former per-unit figure was
        // 100× larger, giving the same MetricId two units across producers
        // (prior fix). Model-parameter attribution consumes this `$ per 1%`
        // convention.
        let recovery01 = if achieved_bump > 0.0 {
            (pv_up - pv_down) / achieved_bump * 0.01
        } else {
            return Err(finstack_quant_core::Error::Validation(
                "Recovery01 has no representable positive bump width".into(),
            ));
        };

        Ok(recovery01)
    }
}

/// Recovery rate a bumped spec actually applies: the flat `rate`, or one
/// minus the default-mass-weighted severity vector average when a monthly
/// severity vector is configured. Falls back to equal weighting only when the
/// default spec yields zero weight across the severity horizon.
fn effective_recovery(
    spec: &finstack_quant_cashflows::builder::RecoveryModelSpec,
    default_spec: &finstack_quant_cashflows::builder::DefaultModelSpec,
) -> f64 {
    match spec.curve() {
        finstack_quant_cashflows::builder::RecoveryCurve::Vector {
            severity_by_month: severities,
            ..
        } => {
            if severities.is_empty() {
                return 0.0;
            }
            let mut weighted_sev = 0.0_f64;
            let mut total_weight = 0.0_f64;
            let mut survival = 1.0_f64;
            for (idx, &severity) in severities.iter().enumerate() {
                let month = u32::try_from(idx + 1).unwrap_or(u32::MAX);
                let hazard = default_spec.mdr(month, None).unwrap_or(0.0).max(0.0);
                let weight = survival * hazard;
                weighted_sev += weight * severity;
                total_weight += weight;
                survival *= (1.0 - hazard).max(0.0);
            }
            if total_weight > 0.0 {
                1.0 - weighted_sev / total_weight
            } else {
                1.0 - severities.iter().sum::<f64>() / severities.len() as f64
            }
        }
        finstack_quant_cashflows::builder::RecoveryCurve::Constant { rate, .. } => *rate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::builder::{DefaultModelSpec, RecoveryModelSpec};

    #[test]
    fn effective_recovery_weights_severity_vector_by_default_mass() {
        let spec = RecoveryModelSpec::vector(vec![0.2, 0.8], 0).expect("vector recovery");
        let default_spec = DefaultModelSpec::constant_cdr(0.50).expect("cdr");
        let actual = effective_recovery(&spec, &default_spec);
        // Independent 58-digit Python Decimal: 1 - (w1*0.2 + w2*0.8)/(w1+w2)
        // for mdr = 1 - 0.5^(1/12). Unweighted mean would be 0.5.
        assert!(
            (actual - 0.508_661_931_528_002_6).abs() < 1e-12,
            "actual={actual}"
        );
        assert!((actual - 0.5).abs() > 0.008);
    }
}
