//! Equity option Heston semi-analytical pricer (Fourier inversion).

use super::{ModelInputs, stochastic_vol_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::heston_price;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

/// Equity option Heston semi-analytical pricer (Fourier inversion).
pub(crate) struct EquityOptionHestonFourierPricer;

impl EquityOptionHestonFourierPricer {
    fn price_raw_internal(
        equity_option: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let (spot, r, q, t, payment_scale) = match stochastic_vol_inputs(
            equity_option,
            market,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::HestonFourier,
            "Heston Fourier",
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

        // Source production Heston parameters from explicit market scalars.
        // Validation is still enforced inside `HestonParams::new`.
        let err_ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
            equity_option,
        )
        .model(finstack_quant_valuations_core::pricer::ModelKey::HestonFourier);
        finstack_quant_valuations_core::instruments::pricing::heston_market::validate_stochastic_vol_clock(
            market,
            finstack_quant_core::market_data::context::StochasticVolModelKind::Heston,
            &equity_option.underlying_ticker,
            as_of,
            equity_option.day_count,
        )
        .map_err(|e| finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone()))?;
        let params = finstack_quant_valuations_core::instruments::pricing::heston_market::heston_params_from_market_strict(
            market,
            &equity_option.underlying_ticker,
        )
        .map_err(|e| finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone()))?;

        let contract = finstack_quant_models::types::OptionContractParams {
            spot,
            strike: equity_option.strike,
            rate: r,
            dividend_yield: q,
            time_to_expiry: t,
            option_type: equity_option.option_type,
        };
        let price = heston_price(&contract, &params).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(error, err_ctx)
        })? * payment_scale;
        Ok(price * equity_option.quantity)
    }
}

impl finstack_quant_valuations_core::pricer::Pricer for EquityOptionHestonFourierPricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
            finstack_quant_valuations_core::pricer::ModelKey::HestonFourier,
        )
    }

    #[tracing::instrument(
        name = "equity_option.heston_fourier.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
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
        let raw = Self::price_raw_internal(equity_option, market, as_of)?;
        let err_ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
            equity_option,
        )
        .model(finstack_quant_valuations_core::pricer::ModelKey::HestonFourier);
        let pv = Money::from_model_value(raw, equity_option.currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(error, err_ctx)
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
        as_of: Date,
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
    use super::super::tests::{date, market, option};
    use super::*;
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_valuations_core::pricer::Pricer;

    #[test]
    fn heston_fourier_rejects_future_discrete_dividend() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let mut opt = option(expiry, OptionType::Call, ExerciseStyle::European);
        opt.discrete_dividends = vec![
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

        let err = EquityOptionHestonFourierPricer
            .price_dyn(&opt, &market(as_of, 100.0, 0.20, 0.03, 0.0), as_of)
            .expect_err("Heston Fourier must reject discrete dividends");
        let msg = err.to_string();
        assert!(
            msg.contains("discrete dividends"),
            "unexpected error message: {msg}"
        );
    }

    #[test]
    fn heston_fourier_prices_without_vol_surface() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let opt = option(expiry, OptionType::Call, ExerciseStyle::European);
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.941_764_533_584_248_7)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market_no_vol = MarketContext::new()
            .insert(disc)
            .expect("insert curve")
            .insert_price("SPX-SPOT", MarketScalar::unitless(100.0).expect("spot"))
            .insert_price("SPX-DIV", MarketScalar::unitless(0.01).expect("div"))
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                            v0: 0.04,
                            kappa: 1.5,
                            theta: 0.04,
                            vol_of_vol: 0.3,
                            rho: -0.5,
                        },
                },
            )
            .expect("Heston block");

        let res = EquityOptionHestonFourierPricer
            .price_dyn(&opt, &market_no_vol, as_of)
            .expect("Heston Fourier prices without VolSurface");
        assert!(res.value.amount() > 0.0 && res.value.amount().is_finite());
    }
}
