//! Signed log-CPR shocks on cashflow prepayment curves.
use super::super::expected_shocked_smm;
use super::super::{MonthlyControls, MonthlyEstimate};
use super::traits::StochasticPrepayment;
use finstack_quant_cashflows::builder::{PrepaymentCurve, PrepaymentModelSpec};
use finstack_quant_core::{Error, Result};

#[derive(Debug, Clone)]
pub(crate) struct FactorCorrelatedPrepay {
    base_spec: PrepaymentModelSpec,
    log_loading: f64,
}
impl FactorCorrelatedPrepay {
    pub(crate) fn new(base_spec: PrepaymentModelSpec, log_loading: f64) -> Result<Self> {
        base_spec.validate()?;
        if matches!(base_spec.curve(), PrepaymentCurve::Abs { .. }) {
            return Err(Error::Validation(
                "ABS loan-count speeds cannot be shocked as annual CPR".into(),
            ));
        }
        finstack_quant_core::validation::validate_f64_finite(log_loading, "log_loading")?;
        Ok(Self {
            base_spec,
            log_loading,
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
    ) -> Result<f64> {
        if burnout.to_bits() != 1.0_f64.to_bits() {
            return Err(Error::Validation(
                "factor prepayment has no burnout state".into(),
            ));
        }
        let [z] = factors else {
            return Err(Error::Validation("one prepayment factor required".into()));
        };
        finstack_quant_core::validation::validate_f64_finite(*z, "prepayment factor")?;
        if self.log_loading == 0.0 || *z == 0.0 {
            return self.base_spec.smm(seasoning);
        }
        super::shocked_smm(
            self.base_spec.annual_cpr(seasoning)?,
            self.log_loading,
            factors,
        )
    }
    fn expected_smm(
        &self,
        seasoning: u32,
        controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        if self.log_loading == 0.0 {
            return Ok(MonthlyEstimate::exact(self.base_spec.smm(seasoning)?));
        }
        expected_shocked_smm(
            self.base_spec.annual_cpr(seasoning)?,
            self.log_loading,
            controls,
        )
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
        let model = FactorCorrelatedPrepay::new(base, 0.0).unwrap();
        assert_eq!(
            model.conditional_smm(1, &[-3.0], 0.05, 1.0).unwrap(),
            monthly
        );
        assert_eq!(
            model
                .expected_smm(1, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate,
            monthly
        );
    }

    #[test]
    fn expected_smm_matches_conditional_rate_with_clipping_and_nonlinear_conversion() {
        let model = FactorCorrelatedPrepay::new(
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model"),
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
        assert!(
            (model
                .expected_smm(30, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate
                - integrated)
                .abs()
                < 2e-6
        );
        assert!(
            model
                .expected_smm(30, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate
                > 0.08
        );
    }

    #[test]
    fn test_factor_correlated_creation() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.08).unwrap();

        assert_eq!(model.log_loading, 0.08);
    }

    #[test]
    fn test_conditional_smm_at_zero_factor() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.08).unwrap();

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
        let model = FactorCorrelatedPrepay::new(base, 0.08).unwrap();

        let smm_neg = model.conditional_smm(12, &[-2.0], 0.05, 1.0).unwrap();
        let smm_zero = model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap();
        let smm_pos = model.conditional_smm(12, &[2.0], 0.05, 1.0).unwrap();

        assert!(smm_pos > smm_zero, "Positive factor should increase SMM");
        assert!(smm_neg < smm_zero, "Negative factor should decrease SMM");
    }

    #[test]
    fn test_psa_ramp() {
        let base = PrepaymentModelSpec::psa(1.0).expect("valid model");
        let model = FactorCorrelatedPrepay::new(base, 0.08).unwrap();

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
            0.08,
        )
        .unwrap();
        assert!(!model.has_burnout());
        assert_eq!(model.update_burnout(0.8, 0.04, 0.01).unwrap(), 0.8);
        assert!(model.update_burnout(-0.2, 0.04, 0.0).is_err());
        assert!(model.update_burnout(1.2, 0.0, 0.01).is_err());
    }

    #[test]
    fn factor_only_requires_one_finite_factor_and_no_burnout() {
        let base = PrepaymentModelSpec::constant_cpr(0.10).unwrap();
        let model = FactorCorrelatedPrepay::new(base, 0.08).unwrap();
        assert!(model.conditional_smm(12, &[0.0], 0.05, 0.5).is_err());
        assert!(model.conditional_smm(12, &[], 0.05, 1.0).is_err());
        assert!(model.conditional_smm(12, &[f64::NAN], 0.05, 1.0).is_err());
    }
}
