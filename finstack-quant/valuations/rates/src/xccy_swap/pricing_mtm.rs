//! MtM-resetting cross-currency swap PV path.
//!
//! Implements the cashflow stream under the CIP no-FX-vol approximation. The constant leg
//! behaves like a vanilla fixed-notional XCCY leg (initial exchange, periodic coupons on
//! `N_C`, final exchange). The resetting leg's notional is re-marked at each accrual-period
//! start using `N_j^R = N_C / X_j^FRA` where `X_j^FRA = X_0 * P_R(T_j) / P_C(T_j)`, with
//! coupons accruing on the new notional and a rebalancing cashflow paid on the resetting
//! leg only to fund the notional change.
//!
//! The constant leg has **no** rebalancing cashflow — this matches standard MtM-XCCY market
//! convention (QuantLib's `MtMCrossCurrencyBasisSwap` is structured the same way). Under
//! CIP no-FX-vol, the constant-currency half of the FX swap that funds the rebalancing is
//! PV-fair from today's perspective, so emitting it explicitly would double-count.
//!
//! The whole PV reduces to a Neumaier-accumulated sum of reporting-currency-converted
//! discounted cashflows, requiring no additional FX surface beyond what
//! `pv_leg_in_reporting_currency` already needs for fixed-notional XCCY.
//!
//! Canonical citation: `docs/REFERENCES.md`
//! (`#andersen-piterbarg-xccy-mtm-reset`).

use crate::xccy_swap::types::{XccySwap, initial_principal_sign};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_valuations_core::instruments::ResettingSide;

fn require_positive_finite(value: f64, id: &str, label: &str) -> Result<()> {
    if !value.is_finite() || value <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XccySwap '{id}' requires a positive finite {label}, got {value}"
        )));
    }
    Ok(())
}

/// Canonical fixing-series ID for an MtM notional reset quoted as
/// `resetting_currency -> constant_currency`.
pub(super) fn mtm_fx_fixing_series_id(
    resetting_currency: finstack_quant_core::currency::Currency,
    constant_currency: finstack_quant_core::currency::Currency,
) -> String {
    finstack_quant_core::market_data::fixings::fixing_series_id(&format!(
        "FX-{resetting_currency}-{constant_currency}"
    ))
}

/// Published `resetting_currency -> constant_currency` MtM reset on `reset_date`, if any.
fn observed_fx_reset(
    context: &finstack_quant_core::market_data::context::MarketContext,
    resetting_currency: finstack_quant_core::currency::Currency,
    constant_currency: finstack_quant_core::currency::Currency,
    reset_date: Date,
) -> Option<f64> {
    let series_id = mtm_fx_fixing_series_id(resetting_currency, constant_currency);
    context
        .get_series(&series_id)
        .ok()?
        .get_value_exact(reset_date)
        .ok()
}

/// Error for a past MtM reset that a still-unsettled flow depends on.
fn missing_fx_reset(
    resetting_currency: finstack_quant_core::currency::Currency,
    constant_currency: finstack_quant_core::currency::Currency,
    reset_date: Date,
    as_of: Date,
) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "Missing MtM FX reset 'FX-{resetting_currency}-{constant_currency}' on {reset_date} \
         (valuation date: {as_of}). Provide it in fixing series '{}'.",
        mtm_fx_fixing_series_id(resetting_currency, constant_currency)
    ))
}

