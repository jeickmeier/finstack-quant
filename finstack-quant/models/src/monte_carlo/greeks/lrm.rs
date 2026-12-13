//! Likelihood Ratio Method (LRM) for Greeks.
//!
//! Computes derivatives using the likelihood ratio (score function) method.
//! Works for discontinuous payoffs where pathwise differentiation fails.
//!
//! The key insight is: E[∂f/∂θ] = E[f * ∂ln(p)/∂θ]
//!
//! # Variance blow-up for short maturities and low volatility
//!
//! The GBM score functions scale like `1/(σ√T)` (delta) and `1/σ` (vega), so
//! the estimator variance grows without bound as `T → 0` or `σ → 0` — a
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
use crate::monte_carlo::results::MoneyEstimate;
use finstack_quant_core::math::stats::OnlineStats;
use serde::{Deserialize, Serialize};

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
        /// Vega: change in price per one volatility point (`0.01` of annualized
        /// volatility).
        pub vega: Estimate,
    }

    #[serde(remote = "LrmGreeks", deny_unknown_fields)]
    struct LrmGreeksWire;
}

impl Serialize for LrmGreeks {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate_population()
            .map_err(serde::ser::Error::custom)?;
        LrmGreeksWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for LrmGreeks {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let result = LrmGreeksWire::deserialize(deserializer)?;
        result
            .validate_population()
            .map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

impl LrmGreeks {
    fn validate_population(&self) -> finstack_quant_core::Result<()> {
        if self.price_distribution.currency != self.price.mean.currency()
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
                TableColumn::new(
                    "mean",
                    TableColumnData::Float64(vec![
                        self.price.mean.amount(),
                        self.delta.mean,
                        self.vega.mean,
                    ]),
                ),
                TableColumn::new(
                    "stderr",
                    TableColumnData::Float64(vec![stderr, self.delta.stderr, self.vega.stderr]),
                ),
                TableColumn::new(
                    "ci_lower",
                    TableColumnData::Float64(vec![
                        lo.amount(),
                        self.delta.ci_95.0,
                        self.vega.ci_95.0,
                    ]),
                ),
                TableColumn::new(
                    "ci_upper",
                    TableColumnData::Float64(vec![
                        hi.amount(),
                        self.delta.ci_95.1,
                        self.vega.ci_95.1,
                    ]),
                ),
            ],
            Default::default(),
        )
    }
}

/// Compute delta using Likelihood Ratio Method for GBM.
///
/// For GBM, when the input is the standardized terminal shock `Z`, the score
/// function for delta is:
/// ```text
/// ∂ln(p)/∂S₀ = Z / (S₀ σ √T)
/// ```
///
/// where `Z = W_T / √T`. The `1/(σ√T)` factor makes the estimator variance
/// blow up as `T → 0` or `σ → 0`; see the [module docs](self) for
/// alternatives in that regime.
///
/// # Payoff contract
///
/// The terminal score is the score of the *terminal marginal density*, so
/// this estimator is unbiased **only for payoffs that are functions of `S_T`
/// alone** (European-style). For path-dependent payoffs (Asian averages,
/// barriers, lookbacks) only the first-transition density depends on `S₀`:
/// pass the *first-step* shock together with the *first step's* Δt instead
/// (Glasserman 2003, §7.3) — this is what
/// [`PathDependentPricer::price_with_lrm_greeks_from_payoff`](crate::monte_carlo::pricer::path_dependent::PathDependentPricer::price_with_lrm_greeks_from_payoff)
/// does. Feeding terminal shocks with a path-dependent payoff silently
/// biases delta (≈ ×0.5 for a uniform-fixing Asian).
///
/// # Arguments
///
/// * `payoffs` - Payoff values from MC paths
/// * `terminal_shocks` - Standardized terminal shocks (Z = W_T / √T)
/// * `initial_spot` - Initial spot price
/// * `volatility` - Annualized GBM volatility as a positive decimal, such as
///   `0.20` for 20%.
/// * `time_to_maturity` - Time to maturity
/// * `discount_factor` - Discount factor from maturity to valuation, applied
///   to each undiscounted path payoff.
///
/// # Returns
///
/// The delta estimate with its standard error and 95% confidence interval
/// over the supplied paths.
///
/// # Errors
///
/// Propagates accumulator errors if any path contribution produces non-finite
/// intermediate statistics.
pub fn lrm_delta(
    payoffs: &[f64],
    terminal_shocks: &[f64],
    initial_spot: f64,
    volatility: f64,
    time_to_maturity: f64,
    discount_factor: f64,
) -> finstack_quant_core::Result<Estimate> {
    let mut stats = OnlineStats::new();
    let sqrt_t = time_to_maturity.sqrt();
    let score_multiplier = 1.0 / (initial_spot * volatility * sqrt_t);

    for (i, &payoff) in payoffs.iter().enumerate() {
        let z_t = terminal_shocks[i];
        let score = z_t * score_multiplier;
        let delta_contribution = discount_factor * payoff * score;
        stats.update(delta_contribution)?;
    }

    Estimate::from_stats(&stats)
}

