//! Template construction helpers: coupon, exercise, make-whole and grid utilities.

use super::super::bond_valuator::BondValuator;
use super::state::*;
use crate::bond::{Bond, CallPut, ProtectionWindow};
use finstack_quant_cashflows::builder::FloatingCouponSpec;
use finstack_quant_cashflows::builder::OvernightObservationSchedule;
use finstack_quant_core::cashflow::{CFKind, CashFlow};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditPathState, RatesCreditTree,
};

use std::collections::BTreeMap;
use time::Duration;

/// Compile the overnight coupon using the compiled parent blocks on the tree grid.
pub(super) fn build_overnight_coupon(
    tree: &RatesCreditTree,
    rows: &[finstack_quant_cashflows::builder::OvernightFixing],
    discount: &dyn Discounting,
    as_of: Date,
    times: &[f64],
    observations: &OvernightObservationSchedule,
    spec: &FloatingCouponSpec,
) -> Result<OvernightCoupon> {
    let day_count_basis = finstack_quant_cashflows::builder::overnight_index_basis(
        spec.rate_spec.index_id.as_str(),
        spec.rate_spec.overnight_basis,
    )?;
    if rows.len() != observations.get_observations().len() {
        return Err(Error::Validation(
            "incomplete frozen overnight observations".into(),
        ));
    }
    let mut projected = std::collections::BTreeSet::new();
    let mut sources = BTreeMap::new();
    for (observation, row) in observations.get_observations().iter().zip(rows) {
        let observation_date = observation.observation_date;
        let observation_end = observation.observation_end;
        if row.observation_date != observation_date
            || row.observation_end != observation_end
            || row.weight_start != observation.weight_start
            || row.weight_end != observation.weight_end
        {
            return Err(Error::Validation(
                "overnight observations belong to a different coupon".into(),
            ));
        }
        if sources.contains_key(&observation_date) {
            continue;
        }
        // Reuse the builder's exact publication phase, projection curve and quote.
        // Historical and rolled inputs are locked before any forward simulation.
        let base_index_rate = row.raw_rate;
        let source = if row.published {
            ObservedRateSource::Fixed(base_index_rate)
        } else if observation_date < as_of || row.model.is_some() {
            projected.insert(observation_date);
            ObservedRateSource::Fixed(base_index_rate)
        } else {
            let accrual =
                (observation_end - observation_date).whole_days() as f64 / day_count_basis;
            let base_df = discount.df_between_dates(observation_date, observation_end)?;
            if !base_df.is_finite() || base_df <= 0.0 {
                return Err(Error::Validation(format!(
                    "invalid overnight discount factor on {observation_date}"
                )));
            }
            let observation_step = exact_grid_step(times, as_of, observation_date)?;
            let end_step = exact_grid_step(times, as_of, observation_end)?;
            ObservedRateSource::Conditional(ConditionalRate {
                observation_step,
                accrual,
                base_index_rate,
                rates: tree
                    .conditional_discount_factors(observation_step, end_step)?
                    .into_iter()
                    .map(|node_df| {
                        // Multiplicative gross projection (VALUATIONS-BONDS-06 §3):
                        // G_node = G_0 * [B(f,s)/B(f,e)] / [B(0,s)/B(0,e)]
                        //        = (1 + base_index_rate * accrual) * (base_df / node_df).
                        let gross_0 = 1.0 + base_index_rate * accrual;
                        let rate = (gross_0 * (base_df / node_df) - 1.0) / accrual;
                        if !rate.is_finite() {
                            return Err(Error::Validation(
                                "non-finite conditional overnight quote".into(),
                            ));
                        }
                        Ok(rate)
                    })
                    .collect::<Result<_>>()?,
            })
        };
        sources.insert(observation_date, source);
    }

    let mut max_history_steps = 0_usize;
    for observation in observations.get_observations() {
        let Some(ObservedRateSource::Conditional(source)) =
            sources.get(&observation.observation_date)
        else {
            continue;
        };
        // A fixing is first needed once the coupon reaches the days it covers.
        let accrual_end_step = exact_grid_step(times, as_of, observation.accrual_end)?;
        max_history_steps =
            max_history_steps.max(accrual_end_step.saturating_sub(source.observation_step));
    }

    Ok(OvernightCoupon {
        sources,
        projected,
        max_history_steps,
    })
}