/// Compute the PV of an MtM-resetting XCCY swap in reporting currency.
///
/// Dispatched from `XccySwap::base_value` when `notional_exchange` is `MtmResetting`.
/// Assumes the swap has been validated (schedules aligned, legs in distinct currencies,
/// FX matrix reachable).
pub(crate) fn pv_mtm_reset_raw(
    swap: &XccySwap,
    resetting_side: ResettingSide,
    context: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<f64> {
    let (flows, _) = project_mtm_cashflows(swap, resetting_side, context, as_of)?;
    let fx = context.fx().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "XccySwap '{}': MtM-reset PV requires an FxMatrix in the MarketContext",
            swap.id
        ))
    })?;
    let (constant_leg, resetting_leg) = swap.partition_legs(resetting_side)?;
    let constant_discount = context.get_discounting(&constant_leg.leg.discount_curve_id)?;
    let resetting_discount = context.get_discounting(&resetting_leg.leg.discount_curve_id)?;
    let mut pv = NeumaierAccumulator::new();
    for cashflow in flows.iter().filter(|flow| flow.get_date() > as_of) {
        let curve = if cashflow.get_amount().currency() == constant_leg.notional.currency() {
            &constant_discount
        } else {
            &resetting_discount
        };
        let df = curve
            .as_ref()
            .df_between_dates(as_of, cashflow.get_date())?;
        let df = require_positive_df(df, &swap.id, "native cashflow", cashflow.get_date())?;
        let amount = cashflow.get_amount().amount() * df;
        let converted = if cashflow.get_amount().currency() == swap.reporting_currency {
            amount
        } else {
            amount
                * fx.rate(FxQuery::new(
                    cashflow.get_amount().currency(),
                    swap.reporting_currency,
                    as_of,
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                ))?
                .rate
        };
        pv.add(converted)?;
    }
    pv.get_total()
}