/// Compute vega from precomputed per-path log-density score sums.
///
/// For a payoff measurable with respect to the *discretized path*, the σ
/// score of the joint transition density is the sum of per-step scores
/// (Glasserman 2003, §7.3):
/// ```text
/// ∂ln(p)/∂σ = Σᵢ [(zᵢ² − 1)/σ − √Δtᵢ·zᵢ]
/// ```
/// where `zᵢ` is the standardized shock of step i. Callers compute the sum
/// per path (e.g. by reconstructing `zᵢ` from consecutive spots under exact
/// GBM stepping) and pass one score per payoff.
///
/// Returns vega scaled by 0.01 (sensitivity per 1% volatility change), with
/// its standard error and 95% confidence interval over the supplied paths.
///
/// # Caveat
///
/// The LR estimator differentiates the path *density* only. If the payoff
/// functional itself depends explicitly on σ (e.g. a barrier payoff using a
/// σ-dependent Brownian-bridge crossing probability), the `E[∂f/∂σ]` term is
/// not captured and must be handled separately.
///
/// # Arguments
///
/// * `payoffs` - Undiscounted path payoffs aligned one-for-one with
///   `path_scores`.
/// * `path_scores` - Precomputed per-path sums of volatility log-density
///   scores over all simulated transitions.
/// * `discount_factor` - Discount factor from payoff horizon to valuation,
///   applied before estimating vega.
///
/// # Errors
///
/// Propagates accumulator errors if any path contribution produces non-finite
/// intermediate statistics.
pub fn lrm_vega_from_scores(
    payoffs: &[f64],
    path_scores: &[f64],
    discount_factor: f64,
) -> finstack_quant_core::Result<Estimate> {
    let mut stats = OnlineStats::new();
    for (&payoff, &score) in payoffs.iter().zip(path_scores) {
        stats.update(discount_factor * payoff * score * 0.01)?;
    }
    Estimate::from_stats(&stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compute rho (sensitivity to the flat risk-free rate) using LRM.
    ///
    /// For discounted GBM payoffs with standardized terminal shock `Z`, the score is:
    /// ```text
    /// ∂ln(p)/∂r = √T Z / σ
    /// ```
    /// so the present-value contribution becomes:
    /// ```text
    /// e^{-rT} payoff × (√T Z / σ - T)
    /// ```
    fn lrm_rho(
        payoffs: &[f64],
        terminal_shocks: &[f64],
        volatility: f64,
        time_to_maturity: f64,
        discount_factor: f64,
    ) -> (f64, f64) {
        let mut stats = OnlineStats::new();
        let drift_score_multiplier = time_to_maturity.sqrt() / volatility;

        for (i, &payoff) in payoffs.iter().enumerate() {
            let z_t = terminal_shocks[i];
            let score = drift_score_multiplier * z_t - time_to_maturity;
            let rho_contribution = discount_factor * payoff * score;
            stats.update(rho_contribution).expect("finite contribution");
        }

        (
            stats.get_mean().expect("finite mean").unwrap_or(f64::NAN),
            stats
                .get_stderr()
                .expect("finite stderr")
                .unwrap_or(f64::NAN),
        )
    }

    #[test]
    fn test_lrm_delta_basic() {
        // Simple test with fixed payoffs and Wiener paths
        let payoffs = vec![10.0, 5.0, 15.0];
        let wiener = vec![0.5, -0.3, 0.8];

        let delta = lrm_delta(&payoffs, &wiener, 100.0, 0.2, 1.0, 1.0).expect("finite delta");

        // Delta should be finite
        assert!(delta.mean.is_finite());
        assert!(delta.stderr >= 0.0);
        assert_eq!(delta.num_paths, 3);
        assert!(delta.ci_95.0 < delta.mean && delta.mean < delta.ci_95.1);
    }

    #[test]
    fn test_lrm_rho() {
        let payoffs = vec![10.0, 8.0, 12.0];
        let z_t = vec![0.5, -0.2, 0.3];

        let (rho, _) = lrm_rho(&payoffs, &z_t, 0.2, 1.0, 0.95);

        let expected = 0.95
            * ((10.0 * (0.5 / 0.2 - 1.0))
                + (8.0 * (-0.2 / 0.2 - 1.0))
                + (12.0 * (0.3 / 0.2 - 1.0)))
            / 3.0;
        assert!((rho - expected).abs() < 1e-12);
    }

    #[test]
    fn test_lrm_zero_payoffs() {
        let payoffs = vec![0.0, 0.0, 0.0];
        let wiener = vec![0.1, 0.2, 0.3];

        let delta = lrm_delta(&payoffs, &wiener, 100.0, 0.2, 1.0, 1.0).expect("finite delta");

        // Zero payoffs should give zero Greeks
        assert_eq!(delta.mean, 0.0);
        let vega = lrm_vega_from_scores(&payoffs, &wiener, 1.0).expect("finite vega");
        assert_eq!(vega.mean, 0.0);
    }
}
