//! Monte Carlo pricer for the rough Heston stochastic volatility model.
//!
//! Uses `RoughHestonProcess` with the `RoughHestonHybrid` Volterra discretization
//! to simulate spot and variance paths. The rough Heston discretization handles the
//! fractional kernel internally using standard normal increments — no fBM generator
//! is required.

use super::{ModelInputs, stochastic_vol_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::monte_carlo::engine::McPricingInputs;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

/// Monte Carlo pricer for the rough Heston model.
///
/// Simulates spot and variance jointly under the rough Heston dynamics using the
/// hybrid quadratic-exponential scheme with Volterra integral evaluation at every step.
/// The discretization is O(n^2) per path due to the non-Markovian variance kernel.
///
/// Rough Heston parameters are read from the scoped `StochasticVolModel`
/// block (`StochasticVolModelKind::RoughHeston`) for the option's underlying.
pub(crate) struct EquityOptionRoughHestonMcPricer;

type RoughHestonMcDetails = (
    u64,
    Vec<f64>,
    finstack_quant_models::monte_carlo::results::MoneyEstimate,
);

impl EquityOptionRoughHestonMcPricer {
    fn price_internal(
        equity_option: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<
        (
            finstack_quant_core::money::Money,
            Option<RoughHestonMcDetails>,
        ),
        PricingError,
    > {
        let (spot, r, q, t, payment_date, payment_df) = match stochastic_vol_inputs(
            equity_option,
            market,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughHeston,
            "rough Heston Monte Carlo",
        )? {
            ModelInputs::Settled(pv) => return Ok((pv, None)),
            ModelInputs::Live(inputs) => (
                inputs.spot,
                inputs.r,
                inputs.q,
                inputs.t_vol,
                inputs.payment_date,
                inputs.payment_df,
            ),
        };

        let err_ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
            equity_option,
        )
        .model(finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughHeston);

        // Source production rough-Heston parameters from the scoped market block.
        finstack_quant_valuations_core::instruments::pricing::heston_market::validate_stochastic_vol_clock(
            market,
            finstack_quant_core::market_data::context::StochasticVolModelKind::RoughHeston,
            &equity_option.underlying_ticker,
            as_of,
            equity_option.day_count,
        )
        .map_err(|e| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
        })?;
        let s = super::rough_heston_market::RoughHestonScalars::from_market_strict(
            market,
            &equity_option.underlying_ticker,
        )
        .map_err(|e| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
        })?;

        let hurst_exp = finstack_quant_core::math::fractional::HurstExponent::new(s.hurst)
            .map_err(|e| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
            })?;
        let to_pricing_error =
            |e| finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone());
        let model = finstack_quant_models::volatility::heston::HestonParams::new(
            s.v0,
            s.kappa,
            s.theta,
            s.vol_of_vol,
            s.rho,
        )
        .map_err(to_pricing_error)?;
        let params =
            finstack_quant_models::monte_carlo::process::rough_heston::RoughHestonParams::new(
                r, q, hurst_exp, model,
            )
            .map_err(to_pricing_error)?;
        let process =
            finstack_quant_models::monte_carlo::process::rough_heston::RoughHestonProcess::new(
                params,
            );

        // Use the exact knots the engine will visit. Recomputing i * t / n
        // independently can move an interior knot by one binary64 ULP.
        let super::rough_mc::Run {
            seed: seed_val,
            groups: num_paths,
            grid: time_grid,
            parallel,
            paired,
        } = super::rough_mc::prepare(equity_option, t, &[]).map_err(to_pricing_error)?;
        let disc =
            finstack_quant_models::monte_carlo::discretization::rough_heston::RoughHestonHybrid::new(
                time_grid.get_times(),
                &process,
            )
            .map_err(to_pricing_error)?;

        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                equity_option.expiry,
                [],
            );
        let actual_times = time_grid.get_times().to_vec();
        let mut config = finstack_quant_models::monte_carlo::engine::McEngineConfig::new(
            num_paths, time_grid, parallel, paired,
        );
        config.seed = Some(seed_val);
        config.settlement_date = Some(payment_date);
        let engine = finstack_quant_models::monte_carlo::engine::McEngine::new(
            config.with_process(&process),
        );

        let ccy = equity_option.currency;
        let discount_factor = payment_df;
        let initial_state = [spot, s.v0];
        let rng =
            finstack_quant_models::monte_carlo::rng::philox::PhiloxRng::with_stream(seed_val, 0);

        let payoff = finstack_quant_models::monte_carlo::payoff::vanilla::European::new(
            equity_option.option_type,
            equity_option.strike,
            equity_option.quantity,
            actual_times.len() - 1,
        )
        .map_err(|e| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
        })?
        .with_observation_dates(dates);
        let result = engine
            .price(McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &initial_state,
                payoff: &payoff,
                currency: ccy,
                discount_factor,
            })
            .map_err(|e| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
            })?;

        let pv = result.estimate.mean;
        Ok((pv, Some((seed_val, actual_times, result.estimate))))
    }
}

impl finstack_quant_valuations_core::pricer::Pricer for EquityOptionRoughHestonMcPricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughHeston,
        )
    }

    #[tracing::instrument(
        name = "equity_option.rough_heston_mc.price_dyn",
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
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<finstack_quant_valuations_core::results::ValuationResult, PricingError>
    {
        let equity_option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        let (pv, details) = Self::price_internal(equity_option, market, as_of)?;
        let Some((seed_val, actual_times, estimate)) = details else {
            return Ok(
                finstack_quant_valuations_core::results::ValuationResult::stamped(
                    equity_option.id(),
                    as_of,
                    pv,
                ),
            );
        };
        super::rough_mc::finish(
            equity_option,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughHeston,
            seed_val,
            actual_times,
            estimate,
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let equity_option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        let (pv, _) = Self::price_internal(equity_option, market, as_of)?;
        Ok((pv.amount(), pv.currency()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::ExerciseStyle;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::SettlementType;
    use finstack_quant_valuations_core::pricer::Pricer;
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
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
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
            .id(InstrumentId::new("EQ-OPT-ROUGH-HESTON-TEST"))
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

    /// W-31: a single-stock rough Heston MC option with a future discrete
    /// dividend must be rejected — the escrowed-dividend model is BS-only.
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

        let err = EquityOptionRoughHestonMcPricer
            .price_dyn(&inst, &market(as_of), as_of)
            .expect_err("discrete dividend must be rejected");
        assert!(
            err.to_string().contains("discrete dividends"),
            "unexpected error message: {err}"
        );
    }

    /// W-31: an out-of-window (past) discrete dividend must NOT trigger the
    /// rejection.
    #[test]
    fn past_discrete_dividend_does_not_trigger_rejection() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2025, 12, 31));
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
        let error = EquityOptionRoughHestonMcPricer
            .price_dyn(&inst, &market(as_of), as_of)
            .expect_err("the past dividend must allow parameter resolution");
        assert!(
            error.to_string().contains("rough_heston") && error.to_string().contains("SPX"),
            "unexpected error {error}"
        );
    }
}
