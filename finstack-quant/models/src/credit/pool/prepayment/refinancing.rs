//! Explicit refinancing response and monthly prepayment propensity.
use super::super::expected_shocked_smm;
use super::super::{MonthlyControls, MonthlyEstimate};
use super::traits::StochasticPrepayment;
use finstack_quant_cashflows::builder::PSA_RAMP_MONTHS;
use finstack_quant_core::{Error, Result, validation};

#[derive(Debug, Clone)]
pub(crate) struct RefinancingBurnout {
    base_cpr: f64,
    refi_sensitivity: f64,
    pool_coupon: f64,
    burnout_rate: f64,
    log_loading: f64,
    refi_slope: f64,
}
impl RefinancingBurnout {
    pub(crate) fn new(
        base_cpr: f64,
        refi_sensitivity: f64,
        pool_coupon: f64,
        burnout_rate: f64,
        log_loading: f64,
        refi_slope: f64,
    ) -> Self {
        Self {
            base_cpr,
            refi_sensitivity,
            pool_coupon,
            burnout_rate,
            log_loading,
            refi_slope,
        }
    }
    /// Calculate the refinancing incentive multiplier.
    ///
    /// Uses arctangent function for smooth, bounded response:
    /// ```text
    /// refi_mult = 1 + γ × arctan(λ × incentive) / (π/2)
    /// ```
    fn refi_multiplier(&self, market_rate: f64) -> f64 {
        if self.refi_slope == 0.0 || self.refi_sensitivity == 0.0 {
            return 1.0;
        }
        let incentive = self.pool_coupon - market_rate;
        let argument = if incentive.is_finite() {
            self.refi_slope * incentive
        } else {
            // Opposite-signed rates can overflow their difference even when
            // the scaled incentive lies inside the arctangent transition.
            self.refi_slope * self.pool_coupon - self.refi_slope * market_rate
        };
        let atan_term = argument.atan();
        let normalized = atan_term / (std::f64::consts::PI / 2.0);
        self.refi_sensitivity.mul_add(normalized, 1.0).max(0.0)
    }

    fn conditional_base(&self, seasoning: u32, market_rate: f64, burnout: f64) -> Result<f64> {
        validation::validate_f64_finite(market_rate, "market_rate")?;
        validation::validate_f64_unit_interval(burnout, "burnout")?;
        if seasoning == 0 {
            return Err(Error::Validation(
                "prepayment month must be positive".into(),
            ));
        }
        let refi_mult = self.refi_multiplier(market_rate);
        let season_mult = self.seasoning_multiplier(seasoning);

        let base_conditional_cpr = self.base_cpr * refi_mult * season_mult * burnout;

        if base_conditional_cpr == 0.0 && self.base_cpr > 0.0 && refi_mult > 0.0 && burnout > 0.0 {
            return Err(Error::Computation(
                "positive refinancing base lost to rounding".into(),
            ));
        }
        Ok(base_conditional_cpr)
    }

    /// Calculate the seasoning ramp multiplier.
    fn seasoning_multiplier(&self, seasoning: u32) -> f64 {
        if seasoning >= PSA_RAMP_MONTHS {
            1.0
        } else {
            seasoning as f64 / PSA_RAMP_MONTHS as f64
        }
    }
}

