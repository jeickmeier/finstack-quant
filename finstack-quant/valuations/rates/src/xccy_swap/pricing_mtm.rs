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

use crate::xccy_swap::types::{MtMFxResetSpec, XccySwap, initial_principal_sign};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, HolidayCalendar};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::money::Money;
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

/// Distinct contractual date roles for one MtM FX notional reset (Rec 16 Cl. 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MtMFxResetDates {
    /// Date on which the FX benchmark fixing is observed / released.
    fixing_date: Date,
    /// FX reference value date at which the CIP forward `X_L` is formed.
    fx_value_date: Date,
    /// Date from which the new resetting notional governs coupon accrual.
    notional_effective_date: Date,
    /// Actual payment date of the principal rebalancing cashflow.
    settlement_date: Date,
}

impl MtMFxResetDates {
    fn resolve(
        notional_effective_date: Date,
        spec: Option<&MtMFxResetSpec>,
        resetting_cal: &dyn HolidayCalendar,
        fixing_cal: &dyn HolidayCalendar,
    ) -> Result<Self> {
        let Some(spec) = spec else {
            return Ok(Self {
                fixing_date: notional_effective_date,
                fx_value_date: notional_effective_date,
                notional_effective_date,
                settlement_date: notional_effective_date,
            });
        };
        let fixing_date =
            notional_effective_date.add_business_days(-spec.fixing_lag_days, fixing_cal)?;
        let fx_value_date = fixing_date.add_business_days(spec.fx_value_lag_days, fixing_cal)?;
        let settlement_date =
            notional_effective_date.add_business_days(spec.payment_lag_days, resetting_cal)?;
        Ok(Self {
            fixing_date,
            fx_value_date,
            notional_effective_date,
            settlement_date,
        })
    }
}

/// Convert an FX quote with value date `quote_value_date` to valuation-date
/// cash FX `X_V` on the active collateral/funding discount curves (Rec 16 Cl. 4).
///
/// When `quote_value_date == as_of`, returns the quote directly as cash FX.
/// For a later-value spot quote `S_P` (`quote_value_date > as_of`), bridges via
/// `X_V = S_P * D_C(as_of, P) / D_R(as_of, P)`.
fn bridge_spot_fx_to_cash(
    quote_rate: f64,
    as_of: Date,
    quote_value_date: Date,
    disc_c: &dyn Discounting,
    disc_r: &dyn Discounting,
    swap_id: &finstack_quant_core::types::InstrumentId,
) -> Result<f64> {
    require_positive_finite(quote_rate, swap_id.as_str(), "FX quote rate")?;
    if quote_value_date == as_of {
        return Ok(quote_rate);
    }
    let p_c = require_positive_df(
        disc_c.df_between_dates(as_of, quote_value_date)?,
        swap_id,
        "constant-leg FX spot bridge",
        quote_value_date,
    )?;
    let p_r = require_positive_df(
        disc_r.df_between_dates(as_of, quote_value_date)?,
        swap_id,
        "resetting-leg FX spot bridge",
        quote_value_date,
    )?;
    let cash_fx = quote_rate * (p_c / p_r);
    require_positive_finite(cash_fx, swap_id.as_str(), "bridged cash FX X_V")?;
    Ok(cash_fx)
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

/// Exact retained MtM reset in the direction `resetting_currency -> constant_currency`
/// looked up under the explicit FX benchmark index identifier.
fn observed_fx_reset(
    context: &finstack_quant_core::market_data::context::MarketContext,
    fx_index_id: &str,
    reset_date: Date,
) -> Result<Option<f64>> {
    let Some(series) = crate::swap_legs::optional_fixing_series(context, fx_index_id)? else {
        return Ok(None);
    };
    match series.get_value_exact(reset_date) {
        Ok(rate) => Ok(Some(rate)),
        Err(error) if error.kind() == finstack_quant_core::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Error for a past MtM reset that a still-unsettled flow depends on.
fn missing_fx_reset(
    fx_index_id: &str,
    reset_date: Date,
    as_of: Date,
) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "Missing MtM FX reset '{fx_index_id}' on {reset_date} \
         (valuation date: {as_of}). Provide it in fixing series '{}'.",
        finstack_quant_core::market_data::fixings::fixing_series_id(fx_index_id)
    ))
}

