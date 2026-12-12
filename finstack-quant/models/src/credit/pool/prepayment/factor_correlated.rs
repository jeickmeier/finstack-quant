//! Factor-correlated prepayment model.
//!
//! The simplest stochastic prepayment model where CPR is shocked by a
//! systematic factor. This model is suitable when prepayment risk needs
//! to be correlated with other credit events but detailed rate modeling
//! is not required.
//!
//! # Mathematical Model
//!
//! ```text
//! CPR(Z) = base_cpr × exp(β × Z × σ)
//! ```
//!
//! where:
//! - base_cpr is the deterministic CPR from PSA/CPR curve
//! - β is the factor loading
//! - Z ~ N(0,1) is the systematic factor
//! - σ is the CPR volatility
//!
//! # Calibration
//!
//! Typical parameters for RMBS:
//! - Factor loading (β): 0.3-0.5
//! - CPR volatility (σ): 0.15-0.30

use super::super::{capped_annual_to_monthly, expected_shocked_smm};
use super::traits::StochasticPrepayment;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_cashflows::builder::monthly_to_annual;

/// Factor-correlated prepayment model.
///
/// Shocks a base CPR specification by a systematic factor.
/// Used for simple stochastic prepayment correlation.
#[derive(Debug, Clone)]
pub(crate) struct FactorCorrelatedPrepay {
    /// Base deterministic prepayment specification
    base_spec: PrepaymentModelSpec,
    /// Factor loading (sensitivity to systematic factor)
    factor_loading: f64,
    /// CPR volatility (log-normal shock scale)
    cpr_volatility: f64,
}

impl FactorCorrelatedPrepay {
    /// Create a factor-correlated prepayment model.
    ///
    /// # Arguments
    /// * `base_spec` - Base deterministic prepayment model (PSA, CPR curve, etc.)
    /// * `factor_loading` - Sensitivity to systematic factor (typical: 0.3-0.5)
    /// * `cpr_volatility` - CPR volatility (typical: 0.15-0.30)
    pub(crate) fn new(
        base_spec: PrepaymentModelSpec,
        factor_loading: f64,
        cpr_volatility: f64,
    ) -> finstack_quant_core::Result<Self> {
        base_spec.validate()?;
        Ok(Self {
            base_spec,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            cpr_volatility: cpr_volatility.clamp(0.0, 1.0),
        })
    }

    /// Get the base CPR at a given seasoning.
    fn base_cpr_at_seasoning(&self, seasoning: u32) -> finstack_quant_core::Result<f64> {
        monthly_to_annual(self.base_spec.smm(seasoning)?)
    }
}

impl StochasticPrepayment for FactorCorrelatedPrepay {
    fn conditional_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        _market_rate: f64,
        burnout: f64,
    ) -> finstack_quant_core::Result<f64> {
        let base_cpr = self.base_cpr_at_seasoning(seasoning)?;

        // No prepayment model
        if base_cpr < 1e-10 {
            return Ok(0.0);
        }

        // Apply factor shock: CPR(Z) = base × exp(β × Z × σ)
        let z = factors.first().copied().unwrap_or(0.0);
        let shock = (self.factor_loading * z * self.cpr_volatility).exp();
        capped_annual_to_monthly(base_cpr * shock * burnout)
    }

    fn expected_smm(&self, seasoning: u32) -> finstack_quant_core::Result<f64> {
        let base_cpr = self.base_cpr_at_seasoning(seasoning)?;
        if base_cpr < 1e-10 {
            return Ok(0.0);
        }
        expected_shocked_smm(base_cpr, self.factor_loading * self.cpr_volatility)
    }

    fn factor_loading(&self) -> f64 {
        self.factor_loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_smm_matches_conditional_rate_with_clipping_and_nonlinear_conversion() {
        let model =
            FactorCorrelatedPrepay::new(PrepaymentModelSpec::constant_cpr(0.20), 1.0, 1.0).unwrap();
        let step = 0.0001;
        let integrated: f64 = (0..200_000)
            .map(|i| {
                let z = -10.0 + (f64::from(i) + 0.5) * step;
                let density = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
                model.conditional_smm(30, &[z], 0.05, 1.0).unwrap() * density * step
            })
            .sum();
        assert!((model.expected_smm(30).unwrap() - integrated).abs() < 2e-6);
        assert!(model.expected_smm(30).unwrap() > 0.08);
    }

    #[test]
    fn test_factor_correlated_creation() {
        let base = PrepaymentModelSpec::constant_cpr(0.10);
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        assert!((model.factor_loading() - 0.4).abs() < 1e-10);
        assert!((model.cpr_volatility - 0.20).abs() < 1e-10);
    }

    #[test]
    fn test_conditional_smm_at_zero_factor() {
        let base = PrepaymentModelSpec::constant_cpr(0.10);
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm = model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap();
        let expected_smm = capped_annual_to_monthly(0.10).unwrap();

        assert!(
            (smm - expected_smm).abs() < 1e-6,
            "At Z=0, SMM {} should equal base SMM {}",
            smm,
            expected_smm
        );
    }

    #[test]
    fn test_positive_factor_increases_smm() {
        let base = PrepaymentModelSpec::constant_cpr(0.10);
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm_neg = model.conditional_smm(12, &[-2.0], 0.05, 1.0).unwrap();
        let smm_zero = model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap();
        let smm_pos = model.conditional_smm(12, &[2.0], 0.05, 1.0).unwrap();

        assert!(smm_pos > smm_zero, "Positive factor should increase SMM");
        assert!(smm_neg < smm_zero, "Negative factor should decrease SMM");
    }

    #[test]
    fn test_psa_ramp() {
        let base = PrepaymentModelSpec::psa(1.0);
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        // Early seasoning should have lower CPR
        let smm_early = model.conditional_smm(6, &[0.0], 0.05, 1.0).unwrap();
        let smm_late = model.conditional_smm(36, &[0.0], 0.05, 1.0).unwrap();

        assert!(
            smm_early < smm_late,
            "Later seasoning should have higher SMM"
        );
    }

    #[test]
    fn default_burnout_preserves_the_current_propensity_within_bounds() {
        let model =
            FactorCorrelatedPrepay::new(PrepaymentModelSpec::constant_cpr(0.10), 0.4, 0.2).unwrap();
        assert!(!model.has_burnout());
        assert_eq!(model.update_burnout(0.8, 0.04, 0.01), 0.8);
        assert_eq!(model.update_burnout(-0.2, 0.04, 0.0), 0.0);
        assert_eq!(model.update_burnout(1.2, 0.0, 0.01), 1.0);
    }

    #[test]
    fn test_burnout_reduces_smm() {
        let base = PrepaymentModelSpec::constant_cpr(0.10);
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm_full = model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap();
        let smm_half = model.conditional_smm(12, &[0.0], 0.05, 0.5).unwrap();

        // Burnout should reduce SMM
        assert!(smm_half < smm_full, "Half burnout should give lower SMM");
        // SMM scales with CPR but not linearly due to the 1-(1-CPR)^(1/12) formula
        // Just verify it's roughly in the right range
        assert!(smm_half > 0.0 && smm_half < smm_full);
    }

    #[test]
    fn test_no_prepayment() {
        let base = PrepaymentModelSpec::constant_cpr(0.0);
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm = model.conditional_smm(12, &[2.0], 0.05, 1.0).unwrap();
        assert!(smm.abs() < 1e-10);
    }
}
