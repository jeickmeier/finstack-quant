//! FX option pricer implementation using the Garman-Kohlhagen model.

use crate::fx_option::{FxOption, FxOptionDelivery};
use crate::market_inputs::{
    FxOptionInputRequest, FxOptionInputs, FxOptionInputsNoVol, collect_fx_option_inputs,
    collect_fx_option_inputs_no_vol,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::{bs_greeks, bs_price};
use finstack_quant_models::types::{OptionMarketParams, OptionType};

#[cfg(test)]
thread_local! {
    pub(crate) static COMPUTE_GREEKS_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Expiry fixes the exchange or cash claim. Payment cut governs same-day inclusion.
pub(super) enum OptionState {
    Live,
    CashDue { date: Date },
    Exchange { date: Date, base_amount: f64 },
    Closed,
}

pub(super) fn option_state(inst: &FxOption, as_of: Date) -> Result<OptionState> {
    inst.validate()?;
    if as_of < inst.expiry {
        return Ok(OptionState::Live);
    }
    let value_date = inst.delivery.value_date(inst.expiry);
    if !crate::market_inputs::cashflow_payable(inst.delivery.payment_status(), value_date, as_of)? {
        return Ok(OptionState::Closed);
    }
    match inst.delivery {
        FxOptionDelivery::CashAtExpiry { .. } => Ok(OptionState::CashDue { date: value_date }),
        FxOptionDelivery::Physical {
            exercised: Some(false),
            ..
        } => Ok(OptionState::Closed),
        FxOptionDelivery::Physical {
            exercised: None, ..
        } => Err(finstack_quant_core::Error::Validation(
            "deliverable FX option requires a confirmed exercise outcome at expiry".into(),
        )),
        FxOptionDelivery::Physical {
            date,
            exercised: Some(true),
            ..
        } => {
            let sign = match inst.option_type {
                OptionType::Call => 1.0,
                OptionType::Put => -1.0,
            };
            Ok(OptionState::Exchange {
                date,
                base_amount: sign * inst.notional.amount() * inst.delivery.position_sign(),
            })
        }
    }
}

/// Signed cash settlement amount for a cash-settled option at or after expiry.
pub(super) fn cash_settlement_amount(
    inst: &FxOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    let observed_fixing = match inst.delivery {
        FxOptionDelivery::CashAtExpiry {
            observed_fixing, ..
        } => observed_fixing,
        FxOptionDelivery::Physical { .. } => None,
    };
    let fixing = if let Some(rate) = observed_fixing {
        rate
    } else if as_of == inst.expiry {
        expiry_spot(inst, curves, as_of)?.0
    } else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "cash-settled FX option {} past expiry ({}) requires observed_fixing until payment",
            inst.id, inst.expiry
        )));
    };
    Ok(inst.option_type.intrinsic(fixing, inst.strike)
        * inst.notional.amount()
        * inst.delivery.position_sign())
}

/// Quote-currency PV of any unpaid booked premium obligation.
fn booked_premium_pv(inst: &FxOption, curves: &MarketContext, as_of: Date) -> Result<f64> {
    let Some(premium) = inst.booked_premium else {
        return Ok(0.0);
    };
    if !crate::market_inputs::cashflow_payable(premium.payment_status, premium.payment_date, as_of)?
        || premium.amount.amount() == 0.0
    {
        return Ok(0.0);
    }
    if premium.amount.currency() == inst.quote_currency {
        let df = curves
            .get_discount(inst.domestic_discount_curve_id.as_str())?
            .df_between_dates(as_of, premium.payment_date)?;
        Ok(premium.amount.amount() * df)
    } else {
        let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
        let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
        let df_base = foreign.df_between_dates(as_of, premium.payment_date)?;
        let quote_spot = input_request(inst, curves, as_of).spot()?;
        let (cash_fx, ..) =
            inst.spot_basis
                .cash_rate(quote_spot, domestic.as_ref(), foreign.as_ref(), as_of)?;
        Ok(premium.amount.amount() * df_base * cash_fx)
    }
}

fn exchange_inputs(
    inst: &FxOption,
    curves: &MarketContext,
    as_of: Date,
    date: Date,
) -> Result<crate::market_inputs::forward::FxForwardInputs> {
    crate::market_inputs::collect_fx_forward_inputs(crate::market_inputs::FxForwardRateRequest {
        market: curves,
        as_of,
        maturity: date,
        base_currency: inst.base_currency,
        quote_currency: inst.quote_currency,
        domestic_discount_curve_id: &inst.domestic_discount_curve_id,
        foreign_discount_curve_id: &inst.foreign_discount_curve_id,
        quoted_spot: None,
        spot_basis: inst.spot_basis,
        context: "FxOption physical exercise",
    })
}

