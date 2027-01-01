//! Dated geometric pricing and arithmetic two-moment lognormal approximation.

use super::inputs::{fixed_value, live_inputs};
use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::asian_option_price;
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

fn price_raw(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    method: AveragingMethod,
    selected: ModelKey,
) -> Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
    let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
    let error = |e| PricingError::from_core(e, PricingErrorContext::from_instrument(asian));
    if asian.averaging_method != method {
        return Err(error(finstack_quant_core::Error::Validation(format!(
            "AsianOption '{}' uses {} averaging but the selected pricer requires {method}",
            asian.id, asian.averaging_method
        ))));
    }
    let raw = match fixed_value(asian, market, as_of, selected).map_err(error)? {
        Some(value) => value.amount(),
        None => {
            let (_, params) = live_inputs(asian, market, as_of).map_err(error)?;
            let premium = asian_option_price(&params).map_err(error)?;
            premium * asian.quantity * asian.position.sign()
        }
    };
    Ok((raw, asian.currency))
}

fn price(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    method: AveragingMethod,
    selected: ModelKey,
) -> Result<ValuationResult, PricingError> {
    let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
    let error = |e| PricingError::from_core(e, PricingErrorContext::from_instrument(asian));
    let (raw, ccy) = price_raw(instrument, market, as_of, method, selected)?;
    let value = Money::from_model_value(raw, ccy).map_err(error)?;
    Ok(ValuationResult::stamped(asian.id(), as_of, value))
}

/// Geometric Asian option analytical pricer.
pub struct AsianOptionAnalyticalGeometricPricer;

impl Pricer for AsianOptionAnalyticalGeometricPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::AsianOption, ModelKey::AsianGeometricBS)
    }

    #[tracing::instrument(
        name = "asian_option.geometric_bs.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        price(
            instrument,
            market,
            as_of,
            AveragingMethod::Geometric,
            self.key().model,
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        price_raw(
            instrument,
            market,
            as_of,
            AveragingMethod::Geometric,
            self.key().model,
        )
    }
}

/// Arithmetic Asian option semi-analytical pricer (Turnbull-Wakeman).
pub struct AsianOptionSemiAnalyticalTwPricer;

impl Pricer for AsianOptionSemiAnalyticalTwPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::AsianOption, ModelKey::AsianTurnbullWakeman)
    }

    #[tracing::instrument(
        name = "asian_option.turnbull_wakeman.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        price(
            instrument,
            market,
            as_of,
            AveragingMethod::Arithmetic,
            self.key().model,
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        price_raw(
            instrument,
            market,
            as_of,
            AveragingMethod::Arithmetic,
            self.key().model,
        )
    }
}
