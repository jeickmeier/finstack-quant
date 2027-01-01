//! FX digital option pricer implementation.

use crate::fx_digital_option::types::{DigitalPayoutType, FxDigitalOption};
use crate::market_inputs::{
    FxOptionInputRequest, FxSpotBasis, cip_forward_from_dfs, resolve_fx_matrix_spot,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::PaymentDisposition;

/// Resolved dated market inputs for a live FX digital option.
#[derive(Debug, Clone, Copy)]
struct DatedDigitalInputs {
    /// Active market quote (before spot-to-cash bridge).
    raw_spot: f64,
    /// Cash-equivalent FX rate `X_V` at `as_of`.
    cash_fx: f64,
    /// Derivative `∂X_V / ∂S_quote`.
    spot_conversion: f64,
    /// Qualified benchmark forward `F_L` at `benchmark_value_date`.
    forward_bench: f64,
    /// Expiry volatility time `t` on the option day-count basis.
    t: f64,
    /// Annualized volatility `σ` on the option clock.
    sigma: f64,
    /// Quote discount factor `D_Q(as_of, payment_date)`.
    df_dom_pay: f64,
    /// Base discount factor `D_B(as_of, payment_date)`.
    df_for_pay: f64,
    /// Implied continuous quote zero rate to `payment_date` on `inst.day_count`.
    r_dom_pay: f64,
    /// Implied continuous base zero rate to `payment_date` on `inst.day_count`.
    r_for_pay: f64,
    /// Implied drift `d(ln F_L)/dτ` on `inst.day_count`.
    bench_drift: f64,
    /// Implied spot-bridge carry `r_d_spot - r_f_spot` on `inst.day_count`.
    spot_carry: f64,
    /// Quote curve clock times `[spot_value_date, benchmark_value_date, payment_date]`.
    t_q_spot: f64,
    t_q_bench: f64,
    t_q_pay: f64,
    /// Base curve clock times `[spot_value_date, benchmark_value_date, payment_date]`.
    t_b_spot: f64,
    t_b_bench: f64,
    t_b_pay: f64,
}

/// Resolve the valuation-date cash FX rate `X_V` using the option's `spot_basis`.
pub(crate) fn cash_fx_rate(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    let raw_spot = resolve_fx_matrix_spot(
        curves,
        inst.base_currency,
        inst.quote_currency,
        as_of,
        None,
        None,
    )?;
    if matches!(inst.spot_basis, FxSpotBasis::Cash) {
        finstack_quant_core::validation::validate_f64_positive(raw_spot, "FxDigitalOption spot")?;
        return Ok(raw_spot);
    }
    let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
    let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
    let (cash_fx, _, _) =
        inst.spot_basis
            .cash_rate(raw_spot, domestic.as_ref(), foreign.as_ref(), as_of)?;
    Ok(cash_fx)
}

/// Resolve the authoritative expiry fixing on or after `inst.expiry`.
pub(crate) fn resolve_expiry_fixing(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    if let Some(fixing) = inst.observed_fixing {
        finstack_quant_core::validation::validate_f64_positive(
            fixing,
            "FxDigitalOption observed_fixing",
        )?;
        return Ok(fixing);
    }
    if as_of == inst.expiry {
        let spot = resolve_fx_matrix_spot(
            curves,
            inst.base_currency,
            inst.quote_currency,
            as_of,
            None,
            None,
        )?;
        finstack_quant_core::validation::validate_f64_positive(spot, "FxDigitalOption spot")?;
        return Ok(spot);
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "FxDigitalOption '{}' after expiry ({}) requires observed_fixing or discharged payment_status at {as_of}",
        inst.id, inst.expiry
    )))
}

fn rate_over(
    day_count: finstack_quant_core::dates::DayCount,
    as_of: Date,
    end: Date,
    df: f64,
    context: &str,
) -> Result<f64> {
    if end == as_of {
        return Ok(0.0);
    }
    let tau = day_count.year_fraction(as_of, end, DayCountContext::default())?;
    if tau <= 0.0 {
        return Ok(0.0);
    }
    finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        df, tau, context,
    )
}