/// Calendar dates can coincide with a node on coarse, daily or subdaily
/// grids. The horizon must represent an integer number of ACT/365F days.
pub(super) fn grid_span_days(times: &[f64]) -> Result<usize> {
    let invalid =
        || Error::Validation("bond hazard LSMC requires an exact ACT/365F calendar horizon".into());
    let horizon = *times.last().ok_or_else(invalid)?;
    let days = (horizon * 365.).round() as usize;
    if days == 0 || horizon.to_bits() != (days as f64 / 365.).to_bits() {
        return Err(invalid());
    }
    Ok(days)
}

pub(super) fn exact_grid_step(times: &[f64], as_of: Date, date: Date) -> Result<usize> {
    if date <= as_of {
        return Ok(0);
    }
    let invalid = || {
        Error::Validation(format!(
            "bond hazard LSMC date {date} is not an exact node on the ACT/365F grid"
        ))
    };
    let days = usize::try_from((date - as_of).whole_days()).map_err(|_| invalid())?;
    let span = grid_span_days(times)?;
    let steps = times.len() - 1;
    let position = days.checked_mul(steps).ok_or_else(invalid)?;
    if !position.is_multiple_of(span) {
        return Err(invalid());
    }
    let step = position / span;
    let time = times.get(step).ok_or_else(invalid)?;
    let coordinate = times[steps] * (step as f64 / steps as f64);
    if time.to_bits() != coordinate.to_bits() && time.to_bits() != (days as f64 / 365.).to_bits() {
        return Err(invalid());
    }
    Ok(step)
}

pub(super) fn build_make_whole_claim(
    call: &CallPut,
    exercise_date: Date,
    discount: &dyn Discounting,
    market: &MarketContext,
    as_of: Date,
    times: &[f64],
) -> Result<(usize, MakeWholeBasis)> {
    let spec = call.make_whole.as_ref().ok_or_else(|| {
        Error::Internal("bond hazard LSMC attempted to build an absent make-whole claim".into())
    })?;
    let reference = market.get_discount(&spec.reference_curve_id)?;
    let base_grid = relative_curve_grid(discount, as_of, times, 0.0)?;
    let reference_grid =
        relative_curve_grid(reference.as_ref(), as_of, times, spec.spread_bp / 10_000.0)?;
    let mut interval_adjustments = Vec::with_capacity(times.len().saturating_sub(1));
    for step in 0..times.len().saturating_sub(1) {
        let base_interval = base_grid[step + 1] / base_grid[step];
        let reference_interval = reference_grid[step + 1] / reference_grid[step];
        let adjustment = reference_interval / base_interval;
        if !adjustment.is_finite() || adjustment <= 0.0 {
            return Err(Error::Validation(format!(
                "make-whole reference-basis adjustment at step {step} is not positive and finite"
            )));
        }
        interval_adjustments.push(adjustment);
    }
    Ok((
        exact_grid_step(times, as_of, exercise_date)?,
        MakeWholeBasis {
            interval_adjustments,
        },
    ))
}

