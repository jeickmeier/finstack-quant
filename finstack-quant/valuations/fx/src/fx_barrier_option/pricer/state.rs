//! FX barrier option state resolution and market input assembly.

use crate::fx_barrier_option::types::FxBarrierOption;
use crate::market_inputs::{
    FxOptionInputRequest, FxOptionInputs, collect_fx_option_inputs_at_spot,
};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::OptionMarketParams;
use finstack_quant_valuations_core::instruments::Monitoring;
use finstack_quant_valuations_core::pricer::{ModelKey, PricingErrorContext};

pub(super) fn barrier_pricing_context(
    inst: &FxBarrierOption,
    model: ModelKey,
) -> PricingErrorContext {
    let mut context = PricingErrorContext::from_instrument(inst)
        .model(model)
        .curve_ids([
            inst.domestic_discount_curve_id.as_str(),
            inst.foreign_discount_curve_id.as_str(),
            inst.vol_surface_id.as_str(),
        ]);
    if let Some(spot_id) = &inst.fx_spot_id {
        context = context.curve_id(spot_id.as_str());
    }
    context
}

pub(super) fn validate_monitoring_state(
    inst: &FxBarrierOption,
    as_of: Date,
) -> finstack_quant_core::Result<()> {
    inst.validate()?;
    let has_past_monitoring = match &inst.monitoring {
        Monitoring::Continuous => {
            let start = inst.monitoring_start_date.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "FxBarrierOption requires monitoring_start_date".to_string(),
                )
            })?;
            as_of > start
        }
        Monitoring::Discrete { observation_dates } => {
            observation_dates.iter().any(|date| *date < as_of)
        }
    };
    if inst.observed_barrier_breached == Some(true)
        && match &inst.monitoring {
            Monitoring::Continuous => inst
                .monitoring_start_date
                .is_some_and(|start| start > as_of),
            Monitoring::Discrete { observation_dates } => {
                !observation_dates.iter().any(|d| *d <= as_of)
            }
        }
    {
        return Err(finstack_quant_core::Error::Validation(
            "FX barrier hit before monitoring start".into(),
        ));
    }
    if has_past_monitoring && as_of <= inst.expiry && inst.observed_barrier_breached.is_none() {
        return Err(finstack_quant_core::Error::Validation(
            "Seasoned FX barrier option requires observed_barrier_breached after monitoring starts"
                .to_string(),
        ));
    }
    Ok(())
}

pub(super) fn expired_barrier_value_per_unit(
    inst: &FxBarrierOption,
    spot: f64,
) -> finstack_quant_core::Result<f64> {
    let strike = inst.strike;
    let barrier_hit = inst.observed_barrier_breached.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Expired FX barrier option requires `observed_barrier_breached` to determine realized payoff"
                .to_string(),
        )
    })?;
    let intrinsic = match inst.option_type {
        finstack_quant_models::types::OptionType::Call => (spot - strike).max(0.0),
        finstack_quant_models::types::OptionType::Put => (strike - spot).max(0.0),
    };
    // The separate dated claim resolver handles at-hit cash.
    if barrier_hit == inst.barrier_type.is_knock_in() {
        return Ok(intrinsic);
    }
    inst.validate()?;
    match inst.rebate_terms_per_unit() {
        Some((amount, finstack_quant_core::types::PayoutTiming::AtExpiry)) => Ok(amount),
        Some((amount, _)) if amount != 0. => match inst.at_hit_payment {
            Some(finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
                discharge_date,
                ..
            }) if discharge_date <= inst.expiry => Ok(0.),
            _ => Err(finstack_quant_core::Error::Validation(
                "at-hit cash requires dated settlement".into(),
            )),
        },
        _ => Ok(0.),
    }
}

/// FX spot from the `fx_spot_id` scalar when set, else the FX matrix.
pub(crate) fn resolve_fx_spot(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    crate::market_inputs::resolve_fx_spot(
        curves,
        as_of,
        inst.base_currency,
        inst.quote_currency,
        inst.fx_spot_id.as_ref(),
        "FxBarrierOption",
    )
}