fn collect_dated_inputs(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<DatedDigitalInputs> {
    let raw_spot = resolve_fx_matrix_spot(
        curves,
        inst.base_currency,
        inst.quote_currency,
        as_of,
        None,
        None,
    )?;
    finstack_quant_core::validation::validate_f64_positive(raw_spot, "FxDigitalOption spot")?;
    let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
    let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
    let (cash_fx, spot_conversion, _) =
        inst.spot_basis
            .cash_rate(raw_spot, domestic.as_ref(), foreign.as_ref(), as_of)?;

    let t = inst
        .day_count
        .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
    if t <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "live FxDigitalOption requires positive model time to expiry".into(),
        ));
    }

    let df_dom_bench = domestic.df_between_dates(as_of, inst.benchmark_value_date)?;
    let df_for_bench = foreign.df_between_dates(as_of, inst.benchmark_value_date)?;
    let forward_bench = cip_forward_from_dfs(
        cash_fx,
        df_for_bench,
        df_dom_bench,
        "FxDigitalOption benchmark",
    )?;

    let df_dom_pay = domestic.df_between_dates(as_of, inst.payment_date)?;
    let df_for_pay = foreign.df_between_dates(as_of, inst.payment_date)?;

    let pair =
        finstack_quant_core::money::fx::CurrencyPair::new(inst.base_currency, inst.quote_currency)?;
    let sigma = finstack_quant_valuations_core::instruments::pricing::volatility::resolve_fx_sigma(
        finstack_quant_valuations_core::instruments::pricing::volatility::FxVolatilityRequest {
            delta_rel_tol: 1e-3,
            overrides: &inst.instrument_pricing_overrides.market_quotes,
            curves,
            vol_surface_id: inst.vol_surface_id.as_str(),
            pair,
            as_of,
            expiry: inst.expiry,
            model_time: t,
            strike: inst.strike,
            forward: forward_bench,
            extrapolation: inst
                .instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
        },
    )?;

    let r_dom_pay = rate_over(
        inst.day_count,
        as_of,
        inst.payment_date,
        df_dom_pay,
        "FxDigitalOption domestic payment",
    )?;
    let r_for_pay = rate_over(
        inst.day_count,
        as_of,
        inst.payment_date,
        df_for_pay,
        "FxDigitalOption foreign payment",
    )?;
    let r_dom_bench = rate_over(
        inst.day_count,
        as_of,
        inst.benchmark_value_date,
        df_dom_bench,
        "FxDigitalOption domestic benchmark",
    )?;
    let r_for_bench = rate_over(
        inst.day_count,
        as_of,
        inst.benchmark_value_date,
        df_for_bench,
        "FxDigitalOption foreign benchmark",
    )?;
    let (spot_carry, t_q_spot, t_b_spot) = match inst.spot_basis {
        FxSpotBasis::Cash => (0.0, 0.0, 0.0),
        FxSpotBasis::ValueDate { date } => {
            let df_q_s = domestic.df_between_dates(as_of, date)?;
            let df_b_s = foreign.df_between_dates(as_of, date)?;
            let r_q_s = rate_over(
                inst.day_count,
                as_of,
                date,
                df_q_s,
                "FxDigitalOption domestic spot value date",
            )?;
            let r_b_s = rate_over(
                inst.day_count,
                as_of,
                date,
                df_b_s,
                "FxDigitalOption foreign spot value date",
            )?;
            let tqs =
                domestic
                    .day_count()
                    .year_fraction(as_of, date, domestic.day_count_context())?;
            let tbs =
                foreign
                    .day_count()
                    .year_fraction(as_of, date, foreign.day_count_context())?;
            (r_q_s - r_b_s, tqs, tbs)
        }
    };
    let bench_drift = (r_dom_bench - r_for_bench) - spot_carry;
    let t_q_bench = domestic.day_count().year_fraction(
        as_of,
        inst.benchmark_value_date,
        domestic.day_count_context(),
    )?;
    let t_q_pay = domestic.day_count().year_fraction(
        as_of,
        inst.payment_date,
        domestic.day_count_context(),
    )?;
    let t_b_bench = foreign.day_count().year_fraction(
        as_of,
        inst.benchmark_value_date,
        foreign.day_count_context(),
    )?;
    let t_b_pay =
        foreign
            .day_count()
            .year_fraction(as_of, inst.payment_date, foreign.day_count_context())?;

    Ok(DatedDigitalInputs {
        raw_spot,
        cash_fx,
        spot_conversion,
        forward_bench,
        t,
        sigma,
        df_dom_pay,
        df_for_pay,
        r_dom_pay,
        r_for_pay,
        bench_drift,
        spot_carry,
        t_q_spot,
        t_q_bench,
        t_q_pay,
        t_b_spot,
        t_b_bench,
        t_b_pay,
    })
}

pub(crate) fn compute_pv(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let raw = compute_pv_raw(inst, curves, as_of)?;
    Money::from_model_value(raw, inst.quote_currency)
}

pub(crate) fn compute_pv_raw(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    inst.validate()?;
    if inst.payment_status == Some(PaymentDisposition::Discharged) && as_of >= inst.payment_date {
        return Ok(0.0);
    }
    if as_of >= inst.expiry {
        let fixing = resolve_expiry_fixing(inst, curves, as_of)?;
        let itm = match inst.option_type {
            OptionType::Call => fixing > inst.strike,
            OptionType::Put => fixing < inst.strike,
        };
        if !itm {
            if inst.payment_status == Some(PaymentDisposition::Discharged)
                && inst.payment_date > as_of
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "future cash due {} cannot be discharged at {as_of}",
                    inst.payment_date
                )));
            }
            return Ok(0.0);
        }
        if !PaymentDisposition::payable(inst.payment_status, inst.payment_date, as_of)? {
            return Ok(0.0);
        }
        let sign = inst.position.sign();
        return match inst.payout_type {
            DigitalPayoutType::CashOrNothing => {
                let df = if as_of == inst.payment_date {
                    1.0
                } else {
                    curves
                        .get_discount(inst.domestic_discount_curve_id.as_str())?
                        .df_between_dates(as_of, inst.payment_date)?
                };
                Ok(sign * inst.payout_amount.amount() * df)
            }
            DigitalPayoutType::AssetOrNothing => {
                let df = if as_of == inst.payment_date {
                    1.0
                } else {
                    curves
                        .get_discount(inst.foreign_discount_curve_id.as_str())?
                        .df_between_dates(as_of, inst.payment_date)?
                };
                let cash_fx = cash_fx_rate(inst, curves, as_of)?;
                Ok(sign * inst.payout_amount.amount() * cash_fx * df)
            }
        };
    }

    if inst.payment_status == Some(PaymentDisposition::Discharged) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "future cash due {} cannot be discharged at {as_of}",
            inst.payment_date
        )));
    }
    let inputs = collect_dated_inputs(inst, curves, as_of)?;
    price_dated_digital(inst, &inputs)
}

