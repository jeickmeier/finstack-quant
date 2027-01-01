//! Equity option Heston Monte Carlo pricer.
//!
//! Prices European equity options under the Heston stochastic volatility model
//! using Monte Carlo simulation with the QE (Quadratic Exponential) discretization
//! scheme.

use crate::equity_option::pricing::inputs::EquityOptionInputs;
use crate::equity_option::pricing::{ModelInputs, model_error, stochastic_vol_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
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

/// Equity option Heston Monte Carlo pricer.
///
/// Prices European equity options under the Heston stochastic volatility model
/// using QE discretization. Heston parameters are sourced from the scoped
/// [`StochasticVolParameters::Heston`](finstack_quant_core::market_data::context::StochasticVolParameters::Heston)
/// block keyed by `(Heston, underlying_ticker)` in `MarketContext`.
pub(crate) struct EquityOptionHestonMcPricer;

impl EquityOptionHestonMcPricer {
    /// Create a new Heston MC pricer requiring explicit `mc_paths`,
    /// `steps_per_year`, and `mc_seed_scenario` on the instrument's
    /// `model_config`.
    pub(crate) fn new() -> Self {
        Self
    }

    /// Price an equity option using Heston Monte Carlo; returns the full
    /// Monte Carlo estimate (deterministic for a settled value).
    fn price_internal(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<MoneyEstimate, PricingError> {
        let model = ModelKey::MonteCarloHeston;
        match stochastic_vol_inputs(inst, market, as_of, model, "Heston Monte Carlo")? {
            ModelInputs::Settled(pv) => Ok(MoneyEstimate::deterministic(pv)),
            ModelInputs::Live(inputs) => self
                .simulate(inst, market, as_of, inputs)
                .map_err(|e| model_error(inst, model, e)),
        }
    }

    /// Simulate the live option under Heston QE dynamics.
    fn simulate(
        &self,
        inst: &EquityOption,
        market: &MarketContext,
        as_of: Date,
        inputs: EquityOptionInputs,
    ) -> finstack_quant_core::Result<MoneyEstimate> {
        let (spot, r, q, t) = (inputs.spot, inputs.r, inputs.q, inputs.t_vol);
        let model_cfg = &inst.instrument_pricing_overrides.model_config;
        let num_paths = model_cfg.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Heston MC requires explicit model_config.mc_paths".into(),
            )
        })?;
        let scenario = model_cfg.mc_seed_scenario.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Heston MC requires explicit model_config.mc_seed_scenario".into(),
            )
        })?;
        let steps_per_year = model_cfg.steps_per_year.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Heston MC requires explicit model_config.steps_per_year".into(),
            )
        })?;
        if !steps_per_year.is_finite() || steps_per_year <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Heston MC requires finite positive model_config.steps_per_year, got {steps_per_year}"
            )));
        }
        let seed = finstack_quant_models::monte_carlo::seed::derive_seed(&inst.id, scenario);
        let steps = (t * steps_per_year).ceil().max(1.0) as usize;
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(t, steps)?;
        let _ = (num_paths, seed);
        finstack_quant_valuations_core::instruments::pricing::heston_market::validate_stochastic_vol_clock(
            market,
            finstack_quant_core::market_data::context::StochasticVolModelKind::Heston,
            &inst.underlying_ticker,
            as_of,
            inst.day_count,
        )?;

        price_heston_mc(
            market,
            HestonMcRequest {
                instrument_id: &inst.id,
                underlying: &inst.underlying_ticker,
                settlement_date: inputs.payment_date,
                model_config: model_cfg,
                default_num_paths: None,
                spot,
                r,
                q,
                discount_factor: inputs.payment_df,
                currency: inst.currency,
                time_grid,
                drift_schedule: None,
            },
            |grid| {
                Ok(European::new(
                    inst.option_type,
                    inst.strike,
                    inst.quantity,
                    grid.get_num_steps(),
                )?.with_observation_dates(
                    finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                        grid, as_of, inst.expiry, [],
                    ),
                ))
            },
        )
    }
}

impl Default for EquityOptionHestonMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for EquityOptionHestonMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::EquityOption, ModelKey::MonteCarloHeston)
    }

    #[tracing::instrument(
        name = "equity_option.heston_mc.price_dyn",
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
        let equity_option = expect_inst::<EquityOption>(instrument, InstrumentType::EquityOption)?;
        let estimate = self.price_internal(equity_option, market, as_of)?;

        let mut result = ValuationResult::stamped(equity_option.id(), as_of, estimate.mean);
        attach_mc_diagnostics(&mut result, &estimate)?;
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let equity_option = expect_inst::<EquityOption>(instrument, InstrumentType::EquityOption)?;
        let estimate = self.price_internal(equity_option, market, as_of)?;
        Ok((estimate.mean.amount(), estimate.mean.currency()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::VolSurface;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_valuations_core::instruments::SettlementType;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        let curve = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .expiries(&[0.25, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[0.2, 0.2, 0.2])
            .row(&[0.2, 0.2, 0.2])
            .row(&[0.2, 0.2, 0.2])
            .build()
            .expect("surface");
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
    }

    fn option(expiry: Date) -> EquityOption {
        EquityOption::builder()
            .id(InstrumentId::new("EQ-OPT-HESTON-TEST"))
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .quantity(100.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("equity option")
    }

    /// W-31: a single-stock Heston MC option with a future discrete dividend
    /// must be rejected — the escrowed-dividend model is Black-Scholes-only.
    #[test]
    fn rejects_future_discrete_dividend() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2025, 12, 31));
        inst.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 6, 15),
                date(2025, 6, 15),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let err = EquityOptionHestonMcPricer::new()
            .price_internal(&inst, &market(as_of), as_of)
            .expect_err("discrete dividend must be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("discrete dividends"),
            "unexpected error message: {msg}"
        );
    }

    /// W-31: a past or post-expiry discrete dividend is not in-window and must
    /// NOT trigger the rejection (it is harmless — the escrowed model ignores
    /// it too).
    #[test]
    fn past_discrete_dividend_does_not_trigger_rejection() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2025, 12, 31));
        inst.instrument_pricing_overrides.model_config.mc_paths = Some(10_000);
        inst.instrument_pricing_overrides
            .model_config
            .steps_per_year = Some(252.0);
        inst.instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        inst.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2024, 6, 15),
                date(2024, 6, 15),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        let error = EquityOptionHestonMcPricer::new()
            .price_internal(&inst, &market(as_of), as_of)
            .expect_err("the past dividend must allow parameter resolution");
        assert!(
            error.to_string().contains("heston") && error.to_string().contains("SPX"),
            "unexpected error {error}"
        );
    }

    #[test]
    fn missing_steps_per_year_is_rejected() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2025, 12, 31));
        inst.instrument_pricing_overrides.model_config.mc_paths = Some(10_000);
        inst.instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        let err = EquityOptionHestonMcPricer::new()
            .price_internal(&inst, &market(as_of), as_of)
            .expect_err("missing steps_per_year must be rejected");
        assert!(
            err.to_string().contains("steps_per_year"),
            "unexpected error: {err}"
        );
    }
}