pub(crate) fn input_request<'a>(
    inst: &'a FxBarrierOption,
    curves: &'a MarketContext,
    as_of: Date,
) -> FxOptionInputRequest<'a> {
    FxOptionInputRequest {
        market: curves,
        as_of,
        base_currency: inst.base_currency,
        quote_currency: inst.quote_currency,
        expiry: inst.expiry,
        delivery: inst.expiry,
        spot_basis: crate::market_inputs::FxSpotBasis::Cash,
        day_count: inst.day_count,
        domestic_discount_curve_id: &inst.domestic_discount_curve_id,
        foreign_discount_curve_id: &inst.foreign_discount_curve_id,
        vol_surface_id: inst.vol_surface_id.as_str(),
        vol_strike: Some(inst.strike),
        instrument_pricing_overrides: &inst.instrument_pricing_overrides,
        spot_id: inst.fx_spot_id.as_ref(),
        rate_context: "FxBarrierOption",
    }
}

/// Live FX barrier inputs at an already resolved `spot`.
pub(super) fn collect_fx_barrier_inputs(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
    spot: f64,
) -> finstack_quant_core::Result<FxOptionInputs> {
    collect_fx_option_inputs_at_spot(input_request(inst, curves, as_of), spot)
}

/// FX barrier state at a valuation date on or before expiry.
pub(super) enum BarrierState {
    /// Total quote-currency value fixed by the observed barrier state.
    Fixed(Money),
    /// Live market inputs for a model price.
    Live(FxOptionInputs),
}

/// Settle expired and knocked-out contracts without requiring volatility inputs,
/// otherwise resolve spot and market inputs for knocked-in or live pricing.
pub(super) fn barrier_state(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<BarrierState> {
    validate_monitoring_state(inst, as_of)?;
    if let (Some(payment), Some(amount)) = (inst.at_hit_payment, inst.rebate) {
        return payment
            .value(
                amount,
                curves,
                inst.domestic_discount_curve_id.as_str(),
                as_of,
            )
            .map(BarrierState::Fixed);
    }
    if as_of > inst.expiry {
        return Ok(BarrierState::Fixed(Money::zero(inst.quote_currency)));
    }
    let known_knockout =
        inst.observed_barrier_breached == Some(true) && inst.barrier_type.is_knock_out();
    let inactive_knockin = (as_of == inst.expiry || inst.monitoring.closed_before(as_of))
        && inst.observed_barrier_breached == Some(false)
        && inst.barrier_type.is_knock_in();
    let rebate_value = || {
        let cash = inst
            .rebate
            .unwrap_or_else(|| Money::zero(inst.quote_currency));
        if as_of == inst.expiry
            || cash.amount() == 0.
            || inst.rebate_timing == Some(finstack_quant_core::types::PayoutTiming::AtHit)
        {
            return Ok(BarrierState::Fixed(cash));
        }
        let df = curves
            .get_discount(inst.domestic_discount_curve_id.as_str())?
            .df_between_dates(as_of, inst.expiry)?;
        Money::from_model_value(cash.amount() * df, inst.quote_currency).map(BarrierState::Fixed)
    };
    if known_knockout || inactive_knockin {
        return rebate_value();
    }
    if as_of == inst.expiry {
        let spot = resolve_fx_spot(inst, curves, as_of)?;
        return Ok(BarrierState::Fixed(notional_value(
            inst,
            expired_barrier_value_per_unit(inst, spot)?,
        )?));
    }
    let t = inst
        .day_count
        .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
    if t <= 0. {
        return Err(finstack_quant_core::Error::Validation(
            "live FX barrier needs positive model time".into(),
        ));
    }
    let spot = resolve_fx_spot(inst, curves, as_of)?;
    if inst.barrier_type.is_knock_out()
        && inst.monitoring.observes(as_of, inst.monitoring_start_date)
        && (if inst.barrier_type.is_up() {
            spot >= inst.barrier
        } else {
            spot <= inst.barrier
        })
    {
        return rebate_value();
    }
    let inputs = collect_fx_barrier_inputs(inst, curves, as_of, spot)?;
    if inst.observed_barrier_breached == Some(true) || inst.monitoring.closed_before(as_of) {
        return Ok(BarrierState::Fixed(notional_value(
            inst,
            bs_price(&OptionMarketParams {
                spot: inputs.spot,
                strike: inst.strike,
                rate: inputs.r_domestic,
                dividend_yield: inputs.r_foreign,
                volatility: inputs.sigma,
                time_to_expiry: inputs.t,
                option_type: inst.option_type,
            })?,
        )?));
    }
    Ok(BarrierState::Live(inputs))
}

/// Scale a per-unit value by the base notional into quote currency.
pub(super) fn notional_value(
    inst: &FxBarrierOption,
    per_unit: f64,
) -> finstack_quant_core::Result<Money> {
    Money::from_model_value(per_unit * inst.notional.amount(), inst.quote_currency)
}