fn price_dated_digital(inst: &FxDigitalOption, inputs: &DatedDigitalInputs) -> Result<f64> {
    let sign = inst.position.sign();
    let phi = match inst.option_type {
        OptionType::Call => 1.0,
        OptionType::Put => -1.0,
    };
    let probability = if inputs.sigma == 0.0 {
        let m = phi * (inputs.forward_bench - inst.strike);
        if m > 0.0 { 1.0 } else { 0.0 }
    } else {
        let sd = inputs.sigma * inputs.t.sqrt();
        let d1 = ((inputs.forward_bench / inst.strike).ln() + 0.5 * sd * sd) / sd;
        let d2 = d1 - sd;
        let d = match inst.payout_type {
            DigitalPayoutType::CashOrNothing => d2,
            DigitalPayoutType::AssetOrNothing => d1,
        };
        finstack_quant_core::math::special_functions::norm_cdf(phi * d)?
    };
    Ok(match inst.payout_type {
        DigitalPayoutType::CashOrNothing => {
            sign * inputs.df_dom_pay * probability * inst.payout_amount.amount()
        }
        DigitalPayoutType::AssetOrNothing => {
            sign * inputs.cash_fx * inputs.df_for_pay * probability * inst.payout_amount.amount()
        }
    })
}

pub(crate) fn compute_greeks(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<FxDigitalOptionGreeks> {
    inst.validate()?;
    if inst.payment_status == Some(PaymentDisposition::Discharged) && as_of >= inst.payment_date {
        return Ok(FxDigitalOptionGreeks::default());
    }
    if as_of >= inst.expiry {
        let fixing = resolve_expiry_fixing(inst, curves, as_of)?;
        let itm = match inst.option_type {
            OptionType::Call => fixing > inst.strike,
            OptionType::Put => fixing < inst.strike,
        };
        if !itm || !PaymentDisposition::payable(inst.payment_status, inst.payment_date, as_of)? {
            return Ok(FxDigitalOptionGreeks::default());
        }
        let theta_days = inst.metric_pricing_overrides.theta_days_per_year();
        let sign = inst.position.sign();
        let amount = inst.payout_amount.amount();
        return match inst.payout_type {
            DigitalPayoutType::CashOrNothing => {
                if as_of == inst.payment_date {
                    return Ok(FxDigitalOptionGreeks::default());
                }
                let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
                let df = domestic.df_between_dates(as_of, inst.payment_date)?;
                let pv = sign * amount * df;
                let r_d_pay = rate_over(
                    inst.day_count,
                    as_of,
                    inst.payment_date,
                    df,
                    "FxDigitalOption post-expiry domestic",
                )?;
                let t_q_pay = domestic.day_count().year_fraction(
                    as_of,
                    inst.payment_date,
                    domestic.day_count_context(),
                )?;
                Ok(FxDigitalOptionGreeks {
                    theta: r_d_pay * pv / theta_days,
                    rho_domestic_bp: -t_q_pay * pv * 0.0001,
                    ..Default::default()
                })
            }
            DigitalPayoutType::AssetOrNothing => {
                let raw_spot = resolve_fx_matrix_spot(
                    curves,
                    inst.base_currency,
                    inst.quote_currency,
                    as_of,
                    None,
                    None,
                )?;
                let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
                let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
                let (cash_fx, spot_conversion, _) = inst.spot_basis.cash_rate(
                    raw_spot,
                    domestic.as_ref(),
                    foreign.as_ref(),
                    as_of,
                )?;
                let df_b = if as_of == inst.payment_date {
                    1.0
                } else {
                    foreign.df_between_dates(as_of, inst.payment_date)?
                };
                let delta = sign * spot_conversion * amount * df_b;
                let pv = sign * amount * cash_fx * df_b;
                let (spot_carry, t_q_spot, t_b_spot) = match inst.spot_basis {
                    FxSpotBasis::Cash => (0.0, 0.0, 0.0),
                    FxSpotBasis::ValueDate { date } => {
                        let df_q_s = domestic.df_between_dates(as_of, date)?;
                        let df_b_s = foreign.df_between_dates(as_of, date)?;
                        let r_q_s =
                            rate_over(inst.day_count, as_of, date, df_q_s, "spot domestic")?;
                        let r_b_s = rate_over(inst.day_count, as_of, date, df_b_s, "spot foreign")?;
                        let tqs = domestic.day_count().year_fraction(
                            as_of,
                            date,
                            domestic.day_count_context(),
                        )?;
                        let tbs = foreign.day_count().year_fraction(
                            as_of,
                            date,
                            foreign.day_count_context(),
                        )?;
                        (r_q_s - r_b_s, tqs, tbs)
                    }
                };
                let (r_f_pay, t_b_pay) = if as_of == inst.payment_date {
                    (0.0, 0.0)
                } else {
                    (
                        rate_over(
                            inst.day_count,
                            as_of,
                            inst.payment_date,
                            df_b,
                            "FxDigitalOption post-expiry foreign",
                        )?,
                        foreign.day_count().year_fraction(
                            as_of,
                            inst.payment_date,
                            foreign.day_count_context(),
                        )?,
                    )
                };
                let theta =
                    if as_of == inst.payment_date && matches!(inst.spot_basis, FxSpotBasis::Cash) {
                        0.0
                    } else {
                        (r_f_pay + spot_carry) * pv / theta_days
                    };
                Ok(FxDigitalOptionGreeks {
                    delta,
                    theta,
                    rho_domestic_bp: -t_q_spot * pv * 0.0001,
                    rho_foreign_bp: (t_b_spot - t_b_pay) * pv * 0.0001,
                    ..Default::default()
                })
            }
        };
    }

    if inst.payment_status == Some(PaymentDisposition::Discharged) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "future cash due {} cannot be discharged at {as_of}",
            inst.payment_date
        )));
    }
    let inputs = collect_dated_inputs(inst, curves, as_of)?;
    greeks_dated_digital(
        inst,
        &inputs,
        inst.metric_pricing_overrides.theta_days_per_year(),
    )
}

