//! Factor-correlated default model.
//!
//! Follows the canonical copula sign convention: a LOW systematic factor
//! (`Z < 0`) is the stress state, so a positive `factor_loading` scales the
//! base default curve UP when `Z` falls (`exp(−loading·Z·σ)`).

use super::traits::StochasticDefault;
use finstack_quant_cashflows::builder::DefaultModelSpec;

/// Default model that shocks a deterministic default curve by a systematic factor.
#[derive(Debug, Clone)]
pub(crate) struct FactorCorrelatedDefault {
    base_spec: DefaultModelSpec,
    factor_loading: f64,
    cdr_volatility: f64,
}

impl FactorCorrelatedDefault {
    /// Create a factor-correlated default model.
    pub(crate) fn new(
        base_spec: DefaultModelSpec,
        factor_loading: f64,
        cdr_volatility: f64,
    ) -> finstack_quant_core::Result<Self> {
        base_spec.validate()?;
        Ok(Self {
            base_spec,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            cdr_volatility: cdr_volatility.clamp(0.0, 1.0),
        })
    }
}

impl StochasticDefault for FactorCorrelatedDefault {
    fn conditional_mdr(&self, seasoning: u32, factors: &[f64]) -> finstack_quant_core::Result<f64> {
        let base_mdr = self.base_spec.mdr(seasoning)?;
        if base_mdr == 0.0 {
            return Ok(0.0);
        }

        let z = factors.first().copied().unwrap_or(0.0);
        let shock = (-self.factor_loading * z * self.cdr_volatility).exp();
        Ok((base_mdr * shock).clamp(0.0, 0.50))
    }

    /// Reports `|factor_loading|` as a correlation PROXY: this model has no
    /// separate asset-correlation parameter — the loading is the only
    /// dependence parameter, and under a one-factor structure the implied
    /// asset correlation is the squared loading, not the loading itself.
    /// Callers needing a true asset correlation should use a copula-based
    /// model.
    fn correlation(&self) -> f64 {
        self.factor_loading.abs().clamp(0.0, 0.99)
    }

    fn expected_mdr(&self, seasoning: u32) -> finstack_quant_core::Result<f64> {
        let base_mdr = self.base_spec.mdr(seasoning)?;
        if base_mdr == 0.0 {
            return Ok(0.0);
        }
        let sigma = (self.factor_loading * self.cdr_volatility).abs();
        if sigma == 0.0 {
            return Ok(base_mdr.min(0.50));
        }
        // E[min(cap, b exp(sigma Z))] has an exact truncated-lognormal
        // expression. The shock sign does not affect its unconditional mean.
        let cutoff = (0.50 / base_mdr).ln() / sigma;
        Ok(base_mdr
            * (0.5 * sigma * sigma).exp()
            * finstack_quant_core::math::special_functions::norm_cdf(cutoff - sigma)?
            + 0.50 * finstack_quant_core::math::special_functions::norm_cdf(-cutoff)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_loading_preserves_small_positive_defaults() {
        let base = DefaultModelSpec::constant_cdr(1e-15);
        let monthly = base.mdr(1).unwrap();
        assert!((monthly * 12.0 / 1e-15 - 1.0).abs() < 2e-15);
        let model = FactorCorrelatedDefault::new(base, 0.0, 0.4).unwrap();
        assert_eq!(model.conditional_mdr(1, &[-3.0]).unwrap(), monthly);
        assert_eq!(model.expected_mdr(1).unwrap(), monthly);
    }

    #[test]
    fn expected_mdr_matches_conditional_log_normal_mean_including_cap() {
        for base_cdr in [0.20, 0.99] {
            let model =
                FactorCorrelatedDefault::new(DefaultModelSpec::constant_cdr(base_cdr), 1.0, 1.0)
                    .unwrap();
            let step = 0.0001;
            let integrated: f64 = (0..200_000)
                .map(|i| {
                    let z = -10.0 + (f64::from(i) + 0.5) * step;
                    let density = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
                    model.conditional_mdr(30, &[z]).unwrap() * density * step
                })
                .sum();
            assert!((model.expected_mdr(30).unwrap() - integrated).abs() < 1e-8);
        }
    }

    #[test]
    fn deterministic_expected_mdr_matches_the_conditional_cap() {
        let model =
            FactorCorrelatedDefault::new(DefaultModelSpec::constant_cdr(1.0), 1.0, 0.0).unwrap();
        assert_eq!(
            model.expected_mdr(30).unwrap(),
            model.conditional_mdr(30, &[0.0]).unwrap()
        );
    }
}
