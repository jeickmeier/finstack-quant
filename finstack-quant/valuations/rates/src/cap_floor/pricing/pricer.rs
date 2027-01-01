//! Pricing and metric helpers for interest-rate instruments.
//!
use crate::cap_floor::pricing::CapletFloorletInputs;
use crate::cap_floor::pricing::projection::{UnpaidCaplet, unpaid_caplets};
use crate::cap_floor::{CapFloor, CapFloorVolType};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Resolve the quote convention once for pricing, inversion and analytic risk.
pub(crate) fn resolve_caplet_volatility(
    cap_floor: &CapFloor,
    curves: &MarketContext,
    expiry: f64,
    strike: f64,
) -> finstack_quant_core::Result<crate::vol_resolution::ResolvedVolatility> {
    use crate::vol_resolution::{QuoteSelection, VolatilityRequest, resolve_volatility};
    use finstack_quant_models::volatility::VolatilityConvention;
    let convention = match cap_floor.vol_type {
        CapFloorVolType::Normal => QuoteSelection::Exact(VolatilityConvention::Normal),
        CapFloorVolType::Lognormal => QuoteSelection::Exact(VolatilityConvention::Lognormal),
        CapFloorVolType::ShiftedLognormal => {
            QuoteSelection::Exact(VolatilityConvention::ShiftedLognormal {
                shift: cap_floor.resolved_vol_shift(),
            })
        }
    };
    resolve_volatility(
        &cap_floor.instrument_pricing_overrides.market_quotes,
        curves,
        cap_floor.vol_surface_id.as_str(),
        VolatilityRequest {
            expiry,
            tenor: None,
            strike,
            convention,
            clamp: false,
            required_cube_clock: None,
        },
    )
}

/// Price in the resolved quote convention without conversion or rate fallback.
pub(crate) fn price_caplet_quote(
    inputs: CapletFloorletInputs,
    quote: crate::vol_resolution::ResolvedVolatility,
) -> finstack_quant_core::Result<Money> {
    let ccy = inputs.currency;
    let pv = price_caplet_quote_raw(inputs, quote)?;
    Money::from_model_value(pv, ccy)
}

pub(crate) fn price_caplet_quote_raw(
    inputs: CapletFloorletInputs,
    quote: crate::vol_resolution::ResolvedVolatility,
) -> finstack_quant_core::Result<f64> {
    use crate::cap_floor::pricing::{black, normal};
    use finstack_quant_models::volatility::VolatilityConvention;
    // Validate the quote in product units but retain the original legs.
    quote.model_rates(inputs.forward, inputs.strike)?;
    let inputs = CapletFloorletInputs {
        sigma: quote.sigma,
        ..inputs
    };
    match quote.convention {
        VolatilityConvention::Normal => normal::price_caplet_floorlet_raw(inputs),
        VolatilityConvention::Lognormal => black::price_caplet_floorlet_raw(inputs, None),
        VolatilityConvention::ShiftedLognormal { shift } => {
            black::price_caplet_floorlet_raw(inputs, Some(shift))
        }
    }
}

#[cfg(test)]
pub(crate) fn price_cap_floor(
    cap_floor: &CapFloor,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    let pv = price_cap_floor_raw(cap_floor, curves, as_of)?;
    Money::new(pv, cap_floor.notional.currency())
}

pub(crate) fn price_cap_floor_raw(
    cap_floor: &CapFloor,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    use crate::vol_resolution::ResolvedVolatility;
    use finstack_quant_models::volatility::VolatilityConvention;

    cap_floor.validate_for_pricing()?;

    let mut total_pv = 0.0;
    let is_cap = cap_floor.rate_option_type.is_cap();
    for caplet in unpaid_caplets(cap_floor, curves, as_of)? {
        let UnpaidCaplet {
            inputs: resolved_inputs,
            forward,
            strike,
        } = caplet?;
        let projection = &resolved_inputs.coupon;

        let fixing_date = projection.fixing_date;
        // No option time remains on or after the contractual fixing date.
        // Earlier fixings are observed; under the explicit start-of-day policy,
        // a same-day unpublished fixing is projected but priced intrinsically.
        let has_no_option_time = fixing_date <= as_of;
        let effective_t_fix = if has_no_option_time {
            0.0
        } else {
            resolved_inputs.time_to_fixing
        };

        let df = resolved_inputs.discount_factor;
        let quote = if !has_no_option_time {
            resolve_caplet_volatility(cap_floor, curves, effective_t_fix, strike)?
        } else {
            ResolvedVolatility {
                sigma: 0.0,
                convention: VolatilityConvention::Normal,
            }
        };
        let tau = projection.accrual_year_fraction;

        let inputs = CapletFloorletInputs {
            is_cap,
            notional: cap_floor.notional.amount(),
            strike,
            forward,
            discount_factor: df,
            sigma: quote.sigma,
            time_to_fixing: effective_t_fix,
            accrual_year_fraction: tau,
            currency: cap_floor.notional.currency(),
        };
        let leg_pv = price_caplet_quote_raw(inputs, quote)?;
        total_pv += leg_pv;
    }

    Ok(total_pv)
}

/// Black76 cap/floor pricer.
pub(crate) struct SimpleCapFloorBlackPricer;

/// Normal (Bachelier) cap/floor pricer.
pub(crate) struct SimpleCapFloorNormalPricer;

impl Pricer for SimpleCapFloorBlackPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CapFloor, ModelKey::Black76)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cap_floor = finstack_quant_valuations_core::pricer::expect_inst::<CapFloor>(
            instrument,
            InstrumentType::CapFloor,
        )?;
        if cap_floor.vol_type == CapFloorVolType::Normal {
            return Err(finstack_quant_core::Error::Validation(
                "ModelKey::Black76 requires Lognormal or ShiftedLognormal CapFloorVolType, got Normal"
                    .to_string(),
            )
            .into());
        }
        let pv = cap_floor.base_value(market, as_of)?;
        Ok(ValuationResult::stamped(cap_floor.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cap_floor = finstack_quant_valuations_core::pricer::expect_inst::<CapFloor>(
            instrument,
            InstrumentType::CapFloor,
        )?;
        if cap_floor.vol_type == CapFloorVolType::Normal {
            return Err(finstack_quant_core::Error::Validation(
                "ModelKey::Black76 requires Lognormal or ShiftedLognormal CapFloorVolType, got Normal"
                    .to_string(),
            )
            .into());
        }
        Ok(cap_floor.base_value_raw_with_currency(market, as_of)?)
    }
}

impl Pricer for SimpleCapFloorNormalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CapFloor, ModelKey::Normal)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cap_floor = finstack_quant_valuations_core::pricer::expect_inst::<CapFloor>(
            instrument,
            InstrumentType::CapFloor,
        )?;
        if cap_floor.vol_type != CapFloorVolType::Normal {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ModelKey::Normal requires CapFloorVolType::Normal, got {:?}",
                cap_floor.vol_type
            ))
            .into());
        }
        let pv = cap_floor.base_value(market, as_of)?;
        Ok(ValuationResult::stamped(cap_floor.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cap_floor = finstack_quant_valuations_core::pricer::expect_inst::<CapFloor>(
            instrument,
            InstrumentType::CapFloor,
        )?;
        if cap_floor.vol_type != CapFloorVolType::Normal {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ModelKey::Normal requires CapFloorVolType::Normal, got {:?}",
                cap_floor.vol_type
            ))
            .into());
        }
        Ok(cap_floor.base_value_raw_with_currency(market, as_of)?)
    }
}