impl StochasticPrepayment for RefinancingBurnout {
    fn conditional_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        market_rate: f64,
        burnout: f64,
    ) -> finstack_quant_core::Result<f64> {
        let base_conditional_cpr = self.conditional_base(seasoning, market_rate, burnout)?;
        super::shocked_smm(base_conditional_cpr, self.log_loading, factors)
    }

    fn expected_smm(
        &self,
        seasoning: u32,
        controls: Option<MonthlyControls>,
    ) -> finstack_quant_core::Result<MonthlyEstimate> {
        self.expected_refinancing_smm(seasoning, self.pool_coupon, 1.0, controls)
    }

    fn expected_refinancing_smm(
        &self,
        seasoning: u32,
        market_rate: f64,
        burnout: f64,
        controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        let base = self.conditional_base(seasoning, market_rate, burnout)?;
        let estimate = expected_shocked_smm(base, self.log_loading, controls)?;
        if base > 0.0 && estimate.rate == 0.0 {
            return Err(Error::Computation(
                "positive refinancing baseline lost to rounding".into(),
            ));
        }
        Ok(estimate)
    }

    fn has_burnout(&self) -> bool {
        self.burnout_rate > 0.0
    }

    fn update_burnout(
        &self,
        current_burnout: f64,
        realized_smm: f64,
        expected_smm: f64,
    ) -> Result<f64> {
        validation::validate_f64_unit_interval(current_burnout, "current_burnout")?;
        validation::validate_f64_unit_interval(realized_smm, "realized_smm")?;
        validation::validate_f64_unit_interval(expected_smm, "expected_smm")?;
        let delta = self.burnout_rate;
        if delta == 0.0 || current_burnout == 0.0 || (realized_smm == 0.0 && expected_smm == 0.0) {
            return Ok(current_burnout);
        }
        if expected_smm == 0.0 {
            return Err(Error::Validation(
                "positive SMM with zero burnout baseline".into(),
            ));
        }
        // Cross-multiply before comparison. Tiny baselines can overflow m/e
        // even when both the feedback and the updated propensity are regular.
        use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
        let one = rational(1.0)?;
        let d = rational(delta)?;
        let e = rational(expected_smm)?;
        let numerator = (&one + &d) * &e - d * rational(realized_smm)?;
        if numerator <= rational(0.0)? {
            return Ok(0.0);
        }
        let scaled = rational(current_burnout)? * numerator;
        if scaled >= e {
            return Ok(1.0);
        }
        rational_to_f64(&(scaled / e))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn expected_smm_integrates_the_monthly_rate_used_for_burnout() {
        let model = RefinancingBurnout::new(0.20, 0.0, 0.05, 0.10, 1.0, 20.0);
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
        assert!(model.has_burnout());
    }

    /// Refi incentive moves SMM in the right direction: above-market coupons
    /// prepay faster; below-market coupons prepay slower.
    #[test]
    fn refi_incentive_moves_prepayment_speed_in_the_right_direction() {
        let pool_coupon = 0.06_f64;
        let model = RefinancingBurnout::new(0.06, 2.0, pool_coupon, 0.0, 0.08, 20.0);

        // No incentive: coupon exactly at market.
        let at_market = model.refi_multiplier(pool_coupon);
        // In the money: market rates 200bp BELOW the pool coupon.
        let in_the_money = model.refi_multiplier(0.04);
        // Out of the money: market rates 200bp ABOVE the pool coupon.
        let out_of_the_money = model.refi_multiplier(0.08);

        assert!(
            (at_market - 1.0).abs() < 1e-12,
            "at market the refi multiplier must be exactly 1, got {at_market}"
        );
        assert!(
            (in_the_money - 1.4844757663633736).abs() < 1e-12,
            "a pool 200bp in the money must prepay faster: \
             multiplier {in_the_money} vs {at_market} at market"
        );
        assert!(
            (out_of_the_money - 0.5155242336366264).abs() < 1e-12,
            "a pool 200bp OUT OF THE MONEY must prepay materially slower: \
             multiplier {out_of_the_money} vs {at_market} at market"
        );
        assert!(
            in_the_money > out_of_the_money,
            "refi response must be monotone in the incentive"
        );
    }

    use super::*;

    #[test]
    fn test_refinancing_burnout_creation() {
        let model = RefinancingBurnout::new(0.06, 2.0, 0.045, 0.10, 0.08, 20.0);

        assert!((model.base_cpr - 0.06).abs() < 1e-10);
        assert!((model.refi_sensitivity - 2.0).abs() < 1e-10);
        assert!((model.burnout_rate - 0.10).abs() < 1e-10);
        assert!(model.has_burnout());
    }

    #[test]
    fn test_refi_incentive_increases_prepay() {
        let model = RefinancingBurnout::new(0.06, 2.0, 0.045, 0.10, 0.08, 20.0);

        // When market rate is below pool coupon (refi incentive)
        let smm_low_rate = model.conditional_smm(36, &[0.0], 0.03, 1.0).unwrap();
        let smm_at_coupon = model.conditional_smm(36, &[0.0], 0.045, 1.0).unwrap();
        let smm_high_rate = model.conditional_smm(36, &[0.0], 0.06, 1.0).unwrap();

        assert!(
            (smm_low_rate - 0.007128414719799095).abs() < 1e-14
                && (smm_at_coupon - 0.005143012831822945).abs() < 1e-14,
            "Low rate should increase prepay"
        );
        assert!(
            (smm_high_rate - 0.0032002610176731063).abs() < 1e-14,
            "High rate should decrease prepay"
        );
    }

    #[test]
    fn test_seasoning_ramp() {
        let model = RefinancingBurnout::new(0.06, 0.0, 0.045, 0.0, 0.08, 20.0);

        let smm_early = model.conditional_smm(6, &[0.0], 0.045, 1.0).unwrap();
        let smm_late = model.conditional_smm(36, &[0.0], 0.045, 1.0).unwrap();

        assert!((smm_early - 0.001005542539127662).abs() < 1e-14);
        assert!((smm_late - 0.005143012831822945).abs() < 1e-14);
    }

    #[test]
    fn test_burnout_update() {
        let model = RefinancingBurnout::new(0.06, 2.0, 0.045, 0.10, 0.08, 20.0);

        // When realized prepayments exceed expected
        let new_burnout = model.update_burnout(1.0, 0.02, 0.01).unwrap();
        assert!(
            new_burnout < 1.0,
            "Burnout should decrease when prepay is high"
        );

        // When realized prepayments are below expected, burnout factor increases
        // (pool rejuvenation: surviving borrowers are less rate-sensitive)
        let new_burnout2 = model.update_burnout(0.8, 0.005, 0.01).unwrap();
        // ratio = 0.5, burnout_change = 0.10 * (0.5 - 1) = -0.05
        // new_burnout = 0.8 * (1 - (-0.05)) = 0.84
        assert!(
            new_burnout2 > 0.8,
            "Burnout should increase (rejuvenate) when prepay is below expected, got {}",
            new_burnout2
        );
        assert!(
            (new_burnout2 - 0.84).abs() < 1e-10,
            "Expected burnout of 0.84, got {}",
            new_burnout2
        );
    }

    #[test]
    fn test_factor_shock() {
        let model = RefinancingBurnout::new(0.06, 0.0, 0.045, 0.0, 0.08, 20.0);

        let smm_neg = model.conditional_smm(36, &[-2.0], 0.045, 1.0).unwrap();
        let smm_zero = model.conditional_smm(36, &[0.0], 0.045, 1.0).unwrap();
        let smm_pos = model.conditional_smm(36, &[2.0], 0.045, 1.0).unwrap();

        assert!(smm_pos > smm_zero);
        assert!(smm_neg < smm_zero);
    }

    #[test]
    fn supplied_refinancing_state_and_feedback_are_scale_aware() {
        let model = RefinancingBurnout::new(0.20, 0.5, 0.05, f64::from_bits(2), 0.0, 20.0);
        // At the coupon, full ramp and half propensity give 10% CPR.
        // Independent 85-digit Decimal survival-root complement.
        let expected = model.expected_refinancing_smm(30, 0.05, 0.5, None).unwrap();
        assert!((expected.rate - 0.008741610954696706).abs() < 1e-16);
        assert_eq!(expected.evaluations, 0);
        // delta is two least subnormals, e is one. delta*m/e = 1/2
        // even though the unscaled m/e cannot fit in a double.
        assert_eq!(
            model.update_burnout(1.0, 0.25, f64::from_bits(1)).unwrap(),
            0.5
        );
        assert!(model.update_burnout(1.0, 0.25, 0.0).is_err());
    }
}
