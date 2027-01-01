//! Stochastic pricer configuration and the scenario inputs it carries.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations_core::results::structured_credit::StructuredCreditPricingMode;

use finstack_quant_models::correlation::RecoverySpec;
use finstack_quant_models::credit::pool::PoolGranularity;
use finstack_quant_models::credit::pool::StochasticDefaultSpec;
use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use std::sync::Arc;

/// Configuration for stochastic pricer.
pub(crate) struct StochasticPricerConfig {
    /// Valuation date
    pub valuation_date: Date,

    /// Discount curve for present value calculations
    pub discount_curve: Arc<DiscountCurve>,

    /// Monte Carlo estimator count and antithetic pairing.
    pub pricing_mode: StructuredCreditPricingMode,

    /// Scenario configuration: horizon, factor/prepay/default/recovery specs
    /// and the path seed.
    pub tree_config: ScenarioTreeConfig,

    /// Required for copula defaults. Other default models leave this unset.
    pub pool_granularity: Option<PoolGranularity>,

    /// Explicit valuation-date cashflow entitlement cut (Record 01 item 5).
    pub include_same_day_cashflows: bool,

    /// Explicitly request matched reference-path draw spread attribution
    /// (Record 16 items 5–6).
    pub compute_draw_spread_attribution: bool,
}

impl StochasticPricerConfig {
    /// Create a new pricer configuration without a copula granularity.
    ///
    /// # Arguments
    ///
    /// * `valuation_date` - Date the scenario PVs are discounted to.
    /// * `discount_curve` - Curve discounting every path's tranche cashflows.
    /// * `tree_config` - Scenario horizon, factor/prepay/default/recovery
    ///   specs and the path seed.
    /// * `pricing_mode` - Monte Carlo estimator count and antithetic pairing.
    pub(crate) fn new(
        valuation_date: Date,
        discount_curve: Arc<DiscountCurve>,
        tree_config: ScenarioTreeConfig,
        pricing_mode: StructuredCreditPricingMode,
    ) -> Self {
        Self {
            valuation_date,
            discount_curve,
            pricing_mode,
            tree_config,
            pool_granularity: None,
            include_same_day_cashflows: false,
            compute_draw_spread_attribution: false,
        }
    }

    /// Select the pool-granularity policy for copula-based default models.
    ///
    pub(crate) fn with_pool_granularity(mut self, granularity: PoolGranularity) -> Self {
        self.pool_granularity = Some(granularity);
        self
    }
}

impl std::fmt::Debug for StochasticPricerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StochasticPricerConfig")
            .field("valuation_date", &self.valuation_date)
            .field("pricing_mode", &self.pricing_mode)
            .finish()
    }
}

// Scenario configuration for stochastic structured-credit pricing.

/// Internal inputs shared by structured-credit setup and stochastic pricing.
pub(crate) struct ScenarioTreeConfig {
    /// Number of time periods (typically monthly); sizes the Monte Carlo
    /// horizon.
    pub num_periods: usize,

    /// Annual speed of the systematic factor under the product clock.
    pub factor_mean_reversion: f64,

    /// Stochastic prepayment model specification.
    pub prepay_spec: StochasticPrepaySpec,

    /// Stochastic default model specification.
    pub default_spec: StochasticDefaultSpec,

    /// Recovery model specification.
    pub recovery_spec: RecoverySpec,

    /// Random seed for reproducibility.
    pub seed: u64,

    /// Balance-weighted pool seasoning (loan age) at the valuation date, in
    /// months.
    pub seasoning_months: u32,

    /// Prevailing market refinancing rate for the RefinancingBurnout incentive,
    /// sourced from `StructuredCredit::market_conditions.refi_rate`.
    /// Required only when a refinancing-sensitive prepayment model runs.
    pub market_refi_rate: Option<f64>,
}

impl ScenarioTreeConfig {
    /// Build the pricing horizon from the selected monthly laws, explicit
    /// annual factor mean reversion `factor_mean_reversion >= 0`, and seed.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `factor_mean_reversion` is non-finite
    /// or negative.
    pub(crate) fn new(
        num_periods: usize,
        factor_mean_reversion: f64,
        prepay_spec: StochasticPrepaySpec,
        default_spec: StochasticDefaultSpec,
        recovery_spec: RecoverySpec,
        seed: u64,
    ) -> finstack_quant_core::Result<Self> {
        finstack_quant_core::validation::validate_f64_non_negative(
            factor_mean_reversion,
            "factor mean reversion",
        )?;
        Ok(Self {
            num_periods: num_periods.max(1),
            factor_mean_reversion,
            prepay_spec,
            default_spec,
            recovery_spec,
            seed,
            seasoning_months: 0,
            market_refi_rate: None,
        })
    }

    #[cfg(test)]
    pub(super) fn psa_cdr_fixture(num_periods: usize) -> Self {
        Self::new(
            num_periods,
            0.0,
            StochasticPrepaySpec::Deterministic(
                finstack_quant_cashflows::builder::PrepaymentModelSpec::PSA_100,
            ),
            StochasticDefaultSpec::Deterministic(
                finstack_quant_cashflows::builder::DefaultModelSpec::CDR_2_PERCENT,
            ),
            RecoverySpec::constant(0.4).expect("explicit test recovery"),
            42,
        )
        .expect("valid test fixture")
    }
}

#[cfg(test)]
mod scenario_tree_tests {
    use super::*;

    #[test]
    fn num_periods_is_clamped_to_at_least_one() {
        assert_eq!(ScenarioTreeConfig::psa_cdr_fixture(0).num_periods, 1);
        assert_eq!(ScenarioTreeConfig::psa_cdr_fixture(5).num_periods, 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use time::Month;

    fn test_discount_curve() -> Arc<DiscountCurve> {
        Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(Date::from_calendar_date(2024, Month::January, 15).expect("Valid date"))
                .knots([
                    (0.0, 1.0),
                    (0.5, 0.975),
                    (1.0, 0.95),
                    (2.0, 0.90),
                    (5.0, 0.78),
                ])
                .interp(InterpStyle::LogLinear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("Valid curve"),
        )
    }

    fn test_date() -> Date {
        Date::from_calendar_date(2024, Month::January, 15).expect("Valid date")
    }

    #[test]
    fn test_config_creation() {
        let today = test_date();
        let curve = test_discount_curve();
        let tree_config = ScenarioTreeConfig::psa_cdr_fixture(12);

        let mode = StructuredCreditPricingMode::monte_carlo(1_000).expect("valid estimator count");

        let config = StochasticPricerConfig::new(today, curve, tree_config, mode.clone());

        assert_eq!(config.valuation_date, today);
        assert_eq!(config.pricing_mode, mode);
    }
}