/// Cash fixing, sensitivity to the active quote and foreign discount to
/// its value date. Same-day quotes require no curves or volatility.
pub(super) fn expiry_spot(
    inst: &FxOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<(f64, f64, f64)> {
    let quote = input_request(inst, curves, as_of).spot()?;
    match inst.spot_basis {
        crate::FxSpotBasis::ValueDate { date } if date != as_of => inst.spot_basis.cash_rate(
            quote,
            curves
                .get_discount(inst.domestic_discount_curve_id.as_str())?
                .as_ref(),
            curves
                .get_discount(inst.foreign_discount_curve_id.as_str())?
                .as_ref(),
            as_of,
        ),
        _ => Ok((quote, 1.0, 1.0)),
    }
}

fn spot_time(inst: &FxOption, as_of: Date) -> Result<f64> {
    match inst.spot_basis {
        crate::FxSpotBasis::Cash => Ok(0.0),
        crate::FxSpotBasis::ValueDate { date } => {
            inst.day_count
                .year_fraction(as_of, date, Default::default())
        }
    }
}

pub(crate) fn compute_pv(inst: &FxOption, curves: &MarketContext, as_of: Date) -> Result<Money> {
    let raw = compute_pv_raw(inst, curves, as_of)?;
    Money::from_model_value(raw, inst.quote_currency)
}

pub(crate) fn compute_pv_raw(inst: &FxOption, curves: &MarketContext, as_of: Date) -> Result<f64> {
    let prem_pv = booked_premium_pv(inst, curves, as_of)?;
    let option_pv = match option_state(inst, as_of)? {
        OptionState::Closed => 0.0,
        OptionState::Exchange { date, base_amount } => {
            let inputs = exchange_inputs(inst, curves, as_of, date)?;
            base_amount * (inputs.spot * inputs.df_foreign - inst.strike * inputs.df_domestic)
        }
        OptionState::CashDue { date } => {
            let amount = cash_settlement_amount(inst, curves, as_of)?;
            let df = if date == as_of {
                1.0
            } else {
                curves
                    .get_discount(inst.domestic_discount_curve_id.as_str())?
                    .df_between_dates(as_of, date)?
            };
            amount * df
        }
        OptionState::Live => {
            let signed_notional = inst.notional.amount() * inst.delivery.position_sign();
            let FxOptionInputs {
                spot,
                r_domestic: r_d,
                r_foreign: r_f,
                sigma,
                t,
                df_domestic,
                df_foreign,
                ..
            } = collect_fx_option_inputs(input_request(inst, curves, as_of))?;

            if t <= 0.0 {
                let intrinsic = inst
                    .option_type
                    .intrinsic(spot * df_foreign / df_domestic, inst.strike);
                intrinsic * df_domestic * signed_notional
            } else {
                let price = bs_price(&OptionMarketParams {
                    spot,
                    strike: inst.strike,
                    rate: r_d,
                    dividend_yield: r_f,
                    volatility: sigma,
                    time_to_expiry: t,
                    option_type: inst.option_type,
                })?;
                price * signed_notional
            }
        }
    };
    Ok(option_pv + prem_pv)
}

pub(crate) fn input_request<'a>(
    inst: &'a FxOption,
    curves: &'a MarketContext,
    as_of: Date,
) -> FxOptionInputRequest<'a> {
    FxOptionInputRequest {
        market: curves,
        as_of,
        base_currency: inst.base_currency,
        quote_currency: inst.quote_currency,
        expiry: inst.expiry,
        delivery: inst.delivery.value_date(inst.expiry),
        spot_basis: inst.spot_basis,
        day_count: inst.day_count,
        domestic_discount_curve_id: &inst.domestic_discount_curve_id,
        foreign_discount_curve_id: &inst.foreign_discount_curve_id,
        vol_surface_id: inst.vol_surface_id.as_str(),
        vol_strike: Some(inst.strike),
        instrument_pricing_overrides: &inst.instrument_pricing_overrides,
        spot_id: None,
        rate_context: "FxOption",
    }
}

pub(crate) fn implied_vol(
    inst: &FxOption,
    curves: &MarketContext,
    as_of: Date,
    target_price: f64,
    controls: &finstack_quant_models::closed_form::IvControls,
) -> Result<f64> {
    inst.validate()?;
    let FxOptionInputsNoVol {
        spot,
        r_domestic: r_d,
        r_foreign: r_f,
        t,
        ..
    } = collect_fx_option_inputs_no_vol(input_request(inst, curves, as_of))?;
    if spot <= 0.0 || inst.strike <= 0.0 || inst.notional.amount() <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Implied vol requires spot > 0, strike > 0, and notional > 0; got spot={spot}, strike={}, notional={}",
            inst.strike,
            inst.notional.amount()
        )));
    }

    let target_unit = target_price / (inst.notional.amount() * inst.delivery.position_sign());

    use finstack_quant_models::closed_form::{OptionModel, implied_vol};
    let model = OptionModel::BlackScholes {
        spot,
        strike: inst.strike,
        rate: r_d,
        div_yield: r_f,
        expiry: t,
        is_call: inst.option_type == finstack_quant_models::types::OptionType::Call,
    };
    implied_vol(&model, target_unit, controls)
}

/// The active quote and the hedge amount have different settlement dates.
/// Attributed rhos include the rate sensitivity of the quote-to-cash bridge.
fn exchange_greeks(
    inst: &FxOption,
    curves: &MarketContext,
    as_of: Date,
    date: Date,
    base_amount: f64,
) -> Result<FxOptionGreeks> {
    let inputs = exchange_inputs(inst, curves, as_of, date)?;
    let delivery_time = inst
        .day_count
        .year_fraction(as_of, date, Default::default())?;
    let spot_time = spot_time(inst, as_of)?;
    let delta_spot = base_amount * inputs.df_foreign / inputs.spot_base_df;
    let adjusted_forward = if inst.delta_convention.premium_currency == inst.base_currency {
        base_amount * inst.strike / inputs.forward_rate()
    } else {
        base_amount
    };
    let base_pv = base_amount * inputs.spot * inputs.df_foreign;
    let quote_pv = base_amount * inst.strike * inputs.df_domestic;
    Ok(FxOptionGreeks {
        delta: base_amount * inputs.df_foreign * inputs.spot_conversion,
        delta_spot,
        delta_forward: base_amount,
        delta_premium_adjusted_spot: adjusted_forward * inputs.df_foreign / inputs.spot_base_df,
        delta_premium_adjusted_forward: adjusted_forward,
        rho_domestic_bp: (delivery_time * quote_pv - spot_time * base_pv) * 1e-4,
        rho_foreign_bp: (spot_time - delivery_time) * base_pv * 1e-4,
        // The exchange is linear and has no volatility risk. Dated theta is
        // calculated by the registry through the last delivery date.
        ..Default::default()
    })
}

