//! FX barrier option state resolution and market input assembly.

use crate::fx_barrier_option::types::{FxBarrierObservation, FxBarrierOption};
use crate::market_inputs::{
    FxOptionInputRequest, FxOptionInputs, FxSpotBasis, collect_fx_option_inputs_at_spot,
};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::PayoutTiming;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use finstack_quant_valuations_core::instruments::{Monitoring, PaymentDisposition, SettlementType};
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
    let start = inst.monitoring_start_date.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "FxBarrierOption requires monitoring_start_date".to_string(),
        )
    })?;
    if let Some(obs) = &inst.barrier_observation {
        obs.validate_at(as_of, &inst.monitoring, start, inst.expiry)?;
    }
    if inst.payment_status == Some(PaymentDisposition::Discharged)
        && as_of >= inst.payment_date
        && inst.at_hit_payment.is_none()
    {
        return Ok(());
    }
    let has_past_monitoring = match &inst.monitoring {
        Monitoring::Continuous => as_of > start,
        Monitoring::Discrete { observation_dates } => {
            observation_dates.iter().any(|date| *date < as_of)
        }
    };
    if has_past_monitoring && inst.barrier_observation.is_none() {
        return Err(finstack_quant_core::Error::Validation(
            "Seasoned FX barrier option requires barrier_observation after monitoring starts"
                .to_string(),
        ));
    }
    Ok(())
}

/// Resolve valuation-date cash FX rate `X_V` using the barrier option's `spot_basis`.
pub(crate) fn cash_fx_rate(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    let raw = resolve_fx_spot(inst, curves, as_of)?;
    if matches!(inst.spot_basis, FxSpotBasis::Cash) {
        return Ok(raw);
    }
    let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
    let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
    let (cash_fx, _, _) =
        inst.spot_basis
            .cash_rate(raw, domestic.as_ref(), foreign.as_ref(), as_of)?;
    Ok(cash_fx)
}

/// Resolve the authoritative expiry FX fixing on or after `inst.expiry`.
pub(crate) fn resolve_expiry_fixing(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if let Some(fixing) = inst.observed_fixing {
        finstack_quant_core::validation::validate_f64_positive(
            fixing,
            "FxBarrierOption observed_fixing",
        )?;
        return Ok(fixing);
    }
    if as_of == inst.expiry {
        return resolve_fx_spot(inst, curves, as_of);
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "Post-expiry active FX barrier option '{}' requires observed_fixing or discharged payment_status at {as_of}",
        inst.id
    )))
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
        spot_basis: inst.spot_basis,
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

/// Live market inputs plus expiry-to-payment discount ratios.
pub(super) struct FxBarrierLiveInputs {
    /// Option inputs on `[as_of, expiry]` with `spot` bridged to cash FX.
    pub(super) option: FxOptionInputs,
    /// Quote discount ratio `D_Q(expiry, payment_date)`.
    pub(super) d_q_lag: f64,
    /// Base discount ratio `D_B(expiry, payment_date)`.
    pub(super) d_b_lag: f64,
}

/// FX barrier state at a valuation date.
pub(super) enum BarrierState {
    /// Total signed quote-currency value fixed by the observed barrier / expiry state.
    Fixed(Money),
    /// Live market inputs for a model price.
    Live(FxBarrierLiveInputs),
}

fn delivery_lag_factors(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
    df_dom_exp: f64,
    df_for_exp: f64,
) -> finstack_quant_core::Result<(f64, f64)> {
    if inst.payment_date == inst.expiry {
        return Ok((1.0, 1.0));
    }
    let dom = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
    let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
    let df_dom_pay = dom.df_between_dates(as_of, inst.payment_date)?;
    let df_for_pay = foreign.df_between_dates(as_of, inst.payment_date)?;
    let d_q_lag = df_dom_pay / df_dom_exp;
    let d_b_lag = df_for_pay / df_for_exp;
    finstack_quant_core::validation::validate_f64_positive(
        d_q_lag,
        "FxBarrierOption quote delivery lag factor",
    )?;
    finstack_quant_core::validation::validate_f64_positive(
        d_b_lag,
        "FxBarrierOption base delivery lag factor",
    )?;
    Ok((d_q_lag, d_b_lag))
}