/// Enumerate the complete MtM-resetting cashflow stream for `cashflow_schedule`.
///
/// Projects the native dated events consumed by both [`pv_mtm_reset`] and the reporting schedule as
/// `CashFlow` records in each leg's native currency (no FX conversion, no
/// discounting — `cashflow_schedule` is the pre-PV reporting view). Both legs
/// use their own schedule conventions and exact historical fixings.
///
/// The emitted flows are, in order:
/// 1. Initial principal exchange at `T_0` with amount `sign * N_0^R` (kind `Notional`).
/// 2. For each future coupon period `[T_j, T_{j+1}]`: a floating coupon at the payment
///    date with amount `sign * N_j^R * (R + s) * τ` (kind `Floating`). The notional
///    `N_j^R` captures the per-period mark.
/// 3. For each interior reset `T_j` (j ≥ 1): a rebalancing flow with amount
///    `sign * (N_j^R - N_{j-1}^R)` (kind `Notional`). The constant leg has no
///    corresponding rebalancing — under CIP no-vol the constant-currency half of the
///    funding FX swap is PV-fair, so we don't double-count it.
/// 4. Final principal exchange at `T_n` with amount `sign * N_n^R` (kind `Notional`).
fn project_mtm_cashflows(
    swap: &XccySwap,
    resetting_side: ResettingSide,
    context: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<(
    Vec<finstack_quant_core::cashflow::CashFlow>,
    finstack_quant_cashflows::builder::CashFlowMeta,
)> {
    use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::FxQuery;

    let (constant_leg, resetting_leg) = swap.partition_legs(resetting_side)?;

    let disc_c = context.get_discounting(&constant_leg.leg.discount_curve_id)?;
    let disc_r = context.get_discounting(&resetting_leg.leg.discount_curve_id)?;
    context.validate_projection_index(
        &constant_leg.leg.forward_curve_id,
        &constant_leg.leg.index_id,
    )?;
    let fwd_c = crate::swap_legs::ResolvedProjectionCurve::resolve(
        context,
        &constant_leg.leg.forward_curve_id,
        &constant_leg.leg.discount_curve_id,
    )?;
    context.validate_projection_index(
        &resetting_leg.leg.forward_curve_id,
        &resetting_leg.leg.index_id,
    )?;
    let fwd_r = crate::swap_legs::ResolvedProjectionCurve::resolve(
        context,
        &resetting_leg.leg.forward_curve_id,
        &resetting_leg.leg.discount_curve_id,
    )?;
    let fixings_c =
        crate::swap_legs::optional_fixing_series(context, constant_leg.leg.index_id.as_str())?;
    let fixings_r =
        crate::swap_legs::optional_fixing_series(context, resetting_leg.leg.index_id.as_str())?;

    let fx = context.fx().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "XccySwap '{}': MtM-reset cashflow_schedule requires an FxMatrix in the MarketContext",
            swap.id
        ))
    })?;

    let n_c = constant_leg.notional.amount();
    let spot_x_at_as_of = fx
        .rate(FxQuery::new(
            resetting_leg.notional.currency(),
            constant_leg.notional.currency(),
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))?
        .rate;

    let constant_periods =
        swap.leg_build_periods(constant_leg, swap.resolve_leg_calendar_id(constant_leg)?)?;
    let resetting_periods =
        swap.leg_build_periods(resetting_leg, swap.resolve_leg_calendar_id(resetting_leg)?)?;

    let mut flows: Vec<CashFlow> =
        Vec::with_capacity(constant_periods.len() + resetting_periods.len() * 2 + 4);
    let mut projected_fixings = Vec::new();

    let start_c = swap.adjusted_leg_start(constant_leg)?;
    let start_r = swap.adjusted_leg_start(resetting_leg)?;
    let end_c = swap.adjusted_leg_end(constant_leg)?;
    let end_r = swap.adjusted_leg_end(resetting_leg)?;

    let resetting_currency = resetting_leg.notional.currency();
    let constant_currency = constant_leg.notional.currency();

    let resetting_cal = finstack_quant_core::dates::calendar_by_id_strict(
        swap.resolve_leg_calendar_id(resetting_leg)?,
    )?;
    let adjusted_period_start = |period: &finstack_quant_cashflows::builder::SchedulePeriod| {
        finstack_quant_core::dates::adjust(
            period.accrual_start,
            resetting_leg.leg.business_day_convention,
            resetting_cal,
        )
    };

    // Period `j`'s notional still drives an unsettled flow: its coupon, the
    // rebalancing exchange at the next period start, or the final exchange.
    // A past reset is only required when this holds.
    let period_needs_notional = |j: usize| -> Result<bool> {
        let coupon_live = resetting_periods
            .get(j)
            .is_some_and(|p| p.payment_date > as_of);
        let next_rebal_live = match resetting_periods.get(j + 1) {
            Some(next) => adjusted_period_start(next)? > as_of,
            None => false,
        };
        let final_live = j + 1 == resetting_periods.len() && end_r > as_of;
        Ok(coupon_live || next_rebal_live || final_live)
    };

    // Per-period notional at T_start — also drives the initial principal cashflow.
    // A reset on or before `as_of` uses its published fixing. An unpublished
    // reset on `as_of`, or a past one nothing depends on, keeps the contractual
    // resetting notional.
    let n_r_initial = if start_r <= as_of {
        match observed_fx_reset(context, resetting_currency, constant_currency, start_r) {
            Some(historical_fx) => {
                require_positive_finite(
                    historical_fx,
                    swap.id.as_str(),
                    "historical initial FX reset",
                )?;
                n_c / historical_fx
            }
            None if start_r < as_of && period_needs_notional(0)? => {
                return Err(missing_fx_reset(
                    resetting_currency,
                    constant_currency,
                    start_r,
                    as_of,
                ));
            }
            None => resetting_leg.notional.amount(),
        }
    } else {
        compute_resetting_notional(
            n_c,
            spot_x_at_as_of,
            as_of,
            start_c,
            disc_c.as_ref(),
            disc_r.as_ref(),
            &swap.id,
        )?
    };

    // Initial principal exchanges.
    flows.push({
        // The swap opens from the schedule notional, and the initial exchange
        // is a principal movement equal to its cash (record
        // CORE-CONVENTIONS-015 #4, #5).
        let cash = Money::new(
            initial_principal_sign(constant_leg.side) * n_c,
            constant_leg.notional.currency(),
        )?;
        CashFlowParams::new(start_c, None, cash, CFKind::Notional, 0.0, None)
            .with_principal_delta(cash.checked_neg())
            .with_principal_date(start_c)
            .build()?
    });
    let cf_initial_amount = initial_principal_sign(resetting_leg.side) * n_r_initial;
    flows.push({
        // The swap opens from the schedule notional, and the initial exchange
        // is a principal movement equal to its cash (record
        // CORE-CONVENTIONS-015 #4, #5).
        let cash = Money::from_model_value(cf_initial_amount, resetting_leg.notional.currency())?;
        CashFlowParams::new(start_r, None, cash, CFKind::Notional, 0.0, None)
            .with_principal_delta(cash.checked_neg())
            .with_principal_date(start_r)
            .build()?
    });

    let spread_c = constant_leg.leg.spread_bp.as_f64() / 10_000.0;
    let constant_final_end = constant_periods.last().map(|period| period.accrual_end);
    for period in &constant_periods {
        if period.payment_date <= as_of {
            continue;
        }
        let projected = swap.projected_leg_period(
            constant_leg,
            &fwd_c,
            fixings_c,
            period,
            as_of,
            crate::xccy_swap::types::XccyPeriodProjectionArgs {
                published_today: context
                    .get_fixing_published(constant_leg.leg.index_id.as_str(), as_of),
                end_is_termination_date: Some(period.accrual_end) == constant_final_end,
                projected_fixings: Some(&mut projected_fixings),
            },
        )?;
        let all_in = projected.all_in_rate(spread_c);
        flows.push(
            CashFlowParams::new(
                period.payment_date,
                projected.fixing_date.or(period.reset_date),
                Money::from_model_value(
                    constant_leg.side.sign() * projected.unsigned_coupon(n_c, spread_c),
                    constant_leg.notional.currency(),
                )?,
                CFKind::Floating,
                projected.year_fraction,
                Some(all_in),
            )
            .build()?,
        );
    }

    let spread_decimal = resetting_leg.leg.spread_bp.as_f64() / 10_000.0;

    let mut n_r_prev = n_r_initial;
    let resetting_final_end = resetting_periods.last().map(|period| period.accrual_end);
    for (j, period) in resetting_periods.iter().enumerate() {
        let mut has_notional_fixing = true;
        let reset_date_j = adjusted_period_start(period)?;
        let n_r_j = if j == 0 {
            n_r_initial
        } else if reset_date_j < as_of {
            match observed_fx_reset(context, resetting_currency, constant_currency, reset_date_j) {
                Some(historical_fx) => {
                    require_positive_finite(
                        historical_fx,
                        swap.id.as_str(),
                        "historical FX reset",
                    )?;
                    n_c / historical_fx
                }
                None if period_needs_notional(j)? => {
                    return Err(missing_fx_reset(
                        resetting_currency,
                        constant_currency,
                        reset_date_j,
                        as_of,
                    ));
                }
                None => {
                    has_notional_fixing = false;
                    resetting_leg.notional.amount()
                }
            }
        } else {
            compute_resetting_notional(
                n_c,
                spot_x_at_as_of,
                as_of,
                reset_date_j,
                disc_c.as_ref(),
                disc_r.as_ref(),
                &swap.id,
            )?
        };

        if j > 0 && has_notional_fixing {
            projected_fixings.push(finstack_quant_cashflows::fixings::ProjectedFixing {
                series_id: mtm_fx_fixing_series_id(
                    resetting_leg.notional.currency(),
                    constant_leg.notional.currency(),
                ),
                date: reset_date_j,
                value: Some(n_c / n_r_j),
            });
        }
        // Coupon at payment date on the period-start notional N_j^R.
        if period.payment_date > as_of {
            let projected_r = swap.projected_leg_period(
                resetting_leg,
                &fwd_r,
                fixings_r,
                period,
                as_of,
                crate::xccy_swap::types::XccyPeriodProjectionArgs {
                    published_today: context
                        .get_fixing_published(resetting_leg.leg.index_id.as_str(), as_of),
                    end_is_termination_date: Some(period.accrual_end) == resetting_final_end,
                    projected_fixings: Some(&mut projected_fixings),
                },
            )?;
            let coupon_amount =
                resetting_leg.side.sign() * projected_r.unsigned_coupon(n_r_j, spread_decimal);
            flows.push(
                CashFlowParams::new(
                    period.payment_date,
                    projected_r.fixing_date.or(period.reset_date),
                    Money::from_model_value(coupon_amount, resetting_leg.notional.currency())?,
                    CFKind::Floating,
                    projected_r.year_fraction,
                    Some(projected_r.all_in_rate(spread_decimal)),
                )
                .build()?,
            );
        }

        // Rebalancing at the START of this period (j >= 1 only).
        if j > 0 && reset_date_j > as_of {
            let delta_n_r = n_r_j - n_r_prev;
            let rebal_amount = initial_principal_sign(resetting_leg.side) * delta_n_r;
            if rebal_amount != 0.0 {
                flows.push({
                    // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                    let cash =
                        Money::from_model_value(rebal_amount, resetting_leg.notional.currency())?;
                    CashFlowParams::new(reset_date_j, None, cash, CFKind::Notional, 0.0, None)
                        .with_principal_delta(cash.checked_neg())
                        .with_principal_date(reset_date_j)
                        .build()?
                });
            }
        }

        n_r_prev = n_r_j;
    }

    // Final principal exchanges; the resetting leg uses its last marked notional.
    flows.push({
        // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
        let cash = Money::new(
            constant_leg.side.sign() * n_c,
            constant_leg.notional.currency(),
        )?;
        CashFlowParams::new(end_c, None, cash, CFKind::Notional, 0.0, None)
            .with_principal_delta(cash.checked_neg())
            .with_principal_date(end_c)
            .build()?
    });
    let cf_final_amount = resetting_leg.side.sign() * n_r_prev;
    flows.push({
        // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
        let cash = Money::from_model_value(cf_final_amount, resetting_leg.notional.currency())?;
        CashFlowParams::new(end_r, None, cash, CFKind::Notional, 0.0, None)
            .with_principal_delta(cash.checked_neg())
            .with_principal_date(end_r)
            .build()?
    });

    Ok((
        flows,
        finstack_quant_cashflows::builder::CashFlowMeta {
            projected_fixings,
            untracked_principal: true,
            ..Default::default()
        },
    ))
}