/// Compute the reporting-currency FX conversion rate for a cashflow currency
/// consistent with the valuation-date bridged cash FX `X_V(resetting -> constant)`.
fn mtm_reporting_fx_rate(
    flow_currency: finstack_quant_core::currency::Currency,
    reporting_currency: finstack_quant_core::currency::Currency,
    constant_currency: finstack_quant_core::currency::Currency,
    resetting_currency: finstack_quant_core::currency::Currency,
    spot_x_at_as_of: f64,
    fx: &finstack_quant_core::money::fx::FxMatrix,
    as_of: Date,
) -> Result<f64> {
    if flow_currency == reporting_currency {
        return Ok(1.0);
    }
    if flow_currency == resetting_currency && reporting_currency == constant_currency {
        return Ok(spot_x_at_as_of);
    }
    if flow_currency == constant_currency && reporting_currency == resetting_currency {
        return Ok(1.0 / spot_x_at_as_of);
    }
    let constant_to_reporting = fx
        .rate(FxQuery::new(
            constant_currency,
            reporting_currency,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))?
        .rate;
    if flow_currency == constant_currency {
        Ok(constant_to_reporting)
    } else {
        Ok(spot_x_at_as_of * constant_to_reporting)
    }
}

/// Reporting-currency cash FX conversion rates for cashflow export of an
/// MtM-resetting XCCY swap, matching [`pv_mtm_reset_raw`].
pub(crate) fn mtm_reporting_fx_rates(
    swap: &XccySwap,
    resetting_side: ResettingSide,
    context: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<std::collections::HashMap<finstack_quant_core::currency::Currency, f64>> {
    let (constant_leg, resetting_leg) = swap.partition_legs(resetting_side)?;
    let disc_c = context.get_discounting(&constant_leg.leg.discount_curve_id)?;
    let disc_r = context.get_discounting(&resetting_leg.leg.discount_curve_id)?;
    let fx = context.fx().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "XccySwap '{}': MtM-reset cashflow export requires an FxMatrix in the MarketContext",
            swap.id
        ))
    })?;
    let resetting_cal = finstack_quant_core::dates::calendar_by_id_strict(
        swap.resolve_leg_calendar_id(resetting_leg)?,
    )?;
    let fixing_cal: &dyn HolidayCalendar = match swap
        .mtm_reset_spec
        .as_ref()
        .and_then(|spec| spec.fixing_calendar_id.as_ref())
    {
        Some(cal_id) => finstack_quant_core::dates::calendar_by_id_strict(cal_id.as_str())?,
        None => resetting_cal,
    };
    let constant_currency = constant_leg.notional.currency();
    let resetting_currency = resetting_leg.notional.currency();
    let raw_fx_quote = fx
        .rate(FxQuery::new(
            resetting_currency,
            constant_currency,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))?
        .rate;
    let spot_value_lag = swap
        .mtm_reset_spec
        .as_ref()
        .map_or(0, |spec| spec.spot_value_lag_days);
    let quote_value_date = as_of.add_business_days(spot_value_lag, fixing_cal)?;
    let spot_x_at_as_of = bridge_spot_fx_to_cash(
        raw_fx_quote,
        as_of,
        quote_value_date,
        disc_c.as_ref(),
        disc_r.as_ref(),
        &swap.id,
    )?;
    let mut rates = std::collections::HashMap::new();
    for flow_currency in [constant_currency, resetting_currency] {
        if flow_currency != swap.reporting_currency {
            let rate = mtm_reporting_fx_rate(
                flow_currency,
                swap.reporting_currency,
                constant_currency,
                resetting_currency,
                spot_x_at_as_of,
                fx,
                as_of,
            )?;
            rates.insert(flow_currency, rate);
        }
    }
    Ok(rates)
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
    let (flows, _, fx, spot_x_at_as_of) =
        project_mtm_cashflows(swap, resetting_side, context, as_of)?;
    let (constant_leg, resetting_leg) = swap.partition_legs(resetting_side)?;
    let constant_currency = constant_leg.notional.currency();
    let resetting_currency = resetting_leg.notional.currency();
    let constant_discount = context.get_discounting(&constant_leg.leg.discount_curve_id)?;
    let resetting_discount = context.get_discounting(&resetting_leg.leg.discount_curve_id)?;
    let mut pv = NeumaierAccumulator::new();
    for cashflow in flows.iter().filter(|flow| flow.get_date() > as_of) {
        let flow_currency = cashflow.get_amount().currency();
        let curve = if flow_currency == constant_currency {
            &constant_discount
        } else {
            &resetting_discount
        };
        let df = curve
            .as_ref()
            .df_between_dates(as_of, cashflow.get_date())?;
        let df = require_positive_df(df, &swap.id, "native cashflow", cashflow.get_date())?;
        let amount = cashflow.get_amount().amount() * df;
        let rate = mtm_reporting_fx_rate(
            flow_currency,
            swap.reporting_currency,
            constant_currency,
            resetting_currency,
            spot_x_at_as_of,
            fx,
            as_of,
        )?;
        pv.add(amount * rate)?;
    }
    pv.get_total()
}

