//! Explicitly capped monthly default rates with signed log loading.
use super::super::{MonthlyControls, MonthlyEstimate};
use super::traits::{StochasticDefault, factor};
use finstack_quant_cashflows::builder::DefaultModelSpec;
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::{Error, Result, validation};

#[derive(Debug, Clone)]
pub(crate) struct FactorCorrelatedDefault {
    base_spec: DefaultModelSpec,
    log_loading: f64,
    monthly_cap: f64,
}

impl FactorCorrelatedDefault {
    pub(crate) fn new(
        base_spec: DefaultModelSpec,
        log_loading: f64,
        monthly_cap: f64,
    ) -> Result<Self> {
        if base_spec.is_target() {
            return Err(Error::Validation(
                "factor-correlated defaults require conditional CDR inputs".into(),
            ));
        }
        validation::validate_f64_finite(log_loading, "log_loading")?;
        validation::validate_f64_unit_interval(monthly_cap, "monthly_cap")?;
        Ok(Self {
            base_spec,
            log_loading,
            monthly_cap,
        })
    }
}

impl StochasticDefault for FactorCorrelatedDefault {
    fn conditional_mdr(&self, seasoning: u32, factors: &[f64]) -> Result<f64> {
        let z = factor(factors)?;
        let d = self.base_spec.mdr(seasoning, None)?;
        let c = self.monthly_cap;
        if d == 0.0 || c == 0.0 {
            return Ok(0.0);
        }
        let shock = -self.log_loading * z;
        if shock == 0.0 {
            return Ok(c.min(d));
        }
        Ok((d.ln() + shock).exp().min(c))
    }

    fn expected_mdr(
        &self,
        seasoning: u32,
        _controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        let d = self.base_spec.mdr(seasoning, None)?;
        let c = self.monthly_cap;
        let sigma = self.log_loading.abs();
        if d == 0.0 || c == 0.0 || sigma == 0.0 {
            return Ok(MonthlyEstimate::exact(d.min(c)));
        }
        let k = (c.ln() - d.ln()) / sigma;
        let a = sigma - k;
        // For a large positive tail use the Mills ratio series to avoid
        // exp(a²/2) overflow and CDF underflow. At a >= 32 the first
        // omitted coefficient (13!! / a^14) contributes less than 2e-16.
        let first = if a >= 32.0 {
            let t = a.recip().powi(2);
            let ratio =
                1.0 - t * (1.0 - t * (3.0 - t * (15.0 - t * (105.0 - t * (945.0 - t * 10395.0)))));
            c * (-0.5 * k * k).exp() * ratio / a / std::f64::consts::TAU.sqrt()
        } else if a >= 0.0 {
            c * (-0.5 * k * k).exp() * ((0.5 * a * a).exp() * norm_cdf(-a)?)
        } else {
            (d.ln() + 0.5 * sigma * sigma).exp() * norm_cdf(-a)?
        };
        let rate = first + c * norm_cdf(-k)?;
        if !(0.0..=c).contains(&rate) {
            return Err(Error::Validation(
                "invalid capped default expectation".into(),
            ));
        }
        Ok(MonthlyEstimate::exact(rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_loading_preserves_small_positive_defaults() {
        let base = DefaultModelSpec::constant_cdr(1e-15).expect("valid model");
        let monthly = 8.333333333333339e-17;
        assert_eq!(base.mdr(1, None).unwrap(), monthly);
        let model = FactorCorrelatedDefault::new(base, 0.0, 0.4).unwrap();
        assert_eq!(model.conditional_mdr(1, &[-3.0]).unwrap(), monthly);
        assert_eq!(model.expected_mdr(1, None).unwrap().rate, monthly);
    }

    #[test]
    fn expected_mdr_matches_conditional_log_normal_mean_including_cap() {
        // Independent truncated-lognormal moments and explicit stress nodes.
        for (base_cdr, mean, at_zero, at_two) in [
            (
                0.20,
                0.030291132099500146,
                0.018423470126248325,
                0.0024933455477370897,
            ),
            (
                0.99,
                0.3161705278197698,
                0.3187079309420387,
                0.04313242810379561,
            ),
        ] {
            let model = FactorCorrelatedDefault::new(
                DefaultModelSpec::constant_cdr(base_cdr).expect("valid model"),
                1.0,
                0.5,
            )
            .unwrap();
            assert!((model.expected_mdr(30, None).unwrap().rate - mean).abs() < 1e-8);
            for (z, rate) in [(-4.0, 0.5), (0.0, at_zero), (2.0, at_two)] {
                assert!((model.conditional_mdr(30, &[z]).unwrap() - rate).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn deterministic_expected_mdr_matches_the_conditional_cap() {
        let model = FactorCorrelatedDefault::new(
            DefaultModelSpec::constant_cdr(1.0).expect("valid model"),
            0.0,
            0.5,
        )
        .unwrap();
        assert_eq!(model.expected_mdr(30, None).unwrap().rate, 0.50);
        assert_eq!(model.conditional_mdr(30, &[0.0]).unwrap(), 0.50);
    }
}
