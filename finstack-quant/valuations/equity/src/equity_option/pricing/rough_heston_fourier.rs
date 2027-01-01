//! Rough Heston semi-analytical pricer via Fourier inversion.
//!
//! Uses the fractional Riccati solver from `finstack_quant_models::volatility::rough_heston`
//! to price European equity options under the rough Heston model (El Euch & Rosenbaum 2019).
//! Model parameters are sourced from required market scalars.

use super::{ModelInputs, stochastic_vol_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::OptionContractParams;
#[cfg(test)]
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

/// Equity option rough Heston semi-analytical pricer (Fourier inversion).
///
/// Prices European options by solving the fractional Riccati ODE for the
/// characteristic function and performing numerical Fourier inversion via the
/// Lewis (2000) single-integral formula.
///
/// Rough Heston parameters are read from the scoped
/// [`StochasticVolParameters::RoughHeston`](finstack_quant_core::market_data::context::StochasticVolParameters::RoughHeston)
/// block keyed by `(RoughHeston, underlying_ticker)` in `MarketContext`.
pub(crate) struct EquityOptionRoughHestonFourierPricer;

impl EquityOptionRoughHestonFourierPricer {
    fn price_raw_internal(
        equity_option: &EquityOption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<f64, PricingError> {
        let (spot, r, q, t, payment_scale) = match stochastic_vol_inputs(
            equity_option,
            market,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::RoughHestonFourier,
            "rough Heston Fourier",
        )? {
            ModelInputs::Settled(pv) => return Ok(pv.amount()),
            ModelInputs::Live(inputs) => (
                inputs.spot,
                inputs.r,
                inputs.q,
                inputs.t_vol,
                inputs.payment_scale(),
            ),
        };

        let err_ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
            equity_option,
        )
        .model(finstack_quant_valuations_core::pricer::ModelKey::RoughHestonFourier);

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

        let params =
            finstack_quant_models::volatility::rough_heston::RoughHestonFourierParams::new(
                s.v0,
                s.kappa,
                s.theta,
                s.vol_of_vol,
                s.rho,
                s.hurst,
            )
            .map_err(|e| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
            })?;

        let controls = equity_option
            .instrument_pricing_overrides
            .model_config
            .rough_heston_fourier
            .as_ref()
            .ok_or_else(|| {
                PricingError::from_core(
                    finstack_quant_core::Error::Validation(
                        "RoughHestonFourier requires model_config.rough_heston_fourier tolerances"
                            .into(),
                    ),
                    err_ctx.clone(),
                )
            })?;
        let contract = OptionContractParams {
            spot,
            strike: equity_option.strike,
            rate: r,
            dividend_yield: q,
            time_to_expiry: t,
            option_type: equity_option.option_type,
        };
        let price = params
            .price_european(&contract, controls)
            .map_err(|error| PricingError::from_core(error, err_ctx))?
            * payment_scale;
        Ok(price * equity_option.quantity)
    }
}

impl finstack_quant_valuations_core::pricer::Pricer for EquityOptionRoughHestonFourierPricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
            finstack_quant_valuations_core::pricer::ModelKey::RoughHestonFourier,
        )
    }

    #[tracing::instrument(
        name = "equity_option.rough_heston_fourier.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<finstack_quant_valuations_core::results::ValuationResult, PricingError>
    {
        let equity_option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        let raw = Self::price_raw_internal(equity_option, market, as_of)?;
        let pv = Money::from_model_value(raw, equity_option.currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    equity_option,
                ),
            )
        })?;
        Ok(
            finstack_quant_valuations_core::results::ValuationResult::stamped(
                equity_option.id(),
                as_of,
                pv,
            ),
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let equity_option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        let raw = Self::price_raw_internal(equity_option, market, as_of)?;
        Ok((raw, equity_option.currency))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::ExerciseStyle;
    use finstack_quant_valuations_core::instruments::SettlementType;
    use finstack_quant_valuations_core::pricer::Pricer;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, 0.740_818_220_681_717_9)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20])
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
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::RoughHeston {
                            v0: 0.04,
                            kappa: 2.0,
                            theta: 0.04,
                            vol_of_vol: 0.3,
                            rho: -0.7,
                            hurst: 0.1,
                        },
                },
            )
            .expect("rough Heston block")
    }

    fn option(expiry: Date) -> EquityOption {
        EquityOption::builder()
            .id(InstrumentId::new("EQ-OPT-ROUGH-TEST"))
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

    #[test]
    fn rough_heston_fourier_rejects_future_discrete_dividend() {
        let as_of = date(2025, 1, 1);
        let mut inst = option(date(2026, 1, 1));
        inst.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 7, 1),
                date(2025, 7, 1),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let err = EquityOptionRoughHestonFourierPricer
            .price_dyn(&inst, &market(as_of), as_of)
            .expect_err("rough Heston Fourier must reject discrete dividends");
        let msg = err.to_string();
        assert!(
            msg.contains("discrete dividends"),
            "unexpected error message: {msg}"
        );
    }
}