pub(crate) fn mtm_cashflow_schedule(
    swap: &XccySwap,
    resetting_side: ResettingSide,
    context: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
    let (flows, meta) = project_mtm_cashflows(swap, resetting_side, context, as_of)?;
    let (_, resetting_leg) = swap.partition_legs(resetting_side)?;
    finstack_quant_cashflows::schedule_from_classified_flows(
        flows,
        resetting_leg.leg.day_count,
        finstack_quant_cashflows::ScheduleBuildOpts {
            notional_hint: Some(resetting_leg.notional),
            meta,
        },
    )
}

/// Per-period resetting-leg notional under CIP no-FX-vol: `N_C / X_t^FRA`.
///
/// Uses *relative* discount factors from `as_of` via
/// [`Discounting::df_between_dates`](finstack_quant_core::market_data::traits::Discounting::df_between_dates) so the CIP forward FX
/// `X_t^FRA = spot_x_at_as_of · P_R(as_of, t) / P_C(as_of, t)` is consistent
/// with the spot rate observed at `as_of`. Using absolute DFs from each curve's
/// base date would only agree when `as_of == curve.base_date` — i.e., the same
/// day the curves were calibrated — and would silently bias every intraday
/// revaluation.
///
fn compute_resetting_notional(
    n_constant: f64,
    spot_x_at_as_of: f64,
    as_of: Date,
    date: Date,
    disc_c: &dyn Discounting,
    disc_r: &dyn Discounting,
    swap_id: &finstack_quant_core::types::InstrumentId,
) -> Result<f64> {
    let p_c = disc_c.df_between_dates(as_of, date)?;
    let p_c = require_positive_df(p_c, swap_id, "constant-leg", date)?;
    let p_r = disc_r.df_between_dates(as_of, date)?;
    let p_r = require_positive_df(p_r, swap_id, "resetting-leg", date)?;
    let x_t = spot_x_at_as_of * (p_r / p_c);
    if !x_t.is_finite() || x_t <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XccySwap '{swap_id}': non-positive forward FX at date {date}"
        )));
    }
    Ok(n_constant / x_t)
}

