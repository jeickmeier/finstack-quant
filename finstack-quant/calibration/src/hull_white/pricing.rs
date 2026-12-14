use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::closed_form::{bachelier_greeks, bachelier_price};
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::types::OptionType;

use super::*;

pub(super) fn scheduled_bachelier_cap_floor_price(
    discount_df: &(dyn Fn(f64) -> f64 + Sync),
    forward_df: &(dyn Fn(f64) -> f64 + Sync),
    schedule: &CapFloorSchedule,
    strike: f64,
    normal_vol: f64,
    is_cap: bool,
) -> Result<f64> {
    schedule
        .periods
        .iter()
        .map(|period| {
            normal_caplet_price(
                scheduled_forward_rate(forward_df, period)?,
                strike,
                normal_vol,
                period.fixing_time,
                period.accrual,
                discount_df(period.payment_time),
                is_cap,
            )
        })
        .sum()
}

pub(super) fn scheduled_cap_floor_bachelier_vega(
    discount_df: &(dyn Fn(f64) -> f64 + Sync),
    forward_df: &(dyn Fn(f64) -> f64 + Sync),
    schedule: &CapFloorSchedule,
    strike: f64,
    normal_vol: f64,
) -> Result<f64> {
    schedule
        .periods
        .iter()
        .map(|period| {
            let greeks = bachelier_greeks(
                scheduled_forward_rate(forward_df, period)?,
                strike,
                normal_vol,
                period.fixing_time,
                OptionType::Call,
            )?
            .ok_or_else(|| {
                Error::Validation("Hull-White caplet quote vega is unavailable".into())
            })?;
            discounted_caplet_value(
                greeks.get_vega(),
                period.accrual,
                discount_df(period.payment_time),
            )
        })
        .sum()
}

/// Simple forward rate over a caplet period from a discount-factor function.
pub(super) fn scheduled_forward_rate(
    forward_df: &(dyn Fn(f64) -> f64 + Sync),
    period: &CapletSchedule,
) -> Result<f64> {
    let p_start = forward_df(period.index_start_time);
    let p_end = forward_df(period.index_end_time);
    if !p_start.is_finite() || !p_end.is_finite() || p_start <= 0.0 || p_end <= 0.0 {
        return Err(Error::Validation(
            "Hull-White projection discounts must be finite and positive".into(),
        ));
    }
    let rate = (p_start / p_end - 1.0) / period.index_accrual;
    if !rate.is_finite() {
        return Err(Error::Validation(
            "Hull-White forward rate is not finite".into(),
        ));
    }
    Ok(rate)
}

/// Price contractual term-index coupons with the same scheduled-HW kernel as
/// production cap/floor valuation. Projection/discount basis is deterministic,
/// while payment delays retain their discount factors and payment-measure
/// convexity adjustment without changing the projected accrual-period end.
pub(crate) fn scheduled_cap_floor_price(
    params: &HullWhiteParams,
    discount_df: &(dyn Fn(f64) -> f64 + Sync),
    forward_df: &(dyn Fn(f64) -> f64 + Sync),
    schedule: &CapFloorSchedule,
    strike: f64,
    is_cap: bool,
) -> finstack_quant_core::Result<f64> {
    schedule
        .periods
        .iter()
        .map(|period| {
            let option = finstack_quant_models::rates::hull_white::hw1f_term_caplet_price_from_dfs_with_model(
                params,
                &finstack_quant_models::rates::hull_white::TermCapletPeriod {
                    pf_start: forward_df(period.index_start_time),
                    pf_end: forward_df(period.index_end_time),
                    pd_pay: discount_df(period.payment_time),
                    t_fix: period.fixing_time,
                    t_start: period.index_start_time,
                    t_end: period.index_end_time,
                    t_pay: period.payment_time,
                    accrual: period.index_accrual,
                },
                strike,
                is_cap,
            )?;
            Ok(option * period.accrual / period.index_accrual)
        })
        .sum()
}

pub(crate) fn scheduled_cap_floor_implied_normal_vol(
    target: f64,
    discount_df: &(dyn Fn(f64) -> f64 + Sync),
    forward_df: &(dyn Fn(f64) -> f64 + Sync),
    schedule: &CapFloorSchedule,
    strike: f64,
    is_cap: bool,
) -> finstack_quant_core::Result<f64> {
    if !target.is_finite() || target < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Hull-White cap price must be finite and non-negative for quote inversion".into(),
        ));
    }
    let residual = |vol: f64| {
        scheduled_bachelier_cap_floor_price(discount_df, forward_df, schedule, strike, vol, is_cap)
            .map(|value| value - target)
    };
    let mut hi = 0.01;
    while residual(hi)? < 0.0 && hi < 100.0 {
        hi *= 2.0;
    }
    BrentSolver::new(1e-14, 100)?.solve_in_bracket(residual, 0.0, hi)
}

/// Caplet periods `(t_start, t_end, accrual)` for a spot-start cap quote.
///
/// The first (spot-start) caplet is **excluded**: its rate fixes at `t = 0`,
/// so it carries no optionality, and standard market cap quotes exclude it.
/// Both the market (Bachelier) and model (HW1F) legs use this iterator, so
/// the convention is applied consistently to both sides of the calibration.
pub(super) fn cap_floor_periods(
    maturity: f64,
    frequency: SwapFrequency,
) -> impl Iterator<Item = (f64, f64, f64)> {
    let periods = (maturity * frequency.periods_per_year() as f64)
        .round()
        .max(1.0) as usize;
    let accrual = maturity / periods as f64;
    (1..periods).map(move |idx| {
        let start = idx as f64 * accrual;
        let end = (idx + 1) as f64 * accrual;
        (start, end, accrual)
    })
}

pub(super) fn normal_caplet_price(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    accrual: f64,
    df: f64,
    is_cap: bool,
) -> Result<f64> {
    let side = if is_cap {
        OptionType::Call
    } else {
        OptionType::Put
    };
    let unit_price = bachelier_price(forward, strike, vol, expiry, side)?;
    discounted_caplet_value(unit_price, accrual, df)
}

fn discounted_caplet_value(unit_value: f64, accrual: f64, df: f64) -> Result<f64> {
    let value = unit_value * (accrual * df);
    if !value.is_finite() || df <= 0.0 || accrual <= 0.0 {
        return Err(Error::Validation(
            "Invalid discounted Hull-White caplet quote".into(),
        ));
    }
    Ok(value)
}
