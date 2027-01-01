//! Asian option Heston Monte Carlo pricer.
//!
//! Prices Asian options under the Heston stochastic volatility model
//! using Monte Carlo simulation with QE discretization. Averaging is
//! performed on the spot component (`state[0]`) of the Heston path.

use super::pricer::schedule::observed_fixings;
use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::monte_carlo::payoff::asian::Asian;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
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

/// Asian option Heston Monte Carlo pricer.
///
/// Prices Asian options under the Heston stochastic volatility model using
/// QE discretization. Averaging is performed on the spot component of the
/// Heston two-factor path. Heston parameters are read from the scoped
/// [`StochasticVolParameters::Heston`](finstack_quant_core::market_data::context::StochasticVolParameters::Heston)
/// block keyed by `(Heston, underlying_ticker)` in `MarketContext`.
pub(crate) struct AsianOptionHestonMcPricer {
    steps_per_year: f64,
    min_steps: usize,
}

impl AsianOptionHestonMcPricer {
    /// Create a new Asian option Heston MC pricer requiring explicit
    /// `mc_paths` and `mc_seed_scenario` on the instrument's `model_config`.
    pub(crate) fn new() -> Self {
        Self {
            steps_per_year: 252.0,
            min_steps: 10,
        }
    }

    /// Price an Asian option using Heston Monte Carlo.
    fn price_internal(
        &self,
        inst: &AsianOption,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<MoneyEstimate> {
        if let Some(value) = super::pricer::fixed_value(inst, market, as_of, self.key().model)? {
            return Ok(MoneyEstimate::deterministic(value));
        }
        let history = observed_fixings(&inst.past_fixings, as_of);
        let t = inst
            .day_count
            .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
        let disc_curve = market.get_discount(inst.discount_curve_id.as_str())?;
        let discount_factor = disc_curve.df_between_dates(as_of, inst.expiry)?;
        let r =
            finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
                discount_factor,
                t,
                "AsianOption Heston MC discount curve",
            )?;

        let spot = crate::exotics::bs_gbm::resolve_positive_spot(
            market,
            &inst.spot_id,
            inst.currency,
            "AsianOption",
        )?;

        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            market,
            inst.div_yield_id.as_ref(),
        )?;

        // Insert each fixing time exactly and retain repeated observations at
        // shared diffusion times.
        let fixing_grid = crate::exotics::asian_option::pricer::map_fixings_to_steps(
            &inst.fixing_dates,
            inst.day_count,
            as_of,
            t,
            &PathDependentPricerConfig {
                steps_per_year: self.steps_per_year,
                min_steps: self.min_steps,
                ..PathDependentPricerConfig {
                    chunk_size: 1000,
                    ..PathDependentPricerConfig::new(
                        100_000,
                        42,
                        !cfg!(target_arch = "wasm32"),
                        false,
                    )
                }
            },
        )?;
        let time_grid = fixing_grid.time_grid;
        let fixing_steps = fixing_grid.fixing_steps;

        // The Heston engine has constant carry r-q. Deterministic observation
        // scaling gives every fixing its dated forward without changing the
        // common stochastic variance path or the declared diffusion clock.
        let fixing_multipliers = inst
            .fixing_dates
            .iter()
            .filter(|&&date| date > as_of)
            .zip(&fixing_steps)
            .map(|(&date, &step)| {
                let time = time_grid.get_time(step)?;
                Ok((-disc_curve.df_between_dates(as_of, date)?.ln() - r * time).exp())
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        price_heston_mc(
            market,
            HestonMcRequest {
                instrument_id: &inst.id,
                underlying: &inst.underlying_ticker,
                settlement_date: inst.expiry,
                model_config: &inst.instrument_pricing_overrides.model_config,
                default_num_paths: None,
                spot,
                r,
                q,
                discount_factor,
                currency: inst.currency,
                time_grid,
                drift_schedule: None,
            },
            |grid| {
                let dates = finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                    grid, as_of, inst.expiry,
                    fixing_steps.iter().map(|&step| grid.get_time(step)).collect::<finstack_quant_core::Result<Vec<_>>>()?.into_iter()
                        .zip(inst.fixing_dates.iter().copied().filter(|&d| d > as_of)),
                );
                Ok(Asian::with_history(
                    inst.option_type,
                    inst.strike,
                    inst.quantity,
                    inst.averaging_method,
                    fixing_steps,
                    &history,
                )?
                .with_fixing_multipliers(&fixing_multipliers)?
                .with_observation_dates(dates))
            },
        )
    }
}

impl Default for AsianOptionHestonMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for AsianOptionHestonMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::AsianOption, ModelKey::MonteCarloHeston)
    }

    #[tracing::instrument(
        name = "asian_option.heston_mc.price_dyn",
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
        let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;

        let estimate = self.price_internal(asian, market, as_of)?;

        let mut result = ValuationResult::stamped(asian.id(), as_of, estimate.mean);
        attach_mc_diagnostics(&mut result, &estimate)?;
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
        let estimate = self.price_internal(asian, market, as_of)?;
        Ok((estimate.mean.amount(), estimate.mean.currency()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;
    use finstack_quant_models::types::OptionType;
    use time::Month;

    #[test]
    fn post_expiry_heston_mc_settles_realized_average() {
        let mut asian = AsianOption::example().expect("example");
        asian.option_type = OptionType::Call;
        asian.strike = 100.0;
        asian.quantity = 10.0;
        asian.fixing_dates = vec![
            Date::from_calendar_date(2024, Month::June, 3).expect("date"),
            Date::from_calendar_date(2024, Month::December, 2).expect("date"),
        ];
        asian.expiry = Date::from_calendar_date(2024, Month::December, 2).expect("date");
        asian.past_fixings = vec![
            (asian.fixing_dates[0], 110.0),
            (asian.fixing_dates[1], 130.0),
        ];
        let as_of = Date::from_calendar_date(2025, Month::January, 10).expect("date");
        let market = MarketContext::new().insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(90.0, Currency::USD).expect("money")),
        );
        let estimate = AsianOptionHestonMcPricer::new()
            .price_internal(&asian, &market, as_of)
            .expect("post-expiry settlement");
        assert_eq!(
            estimate.sampling,
            finstack_quant_models::monte_carlo::results::Sampling::Deterministic
        );
        assert!(estimate.stderr.is_none());
        // Average = (110 + 130)/2 = 120; payoff = (120 - 100) * 10 = 200.
        assert!(
            (estimate.mean.amount() - 200.0).abs() < 1e-10,
            "pv={}",
            estimate.mean.amount()
        );
    }
}
