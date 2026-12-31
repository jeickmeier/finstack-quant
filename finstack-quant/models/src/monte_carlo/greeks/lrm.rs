//! Likelihood Ratio Method (LRM) for Greeks.
//!
//! Computes derivatives using the likelihood ratio (score function) method.
//! Works for discontinuous payoffs where pathwise differentiation fails.
//!
//! For a payoff fixed given the sampled observations, differentiation
//! of their density gives `∂E[f]/∂θ = E[f ∂ln(p)/∂θ]`.
//!
//! # Variance blow-up for short maturities and low volatility
//!
//! The GBM score functions scale like `1/(σ√T)` (delta) and `1/σ` (vega), so
//! the estimator variance can grow without bound as `T → 0` or `σ → 0`, a
//! known structural limitation of the likelihood ratio method (Glasserman
//! 2003, §7.3). For short-dated or low-vol inputs prefer CRN finite
//! differences in [`finite_diff`](crate::monte_carlo::greeks::finite_diff),
//! and always check the returned standard error
//! before trusting the point estimate.
//!
//! Reference: Glasserman (2003) - "Monte Carlo Methods in Financial Engineering", Chapter 7.
//!

use crate::capture::DistributionSummary;
use crate::monte_carlo::estimate::Estimate;
use crate::monte_carlo::results::{MoneyEstimate, RunMetadata, Sampling};

finstack_quant_core::wire_fields! {
    /// Price with likelihood-ratio delta and vega, all estimated from one set of
    /// simulated paths.
    ///
    /// Returned by
    /// [`PathDependentPricer::price_with_lrm_greeks_from_payoff`](crate::monte_carlo::pricer::path_dependent::PathDependentPricer::price_with_lrm_greeks_from_payoff).
    /// The Greeks are sample means of `discounted payoff x score`, so each carries
    /// its own standard error and 95% confidence interval; they share the paths of
    /// `price` and are correlated with it.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct LrmGreeks {
        /// Discounted price estimate in the payoff currency.
        pub price: MoneyEstimate,
        /// Distribution of all discounted price estimators, with one mean per antithetic pair.
        pub price_distribution: DistributionSummary,
        /// Delta: change in price per unit change in the initial spot.
        pub delta: Estimate,
        /// Vega per 1.0 of annualized decimal volatility.
        pub vega: Estimate,
        /// Exact time knots, Philox seed, pairing and execution used for all three estimates.
        pub run: RunMetadata,
    }

    #[serde(remote = "LrmGreeks", deny_unknown_fields)]
    struct LrmGreeksWire;
}

finstack_quant_core::checked_wire!(LrmGreeks, LrmGreeksWire, LrmGreeks::validate_population);

impl LrmGreeks {
    fn validate_population(&self) -> finstack_quant_core::Result<()> {
        if !matches!(
            self.price.sampling,
            Sampling::Antithetic | Sampling::Independent
        ) || self.run.seed.is_none()
            || self.run.antithetic != matches!(self.price.sampling, Sampling::Antithetic)
            || self.run.validate().is_err()
            || self.price_distribution.currency != self.price.mean.currency()
            || self.price_distribution.count != self.price.num_paths
            || self.price_distribution.population != "estimator_groups"
            || [&self.delta, &self.vega].iter().any(|estimate| {
                estimate.num_paths != self.price.num_paths
                    || estimate.num_simulated_paths != self.price.num_simulated_paths
            })
        {
            return Err(finstack_quant_core::Error::Validation(
                "LRM statistics must share the price currency and estimator groups".into(),
            ));
        }
        Ok(())
    }

    /// Export price, delta, and vega estimates (`metric`, `mean`, `stderr`, `ci_lower`, `ci_upper`) as a table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let (Some(stderr), Some((lo, hi))) = (self.price.stderr, self.price.ci_95) else {
            return Err(finstack_quant_core::Error::Validation(
                "LRM requires sampling error and a price interval".into(),
            ));
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "metric",
                    TableColumnData::String(vec![
                        "price".to_string(),
                        "delta".to_string(),
                        "vega".to_string(),
                    ]),
                ),
                TableColumn::float64(
                    "mean",
                    [self.price.mean.amount(), self.delta.mean, self.vega.mean],
                ),
                TableColumn::float64("stderr", [stderr, self.delta.stderr, self.vega.stderr]),
                TableColumn::float64(
                    "ci_lower",
                    [lo.amount(), self.delta.ci_95.0, self.vega.ci_95.0],
                ),
                TableColumn::float64(
                    "ci_upper",
                    [hi.amount(), self.delta.ci_95.1, self.vega.ci_95.1],
                ),
            ],
            Default::default(),
        )
    }
}
