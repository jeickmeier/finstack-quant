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
}

impl StochasticPrepayment for FactorCorrelatedPrepay {
    fn conditional_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        _market_rate: f64,
        burnout: f64,
    ) -> finstack_quant_core::Result<f64> {
        let monthly = self.base_spec.smm(seasoning)?;
        let z = factors.first().copied().unwrap_or(0.0);
        let log_shock = self.factor_loading * z * self.cpr_volatility;
        // Only literal unit burnout preserves the original monthly schedule.
        if monthly == 0.0 || (log_shock == 0.0 && burnout.to_bits() == 1.0_f64.to_bits()) {
            return Ok(monthly);
        }
        capped_annual_to_monthly(monthly_to_annual(monthly)? * log_shock.exp() * burnout)
    }

    fn expected_smm(&self, seasoning: u32) -> finstack_quant_core::Result<f64> {
        let monthly = self.base_spec.smm(seasoning)?;
        let volatility = self.factor_loading * self.cpr_volatility;
        if monthly == 0.0 || volatility == 0.0 {
            return Ok(monthly);
        }
        expected_shocked_smm(monthly_to_annual(monthly)?, volatility)
    }

    fn factor_loading(&self) -> f64 {
        self.factor_loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_loading_preserves_small_positive_prepayments() {
        let base = PrepaymentModelSpec::constant_cpr(5e-11).expect("valid model");
        let monthly = 4.166666666762153e-12;
        assert_eq!(base.smm(1).unwrap(), monthly);
        let model = FactorCorrelatedPrepay::new(base, 0.0, 0.4).unwrap();
        assert_eq!(
            model.conditional_smm(1, &[-3.0], 0.05, 1.0).unwrap(),
            monthly
        );
        assert_eq!(model.expected_smm(1).unwrap(), monthly);
    }

    #[test]
    fn expected_smm_matches_conditional_rate_with_clipping_and_nonlinear_conversion() {
        let model = FactorCorrelatedPrepay::new(
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model"),
            1.0,
            1.0,
        )
        .unwrap();
        // Offline 128-point Gauss-Legendre integral after removing the
        // annual-cap cusp by z = log(5) - u^12, plus the Gaussian upper tail.
        for (z, expected) in [
            (-2.0, 0.002284063929605535),
            (0.0, 0.018423470126248325),
            (2.0, 1.0),
        ] {
            assert!((model.conditional_smm(30, &[z], 0.05, 1.0).unwrap() - expected).abs() < 1e-14);
        }
        let integrated = 0.08176149769301932;
        assert!((model.expected_smm(30).unwrap() - integrated).abs() < 2e-6);
        assert!(model.expected_smm(30).unwrap() > 0.08);
    }

    #[test]
    fn test_factor_correlated_creation() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        assert!((model.factor_loading() - 0.4).abs() < 1e-10);
        assert!((model.cpr_volatility - 0.20).abs() < 1e-10);
    }

    #[test]
    fn test_conditional_smm_at_zero_factor() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm = model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap();
        let expected_smm = 0.008741610954696706;

        assert!(
            (smm - expected_smm).abs() < 1e-6,
            "At Z=0, SMM {} should equal base SMM {}",
            smm,
            expected_smm
        );
    }

    #[test]
    fn test_positive_factor_increases_smm() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm_neg = model.conditional_smm(12, &[-2.0], 0.05, 1.0).unwrap();
        let smm_zero = model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap();
        let smm_pos = model.conditional_smm(12, &[2.0], 0.05, 1.0).unwrap();

        assert!(smm_pos > smm_zero, "Positive factor should increase SMM");
        assert!(smm_neg < smm_zero, "Negative factor should decrease SMM");
    }

    #[test]
    fn test_psa_ramp() {
        let base = PrepaymentModelSpec::psa(1.0).expect("valid model");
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
        let model = FactorCorrelatedPrepay::new(
            PrepaymentModelSpec::constant_cpr(0.10).expect("valid model"),
            0.4,
            0.2,
        )
        .unwrap();
        assert!(!model.has_burnout());
        assert_eq!(model.update_burnout(0.8, 0.04, 0.01), 0.8);
        assert_eq!(model.update_burnout(-0.2, 0.04, 0.0), 0.0);
        assert_eq!(model.update_burnout(1.2, 0.0, 0.01), 1.0);
    }

    #[test]
    fn test_burnout_reduces_smm() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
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
        let base = PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.4, 0.20).unwrap();

        let smm = model.conditional_smm(12, &[2.0], 0.05, 1.0).unwrap();
        assert!(smm.abs() < 1e-10);
    }
}