pub(crate) fn input_request<'a>(
    inst: &'a FxDigitalOption,
    curves: &'a MarketContext,
    as_of: Date,
) -> FxOptionInputRequest<'a> {
    FxOptionInputRequest {
        market: curves,
        as_of,
        base_currency: inst.base_currency,
        quote_currency: inst.quote_currency,
        expiry: inst.expiry,
        delivery: inst.benchmark_value_date,
        spot_basis: inst.spot_basis,
        day_count: inst.day_count,
        domestic_discount_curve_id: &inst.domestic_discount_curve_id,
        foreign_discount_curve_id: &inst.foreign_discount_curve_id,
        vol_surface_id: inst.vol_surface_id.as_str(),
        vol_strike: Some(inst.strike),
        instrument_pricing_overrides: &inst.instrument_pricing_overrides,
        spot_id: None,
        rate_context: "FxDigitalOption",
    }
}

/// Greeks for an FX digital option.
///
/// `theta` is the exact local analytic daily derivative `−∂V/∂τ / theta_days_per_year`
/// for both payout types (including at zero volatility away from the deterministic strike).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FxDigitalOptionGreeks {
    pub(crate) delta: f64,
    pub(crate) gamma: f64,
    pub(crate) vega: f64,
    pub(crate) theta: f64,
    /// Quote PV per positive domestic basis point on the domestic curve clock.
    pub(crate) rho_domestic_bp: f64,
    /// Quote PV per positive foreign basis point on the foreign curve clock.
    pub(crate) rho_foreign_bp: f64,
}