/// Guard that a discount factor is finite and strictly positive; returns the value on success.
fn require_positive_df(
    df: f64,
    swap_id: &finstack_quant_core::types::InstrumentId,
    curve_role: &str,
    date: Date,
) -> Result<f64> {
    if !df.is_finite() || df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XccySwap '{swap_id}': non-positive/non-finite {curve_role} DF at {date}: {df}"
        )));
    }
    Ok(df)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_fx_reset_requires_exact_fixing_series_observation() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
        use time::macros::date;

        let reset_date = date!(2025 - 01 - 02);
        let series = ScalarTimeSeries::new(
            mtm_fx_fixing_series_id(Currency::EUR, Currency::USD),
            vec![(reset_date, 1.08)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("valid FX fixing series");
        let market = MarketContext::new().insert_series(series);

        assert_eq!(
            observed_fx_reset(&market, Currency::EUR, Currency::USD, reset_date),
            Some(1.08)
        );
        assert_eq!(
            observed_fx_reset(&market, Currency::EUR, Currency::USD, date!(2025 - 01 - 01)),
            None
        );
        assert_eq!(
            observed_fx_reset(
                &MarketContext::new(),
                Currency::EUR,
                Currency::USD,
                reset_date
            ),
            None
        );
    }

    #[test]
    fn resetting_notional_matches_formula() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use time::Month;

        let base = Date::from_calendar_date(2025, Month::January, 2).expect("date");
        // Flat 2% USD discount, flat 1% EUR discount, Act/365F.
        let disc_c = DiscountCurve::builder(CurveId::new("USD-OIS"))
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, (-0.02_f64 * 5.0).exp())])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("build USD curve");
        let disc_r = DiscountCurve::builder(CurveId::new("EUR-OIS"))
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, (-0.01_f64 * 5.0).exp())])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("build EUR curve");

        let spot = 1.10_f64; // USD per EUR
        let n_c = 10_000_000.0;
        // Use a date 2.5 years from base (approximately, using Act/365F).
        // 2.5 * 365.25 ≈ 913 days — round to 912 for even arithmetic.
        let date = Date::from_calendar_date(2027, Month::July, 2).expect("date");
        let swap_id = InstrumentId::new("TEST-XCCY-SWAP");

        // Reference values computed via df_on_date (each curve uses its own axis).
        // When `as_of == curve.base_date`, the relative DF equals df_on_date.
        let p_c = disc_c.df_on_date(date).expect("p_c");
        let p_r = disc_r.df_on_date(date).expect("p_r");
        let expected = n_c / (spot * p_r / p_c);

        let actual = compute_resetting_notional(n_c, spot, base, date, &disc_c, &disc_r, &swap_id)
            .expect("formula ok");
        assert!(
            (actual - expected).abs() < 1e-6,
            "got {actual}, expected {expected}"
        );
    }

    /// Regression: the resetting notional must use the CIP forward
    /// `F = S · P_R / P_C` (low-yield currency trades at a forward premium),
    /// verified against a hand-computed value rather than the implementation's
    /// own DF lookups.
    ///
    /// EUR@1% (resetting), USD@2% (constant), S = 1.10 USD per EUR:
    /// F(1y) = 1.10 · e^{-0.01} / e^{-0.02} = 1.10 · e^{0.01} ≈ 1.111055,
    /// so N_R(1y) = N_C / F(1y) ≈ 9,000,455 EUR for N_C = 10mm USD.
    #[test]
    fn resetting_notional_matches_hand_computed_cip_forward() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use time::Month;

        let base = Date::from_calendar_date(2025, Month::January, 2).expect("date");
        // Pin an explicit knot at t = 1.0 so the 1y DF is exactly e^{-r}
        // regardless of the linear-in-DF interpolation between knots.
        let disc_c = DiscountCurve::builder(CurveId::new("USD-OIS"))
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.02_f64).exp()),
                (5.0, (-0.02_f64 * 5.0).exp()),
            ])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("build USD curve");
        let disc_r = DiscountCurve::builder(CurveId::new("EUR-OIS"))
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.01_f64).exp()),
                (5.0, (-0.01_f64 * 5.0).exp()),
            ])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("build EUR curve");

        let spot = 1.10_f64; // USD per EUR
        let n_c = 10_000_000.0; // USD
        // Exactly 365 days from base under Act/365F -> t = 1.0.
        let date = Date::from_calendar_date(2026, Month::January, 2).expect("date");
        let swap_id = InstrumentId::new("TEST-XCCY-SWAP");

        let forward = spot * (0.01_f64).exp(); // S · e^{(r_C − r_R)·1y}
        assert!(
            forward > spot,
            "low-yield EUR must be at a forward premium vs USD"
        );
        let expected = n_c / forward;

        let actual = compute_resetting_notional(n_c, spot, base, date, &disc_c, &disc_r, &swap_id)
            .expect("formula ok");
        assert!(
            (actual - expected).abs() < 1e-6,
            "got {actual}, expected hand-computed {expected}"
        );
    }
}
