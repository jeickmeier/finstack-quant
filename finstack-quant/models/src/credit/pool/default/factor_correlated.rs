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
        if base_spec.is_target() {
            return Err(finstack_quant_core::Error::Validation(
                "factor-correlated defaults require conditional CDR inputs".into(),
            ));
        }
        Ok(Self {
            base_spec,
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            cdr_volatility: cdr_volatility.clamp(0.0, 1.0),
        })
    }
}

impl StochasticDefault for FactorCorrelatedDefault {
    fn conditional_mdr(&self, seasoning: u32, factors: &[f64]) -> finstack_quant_core::Result<f64> {
        let base_mdr = self.base_spec.mdr(seasoning, None)?;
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
        let base_mdr = self.base_spec.mdr(seasoning, None)?;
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
        let base = DefaultModelSpec::constant_cdr(1e-15).expect("valid model");
        let monthly = 8.333333333333339e-17;
        assert_eq!(base.mdr(1, None).unwrap(), monthly);
        let model = FactorCorrelatedDefault::new(base, 0.0, 0.4).unwrap();
        assert_eq!(model.conditional_mdr(1, &[-3.0]).unwrap(), monthly);
        assert_eq!(model.expected_mdr(1).unwrap(), monthly);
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
                1.0,
            )
            .unwrap();
            assert!((model.expected_mdr(30).unwrap() - mean).abs() < 1e-8);
            for (z, rate) in [(-4.0, 0.5), (0.0, at_zero), (2.0, at_two)] {
                assert!((model.conditional_mdr(30, &[z]).unwrap() - rate).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn deterministic_expected_mdr_matches_the_conditional_cap() {
        let model = FactorCorrelatedDefault::new(
            DefaultModelSpec::constant_cdr(1.0).expect("valid model"),
            1.0,
            0.0,
        )
        .unwrap();
        assert_eq!(model.expected_mdr(30).unwrap(), 0.50);
        assert_eq!(model.conditional_mdr(30, &[0.0]).unwrap(), 0.50);
    }
}