pub(crate) fn compute_greeks(
    inst: &FxOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<FxOptionGreeks> {
    #[cfg(test)]
    COMPUTE_GREEKS_CALLS.with(|count| count.set(count.get() + 1));
    match option_state(inst, as_of)? {
        OptionState::Closed => return Ok(FxOptionGreeks::default()),
        OptionState::Exchange { date, base_amount } => {
            return exchange_greeks(inst, curves, as_of, date, base_amount);
        }
        OptionState::Live => {}
        OptionState::CashDue { date } => {
            // Once an observed fixing locks the cash payoff, spot/vol risk is zero
            // and only domestic discounting to payment remains.
            if matches!(
                inst.delivery,
                FxOptionDelivery::CashAtExpiry {
                    observed_fixing: Some(_),
                    ..
                }
            ) {
                let amount = cash_settlement_amount(inst, curves, as_of)?;
                let (df, pay_time) = if date == as_of {
                    (1.0, 0.0)
                } else {
                    (
                        curves
                            .get_discount(inst.domestic_discount_curve_id.as_str())?
                            .df_between_dates(as_of, date)?,
                        inst.day_count
                            .year_fraction(as_of, date, Default::default())?,
                    )
                };
                return Ok(FxOptionGreeks {
                    rho_domestic_bp: -pay_time * amount * df * 1e-4,
                    ..FxOptionGreeks::default()
                });
            }
            // The cash payoff is unfixed on expiry day. Use the midpoint of its two slopes at the strike.
            let (spot, conversion, spot_base_df) = expiry_spot(inst, curves, as_of)?;
            let call_slope = match spot.total_cmp(&inst.strike) {
                std::cmp::Ordering::Less => 0.0,
                std::cmp::Ordering::Equal => 0.5,
                std::cmp::Ordering::Greater => 1.0,
            };
            let slope = match inst.option_type {
                OptionType::Call => call_slope,
                OptionType::Put => call_slope - 1.0,
            };
            let df_pay = if date == as_of {
                1.0
            } else {
                curves
                    .get_discount(inst.domestic_discount_curve_id.as_str())?
                    .df_between_dates(as_of, date)?
            };
            let delta = slope * inst.notional.amount() * inst.delivery.position_sign() * df_pay;
            let adjusted =
                if inst.delta_convention.premium_currency == inst.base_currency && slope != 0.0 {
                    inst.strike / spot * delta
                } else {
                    delta
                };
            let bridge_rho = spot_time(inst, as_of)? * spot * delta * 0.0001;
            let pay_time = if date == as_of {
                0.0
            } else {
                inst.day_count
                    .year_fraction(as_of, date, Default::default())?
            };
            let pv = inst.option_type.intrinsic(spot, inst.strike)
                * inst.notional.amount()
                * inst.delivery.position_sign()
                * df_pay;
            return Ok(FxOptionGreeks {
                delta: delta * conversion,
                delta_spot: delta / spot_base_df,
                delta_forward: delta,
                delta_premium_adjusted_spot: adjusted / spot_base_df,
                delta_premium_adjusted_forward: adjusted,
                rho_domestic_bp: -bridge_rho - pay_time * pv * 0.0001,
                rho_foreign_bp: bridge_rho,
                ..FxOptionGreeks::default()
            });
        }
    }
    let FxOptionInputs {
        spot,
        r_domestic: r_d,
        r_foreign: r_f,
        sigma,
        t,
        spot_conversion,
        ..
    } = collect_fx_option_inputs(input_request(inst, curves, as_of))?;
    if t == 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "live FX option Greeks are unavailable at zero expiry".into(),
        ));
    }
    let day_count = inst.day_count;
    let spot_time = spot_time(inst, as_of)?;
    let spot_base_df = match inst.spot_basis {
        crate::FxSpotBasis::Cash => 1.0,
        crate::FxSpotBasis::ValueDate { date } => curves
            .get_discount(inst.foreign_discount_curve_id.as_str())?
            .df_between_dates(as_of, date)?,
    };
    let scale = inst.notional.amount() * inst.delivery.position_sign();
    let premium_in_base = inst.delta_convention.premium_currency == inst.base_currency;

    let greeks_unit = bs_greeks(&OptionMarketParams {
        spot,
        strike: inst.strike,
        rate: r_d,
        volatility: sigma,
        time_to_expiry: t,
        dividend_yield: r_f,
        option_type: inst.option_type,
    })?
    .ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "live FX option Greeks are unavailable at zero volatility or expiry".into(),
        )
    })?;
    let (d1, d2) =
        finstack_quant_models::closed_form::d1_d2(spot, inst.strike, r_d, sigma, t, r_f)?;
    // Use the put tail directly. Subtracting one from a positive-tail
    // CDF loses the entire hedge once the CDF rounds to one.
    let sign = match inst.option_type {
        OptionType::Call => 1.0,
        OptionType::Put => -1.0,
    };
    let delta_spot_unit = greeks_unit.get_delta() / spot_base_df;
    let delta_forward_unit =
        sign * finstack_quant_core::math::special_functions::norm_cdf(sign * d1)?;
    let signed_cdf_d2 = sign * finstack_quant_core::math::special_functions::norm_cdf(sign * d2)?;
    let exp_rd_t = (-r_d * t).exp();
    let delta_premium_adjusted_spot_unit = if premium_in_base {
        (inst.strike / spot) * exp_rd_t * signed_cdf_d2 / spot_base_df
    } else {
        delta_spot_unit
    };
    let forward = spot * ((r_d - r_f) * t).exp();
    let delta_premium_adjusted_forward_unit = if premium_in_base {
        (inst.strike / forward) * signed_cdf_d2
    } else {
        delta_forward_unit
    };

    let delivery_scale = day_count.year_fraction(
        as_of,
        inst.delivery.value_date(inst.expiry),
        Default::default(),
    )? / t;
    let bridge_rho = spot_time * spot * greeks_unit.get_delta() * scale * 0.0001;
    Ok(FxOptionGreeks {
        delta: greeks_unit.get_delta() * scale * spot_conversion,
        delta_spot: delta_spot_unit * scale,
        delta_forward: delta_forward_unit * scale,
        delta_premium_adjusted_spot: delta_premium_adjusted_spot_unit * scale,
        delta_premium_adjusted_forward: delta_premium_adjusted_forward_unit * scale,
        gamma: greeks_unit.get_gamma() * scale * spot_conversion * spot_conversion,
        vega: greeks_unit.get_vega() * scale / 100.0,
        theta: greeks_unit.get_theta() * scale
            / inst.metric_pricing_overrides.theta_days_per_year(),
        rho_domestic_bp: greeks_unit.get_rho_r() * scale * delivery_scale * 0.0001 - bridge_rho,
        rho_foreign_bp: greeks_unit.get_rho_q() * scale * delivery_scale * 0.0001 + bridge_rho,
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FxOptionGreeks {
    /// PV sensitivity `dPV/dS` per unit of the active spot quote.
    pub(crate) delta: f64,
    /// Unadjusted spot hedge amount in base currency (`dPV/dS / D_Q(V, P)`).
    pub(crate) delta_spot: f64,
    /// Forward delta `N(d1)` — the interbank G10 quoting convention.
    pub(crate) delta_forward: f64,
    /// Premium-adjusted spot delta under the instrument's premium currency.
    pub(crate) delta_premium_adjusted_spot: f64,
    /// Premium-adjusted forward delta under the instrument's premium currency.
    pub(crate) delta_premium_adjusted_forward: f64,
    pub(crate) gamma: f64,
    pub(crate) vega: f64,
    pub(crate) theta: f64,
    /// Quote PV per positive domestic basis point on the option model clock.
    pub(crate) rho_domestic_bp: f64,
    /// Quote PV per positive foreign basis point on the option model clock.
    pub(crate) rho_foreign_bp: f64,
}

#[cfg(test)]
mod delegation_tests {
    use super::*;
    use crate::fx_option::FxDeltaConvention;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::Instrument;
    use std::sync::Arc;
    use time::macros::date;

    fn build_market(as_of: Date) -> MarketContext {
        let usd_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let eur_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.990_049_833_749_168_1)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve");
        let vol_surface = VolSurface::builder("EURUSD-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[0.9, 1.0, 1.1, 1.2, 1.3])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .build()
            .expect("vol surface");
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("valid rate");
        let fx_matrix = FxMatrix::new(Arc::new(provider), None);

        MarketContext::new()
            .insert(usd_curve)
            .expect("insert market curve")
            .insert(eur_curve)
            .expect("insert market curve")
            .insert_surface(vol_surface)
            .insert_fx(fx_matrix)
    }

    fn build_option(expiry: Date) -> FxOption {
        FxOption::builder()
            .spot_basis(crate::FxSpotBasis::Cash)
            .delivery(crate::fx_option::FxOptionDelivery::cash_at_expiry())
            .id(InstrumentId::new("FX-OPTION-TEST"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.20)
            .option_type(OptionType::Call)
            .delta_convention(FxDeltaConvention::new(Currency::USD))
            .expiry(expiry)
            .day_count(DayCount::Act365F)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("fx option")
    }

    #[test]
    fn implied_vol_self_seeding_solver_recovers_market_vol() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let market = build_market(as_of);

        // QuantLib 1.43 Garman-Kohlhagen call, 15% volatility, 366 ACT/365F days.
        let target_price = 82_837.193_474_097_48;
        let pv = compute_pv(&option, &market, as_of).expect("pv");
        assert!((pv.amount() - target_price).abs() < 1e-8);
        let controls =
            finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
                .expect("iv controls");
        let implied =
            implied_vol(&option, &market, as_of, target_price, &controls).expect("implied vol");
        assert!(
            (implied - 0.15).abs() < 1e-6,
            "implied={implied} expected ~0.15"
        );
    }

    #[test]
    fn fx_option_pricer_compute_pv_matches_instrument_value() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let market = build_market(as_of);

        let via_pricer = compute_pv(&option, &market, as_of).expect("pricer pv");
        let via_instrument = option.value(&market, as_of).expect("instrument pv");

        assert!((via_pricer.amount() - via_instrument.amount()).abs() < 1e-10);
        assert_eq!(via_pricer.currency(), via_instrument.currency());
    }

    #[test]
    fn deep_put_preserves_both_hedge_tails() {
        // Offline 100-digit Gaussian integrals at S=1.20, K=0.30, one
        // ACT/365F year, 3% USD, 1% EUR, 15% vol and EUR 1m. Allow
        // 1e-12 relative for normal-tail and curve rounding.
        let as_of = date!(2025 - 01 - 01);
        let mut put = build_option(date!(2026 - 01 - 01));
        put.option_type = OptionType::Put;
        put.strike = 0.30;
        put.instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        let market = build_market(as_of);
        let quote = compute_greeks(&put, &market, as_of).unwrap();
        put.delta_convention = FxDeltaConvention::new(Currency::EUR);
        let base = compute_greeks(&put, &market, as_of).unwrap();
        for (actual, expected) in [
            (quote.delta, -1.672_564_007_702_678_7e-15_f64),
            (quote.delta_forward, -1.689_373_555_439_056_3e-15),
            (
                quote.delta_premium_adjusted_forward,
                -1.689_373_555_439_056_3e-15,
            ),
            (
                base.delta_premium_adjusted_spot,
                -1.698_953_813_344_216_5e-15,
            ),
            (
                base.delta_premium_adjusted_forward,
                -1.716_028_583_036_610_3e-15,
            ),
        ] {
            assert!(
                (actual - expected).abs() < 1e-12 * expected.abs(),
                "{actual}"
            );
        }
    }

    #[test]
    fn premium_currency_selects_explicit_spot_and_forward_delta_adjustments() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let mut base_premium = build_option(expiry);
        base_premium.delta_convention = FxDeltaConvention::new(Currency::EUR);
        let market = build_market(as_of);
        let adjusted = compute_greeks(&base_premium, &market, as_of).expect("adjusted greeks");

        let mut quote_premium = base_premium;
        quote_premium.delta_convention = FxDeltaConvention::new(Currency::USD);
        let unadjusted = compute_greeks(&quote_premium, &market, as_of).expect("quote greeks");

        assert_eq!(unadjusted.delta_premium_adjusted_spot, unadjusted.delta);
        assert_eq!(
            unadjusted.delta_premium_adjusted_forward,
            unadjusted.delta_forward
        );
        assert_ne!(
            adjusted.delta_premium_adjusted_spot,
            unadjusted.delta_premium_adjusted_spot
        );
        assert_ne!(
            adjusted.delta_premium_adjusted_forward,
            unadjusted.delta_premium_adjusted_forward
        );
    }

    #[test]
    fn deliverable_put_call_parity_and_local_rho_use_booked_dates() {
        use crate::FxSpotBasis;
        use crate::fx_option::{FxOptionDelivery, FxOptionPosition};

        let as_of = date!(2025 - 01 - 02);
        let spot_date = date!(2025 - 01 - 06);
        let expiry = date!(2025 - 07 - 02);
        let delivery = date!(2025 - 07 - 07);
        let mut market = build_market(as_of);
        for (id, knots) in [
            ("USD-OIS", [(0.0, 1.0), (0.25, 0.98), (1.0, 0.94)]),
            ("EUR-OIS", [(0.0, 1.0), (0.25, 0.995), (1.0, 0.97)]),
        ] {
            let curve = DiscountCurve::builder(id)
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots(knots)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("sloped curve");
            market.insert_mut(curve).expect("curve");
        }
        let mut call = build_option(expiry);
        call.spot_basis = FxSpotBasis::ValueDate { date: spot_date };
        call.delivery = FxOptionDelivery::Physical {
            date: delivery,
            position: FxOptionPosition::Long,
            exercised: None,
            payment_status: None,
        };
        let mut put = call.clone();
        put.option_type = OptionType::Put;
        let pv = |option: &FxOption, market: &MarketContext| {
            compute_pv(option, market, as_of)
                .expect("option PV")
                .amount()
        };

        // QuantLib 1.43 BlackCalculator using 181 days of volatility and 186
        // days of log-linear discounting. EUR/USD spot settles on January 6.
        assert!((pv(&call, &market) - 62_005.189_350_520_68).abs() < 1e-7);
        assert!((pv(&put, &market) - 38_422.535_985_007_55).abs() < 1e-7);
        assert!((pv(&call, &market) - pv(&put, &market) - 23_582.653_365_513_13).abs() < 1e-7);

        let mut sold = call.clone();
        sold.delivery = FxOptionDelivery::Physical {
            date: delivery,
            position: FxOptionPosition::Short,
            exercised: None,
            payment_status: None,
        };
        assert_eq!(pv(&call, &market), -pv(&sold, &market));

        let greeks = compute_greeks(&call, &market, as_of).expect("option Greeks");
        let sold_greeks = compute_greeks(&sold, &market, as_of).expect("short option Greeks");
        assert_eq!(greeks.delta, -sold_greeks.delta);
        assert_eq!(greeks.rho_domestic_bp, -sold_greeks.rho_domestic_bp);

        // USD per bp including the four-day spot-settlement adjustment.
        assert!((greeks.rho_domestic_bp - 32.000_367_815_702_454).abs() < 1e-4);
        assert!((greeks.rho_foreign_bp + 35.160_084_314_112_55).abs() < 1e-4);
    }

    #[test]
    fn post_expiry_value_is_zero_without_live_spot_or_curves() {
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let empty = MarketContext::new();
        let pv = compute_pv(&option, &empty, date!(2025 - 01 - 02))
            .expect("post-expiry option must be extinguished");
        assert_eq!(pv.amount(), 0.0);
    }
    #[test]
    fn terminal_atm_cash_delta_is_the_payoff_midpoint_and_live_zero_vol_risk_is_unavailable() {
        let as_of = date!(2025 - 01 - 01);
        let market = build_market(as_of);
        let mut option = build_option(as_of);
        option.delivery = FxOptionDelivery::CashAtExpiry {
            position: crate::fx_option::FxOptionPosition::Long,
            payment_date: None,
            observed_fixing: None,
            payment_status: Some(
                finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
            ),
        };
        option.strike = 1.2;
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        for (side, expected) in [(OptionType::Call, 500_000.0), (OptionType::Put, -500_000.0)] {
            option.option_type = side;
            let greeks = compute_greeks(&option, &market, as_of).expect("terminal cash risk");
            assert_eq!(greeks.delta, expected);
            assert_eq!(greeks.delta_forward, expected);
            assert_eq!(greeks.vega, 0.0);
        }
        option.expiry = date!(2025 - 07 - 01);
        let err = compute_greeks(&option, &market, as_of).expect_err("live zero-vol model risk");
        assert!(err.to_string().contains("unavailable at zero volatility"));
    }

    #[test]
    fn limiting_payoffs_populate_all_delta_conventions_and_foreign_rho() {
        let as_of = date!(2025 - 01 - 01);
        let market = build_market(as_of);
        let mut option = build_option(as_of);
        option.delivery = FxOptionDelivery::CashAtExpiry {
            position: crate::fx_option::FxOptionPosition::Long,
            payment_date: None,
            observed_fixing: None,
            payment_status: Some(
                finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
            ),
        };
        option.strike = 1.0;
        let g = compute_greeks(&option, &market, as_of).unwrap();
        assert_eq!(g.delta_spot, 1_000_000.0);
        assert_eq!(g.delta_forward, 1_000_000.0);
        assert_eq!(g.delta_premium_adjusted_forward, 1_000_000.0);
        option.delta_convention.premium_currency = Currency::EUR;
        let g = compute_greeks(&option, &market, as_of).unwrap();
        assert_eq!(g.delta_spot, 1_000_000.0);
        assert!((g.delta_premium_adjusted_forward - 833_333.333_333_333_4).abs() < 1e-9);
        // Zero strike is rejected per FX-VANILLA-DELTA Clause 4.
        option.expiry = date!(2026 - 01 - 01);
        option.strike = 0.0;
        assert!(compute_pv(&option, &market, as_of).is_err());
        assert!(compute_greeks(&option, &market, as_of).is_err());
    }

    #[test]
    fn fx_delta_vol_surface_propagates_cirp_forward_instead_of_expiry() {
        use finstack_quant_core::dates::{DayCountContext, DayCountContextState, VolatilityClock};
        use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
        use finstack_quant_core::money::fx::CurrencyPair;
        use finstack_quant_models::volatility::{
            VolBoundary, VolPoint, VolSource, get_fx_delta_vol,
        };

        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2024 - 04 - 02);
        let mut option = build_option(expiry);
        option.strike = 1.25;
        option.vol_surface_id = CurveId::new("EURUSD-DELTA");

        let eurusd = CurrencyPair::new(Currency::EUR, Currency::USD).expect("eur/usd");
        let clock = VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
            .expect("clock");
        let fx_delta = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: eurusd,
                expiries: vec![0.10, 0.25, 0.50, 1.0],
                atm_vols: vec![0.09, 0.10, 0.11, 0.12],
                rr_25d: vec![0.025, 0.025, 0.025, 0.025],
                bf_25d: vec![0.008, 0.008, 0.008, 0.008],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(clock),
            },
        )
        .expect("fx delta surface");
        let source = VolSource::FxDelta(Arc::new(fx_delta.clone()));
        assert!(
            source
                .quote(
                    VolPoint::Strike {
                        expiry: 0.25,
                        strike: option.strike
                    },
                    VolBoundary::Strict
                )
                .is_err()
        );

        let market = build_market(as_of).insert_fx_delta_vol_surface(fx_delta.clone());
        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        // Offline 92-day forward at 2% continuous carry. Inverting 25-delta
        // strikes and interpolating from the delta-neutral ATM gives 11.71145%.
        let cirp_fwd = 1.206_064_588_311_000_4;
        let expected_vol = 0.117_114_537_688_479_3;
        let queried = get_fx_delta_vol(
            &fx_delta,
            t,
            option.strike,
            cirp_fwd,
            VolBoundary::Flat,
            1e-3,
        )
        .expect("forward smile")
        .sigma;
        assert!((queried - expected_vol).abs() < 1e-12);
        let wrong_expiry_as_fwd_vol =
            get_fx_delta_vol(&fx_delta, t, option.strike, t, VolBoundary::Flat, 1e-3)
                .expect("vol if expiry were passed as forward")
                .sigma;
        assert!(
            (expected_vol - wrong_expiry_as_fwd_vol).abs() > 1e-3,
            "test smile must distinguish forward={cirp_fwd} from expiry={t}"
        );
        assert!(
            (source
                .quote(
                    VolPoint::FxDelta {
                        expiry: t,
                        strike: option.strike,
                        forward: cirp_fwd,
                        delta_rel_tol: 1e-3
                    },
                    VolBoundary::Flat
                )
                .expect("FX quote")
                .sigma
                - expected_vol)
                .abs()
                < 1e-12
        );

        let pv = compute_pv(&option, &market, as_of).expect("fx option pv from fx delta surface");
        // QuantLib 1.43 Black call at the independently interpolated smile vol.
        let premium = 11_915.524_118_282_325;
        assert!((pv.amount() - premium).abs() < 1e-8);
        let controls =
            finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
                .expect("iv controls");
        let recovered =
            implied_vol(&option, &market, as_of, premium, &controls).expect("implied vol");
        assert!((recovered - expected_vol).abs() < 1e-6);
    }

    #[test]
    fn fx_delta_vol_surface_checks_pair_clock_and_variance_bridge() {
        use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
        use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
        use finstack_quant_core::money::fx::CurrencyPair;
        let as_of = date!(2025 - 01 - 02);
        let expiry = date!(2025 - 02 - 01); // 30 calendar days
        let mut option = build_option(expiry);
        option.vol_surface_id = CurveId::new("EURUSD-DELTA");
        option.day_count = DayCount::Act360;

        let eurusd = CurrencyPair::new(Currency::EUR, Currency::USD).expect("eur/usd");
        let usdeur = CurrencyPair::new(Currency::USD, Currency::EUR).expect("usd/eur");
        let matching_clock =
            VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
                .expect("clock");
        let wrong_date_clock = VolatilityClock::new(
            date!(2025 - 01 - 03),
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .expect("wrong date clock");

        // 1. Pair mismatch errors.
        let reversed = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: usdeur,
                expiries: vec![0.05, 0.50, 1.0],
                atm_vols: vec![0.20, 0.20, 0.20],
                rr_25d: vec![0.0, 0.0, 0.0],
                bf_25d: vec![0.0, 0.0, 0.0],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(matching_clock.clone()),
            },
        )
        .expect("reversed");
        let market_rev = build_market(as_of).insert_fx_delta_vol_surface(reversed);
        assert!(compute_pv(&option, &market_rev, as_of).is_err());

        // 2. Missing expiry_clock errors.
        let clockless = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: eurusd,
                expiries: vec![0.05, 0.50, 1.0],
                atm_vols: vec![0.20, 0.20, 0.20],
                rr_25d: vec![0.0, 0.0, 0.0],
                bf_25d: vec![0.0, 0.0, 0.0],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: None,
            },
        )
        .expect("clockless");
        let market_clockless = build_market(as_of).insert_fx_delta_vol_surface(clockless);
        assert!(compute_pv(&option, &market_clockless, as_of).is_err());

        // 3. Stale reference_date != as_of errors.
        let stale = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: eurusd,
                expiries: vec![0.05, 0.50, 1.0],
                atm_vols: vec![0.20, 0.20, 0.20],
                rr_25d: vec![0.0, 0.0, 0.0],
                bf_25d: vec![0.0, 0.0, 0.0],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(wrong_date_clock),
            },
        )
        .expect("stale");
        let market_stale = build_market(as_of).insert_fx_delta_vol_surface(stale);
        assert!(compute_pv(&option, &market_stale, as_of).is_err());

        // 4. Active Act/365F clock bridges variance to Act/360 option clock.
        let bridged = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: eurusd,
                expiries: vec![0.05, 0.50, 1.0],
                atm_vols: vec![0.20, 0.20, 0.20],
                rr_25d: vec![0.0, 0.0, 0.0],
                bf_25d: vec![0.0, 0.0, 0.0],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(matching_clock),
            },
        )
        .expect("bridged");
        let market_ok = build_market(as_of).insert_fx_delta_vol_surface(bridged);
        let pv_bridged = compute_pv(&option, &market_ok, as_of).expect("bridged pv");

        // Garman-Kohlhagen USD call on EUR 1m, evaluated offline using
        // normal CDFs and 30 ACT/365F days of variance and discounting.
        // The option clock is ACT/360. USD 1e-8 allows for CDF roundoff.
        assert!((pv_bridged.amount() - 28_396.675_670_902_76).abs() < 1e-8);
    }

    #[test]
    fn deep_otm_pv_rejects_lost_positive_premium_before_money_conversion() {
        use crate::fx_option::FxOptionDelivery;
        use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2025 - 02 - 01);
        let option = FxOption::builder()
            .spot_basis(crate::FxSpotBasis::Cash)
            .delivery(FxOptionDelivery::cash_at_expiry())
            .id(InstrumentId::new("FXOPT-DEEP-OTM"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(10.0)
            .option_type(OptionType::Call)
            .delta_convention(FxDeltaConvention::new(Currency::USD))
            .expiry(expiry)
            .notional(Money::from((1_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .instrument_pricing_overrides(
                InstrumentPricingOverrides::default().with_implied_volatility(0.05),
            )
            .attributes(Attributes::new())
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("deep OTM option");

        let market = build_market(as_of);
        // MODELS-ANALYTIC-01 §8. The positive lognormal tail at 5% vol
        // lies below binary64, even before conversion to USD money.
        assert!(matches!(
            compute_pv(&option, &market, as_of),
            Err(finstack_quant_core::Error::Internal(message))
                if message.contains("premium is outside the representable range")
        ));
    }

    #[test]
    fn value_date_spot_deltas_match_fx_vanilla_delta_adr() {
        use crate::FxSpotBasis;
        use crate::fx_option::{FxOptionDelivery, FxOptionPosition};
        use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

        let as_of = date!(2025 - 01 - 01);
        let spot_date = date!(2025 - 01 - 03);
        let expiry = date!(2025 - 06 - 30);
        let delivery = date!(2025 - 07 - 02);
        let t_spot = 2.0 / 360.0;
        let t_delivery = 182.0 / 360.0;

        let mut market = build_market(as_of);
        for (id, knots) in [
            ("USD-OIS", [(0.0, 1.0), (t_spot, 0.98), (t_delivery, 0.94)]),
            ("EUR-OIS", [(0.0, 1.0), (t_spot, 0.99), (t_delivery, 0.96)]),
        ] {
            let curve = DiscountCurve::builder(id)
                .base_date(as_of)
                .day_count(DayCount::Act360)
                .knots(knots)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("adr curve");
            market.insert_mut(curve).expect("insert curve");
        }

        let mut call = build_option(expiry);
        call.day_count = DayCount::Act360;
        call.strike = 1.21;
        call.spot_basis = FxSpotBasis::ValueDate { date: spot_date };
        call.delivery = FxOptionDelivery::Physical {
            date: delivery,
            position: FxOptionPosition::Long,
            exercised: None,
            payment_status: None,
        };
        call.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_implied_volatility(0.20);

        // Reference values from docs/decisions/financial/valuations-fx-and-exotics/fx-vanilla-delta.md:134-149.
        let pv = compute_pv(&call, &market, as_of).expect("call pv").amount();
        assert!((pv - 65_693.688_967).abs() < 1e-5, "pv={pv}");

        // Independently booked unpaid EUR 2,500 premium at base factor 0.997 adds USD -2,960.787879.
        let mut with_prem = call.clone();
        let prem_date = date!(2025 - 01 - 02);
        let t_prem = 1.0 / 360.0;
        let mut prem_market = market.clone();
        let eur_prem_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (t_prem, 0.997),
                (t_spot, 0.99),
                (t_delivery, 0.96),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve with premium knot");
        prem_market.insert_mut(eur_prem_curve).expect("insert eur");
        with_prem.booked_premium = Some(crate::fx_option::FxOptionPremium {
            amount: Money::from((-2_500_i64, Currency::EUR)),
            payment_date: prem_date,
            payment_status: None,
        });
        let pv_with_prem = compute_pv(&with_prem, &prem_market, as_of)
            .expect("pv with booked premium")
            .amount();
        assert!(
            ((pv_with_prem - pv) - (-2_960.787_879)).abs() < 1e-5,
            "booked premium delta={}",
            pv_with_prem - pv
        );

        let quote_premium = compute_greeks(&call, &market, as_of).expect("quote-premium greeks");
        assert!(
            (quote_premium.delta - 508_890.365_658).abs() < 1e-5,
            "delta={}",
            quote_premium.delta
        );
        assert!(
            (quote_premium.delta_spot - 519_275.883_324).abs() < 1e-5,
            "delta_spot={}",
            quote_premium.delta_spot
        );
        assert!(
            (quote_premium.delta_premium_adjusted_spot - 519_275.883_324).abs() < 1e-5,
            "delta_pa_spot={}",
            quote_premium.delta_premium_adjusted_spot
        );
        assert!(
            (quote_premium.delta_forward - 535_503.254_678).abs() < 1e-5,
            "delta_forward={}",
            quote_premium.delta_forward
        );

        let mut base_premium_call = call.clone();
        base_premium_call.delta_convention = FxDeltaConvention::new(Currency::EUR);
        let base_premium =
            compute_greeks(&base_premium_call, &market, as_of).expect("base-premium greeks");
        // Unadjusted spot hedge remains distinct from premium-adjusted spot hedge.
        assert!(
            (base_premium.delta_spot - 519_275.883_324).abs() < 1e-5,
            "base-premium delta_spot={}",
            base_premium.delta_spot
        );
        assert!(
            (base_premium.delta_premium_adjusted_spot - 463_413.902_910).abs() < 1e-5,
            "premium_adjusted_spot={}",
            base_premium.delta_premium_adjusted_spot
        );
        assert!(
            (base_premium.delta_premium_adjusted_forward - 477_895.587_376).abs() < 1e-5,
            "premium_adjusted_forward={}",
            base_premium.delta_premium_adjusted_forward
        );

        // Cash due today with a T+2 spot quote (explicitly entitled same-day cut).
        let mut today = call.clone();
        today.delivery = FxOptionDelivery::CashAtExpiry {
            position: FxOptionPosition::Long,
            payment_date: None,
            observed_fixing: None,
            payment_status: Some(
                finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
            ),
        };
        today.expiry = as_of;
        today.strike = 1.19;
        today.vol_surface_id = CurveId::new("UNUSED");
        today.instrument_pricing_overrides = InstrumentPricingOverrides::default();
        assert_eq!(compute_pv(&today, &market, as_of).unwrap().amount(), 0.);
        today.option_type = OptionType::Put;
        let put_pv = compute_pv(&today, &market, as_of).unwrap();
        assert!((put_pv.amount() - 2_121.212_121_212_121).abs() < 1e-8);
        let put = compute_greeks(&today, &market, as_of).unwrap();
        assert!((put.delta + 989_898.989_898_989_9).abs() < 1e-8);
        assert!((put.delta_spot + 1_010_101.010_101_010_1).abs() < 1e-8);
        assert_eq!(put.delta_forward, -1_000_000.);
        assert!((put.delta_premium_adjusted_spot + 1_010_101.010_101_010_1).abs() < 1e-8);
        assert!((put.rho_domestic_bp - 0.659_932_659_932_659_9).abs() < 1e-12);
        assert!((put.rho_foreign_bp + 0.659_932_659_932_659_9).abs() < 1e-12);
        today.delta_convention = FxDeltaConvention::new(Currency::EUR);
        let base = compute_greeks(&today, &market, as_of).unwrap();
        assert!((base.delta_premium_adjusted_forward + 1_001_785.714_285_714_3).abs() < 1e-8);
        assert!((base.delta_premium_adjusted_spot + 1_011_904.761_904_761_9).abs() < 1e-8);

        // Zero strike is rejected for all FX options (FX-VANILLA-DELTA Clause 4).
        call.delivery = FxOptionDelivery::cash_at_expiry();
        call.expiry = delivery;
        call.strike = 0.0;
        assert!(call.validate().is_err());
        assert!(compute_pv(&call, &market, as_of).is_err());
        assert!(compute_greeks(&call, &market, as_of).is_err());
    }
}