pub(super) fn relative_curve_grid(
    curve: &dyn Discounting,
    origin: Date,
    times: &[f64],
    spread: f64,
) -> Result<Vec<f64>> {
    if !spread.is_finite() {
        return Err(Error::Validation(format!(
            "make-whole spread must be finite, got {spread}"
        )));
    }
    times
        .iter()
        .map(|time| {
            let day_position = time * 365.0;
            let lower_days = day_position.floor() as i64;
            let upper_days = day_position.ceil() as i64;
            let weight = day_position - lower_days as f64;
            let lower_date = origin
                .checked_add(Duration::days(lower_days))
                .ok_or_else(|| {
                    Error::Validation("make-whole grid date underflow or overflow".to_string())
                })?;
            let upper_date = origin
                .checked_add(Duration::days(upper_days))
                .ok_or_else(|| {
                    Error::Validation("make-whole grid date underflow or overflow".to_string())
                })?;
            let lower_df = curve.df_between_dates(origin, lower_date)?;
            let upper_df = curve.df_between_dates(origin, upper_date)?;
            if !lower_df.is_finite() || !upper_df.is_finite() || lower_df <= 0.0 || upper_df <= 0.0
            {
                return Err(Error::Validation(
                    "make-whole reference curve returned an invalid discount factor".to_string(),
                ));
            }
            let curve_df = ((1.0 - weight) * lower_df.ln() + weight * upper_df.ln()).exp();
            let lower_tau =
                curve
                    .day_count()
                    .year_fraction(origin, lower_date, DayCountContext::default())?;
            let upper_tau =
                curve
                    .day_count()
                    .year_fraction(origin, upper_date, DayCountContext::default())?;
            let tau = (1.0 - weight) * lower_tau + weight * upper_tau;
            let adjusted = curve_df * (-spread * tau).exp();
            if adjusted.is_finite() && adjusted > 0.0 {
                Ok(adjusted)
            } else {
                Err(Error::Validation(
                    "make-whole spread-adjusted reference discount is invalid".to_string(),
                ))
            }
        })
        .collect()
}

pub(super) fn make_whole_value(
    call: &CallPut,
    exercise_date: Date,
    flows: &[CashFlow],
    market: &MarketContext,
) -> Result<Option<f64>> {
    let Some(spec) = &call.make_whole else {
        return Ok(None);
    };
    let reference = market.get_discount(&spec.reference_curve_id)?;
    let spread = spec.spread_bp / 10_000.0;
    let mut value = 0.0;
    for flow in flows
        .iter()
        .filter(|flow| flow.get_date() > exercise_date && flow.get_kind().is_cash_settlement())
    {
        let tau = reference.day_count().year_fraction(
            exercise_date,
            flow.get_date(),
            DayCountContext::default(),
        )?;
        value += flow.get_amount().amount()
            * reference.df_between_dates(exercise_date, flow.get_date())?
            * (-spread * tau).exp();
    }
    if value.is_finite() && value >= 0.0 {
        Ok(Some(value))
    } else {
        Err(Error::Validation(format!(
            "make-whole value at {exercise_date} must be non-negative and finite, got {value}"
        )))
    }
}

pub(super) fn is_holder_distribution(flow: &CashFlow) -> bool {
    flow.get_amount().amount() > 0.0
        && matches!(
            flow.get_kind(),
            CFKind::Fixed | CFKind::Floating | CFKind::Stub | CFKind::Amortization
        )
}

pub(super) fn static_balance_delta(flow: &CashFlow, terminal_redemption: bool) -> Option<Money> {
    if terminal_redemption {
        return None;
    }
    // Only the explicit delta moves the balance (record CORE-CONVENTIONS-015 #4).
    flow.get_principal_delta()
}

pub(super) fn is_terminal_redemption(flow: &CashFlow, final_date: Option<Date>) -> bool {
    is_par_redemption(flow) && final_date.is_some_and(|date| flow.get_date() == date)
}

/// A positive notional repayment whose explicit delta redeems exactly its cash
/// at par; the
/// latest one is the terminal redemption the replay pays dynamically.
pub(super) fn is_par_redemption(flow: &CashFlow) -> bool {
    flow.get_kind() == CFKind::Notional
        && flow.get_amount().amount() > 0.0
        && flow
            .get_principal_delta()
            .is_some_and(|delta| delta == flow.get_amount().checked_neg())
}

/// The issue funding exchange whose principal the opening balance already
/// holds: its delta is an explicit zero (record
/// CORE-CONVENTIONS-015 #5).
pub(super) fn is_opening_funding(flow: &CashFlow, issue_date: Date) -> bool {
    flow.get_kind() == CFKind::Notional
        && flow.get_date() == issue_date
        && flow.get_amount().amount() < 0.0
        && flow
            .get_principal_delta()
            .is_some_and(|delta| delta.amount() == 0.0)
}