fn greeks_dated_digital(
    inst: &FxDigitalOption,
    inputs: &DatedDigitalInputs,
    theta_days_per_year: f64,
) -> Result<FxDigitalOptionGreeks> {
    let sign = inst.position.sign();
    let phi = match inst.option_type {
        OptionType::Call => 1.0,
        OptionType::Put => -1.0,
    };
    let payout_amount = inst.payout_amount.amount();

    if inputs.sigma == 0.0 {
        let m = phi * (inputs.forward_bench - inst.strike);
        if m == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxDigitalOption Greeks are undefined at zero volatility when the deterministic forward equals the strike"
                    .to_string(),
            ));
        }
        let itm = m > 0.0;
        return Ok(match inst.payout_type {
            DigitalPayoutType::CashOrNothing => {
                let pv = if itm {
                    sign * inputs.df_dom_pay * payout_amount
                } else {
                    0.0
                };
                FxDigitalOptionGreeks {
                    theta: inputs.r_dom_pay * pv / theta_days_per_year,
                    rho_domestic_bp: -inputs.t_q_pay * pv * 0.0001,
                    ..Default::default()
                }
            }
            DigitalPayoutType::AssetOrNothing => {
                let delta = if itm {
                    sign * inputs.spot_conversion * inputs.df_for_pay * payout_amount
                } else {
                    0.0
                };
                let pv = inputs.raw_spot * delta;
                FxDigitalOptionGreeks {
                    delta,
                    theta: (inputs.r_for_pay + inputs.spot_carry) * pv / theta_days_per_year,
                    rho_domestic_bp: -inputs.t_q_spot * pv * 0.0001,
                    rho_foreign_bp: (inputs.t_b_spot - inputs.t_b_pay) * pv * 0.0001,
                    ..Default::default()
                }
            }
        });
    }

    let sqrt_t = inputs.t.sqrt();
    let sigma_sqrt_t = inputs.sigma * sqrt_t;
    let d1 = ((inputs.forward_bench / inst.strike).ln() + 0.5 * sigma_sqrt_t * sigma_sqrt_t)
        / sigma_sqrt_t;
    let d2 = d1 - sigma_sqrt_t;
    let pdf_d1 = finstack_quant_core::math::special_functions::norm_pdf(d1)?;
    let pdf_d2 = finstack_quant_core::math::special_functions::norm_pdf(d2)?;
    let cdf_d1 = finstack_quant_core::math::special_functions::norm_cdf(phi * d1)?;
    let cdf_d2 = finstack_quant_core::math::special_functions::norm_cdf(phi * d2)?;
    let dt_q_bench = inputs.t_q_bench - inputs.t_q_spot;
    let dt_b_bench = inputs.t_b_bench - inputs.t_b_spot;

    Ok(match inst.payout_type {
        DigitalPayoutType::CashOrNothing => {
            let base_pv = sign * inputs.df_dom_pay * cdf_d2 * payout_amount;
            let delta = sign * phi * inputs.df_dom_pay * pdf_d2 * payout_amount
                / (inputs.raw_spot * sigma_sqrt_t);
            let gamma = -sign * phi * inputs.df_dom_pay * pdf_d2 * d1 * payout_amount
                / (inputs.raw_spot * inputs.raw_spot * sigma_sqrt_t * sigma_sqrt_t);
            let vega =
                -sign * phi * inputs.df_dom_pay * pdf_d2 * (d1 / inputs.sigma) * payout_amount
                    / 100.0;
            let dd2_dt = (inputs.bench_drift - 0.5 * inputs.sigma * inputs.sigma) / sigma_sqrt_t
                - d2 / (2.0 * inputs.t);
            let dv_dt = -inputs.r_dom_pay * base_pv
                + sign * phi * inputs.df_dom_pay * pdf_d2 * dd2_dt * payout_amount;
            let theta = -dv_dt / theta_days_per_year;
            let rho_domestic_bp = (-inputs.t_q_pay * base_pv
                + sign
                    * phi
                    * inputs.df_dom_pay
                    * pdf_d2
                    * (dt_q_bench / sigma_sqrt_t)
                    * payout_amount)
                * 0.0001;
            let rho_foreign_bp = -sign
                * phi
                * inputs.df_dom_pay
                * pdf_d2
                * (dt_b_bench / sigma_sqrt_t)
                * payout_amount
                * 0.0001;

            FxDigitalOptionGreeks {
                delta,
                gamma,
                vega,
                theta,
                rho_domestic_bp,
                rho_foreign_bp,
            }
        }
        DigitalPayoutType::AssetOrNothing => {
            let pv_base = sign * inputs.cash_fx * inputs.df_for_pay * cdf_d1 * payout_amount;
            let delta = sign
                * inputs.spot_conversion
                * inputs.df_for_pay
                * (cdf_d1 + phi * pdf_d1 / sigma_sqrt_t)
                * payout_amount;
            let gamma = -sign
                * phi
                * inputs.spot_conversion
                * inputs.df_for_pay
                * pdf_d1
                * d2
                * payout_amount
                / (inputs.raw_spot * sigma_sqrt_t * sigma_sqrt_t);
            let vega = -sign
                * phi
                * inputs.cash_fx
                * inputs.df_for_pay
                * pdf_d1
                * (d2 / inputs.sigma)
                * payout_amount
                / 100.0;
            let dd1_dt = (inputs.bench_drift + 0.5 * inputs.sigma * inputs.sigma) / sigma_sqrt_t
                - d1 / (2.0 * inputs.t);
            let dv_dt = -(inputs.r_for_pay + inputs.spot_carry) * pv_base
                + sign * phi * inputs.cash_fx * inputs.df_for_pay * pdf_d1 * dd1_dt * payout_amount;
            let theta = -dv_dt / theta_days_per_year;
            let rho_domestic_bp = (-inputs.t_q_spot * pv_base
                + sign
                    * phi
                    * inputs.cash_fx
                    * inputs.df_for_pay
                    * pdf_d1
                    * (dt_q_bench / sigma_sqrt_t)
                    * payout_amount)
                * 0.0001;
            let rho_foreign_bp = ((inputs.t_b_spot - inputs.t_b_pay) * pv_base
                - sign
                    * phi
                    * inputs.cash_fx
                    * inputs.df_for_pay
                    * pdf_d1
                    * (dt_b_bench / sigma_sqrt_t)
                    * payout_amount)
                * 0.0001;

            FxDigitalOptionGreeks {
                delta,
                gamma,
                vega,
                theta,
                rho_domestic_bp,
                rho_foreign_bp,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::{Instrument, Position};
    use std::sync::Arc;
    use time::macros::date;

    fn build_market(as_of: Date, usd_rate: f64, eur_rate: f64) -> MarketContext {
        let curve = |id: &str, rate: f64| {
            DiscountCurve::from_zero_rates(
                id,
                as_of,
                &[(0.0, rate), (1.0, rate)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("flat zero curve")
        };
        let usd_curve = curve("USD-OIS", usd_rate);
        let eur_curve = curve("EUR-OIS", eur_rate);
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

    fn build_option(expiry: Date) -> FxDigitalOption {
        FxDigitalOption::builder()
            .id(InstrumentId::new("FX-DIGITAL-TEST"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.20)
            .option_type(OptionType::Call)
            .payout_type(DigitalPayoutType::CashOrNothing)
            .payout_amount(Money::from((100_000_i64, Currency::USD)))
            .expiry(expiry)
            .benchmark_value_date(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("fx digital option")
    }

    #[test]
    fn theta_day_basis_scales_analytic_theta() {
        // QuantLib 1.43 cash-or-nothing BlackCalculator, 181 ACT/365F days.
        let as_of = date!(2025 - 01 - 02);
        let market = build_market(as_of, 0.03, 0.01);
        let calendar = build_option(date!(2025 - 07 - 02));
        let mut trading = calendar.clone();
        trading.metric_pricing_overrides.theta_day_basis =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis::Trading252);

        let calendar_theta = compute_greeks(&calendar, &market, as_of)
            .expect("calendar greeks")
            .theta;
        let trading_theta = compute_greeks(&trading, &market, as_of)
            .expect("trading greeks")
            .theta;
        assert!((calendar_theta - (-0.274_824_762_176_039_4)).abs() < 1e-12);
        assert!((trading_theta - (-0.398_059_675_374_025_3)).abs() < 1e-12);
    }

    #[test]
    fn zero_vol_digital_greeks_use_exact_local_derivatives_and_position_sign() {
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01); // exact 365 days = 1.0 ACT/365F year
        use DigitalPayoutType::{AssetOrNothing, CashOrNothing};
        use OptionType::{Call, Put};

        // Offline exact local derivatives at S=1.20, t=1.0, r_f=0.01, sigma=0.0:
        // Asset ITM (1m EUR): PV = 1.20 * exp(-0.01) * 1e6 = 1_188_059.8004990018,
        //   delta = exp(-0.01)*1e6 = 990_049.8337491681,
        //   exact local theta = r_f * PV / 365 = 32.54958357531512,
        //   foreign_rho_bp = -1.0 * PV * 1e-4 = -118.80598004990018.
        let asset = [
            1_188_059.800_499_001_8,
            990_049.833_749_168_1,
            0.0,
            -118.805_980_049_900_18,
            32.549_583_575_315_12,
        ];
        for (r_d, cash) in [
            (
                0.03,
                [
                    97_044.553_354_850_81,
                    0.0,
                    -9.704_455_335_485_08,
                    0.0,
                    7.976_264_659_302_807,
                ],
            ),
            (
                -0.02,
                [
                    102_020.134_002_675_58,
                    0.0,
                    -10.202_013_400_267_557,
                    0.0,
                    -5.590_144_328_913_730_5,
                ],
            ),
        ] {
            let market = build_market(as_of, r_d, 0.01);
            for position in [Position::Long, Position::Short] {
                let s = position.sign();
                for (strike, side, payout, [pv, delta, rho_d, rho_f, theta]) in [
                    (1.10, Call, CashOrNothing, cash),
                    (1.10, Call, AssetOrNothing, asset),
                    (1.30, Put, CashOrNothing, cash),
                    (1.30, Put, AssetOrNothing, asset),
                    (1.30, Call, CashOrNothing, [0.0; 5]),
                    (1.30, Call, AssetOrNothing, [0.0; 5]),
                    (1.10, Put, CashOrNothing, [0.0; 5]),
                    (1.10, Put, AssetOrNothing, [0.0; 5]),
                ] {
                    let mut option = build_option(expiry);
                    option.position = position;
                    option.strike = strike;
                    option.option_type = side;
                    option.payout_type = payout;
                    option.payout_amount = match payout {
                        CashOrNothing => Money::from((100_000_i64, Currency::USD)),
                        AssetOrNothing => Money::from((1_000_000_i64, Currency::EUR)),
                    };
                    option
                        .instrument_pricing_overrides
                        .market_quotes
                        .implied_volatility = Some(0.0);
                    let price = compute_pv_raw(&option, &market, as_of).expect("digital PV");
                    let greeks = compute_greeks(&option, &market, as_of).expect("greeks");
                    assert!((price - s * pv).abs() < 1e-8);
                    assert!((greeks.delta - s * delta).abs() < 1e-8);
                    assert_eq!(greeks.gamma, 0.0);
                    assert!((greeks.rho_domestic_bp - s * rho_d).abs() < 1e-8);
                    assert!((greeks.rho_foreign_bp - s * rho_f).abs() < 1e-8);
                    assert_eq!(greeks.vega, 0.0);
                    assert!((greeks.theta - s * theta).abs() < 1e-10);
                }
            }
        }
    }

    #[test]
    fn zero_vol_asset_digital_theta_is_exact_local_derivative_near_strike() {
        // Strike sits between the 365-day forward and 364-day forward:
        // accepted FX-DIGITAL Clause 5 requires the exact local branch derivative
        // `r_f * pv / theta_days_per_year` rather than a 1-day finite difference
        // that jumps across the trigger.
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01);
        let market = build_market(as_of, 0.03, 0.01);
        let strike = 1.224_208_067_625_593;
        for (option_type, position, expected_theta) in [
            (OptionType::Call, Position::Long, 32.549_583_575_315_12),
            (OptionType::Call, Position::Short, -32.549_583_575_315_12),
            (OptionType::Put, Position::Long, 0.0),
            (OptionType::Put, Position::Short, 0.0),
        ] {
            let mut option = build_option(expiry);
            option.position = position;
            option.strike = strike;
            option.option_type = option_type;
            option.payout_type = DigitalPayoutType::AssetOrNothing;
            option.payout_amount = Money::from((1_000_000_i64, Currency::EUR));
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.0);
            let greeks = compute_greeks(&option, &market, as_of).expect("greeks");
            assert!(
                (greeks.theta - expected_theta).abs() < 1e-10,
                "option={option_type:?} pos={position:?} got={} expected={expected_theta}",
                greeks.theta
            );
        }
    }

    #[test]
    fn dated_spot_benchmark_and_payment_dates_match_decision_reference() {
        // Independent FX-DIGITAL decision check:
        // spot 1.20 USD/EUR at spot value date with DFs (0.98, 0.99),
        // benchmark value date with DFs (0.94, 0.96) -> F_L = 3136/2585,
        // payment date with DFs (0.93, 0.95), strike 1.21, expiry time 0.5, vol 0.20.
        // USD 10,000 cash call/put: 4,456.009472 / 4,843.990528.
        // EUR 10,000 asset call/put: 6,043.073092 / 5,241.775393.
        let as_of = date!(2025 - 01 - 01);
        let spot_val = date!(2025 - 01 - 03);
        let expiry = date!(2025 - 07 - 02); // 182 days; use 0.5y with Act365F? 182.5 -> use Act360 (180 days = 0.5 exactly!)
        let expiry_180 = date!(2025 - 06 - 30); // 180 days from 2025-01-01 -> exactly 0.5 under Act360!
        let bench_val = date!(2025 - 07 - 02); // 182 days
        let pay_date = date!(2025 - 07 - 04); // 184 days
        let _ = expiry;

        let t_spot = DayCount::Act360
            .year_fraction(as_of, spot_val, DayCountContext::default())
            .expect("t_spot");
        let t_bench = DayCount::Act360
            .year_fraction(as_of, bench_val, DayCountContext::default())
            .expect("t_bench");
        let t_pay = DayCount::Act360
            .year_fraction(as_of, pay_date, DayCountContext::default())
            .expect("t_pay");

        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (t_spot, 0.98), (t_bench, 0.94), (t_pay, 0.93)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (t_spot, 0.99), (t_bench, 0.96), (t_pay, 0.95)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur");
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("spot");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(eur)
            .expect("eur")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        for (payout_type, amount, option_type, expected) in [
            (
                DigitalPayoutType::CashOrNothing,
                Money::from((10_000_i64, Currency::USD)),
                OptionType::Call,
                4_456.009_472,
            ),
            (
                DigitalPayoutType::CashOrNothing,
                Money::from((10_000_i64, Currency::USD)),
                OptionType::Put,
                4_843.990_528,
            ),
            (
                DigitalPayoutType::AssetOrNothing,
                Money::from((10_000_i64, Currency::EUR)),
                OptionType::Call,
                6_043.073_092,
            ),
            (
                DigitalPayoutType::AssetOrNothing,
                Money::from((10_000_i64, Currency::EUR)),
                OptionType::Put,
                5_241.775_393,
            ),
        ] {
            let mut opt = FxDigitalOption::builder()
                .id(InstrumentId::new("FXDIG-DATED-REF"))
                .position(Position::Long)
                .spot_basis(FxSpotBasis::ValueDate { date: spot_val })
                .base_currency(Currency::EUR)
                .quote_currency(Currency::USD)
                .strike(1.21)
                .option_type(option_type)
                .payout_type(payout_type)
                .payout_amount(amount)
                .expiry(expiry_180)
                .benchmark_value_date(bench_val)
                .payment_date(pay_date)
                .day_count(DayCount::Act360)
                .domestic_discount_curve_id(CurveId::new("USD-OIS"))
                .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
                .vol_surface_id(CurveId::new("EURUSD-VOL"))
                .attributes(Attributes::new())
                .build()
                .expect("dated digital");
            opt.instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.20);
            let long_pv = opt.value(&market, as_of).expect("long pv").amount();
            assert!(
                (long_pv - expected).abs() < 1e-5,
                "{payout_type:?} {option_type:?} got {long_pv} expected {expected}"
            );
            opt.position = Position::Short;
            let short_pv = opt.value(&market, as_of).expect("short pv").amount();
            assert!((short_pv + expected).abs() < 1e-5);
        }
    }

    #[test]
    fn zero_vol_asset_digital_reports_nonzero_delta_through_metrics() {
        let as_of = date!(2024 - 01 - 01);
        let mut option = build_option(date!(2025 - 01 - 01));
        option.payout_type = DigitalPayoutType::AssetOrNothing;
        option.payout_amount = Money::from((1_000_000_i64, Currency::EUR));
        option.strike = 1.10;
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let market = build_market(as_of, 0.03, 0.01);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("metric result");
        let expected = 990_022.709_467_755_9; // EUR 1m at 1%, 366 ACT/365F days
        assert!((result.get_measures()["delta"] - expected).abs() < 1e-8);
    }

    #[test]
    fn zero_vol_forward_at_strike_rejects_undefined_greeks() {
        let as_of = date!(2024 - 01 - 01);
        for (eur_rate, strike) in [(0.01, 1.224_308_691_601_943_4), (0.03, 1.20)] {
            let market = build_market(as_of, 0.03, eur_rate);
            let mut option = build_option(date!(2025 - 01 - 01));
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.0);
            option.strike = strike;
            for payout_type in [
                DigitalPayoutType::CashOrNothing,
                DigitalPayoutType::AssetOrNothing,
            ] {
                option.payout_type = payout_type;
                option.payout_amount = match payout_type {
                    DigitalPayoutType::CashOrNothing => Money::from((100_000_i64, Currency::USD)),
                    DigitalPayoutType::AssetOrNothing => {
                        Money::from((1_000_000_i64, Currency::EUR))
                    }
                };
                let price = option.value(&market, as_of).expect("price").amount();
                assert_eq!(
                    price, 0.0,
                    "ATM deterministic zero-vol price at {strike} must be 0.0"
                );
                let error = option
                    .price_with_metrics(
                        &market,
                        as_of,
                        &[finstack_quant_valuations_core::metrics::MetricId::Delta],
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect_err("undefined greeks");
                assert!(
                    error
                        .to_string()
                        .contains("deterministic forward equals the strike")
                );
            }
        }
    }

    #[test]
    fn cash_or_nothing_theta_is_analytic() {
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2025 - 04 - 02); // 91.25 -> use Act360 90 days = 0.25 exactly
        let expiry_90 = date!(2025 - 04 - 01);
        let _ = expiry;
        let curve = |id: &str, rate: f64| {
            DiscountCurve::from_zero_rates(
                id,
                as_of,
                &[(0.0, rate), (1.0, rate)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act360,
                finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("flat zero curve")
        };
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("quote");
        let market = MarketContext::new()
            .insert(curve("USD-OIS", 0.03))
            .expect("usd")
            .insert(curve("EUR-OIS", 0.01))
            .expect("eur")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        for (side, pv, theta) in [
            (
                OptionType::Call,
                50_781.126_451_988_33,
                -2.151_668_013_012_981_3,
            ),
            (
                OptionType::Put,
                48_471.679_029_925_51,
                10.309_432_847_142_897,
            ),
        ] {
            let mut option = build_option(expiry_90);
            option.option_type = side;
            option.day_count = DayCount::Act360;
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.15);
            let price = compute_pv_raw(&option, &market, as_of).expect("digital PV");
            let greeks = compute_greeks(&option, &market, as_of).expect("cash digital Greeks");
            assert!((price - pv).abs() < 1e-8);
            assert!((greeks.theta - theta).abs() < 1e-8);
        }
    }

    #[test]
    fn fx_digital_pricer_compute_pv_matches_instrument_value() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let market = build_market(as_of, 0.03, 0.01);

        let via_pricer = compute_pv(&option, &market, as_of).expect("pricer pv");
        let via_instrument = option.value(&market, as_of).expect("instrument pv");

        assert!((via_pricer.amount() - via_instrument.amount()).abs() < 1e-10);
        assert_eq!(via_pricer.currency(), via_instrument.currency());
    }

    #[test]
    fn asset_or_nothing_scales_strictly_with_payout_amount() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2024 - 12 - 31); // exact 365 days = 1.0 ACT/365F year
        let market = build_market(as_of, 0.03, 0.01);
        let mut option = build_option(expiry);
        option.payout_type = DigitalPayoutType::AssetOrNothing;
        option.payout_amount = Money::from((250_000_i64, Currency::EUR));
        option.strike = 1.10;

        let pv = option.value(&market, as_of).expect("live pv").amount();
        let expected_pv = 233_088.808_095_706_13;
        assert!(
            (pv - expected_pv).abs() < 1e-6,
            "live asset digital pv={pv}, expected {expected_pv}"
        );
        let greeks = compute_greeks(&option, &market, as_of).expect("greeks");
        let expected_delta = 676_676.472_020_041_2;
        assert!(
            (greeks.delta - expected_delta).abs() < 1e-5,
            "asset digital delta={0}, expected {expected_delta}",
            greeks.delta
        );

        // Expiry-day ITM (FX matrix 1.25 > 1.10) with Pending status pays 1.25 * 250,000 EUR = 312,500 USD.
        option.payment_status = Some(PaymentDisposition::Pending);
        let expiry_provider = SimpleFxProvider::new();
        expiry_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
            .expect("valid rate");
        let expiry_market = market.insert_fx(FxMatrix::new(Arc::new(expiry_provider), None));
        let expiry_pv = option
            .value(&expiry_market, expiry)
            .expect("expiry pv")
            .amount();
        assert!(
            (expiry_pv - 312_500.0).abs() < 1e-8,
            "expiry asset digital pv={expiry_pv}, expected 312500.0"
        );
    }
}