/// Settle expired and knocked-out contracts without requiring volatility inputs,
/// otherwise resolve spot and market inputs for knocked-in or live pricing.
pub(super) fn barrier_state(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<BarrierState> {
    validate_monitoring_state(inst, as_of)?;
    let sign = inst.position.sign();
    if let (Some(payment), Some(amount)) = (inst.at_hit_payment, inst.rebate) {
        let signed = Money::from_model_value(sign * amount.amount(), inst.quote_currency)?;
        return payment
            .value(
                signed,
                curves,
                inst.domestic_discount_curve_id.as_str(),
                as_of,
            )
            .map(BarrierState::Fixed);
    }
    if inst.payment_status == Some(PaymentDisposition::Discharged) && as_of >= inst.payment_date {
        return Ok(BarrierState::Fixed(Money::zero(inst.quote_currency)));
    }
    let is_breached = inst
        .barrier_observation
        .as_ref()
        .map(FxBarrierObservation::is_breached);
    let known_knockout = is_breached == Some(true) && inst.barrier_type.is_knock_out();
    let inactive_knockin = (as_of >= inst.expiry || inst.monitoring.closed_before(as_of))
        && is_breached == Some(false)
        && inst.barrier_type.is_knock_in();

    let deferred_rebate_value =
        |live_immediate_hit: bool| -> finstack_quant_core::Result<BarrierState> {
            let cash = inst
                .rebate
                .unwrap_or_else(|| Money::zero(inst.quote_currency));
            if cash.amount() == 0.0 {
                if inst.payment_status == Some(PaymentDisposition::Discharged)
                    && inst.payment_date > as_of
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "future cash due {} cannot be discharged at {as_of}",
                        inst.payment_date
                    )));
                }
                return Ok(BarrierState::Fixed(Money::zero(inst.quote_currency)));
            }
            if live_immediate_hit && inst.rebate_timing == Some(PayoutTiming::AtHit) {
                return Money::from_model_value(sign * cash.amount(), inst.quote_currency)
                    .map(BarrierState::Fixed);
            }
            if !PaymentDisposition::payable(inst.payment_status, inst.payment_date, as_of)? {
                return Ok(BarrierState::Fixed(Money::zero(inst.quote_currency)));
            }
            if as_of == inst.payment_date {
                return Money::from_model_value(sign * cash.amount(), inst.quote_currency)
                    .map(BarrierState::Fixed);
            }
            let df = curves
                .get_discount(inst.domestic_discount_curve_id.as_str())?
                .df_between_dates(as_of, inst.payment_date)?;
            Money::from_model_value(sign * cash.amount() * df, inst.quote_currency)
                .map(BarrierState::Fixed)
        };

    if known_knockout || inactive_knockin {
        return deferred_rebate_value(false);
    }

    if as_of >= inst.expiry {
        let barrier_hit = is_breached.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Expired FX barrier option requires barrier_observation to determine realized payoff"
                    .to_string(),
            )
        })?;
        // Inactive paths (known knockout / inactive knock-in) were handled above;
        // reaching here means the option is active at expiry.
        if barrier_hit != inst.barrier_type.is_knock_in() {
            return deferred_rebate_value(false);
        }
        let fixing = resolve_expiry_fixing(inst, curves, as_of)?;
        let intrinsic = inst.option_type.intrinsic(fixing, inst.strike);
        if intrinsic == 0.0 {
            if inst.payment_status == Some(PaymentDisposition::Discharged)
                && inst.payment_date > as_of
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "future cash due {} cannot be discharged at {as_of}",
                    inst.payment_date
                )));
            }
            return Ok(BarrierState::Fixed(Money::zero(inst.quote_currency)));
        }
        if !PaymentDisposition::payable(inst.payment_status, inst.payment_date, as_of)? {
            return Ok(BarrierState::Fixed(Money::zero(inst.quote_currency)));
        }
        let pv = match inst.settlement_type {
            SettlementType::Cash => {
                let df_q = if as_of == inst.payment_date {
                    1.0
                } else {
                    curves
                        .get_discount(inst.domestic_discount_curve_id.as_str())?
                        .df_between_dates(as_of, inst.payment_date)?
                };
                sign * intrinsic * inst.notional.amount() * df_q
            }
            SettlementType::Physical => {
                let call_sign = match inst.option_type {
                    OptionType::Call => 1.0,
                    OptionType::Put => -1.0,
                };
                let base_amount = sign * call_sign * inst.notional.amount();
                let quote_amount = -base_amount * inst.strike;
                let (df_q, df_b) = if as_of == inst.payment_date {
                    (1.0, 1.0)
                } else {
                    (
                        curves
                            .get_discount(inst.domestic_discount_curve_id.as_str())?
                            .df_between_dates(as_of, inst.payment_date)?,
                        curves
                            .get_discount(inst.foreign_discount_curve_id.as_str())?
                            .df_between_dates(as_of, inst.payment_date)?,
                    )
                };
                let cash_fx = cash_fx_rate(inst, curves, as_of)?;
                base_amount * cash_fx * df_b + quote_amount * df_q
            }
        };
        return Money::from_model_value(pv, inst.quote_currency).map(BarrierState::Fixed);
    }

    if inst.payment_status == Some(PaymentDisposition::Discharged) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "future cash due {} cannot be discharged at {as_of}",
            inst.payment_date
        )));
    }

    let t = inst
        .day_count
        .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
    if t <= 0. {
        return Err(finstack_quant_core::Error::Validation(
            "live FX barrier needs positive model time".into(),
        ));
    }
    let raw_spot = resolve_fx_spot(inst, curves, as_of)?;
    let cash_spot = if matches!(inst.spot_basis, FxSpotBasis::Cash) {
        raw_spot
    } else {
        cash_fx_rate(inst, curves, as_of)?
    };
    if inst.barrier_type.is_knock_out()
        && inst.monitoring.observes(as_of, inst.monitoring_start_date)
        && (if inst.barrier_type.is_up() {
            cash_spot >= inst.barrier
        } else {
            cash_spot <= inst.barrier
        })
    {
        return deferred_rebate_value(true);
    }
    let inputs = collect_fx_barrier_inputs(inst, curves, as_of, raw_spot)?;
    let (d_q_lag, d_b_lag) =
        delivery_lag_factors(inst, curves, as_of, inputs.df_domestic, inputs.df_foreign)?;
    if is_breached == Some(true) || inst.monitoring.closed_before(as_of) {
        let (eff_strike, opt_scale) = match inst.settlement_type {
            SettlementType::Cash => (inst.strike, d_q_lag),
            SettlementType::Physical => (inst.strike * d_q_lag / d_b_lag, d_b_lag),
        };
        let vanilla = bs_price(&OptionMarketParams {
            spot: inputs.spot,
            strike: eff_strike,
            rate: inputs.r_domestic,
            dividend_yield: inputs.r_foreign,
            volatility: inputs.sigma,
            time_to_expiry: inputs.t,
            option_type: inst.option_type,
        })?;
        return Money::from_model_value(
            sign * opt_scale * vanilla * inst.notional.amount(),
            inst.quote_currency,
        )
        .map(BarrierState::Fixed);
    }
    Ok(BarrierState::Live(FxBarrierLiveInputs {
        option: inputs,
        d_q_lag,
        d_b_lag,
    }))
}
