//! Dated commodity Asian pricing under a single lognormal factor.
//!
//! The price curve supplies a forward for each pending contractual date.
//! The shared Asian model prices one unit, discounted at the payment date.
//! The instrument owns observation eligibility, market selection and quantity.

use crate::commodity::commodity_asian_option::types::CommodityAsianOption;
use crate::exotics::asian_option::pricer::schedule::observed_fixings;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::closed_form::{AsianPriceParams, AsianProjection, asian_option_price};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Present value for a commodity Asian option.
pub(crate) fn compute_pv(
    inst: &CommodityAsianOption,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let raw = compute_pv_raw(inst, market, as_of)?;
    Money::from_model_value(raw, inst.underlying.currency)
}

/// Raw full-precision present value for a commodity Asian option.
pub(crate) fn compute_pv_raw(
    inst: &CommodityAsianOption,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    inst.validate_structure()?;
    let pay_date = inst.effective_payment_date();
    if !inst.cash_is_payable(as_of)? {
        return Ok(0.0);
    }
    let known = market.get_information_date(as_of);
    inst.validate_past_fixings(known)?;
    let observed_fixings = observed_fixings(&inst.past_fixings, known);
    let pending = &inst.fixing_dates[observed_fixings.len()..];
    let model_time = |date| {
        inst.day_count
            .year_fraction(as_of, date, DayCountContext::default())
    };
    let expiry_time = if as_of >= inst.expiry {
        0.0
    } else {
        model_time(inst.expiry)?
    };

    let mut projected_fixings = Vec::with_capacity(pending.len());
    let volatility = if pending.is_empty() {
        // The realized claim needs no forecast or volatility source.
        0.0
    } else {
        let curve = market.get_price_curve(&inst.forward_curve_id)?;
        for &date in pending {
            let time = model_time(date)?;
            if !time.is_finite() || time <= 0.0 {
                return Err(Error::Validation(format!(
                    "CommodityAsianOption '{}' pending fixing {date} requires a positive model time",
                    inst.id
                )));
            }
            projected_fixings.push(AsianProjection {
                time,
                forward: curve.price_on_date(date)?,
            });
        }
        resolve_sigma_at(
            &inst.instrument_pricing_overrides.market_quotes,
            market,
            inst.vol_surface_id.as_str(),
            expiry_time,
            inst.strike,
            inst.instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            Some((as_of, inst.expiry)),
        )?
    };

    // Discount once to the actual payment date; same-day unpaid cash uses factor 1.
    let payment_df = if as_of == pay_date {
        1.0
    } else {
        market
            .get_discount(&inst.discount_curve_id)?
            .df_between_dates(as_of, pay_date)?
    };
    let price = asian_option_price(&AsianPriceParams {
        strike: inst.strike,
        option_type: inst.option_type,
        averaging: inst.averaging_method,
        volatility,
        payment_time: expiry_time,
        payment_df,
        observed_fixings,
        projected_fixings,
    })?;
    Ok(inst.position.sign() * price * inst.quantity)
}

/// Exact discrete Kemna–Vorst pricer for geometric commodity Asian options.
///
/// Registered under [`ModelKey::AsianGeometricBS`]. Rejects arithmetic contracts.
pub struct CommodityAsianGeometricPricer;

impl Pricer for CommodityAsianGeometricPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::CommodityAsianOption,
            ModelKey::AsianGeometricBS,
        )
    }

    #[tracing::instrument(
        name = "commodity_asian_option.geometric.price_dyn",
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
        let asian =
            expect_inst::<CommodityAsianOption>(instrument, InstrumentType::CommodityAsianOption)?;
        if asian.averaging_method
            != finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Geometric
        {
            return Err(PricingError::from(Error::Validation(format!(
                "CommodityAsianOption '{}' uses {:?} averaging and cannot be priced with asian_geometric_bs",
                asian.id, asian.averaging_method
            ))));
        }

        let pv = compute_pv(asian, market, as_of)?;

        Ok(ValuationResult::stamped(asian.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let asian =
            expect_inst::<CommodityAsianOption>(instrument, InstrumentType::CommodityAsianOption)?;
        if asian.averaging_method
            != finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Geometric
        {
            return Err(PricingError::from(Error::Validation(format!(
                "CommodityAsianOption '{}' uses {:?} averaging and cannot be priced with asian_geometric_bs",
                asian.id, asian.averaging_method
            ))));
        }
        Ok((
            compute_pv_raw(asian, market, as_of)?,
            asian.underlying.currency,
        ))
    }
}

/// Turnbull–Wakeman two-moment lognormal fit for arithmetic commodity Asian options.
///
/// Registered under [`ModelKey::AsianTurnbullWakeman`]. Rejects geometric contracts.
pub struct CommodityAsianTurnbullWakemanPricer;

impl Pricer for CommodityAsianTurnbullWakemanPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::CommodityAsianOption,
            ModelKey::AsianTurnbullWakeman,
        )
    }

    #[tracing::instrument(
        name = "commodity_asian_option.turnbull_wakeman.price_dyn",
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
        let asian =
            expect_inst::<CommodityAsianOption>(instrument, InstrumentType::CommodityAsianOption)?;
        if asian.averaging_method
            != finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Arithmetic
        {
            return Err(PricingError::from(Error::Validation(format!(
                "CommodityAsianOption '{}' uses {:?} averaging and cannot be priced with asian_turnbull_wakeman",
                asian.id, asian.averaging_method
            ))));
        }

        let pv = compute_pv(asian, market, as_of)?;

        Ok(ValuationResult::stamped(asian.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let asian =
            expect_inst::<CommodityAsianOption>(instrument, InstrumentType::CommodityAsianOption)?;
        if asian.averaging_method
            != finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Arithmetic
        {
            return Err(PricingError::from(Error::Validation(format!(
                "CommodityAsianOption '{}' uses {:?} averaging and cannot be priced with asian_turnbull_wakeman",
                asian.id, asian.averaging_method
            ))));
        }
        Ok((
            compute_pv_raw(asian, market, as_of)?,
            asian.underlying.currency,
        ))
    }
}