pub(super) fn scheduled_outstanding_after(
    bond: &Bond,
    flows: &[CashFlow],
    date: Date,
    final_redemption_date: Option<Date>,
) -> Result<Money> {
    let mut outstanding = bond.notional;
    for flow in flows.iter().filter(|flow| {
        flow.get_balance_date()
            .is_some_and(|balance| balance <= date)
    }) {
        if is_opening_funding(flow, bond.issue_date) {
            continue;
        }
        let terminal_redemption = is_terminal_redemption(flow, final_redemption_date);
        if let Some(delta) = static_balance_delta(flow, terminal_redemption) {
            outstanding = outstanding.checked_sum_exact([delta])?;
        }
    }
    if outstanding.amount_decimal() >= rust_decimal::Decimal::ZERO {
        Ok(outstanding)
    } else {
        Err(Error::Validation(format!(
            "Bond '{}' has invalid scheduled outstanding {outstanding} after {date}",
            bond.id.as_str()
        )))
    }
}

pub(super) fn has_exercise_claim_on_date(bond: &Bond, date: Date) -> Result<bool> {
    if date > bond.maturity {
        return Ok(false);
    }
    if bond.call_put.as_ref().is_some_and(|rights| {
        rights
            .calls
            .iter()
            .chain(&rights.puts)
            .any(|right| right.start <= date && date <= right.end)
    }) {
        return Ok(true);
    }
    let Some(floor) = bond.return_floor.as_ref() else {
        return Ok(false);
    };
    Ok(
        return_floor_dates(floor.window, bond.issue_date, bond.maturity, date, &[])?
            .first()
            .is_some_and(|claim_date| *claim_date == date),
    )
}

pub(super) fn exercise_dates(
    option: &CallPut,
    as_of: Date,
    maturity: Date,
    event_dates: &[Date],
) -> Vec<Date> {
    BondValuator::exercise_candidates(
        option.start.max(as_of),
        option.end.min(maturity),
        event_dates,
    )
}

/// Return-floor exercise candidates: the protection window (clipped to the
/// bond's life after issue and before maturity, and to `as_of`) ends plus the
/// interior `event_dates` (distribution and balance dates).
pub(super) fn return_floor_dates(
    window: ProtectionWindow,
    issue_date: Date,
    maturity: Date,
    as_of: Date,
    event_dates: &[Date],
) -> Result<Vec<Date>> {
    let (window_start, window_end) =
        crate::bond::pricing::return_floor::protection_window_bounds(window, issue_date, maturity)?;
    Ok(BondValuator::exercise_candidates(
        window_start.max(as_of),
        window_end,
        event_dates,
    ))
}

pub(super) fn safe_accrual_ratio(elapsed: f64, total: f64) -> f64 {
    if total > 0.0 && elapsed.is_finite() && total.is_finite() {
        (elapsed / total).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(super) fn path_state(
    path: &[RatesCreditPathState],
    step: usize,
) -> Result<&RatesCreditPathState> {
    let first = path
        .first()
        .map(|state| state.step)
        .ok_or_else(|| Error::Internal("bond hazard LSMC sampled path is empty".into()))?;
    let offset = step.checked_sub(first).ok_or_else(|| {
        Error::Internal(format!(
            "bond hazard LSMC step {step} precedes sampled segment start {first}"
        ))
    })?;
    path.get(offset)
        .filter(|state| state.step == step)
        .ok_or_else(|| {
            Error::Internal(format!(
                "bond hazard LSMC step {step} is outside sampled segment"
            ))
        })
}

pub(super) fn validate_exercise_amount(label: &str, value: Option<f64>) -> Result<()> {
    if value.is_none_or(|amount| amount.is_finite() && amount >= 0.0) {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "bond hazard LSMC {label} amount must be non-negative and finite"
        )))
    }
}