/// Enumerate the complete MtM-resetting cashflow stream for `cashflow_schedule`.
///
/// Projects the native dated events consumed by both [`pv_mtm_reset_raw`] and the reporting schedule as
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
fn project_mtm_cashflows<'a>(
    swap: &XccySwap,
    resetting_side: ResettingSide,
    context: &'a finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<(
    Vec<finstack_quant_core::cashflow::CashFlow>,
    finstack_quant_cashflows::builder::CashFlowMeta,
    &'a finstack_quant_core::money::fx::FxMatrix,
    f64,
)> {
    use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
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

    let resetting_cal = finstack_quant_core::dates::calendar_by_id_strict(
        swap.resolve_leg_calendar_id(resetting_leg)?,
    )?;
    let fixing_cal: &dyn HolidayCalendar = match swap
        .mtm_reset_spec
        .as_ref()
        .and_then(|spec| spec.fixing_calendar_id.as_ref())
    {
        Some(cal_id) => finstack_quant_core::dates::calendar_by_id_strict(cal_id.as_str())?,
        None => resetting_cal,
    };

    let n_c = constant_leg.notional.amount();
    let raw_fx_quote = fx
        .rate(FxQuery::new(
            resetting_leg.notional.currency(),
            constant_leg.notional.currency(),
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))?
        .rate;
    let spot_value_lag = swap
        .mtm_reset_spec
        .as_ref()
        .map_or(0, |spec| spec.spot_value_lag_days);
    let quote_value_date = as_of.add_business_days(spot_value_lag, fixing_cal)?;
    // Bridge spot FX quote S_P at value date P to valuation-date cash FX X_V (Rec 16 Cl. 4).
    let spot_x_at_as_of = bridge_spot_fx_to_cash(
        raw_fx_quote,
        as_of,
        quote_value_date,
        disc_c.as_ref(),
        disc_r.as_ref(),
        &swap.id,
    )?;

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

    let fx_index = match &swap.mtm_reset_spec {
        Some(spec) => spec.fx_index_id.as_str().to_string(),
        None => format!("FX-{resetting_currency}-{constant_currency}"),
    };
    let fx_source = format!("CIP/{}/{}", disc_r.id(), disc_c.id());
    let projected_reset =
        |fixing_date: Date, fx_value_date: Date, projected_fixings: &mut Vec<_>| -> Result<f64> {
            let (notional, quote) = compute_resetting_notional(
                n_c,
                spot_x_at_as_of,
                as_of,
                fx_value_date,
                disc_c.as_ref(),
                disc_r.as_ref(),
                &swap.id,
            )?;
            projected_fixings.push(finstack_quant_cashflows::fixings::ProjectedFixing::new(
                &fx_index,
                fixing_date,
                quote,
                as_of,
                &fx_source,
            )?);
            Ok(notional)
        };

    let reset_dates =
        |period: &finstack_quant_cashflows::builder::SchedulePeriod| -> Result<MtMFxResetDates> {
            let start = finstack_quant_core::dates::adjust(
                period.get_accrual_start(),
                resetting_leg.leg.business_day_convention,
                resetting_cal,
            )?;
            MtMFxResetDates::resolve(
                start,
                swap.mtm_reset_spec.as_ref(),
                resetting_cal,
                fixing_cal,
            )
        };

    // Period `j`'s notional still drives an unsettled flow: its coupon, the
    // rebalancing exchange at the next period start, or the final exchange.
    // A past reset is only required when this holds.
    let period_needs_notional = |j: usize| -> Result<bool> {
        let coupon_live = resetting_periods
            .get(j)
            .is_some_and(|p| p.get_payment_date() > as_of);
        let next_rebal_live = match resetting_periods.get(j + 1) {
            Some(next) => reset_dates(next)?.settlement_date > as_of,
            None => false,
        };
        let final_live = j + 1 == resetting_periods.len() && end_r > as_of;
        Ok(coupon_live || next_rebal_live || final_live)
    };

    // Initial and subsequent resets use the same quote direction and information phase.
    let released = |fixing_date: Date| {
        fixing_date < as_of
            || (fixing_date == as_of && context.get_fixing_published(&fx_index, as_of))
    };
    let initial_dates = MtMFxResetDates::resolve(
        start_r,
        swap.mtm_reset_spec.as_ref(),
        resetting_cal,
        fixing_cal,
    )?;
    let n_r_initial = if released(initial_dates.fixing_date) {
        match observed_fx_reset(context, &fx_index, initial_dates.fixing_date)? {
            Some(historical_fx) => {
                require_positive_finite(
                    historical_fx,
                    swap.id.as_str(),
                    "historical initial FX reset",
                )?;
                n_c / historical_fx
            }
            None if period_needs_notional(0)? => {
                return Err(missing_fx_reset(
                    &fx_index,
                    initial_dates.fixing_date,
                    as_of,
                ));
            }
            None => resetting_leg.notional.amount(),
        }
    } else {
        projected_reset(
            initial_dates.fixing_date,
            initial_dates.fx_value_date,
            &mut projected_fixings,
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
            .with_principal(cash.checked_neg(), start_c)
            .build()?
    });
    let cf_initial_amount = initial_principal_sign(resetting_leg.side) * n_r_initial;
    flows.push({
        // The swap opens from the schedule notional, and the initial exchange
        // is a principal movement equal to its cash (record
        // CORE-CONVENTIONS-015 #4, #5).
        let cash = Money::from_model_value(cf_initial_amount, resetting_leg.notional.currency())?;
        CashFlowParams::new(start_r, None, cash, CFKind::Notional, 0.0, None)
            .with_principal(cash.checked_neg(), start_r)
            .build()?
    });

    let spread_c = constant_leg.leg.spread_bp.as_f64() * ONE_BASIS_POINT;
    let constant_final_end = constant_periods
        .last()
        .map(|period| period.get_accrual_end());
    for period in &constant_periods {
        if period.get_payment_date() <= as_of {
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
                end_is_termination_date: Some(period.get_accrual_end()) == constant_final_end,
                projected_fixings: Some(&mut projected_fixings),
            },
        )?;
        let all_in = projected.all_in_rate(spread_c);
        flows.push(
            CashFlowParams::new(
                period.get_payment_date(),
                projected.fixing_date.or(period.get_reset_date()),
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

    let spread_decimal = resetting_leg.leg.spread_bp.as_f64() * ONE_BASIS_POINT;

    let mut n_r_prev = n_r_initial;
    let resetting_final_end = resetting_periods
        .last()
        .map(|period| period.get_accrual_end());
    for (j, period) in resetting_periods.iter().enumerate() {
        let dates_j = reset_dates(period)?;
        if dates_j.notional_effective_date > period.get_accrual_end() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "XccySwap '{}': MtM notional effective date {} exceeds period accrual end {}",
                swap.id,
                dates_j.notional_effective_date,
                period.get_accrual_end()
            )));
        }
        let n_r_j = if j == 0 {
            n_r_initial
        } else if released(dates_j.fixing_date) {
            match observed_fx_reset(context, &fx_index, dates_j.fixing_date)? {
                Some(historical_fx) => {
                    require_positive_finite(
                        historical_fx,
                        swap.id.as_str(),
                        "historical FX reset",
                    )?;
                    n_c / historical_fx
                }
                None if period_needs_notional(j)? => {
                    return Err(missing_fx_reset(&fx_index, dates_j.fixing_date, as_of));
                }
                None => resetting_leg.notional.amount(),
            }
        } else {
            projected_reset(
                dates_j.fixing_date,
                dates_j.fx_value_date,
                &mut projected_fixings,
            )?
        };

        // Coupon at payment date on the period-start notional N_j^R.
        if period.get_payment_date() > as_of {
            let projected_r = swap.projected_leg_period(
                resetting_leg,
                &fwd_r,
                fixings_r,
                period,
                as_of,
                crate::xccy_swap::types::XccyPeriodProjectionArgs {
                    published_today: context
                        .get_fixing_published(resetting_leg.leg.index_id.as_str(), as_of),
                    end_is_termination_date: Some(period.get_accrual_end()) == resetting_final_end,
                    projected_fixings: Some(&mut projected_fixings),
                },
            )?;
            let coupon_amount =
                resetting_leg.side.sign() * projected_r.unsigned_coupon(n_r_j, spread_decimal);
            flows.push(
                CashFlowParams::new(
                    period.get_payment_date(),
                    projected_r.fixing_date.or(period.get_reset_date()),
                    Money::from_model_value(coupon_amount, resetting_leg.notional.currency())?,
                    CFKind::Floating,
                    projected_r.year_fraction,
                    Some(projected_r.all_in_rate(spread_decimal)),
                )
                .build()?,
            );
        }

        // Rebalancing at the settlement date of this period reset (j >= 1 only).
        if j > 0 && dates_j.settlement_date > as_of {
            let delta_n_r = n_r_j - n_r_prev;
            let rebal_amount = initial_principal_sign(resetting_leg.side) * delta_n_r;
            if rebal_amount != 0.0 {
                flows.push({
                    // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                    let cash =
                        Money::from_model_value(rebal_amount, resetting_leg.notional.currency())?;
                    CashFlowParams::new(
                        dates_j.settlement_date,
                        None,
                        cash,
                        CFKind::Notional,
                        0.0,
                        None,
                    )
                    .with_principal(cash.checked_neg(), dates_j.settlement_date)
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
            .with_principal(cash.checked_neg(), end_c)
            .build()?
    });
    let cf_final_amount = resetting_leg.side.sign() * n_r_prev;
    flows.push({
        // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
        let cash = Money::from_model_value(cf_final_amount, resetting_leg.notional.currency())?;
        CashFlowParams::new(end_r, None, cash, CFKind::Notional, 0.0, None)
            .with_principal(cash.checked_neg(), end_r)
            .build()?
    });

    Ok((
        flows,
        finstack_quant_cashflows::builder::CashFlowMeta {
            representation: finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            projected_fixings,
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
        fx,
        spot_x_at_as_of,
    ))
}

pub(crate) fn mtm_cashflow_schedule(
    swap: &XccySwap,
    resetting_side: ResettingSide,
    context: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
    let (flows, meta, _, _) = project_mtm_cashflows(swap, resetting_side, context, as_of)?;
    finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(flows, None, meta)
}

/// Per-period resetting-leg notional under CIP no-FX-vol: `N_C / X_t^FRA`.
///
/// Uses *relative* discount factors from `as_of` via
/// [`Discounting::df_between_dates`] so the CIP forward FX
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
) -> Result<(f64, f64)> {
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
    Ok((n_constant / x_t, x_t))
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
            observed_fx_reset(&market, "FX-EUR-USD", reset_date).unwrap(),
            Some(1.08)
        );
        assert_eq!(
            observed_fx_reset(&market, "FX-EUR-USD", date!(2025 - 01 - 01)).unwrap(),
            None
        );
        assert_eq!(
            observed_fx_reset(&MarketContext::new(), "FX-EUR-USD", reset_date).unwrap(),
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
        // Five-year ACT/365F factors at continuous USD 2% and EUR 1%.
        let disc_c = DiscountCurve::builder(CurveId::new("USD-OIS"))
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, 0.9048374180359595)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("build USD curve");
        let disc_r = DiscountCurve::builder(CurveId::new("EUR-OIS"))
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, 0.951229424500714)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("build EUR curve");

        let spot = 1.10_f64; // USD per EUR
        let n_c = 10_000_000.0;
        let date = Date::from_calendar_date(2027, Month::July, 2).expect("date");
        let swap_id = InstrumentId::new("TEST-XCCY-SWAP");

        // Independently interpolated linear DFs at 911 ACT/365F days
        // and converted USD 10 million at the resulting CIP forward.
        let expected = 8_875_129.783498239;

        let (actual, _) =
            compute_resetting_notional(n_c, spot, base, date, &disc_c, &disc_r, &swap_id)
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
    /// so N_R(1y) = N_C / F(1y) ≈ 9,000,453 EUR for N_C = 10mm USD.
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
                (1.0, 0.9801986733067553),
                (5.0, 0.9048374180359595),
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
                (1.0, 0.9900498337491681),
                (5.0, 0.951229424500714),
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

        let expected = 9_000_453.034083346;

        // The raw one-year CIP quote above remains defined at zero notional.
        let (zero, zero_quote) =
            compute_resetting_notional(0.0, spot, base, date, &disc_c, &disc_r, &swap_id).unwrap();
        assert_eq!(zero, 0.0);
        assert!((zero_quote - 1.111055183792585).abs() < 1e-14);

        let (actual, quote) =
            compute_resetting_notional(n_c, spot, base, date, &disc_c, &disc_r, &swap_id)
                .expect("formula ok");
        assert_eq!(quote, zero_quote);
        assert!(
            actual < 9_090_909.09090909,
            "EUR notional must fall at a forward premium"
        );
        assert!(
            (actual - expected).abs() < 1e-6,
            "got {actual}, expected hand-computed {expected}"
        );
    }

    #[test]
    fn mtm_reset_spec_resolves_distinct_four_date_roles_and_bridges_spot_to_cash() {
        use finstack_quant_core::dates::WEEKENDS_ONLY;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::types::InstrumentId;
        use time::macros::date;

        let spec = MtMFxResetSpec {
            fx_index_id: "WMR-EURUSD".into(),
            fixing_lag_days: 2,
            fixing_calendar_id: Some("weekends_only".into()),
            fx_value_lag_days: 3,
            payment_lag_days: 1,
            spot_value_lag_days: 2,
        };
        spec.validate().expect("valid MtMFxResetSpec");

        // Period start on Wednesday 2025-04-02:
        // fixing = Mon 2025-03-31 (-2 bd), fx_value = Thu 2025-04-03 (+3 bd from fixing),
        // notional_effective = Wed 2025-04-02, settlement = Thu 2025-04-03 (+1 bd from effective).
        let effective = date!(2025 - 04 - 02);
        let dates =
            MtMFxResetDates::resolve(effective, Some(&spec), &WEEKENDS_ONLY, &WEEKENDS_ONLY)
                .expect("resolve distinct dates");
        assert_eq!(dates.fixing_date, date!(2025 - 03 - 31));
        assert_eq!(dates.notional_effective_date, date!(2025 - 04 - 02));
        assert_eq!(dates.fx_value_date, date!(2025 - 04 - 03));
        assert_eq!(dates.settlement_date, date!(2025 - 04 - 03));
        assert_ne!(dates.fixing_date, dates.notional_effective_date);
        assert_ne!(dates.notional_effective_date, dates.fx_value_date);

        // Real spot-to-cash FX bridge for T+2 quote value date P != as_of:
        // X_V = S_P * D_C(as_of, P) / D_R(as_of, P) = 1.10 * exp(-0.04 * 2/365) / exp(-0.02 * 2/365)
        //     = 1.10 * exp(-0.02 * 2/365) = 1.0998794586480492
        let as_of = date!(2025 - 01 - 02);
        let spot_val = as_of
            .add_business_days(spec.spot_value_lag_days, &WEEKENDS_ONLY)
            .unwrap();
        assert_eq!(spot_val, date!(2025 - 01 - 06)); // Thu + 2bd = Mon (4 calendar days)
        let disc_c = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .unwrap();
        let disc_r = DiscountCurve::flat(
            "EUR-OIS",
            as_of,
            0.02,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .unwrap();
        let bridged = bridge_spot_fx_to_cash(
            1.10,
            as_of,
            spot_val,
            &disc_c,
            &disc_r,
            &InstrumentId::new("XCCY-BRIDGE"),
        )
        .expect("bridged cash FX");
        // Offline 60-digit Decimal: 1.10 * exp(-0.02 * 4 / 365) = 1.09975893052912625
        const EXPECTED_CASH_FX: f64 = 1.099_758_930_529_126_2;
        assert!(
            (bridged - EXPECTED_CASH_FX).abs() < 1e-12,
            "bridged={bridged} vs offline {EXPECTED_CASH_FX}"
        );
        // Verify non-trivial bridge differs from raw spot quote.
        assert!((bridged - 1.10).abs() > 1e-4);
    }

    #[test]
    fn mtm_pv_preserves_cip_parity_when_spot_value_lag_is_positive() {
        use crate::FloatLegSpec;
        use crate::xccy_swap::types::{XccySwap, XccySwapLeg};
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
        use finstack_quant_valuations_core::instruments::{
            Instrument, NotionalExchange, PayReceive, ResettingSide,
        };
        use rust_decimal::Decimal;
        use std::sync::Arc;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 02);
        let start = date!(2025 - 01 - 06); // T+2 spot start
        let end = date!(2026 - 01 - 06);

        let disc_usd = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).unwrap();
        let disc_eur = DiscountCurve::flat("EUR-OIS", as_of, 0.02, DayCount::Act365F).unwrap();
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("quote");
        let fx = FxMatrix::new(Arc::new(provider), None);
        let market = MarketContext::new()
            .insert(disc_usd)
            .unwrap()
            .insert(disc_eur)
            .unwrap()
            .insert_fx(fx);

        let make_leg = |ccy, curve: &str, side, notional: f64| XccySwapLeg {
            leg: FloatLegSpec {
                index_id: curve.into(),
                forward_curve_id: CurveId::new(curve),
                discount_curve_id: CurveId::new(curve),
                start,
                end,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                stub: StubKind::ShortFront,
                spread_bp: Decimal::ZERO,
                payment_lag_days: 0,
                calendar_id: Some("weekends_only".into()),
                reset_lag_days: 0,
                compounding:
                    finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                        lookback_days: 0,
                    },
                fixing_calendar_id: None,
                end_of_month: false,
            },
            notional: Money::from_model_value(notional, ccy).unwrap(),
            side,
        };

        // Zero-spread single-curve MtM-resetting XCCY swap starting at T+2 with
        // spot_value_lag_days = 2: under CIP no-vol, both legs price to exact par (PV = 0)
        // in either reporting currency.
        let mut swap = XccySwap::builder()
            .id(InstrumentId::new("XCCY-MTM-CIP-LAG"))
            .leg1(make_leg(
                Currency::USD,
                "USD-OIS",
                PayReceive::Receive,
                10_000_000.0,
            ))
            .leg2(make_leg(
                Currency::EUR,
                "EUR-OIS",
                PayReceive::Pay,
                10_000_000.0 / 1.10,
            ))
            .reporting_currency(Currency::USD)
            .notional_exchange(NotionalExchange::MtmResetting {
                resetting_side: ResettingSide::Leg2,
            })
            .mtm_reset_spec_opt(Some(MtMFxResetSpec {
                fx_index_id: "FX-EUR-USD".into(),
                fixing_lag_days: 0,
                fx_value_lag_days: 0,
                payment_lag_days: 0,
                spot_value_lag_days: 2,
                fixing_calendar_id: Some("weekends_only".into()),
            }))
            .attributes(Attributes::new())
            .build()
            .expect("valid swap");

        let pv_usd = swap.base_value_raw(&market, as_of).expect("usd pv");
        assert!(
            pv_usd.abs() < 1e-6,
            "zero-spread MtM XCCY with spot_value_lag_days=2 must satisfy CIP parity (PV=0), got {pv_usd}"
        );

        let exported =
            finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows(
                &swap,
                &market,
                "2025-01-02",
                "discounting",
            )
            .expect("cashflow export must reconcile with bridged FX");
        assert!(exported.reconciles_with_base_value);

        swap.reporting_currency = Currency::EUR;
        let pv_eur = swap.base_value_raw(&market, as_of).expect("eur pv");
        assert!(
            pv_eur.abs() < 1e-6,
            "EUR-reported zero-spread MtM XCCY with spot_value_lag_days=2 must satisfy CIP parity (PV=0), got {pv_eur}"
        );
    }
}
