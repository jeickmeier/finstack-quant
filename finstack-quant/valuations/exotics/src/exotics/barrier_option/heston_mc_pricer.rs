//! Barrier option Heston Monte Carlo pricer.
//!
//! Prices barrier options under the Heston stochastic volatility model
//! using QE-M. Continuous monitoring selects a log-bridge approximation
//! driven by the integrated variance supplied by each QE-M step. Discrete
//! monitoring observes only its scheduled spot values.

use crate::exotics::barrier_option::types::BarrierOption;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::heston_market::{
    HestonMcRequest, price_heston_mc,
};
use finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

use finstack_quant_models::monte_carlo::payoff::barrier::BarrierBridge;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

/// Barrier option Heston Monte Carlo pricer.
///
/// Prices barrier options under the Heston stochastic volatility model using
/// QE discretization. The barrier is monitored on the spot component (`state[0]`)
/// of the Heston path. Heston parameters are read from the scoped
/// [`StochasticVolParameters::Heston`](finstack_quant_core::market_data::context::StochasticVolParameters::Heston)
/// block keyed by `(Heston, underlying_ticker)` in `MarketContext`.
pub(crate) struct BarrierOptionHestonMcPricer {
    steps_per_year: f64,
}

impl BarrierOptionHestonMcPricer {
    /// Create a new barrier option Heston MC pricer requiring explicit
    /// `mc_paths` and `mc_seed_scenario` on the instrument's `model_config`.
    pub(crate) fn new() -> Self {
        Self {
            steps_per_year: 252.0,
        }
    }

    /// Price a barrier option using Heston Monte Carlo.
    fn price_internal(
        &self,
        inst: &BarrierOption,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<MoneyEstimate> {
        if let Some(value) = super::pricer::settled_barrier_value(inst, market, as_of)? {
            return Ok(MoneyEstimate::deterministic(value));
        }
        // Time to maturity
        let t = inst
            .day_count
            .year_fraction(as_of, inst.expiry, DayCountContext::default())?;

        let disc_curve = market.get_discount(inst.discount_curve_id.as_str())?;
        let expiry_df = disc_curve.df_between_dates(as_of, inst.expiry)?;
        let pay_ratio = super::pricer::expiry_to_payment_df(inst, market, as_of, expiry_df)?;
        let due = inst.effective_payment_date();
        let at_hit = super::pricer::wants_at_hit_rebate(inst);
        let (discount_factor, notional_scale, settlement_date) = if at_hit {
            (expiry_df, pay_ratio, inst.expiry)
        } else {
            (expiry_df * pay_ratio, 1.0, due)
        };
        let spot = crate::exotics::bs_gbm::resolve_positive_spot(
            market,
            &inst.spot_id,
            inst.currency,
            "BarrierOption",
        )?;
        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            market,
            inst.div_yield_id.as_ref(),
        )?;

        let grid_config = PathDependentPricerConfig {
            steps_per_year: self.steps_per_year,
            min_steps: 10,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        };
        let (time_grid, monitoring) = inst.monitoring.time_grid(
            as_of,
            inst.day_count,
            inst.monitoring_start_date,
            t,
            &grid_config,
        )?;
        let factors =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::barrier_discounts(
                disc_curve.as_ref(),
                &time_grid,
                as_of,
                inst.expiry,
                inst.day_count,
            )?;
        let drift_schedule =
            std::sync::Arc::new(super::pricer::barrier_drift(&time_grid, &factors, q)?);

        let request = HestonMcRequest {
            instrument_id: &inst.id,
            underlying: &inst.underlying_ticker,
            settlement_date,
            model_config: &inst.instrument_pricing_overrides.model_config,
            default_num_paths: None,
            spot,
            r: 0.0,
            q,
            discount_factor,
            currency: inst.currency,
            time_grid,
            drift_schedule: Some(drift_schedule),
        };
        let mut estimate = if inst.observed_barrier_breached == Some(true)
            || inst.monitoring.closed_before(as_of)
        {
            price_heston_mc(market, request, |grid| {
                finstack_quant_models::monte_carlo::payoff::vanilla::European::new(
                    inst.option_type,
                    inst.strike,
                    inst.quantity * notional_scale,
                    grid.get_num_steps(),
                )
            })?
        } else {
            price_heston_mc(market, request, |grid| {
                super::pricer::barrier_payoff(
                    inst,
                    as_of,
                    BarrierBridge::Heston,
                    grid,
                    monitoring,
                    factors,
                    notional_scale,
                )
            })?
        };
        let sign = inst.position.sign();
        if sign < 0.0 {
            estimate.mean = estimate.mean.checked_neg();
            estimate.ci_95 = estimate
                .ci_95
                .map(|(lo, hi)| (hi.checked_neg(), lo.checked_neg()));
            estimate.validate()?;
        }
        Ok(estimate)
    }
}

impl Default for BarrierOptionHestonMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for BarrierOptionHestonMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::BarrierOption, ModelKey::MonteCarloHeston)
    }

    #[tracing::instrument(
        name = "barrier_option.heston_mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(
            inst_id = %instrument.id(),
            as_of = %as_of,
        ),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let barrier = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;

        let estimate = self.price_internal(barrier, market, as_of)?;

        let mut result = ValuationResult::stamped(barrier.id(), as_of, estimate.mean);
        attach_mc_diagnostics(&mut result, &estimate)?;
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let barrier = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;
        let estimate = self.price_internal(barrier, market, as_of)?;
        Ok((estimate.mean.amount(), estimate.mean.currency()))
    }
}
