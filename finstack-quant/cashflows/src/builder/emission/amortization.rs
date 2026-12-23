//! Amortization cashflow emission.

use super::coupons::{EmittedCoupon, ProjectedPeriodRate};
use crate::builder::orchestrator::{
    AmortizationSetup, BuildState, LevelPaymentRuntime, LevelTail, PreparedAmortization,
};
use crate::builder::specs::LevelPaymentResetPolicy;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal_model_value;
use finstack_quant_core::money::Money;
use rust_decimal::{Decimal, RoundingStrategy};

/// Context for emitting scheduled amortization on a single economic date.
pub(in crate::builder) struct AmortizationContext<'a> {
    pub(in crate::builder) date: Date,
    pub(in crate::builder) ccy: Currency,
    pub(in crate::builder) setup: &'a AmortizationSetup,
    pub(in crate::builder) funded_today: Decimal,
    /// Coupon ending on `date`, if any.
    pub(in crate::builder) coupon: Option<&'a EmittedCoupon>,
    /// Rows of `BuildState::flows` that hold it.
    pub(in crate::builder) coupon_rows: std::ops::Range<usize>,
    /// Coupons ending on the `PreparedAmortization::LevelPayment` boundaries (empty for other rules).
    pub(in crate::builder) active_rates: &'a [ProjectedPeriodRate],
}

#[inline]
fn advance_boundary(boundaries: &[Date], cursor: &mut usize, d: Date) -> Option<usize> {
    while *cursor < boundaries.len() && boundaries[*cursor] < d {
        *cursor += 1;
    }
    if boundaries.get(*cursor) == Some(&d) {
        let idx = *cursor;
        *cursor += 1;
        Some(idx)
    } else {
        None
    }
}

/// Decimal places kept by a generated principal movement. Below the minor unit
/// of every ISO 4217 currency, and coarse enough that balances up to about
/// 7.9e16 stay exact (records CASHFLOWS-004, amendment 2026-12-21, and
/// CASHFLOWS-005, amendment 2026-12-22).
pub(crate) const GENERATED_PRINCIPAL_SCALE: u32 = 12;

/// Round a computed repayment or capitalized coupon once, half-even.
///
/// Supplied amounts and the final payoff are not generated and stay exact, so
/// the final payoff absorbs the rounding remainder.
pub(crate) fn generated_principal(amount: Decimal) -> Decimal {
    amount.round_dp_with_strategy(
        GENERATED_PRINCIPAL_SCALE,
        RoundingStrategy::MidpointNearestEven,
    )
}

/// Reduce a supplied amount or target for pro-rata prepayments. With none, it
/// stays exactly as supplied.
fn pro_rated(amount: Decimal, state: &BuildState) -> Decimal {
    if state.pro_rata_scale == Decimal::ONE {
        amount
    } else {
        generated_principal(amount * state.pro_rata_scale)
    }
}

fn emit_principal_repayment(
    d: Date,
    payment_date: Date,
    ccy: Currency,
    outstanding: &mut Decimal,
    pay: Decimal,
    new_flows: &mut Vec<CashFlow>,
) -> finstack_quant_core::Result<()> {
    let pay = pay.min(*outstanding);
    if pay <= Decimal::ZERO {
        return Ok(());
    }

    // Amortization cash is par: the balance falls by the amount paid
    // (record CORE-CONVENTIONS-015 #4, #5).
    let (closing, movement) = super::post_modelled_principal(
        Money::from_decimal(*outstanding, ccy),
        Money::from_decimal(-pay, ccy),
    )?;
    let cash = movement.checked_neg();
    new_flows.push(
        CashFlowParams::new(payment_date, None, cash, CFKind::Amortization, 0.0, None)
            .with_principal(movement, d)
            .build()?,
    );
    *outstanding = closing.amount_decimal();
    Ok(())
}

/// Apply `ForwardOrder` prepayment crediting to a raw scheduled installment.
fn apply_forward_credit(raw_pay: Decimal, state: &mut BuildState) -> Decimal {
    if raw_pay <= Decimal::ZERO || state.prepayment_credit_pool <= Decimal::ZERO {
        return raw_pay;
    }
    let credit = raw_pay.min(state.prepayment_credit_pool);
    state.prepayment_credit_pool -= credit;
    raw_pay - credit
}

/// The last installment cannot draw on same-day funding. Forward-order
/// prepayments that still have no installment to offset reduce the balloon.
fn check_final_target(
    state: &BuildState,
    ctx: &AmortizationContext<'_>,
    target: Decimal,
) -> finstack_quant_core::Result<()> {
    let required = (target - state.prepayment_credit_pool).max(Decimal::ZERO);
    if required.is_zero() {
        return Ok(());
    }
    let available = Money::from_decimal(state.outstanding, ctx.ccy)
        .checked_sum_exact([Money::from_decimal(-ctx.funded_today, ctx.ccy)])?;
    if available.amount_decimal() < required {
        return Err(finstack_quant_core::Error::Validation(format!(
            "available principal {} on {} is below target final_notional {required}",
            available.amount_decimal(),
            ctx.date
        )));
    }
    Ok(())
}

/// Interest of the elapsed coupon, as the level payment covers it: the total,
/// and the part due in cash.
///
/// A pro-rata prepayment scales the installment. An installment is the payment
/// less the period's interest, so interest accrued before the prepayment scales
/// with it, although the borrower still pays that interest in full.
fn installment_interest(
    state: &BuildState,
    ctx: &AmortizationContext<'_>,
) -> finstack_quant_core::Result<(Decimal, Decimal)> {
    let mut total = Decimal::ZERO;
    let mut cash = Decimal::ZERO;
    for flow in &state.flows[ctx.coupon_rows.clone()] {
        let accrued_to = flow
            .get_accrual()
            .as_ref()
            .map_or(ctx.date, |a| a.get_end());
        let scale: Decimal = state
            .pro_rata_prepayments
            .iter()
            .filter(|(date, _)| *date >= accrued_to)
            .map(|(_, scale)| *scale)
            .product();
        let is_pik = flow.get_kind() == CFKind::Pik;
        let amount = if is_pik {
            flow.get_principal_delta()
                .map_or(Decimal::ZERO, |m| m.amount_decimal())
        } else {
            flow.get_amount().amount_decimal()
        };
        let amount = amount * scale;
        total += amount;
        if !is_pik {
            cash += amount;
        }
    }
    Ok((total, cash))
}

/// Solve the level payment `A` due now and at the end of every later period.
///
/// Discounts with `d_k = 1 / prod(1 + g_m)` over the later periods, so
/// non-uniform day counts (`Act/360`, `Act/365F`) and stub periods pay off
/// without residual drift.
///
/// # Arguments
///
/// * `due` - Principal and the interest accrued on it in the period just ended.
/// * `target` - Principal left after the last payment.
/// * `growth` - Interest factor `rate * accrual` of each later period.
fn solve_level_payment(
    due: f64,
    target: f64,
    growth: impl IntoIterator<Item = f64>,
) -> finstack_quant_core::Result<Decimal> {
    let mut discount = 1.0_f64;
    let mut annuity = 1.0_f64;
    for g in growth {
        if !g.is_finite() || 1.0 + g <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LevelPayment period rate factor 1 + {g} must be finite and strictly positive"
            )));
        }
        discount /= 1.0 + g;
        annuity += discount;
    }
    f64_to_decimal_model_value(((due - target * discount) / annuity).max(0.0))
}

/// Interest factors of the periods after `current`, through the last amortization
/// period. A loan that matures early never reaches the ones in `tail`.
fn later_growth<'a>(
    current: &'a ProjectedPeriodRate,
    later: &'a [ProjectedPeriodRate],
    tail: Option<&'a LevelTail>,
    hold_current_rate: bool,
) -> impl Iterator<Item = f64> + 'a {
    let rate = move |period: &ProjectedPeriodRate| {
        if hold_current_rate {
            current.rate
        } else {
            period.rate
        }
    };
    let last_rate = rate(later.last().unwrap_or(current));
    let last_index = later.len().saturating_sub(1);
    let active = later.iter().enumerate().map(move |(k, period)| {
        let accrual = tail
            .filter(|_| k == last_index)
            .and_then(|tail| tail.full_last_period)
            .unwrap_or(period.year_fraction);
        rate(period) * accrual
    });
    let beyond = tail.map_or(&[][..], |tail| &tail.periods);
    active.chain(beyond.iter().map(move |accrual| last_rate * accrual))
}

/// Reduce cash coupons by the unpaid interest posted to the balance as PIK.
fn apply_negative_amortization(
    ctx: &AmortizationContext<'_>,
    shortfall: Decimal,
    state: &mut BuildState,
) -> finstack_quant_core::Result<()> {
    let (d, ccy) = (ctx.date, ctx.ccy);
    let is_cash = |flow: &CashFlow| flow.get_kind() != CFKind::Pik;
    let cash_interest: Decimal = state.flows[ctx.coupon_rows.clone()]
        .iter()
        .filter(|flow| is_cash(flow))
        .map(|flow| flow.get_amount().amount_decimal())
        .sum();
    let opening = Money::from_decimal(state.outstanding, ccy);
    let (closing, capitalized) =
        super::post_modelled_principal(opening, Money::from_decimal(shortfall, ccy))?;
    // A whole coupon can carry more decimal places than the amount capitalized,
    // or than the larger closing balance. Post the rounded amount, but
    // extinguish the entire cash coupon.
    let coupon = Money::from_decimal(cash_interest, ccy);
    let whole = shortfall == generated_principal(cash_interest);
    let full = whole || opening.checked_add(coupon).is_ok_and(|end| end == closing);
    if shortfall > cash_interest && !whole && !(full && shortfall == capitalized.amount_decimal()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "negative amortization on {d} exceeds the net coupon available for capitalization"
        )));
    }
    let mut remaining = if full { coupon } else { capitalized };
    for idx in ctx.coupon_rows.clone().rev() {
        if remaining.amount_decimal().is_zero() {
            break;
        }
        let flow = &state.flows[idx];
        let current = flow.get_amount();
        if !is_cash(flow) || current.amount_decimal() <= Decimal::ZERO {
            continue;
        }
        let reduction = Money::from_decimal(
            current.amount_decimal().min(remaining.amount_decimal()),
            ccy,
        );
        let mut params = CashFlowParams::from(flow);
        params.amount = current.checked_sum_exact([reduction.checked_neg()])?;
        state.flows[idx] = params.build()?;
        remaining = remaining.checked_sum_exact([reduction.checked_neg()])?;
    }
    if !remaining.amount_decimal().is_zero() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "negative amortization on {d} exceeds the cash coupon available for capitalization"
        )));
    }
    let mut params = CashFlowParams::new(
        d,
        None,
        Money::zero(ccy),
        CFKind::Pik,
        ctx.coupon.map_or(0.0, |coupon| coupon.year_fraction),
        ctx.coupon.map(|coupon| coupon.effective_rate),
    )
    .with_principal(capitalized, d);
    if let Some(coupon) = ctx.coupon {
        params = params.with_accrual(coupon.accrual.clone());
    }
    state.flows.push(params.build()?);
    state.outstanding = closing.amount_decimal();
    Ok(())
}

/// Emit scheduled amortization on `ctx.date` and reduce `state.outstanding`.
///
/// Residual outstanding at maturity is redeemed later as [`CFKind::Notional`].
pub(in crate::builder) fn emit_amortization_on(
    ctx: &AmortizationContext<'_>,
    boundary_cursor: &mut usize,
    state: &mut BuildState,
) -> finstack_quant_core::Result<()> {
    let d = ctx.date;
    let ccy = ctx.ccy;
    let setup = ctx.setup;
    let funded_today = ctx.funded_today;
    let is_maturity = setup.final_amortization_date == Some(d);
    let boundary_payment_date = setup.payment_dates.get(&d).copied();
    let on_boundary = boundary_payment_date.is_some();
    let prior_funded = (state.installment_base - funded_today).max(Decimal::ZERO);

    let opening = Money::from_decimal(state.outstanding, ccy);
    let payoff_to = |target: Decimal, reserved: Decimal| {
        let s1 = state.outstanding.scale().max(target.scale());
        if let Some(d1) = state.outstanding.checked_sub(target)
            && d1.scale() == s1
        {
            let s2 = d1.scale().max(reserved.scale());
            if let Some(d2) = d1.checked_sub(reserved)
                && d2.scale() == s2
            {
                return Ok(d2.max(Decimal::ZERO));
            }
        }
        opening
            .checked_sum_exact([
                Money::from_decimal(-target, ccy),
                Money::from_decimal(-reserved, ccy),
            ])
            .map(|cash| cash.amount_decimal().max(Decimal::ZERO))
    };
    let pay = match &setup.rule {
        PreparedAmortization::LinearTo {
            total_boundaries,
            final_notional,
        } if on_boundary => {
            let effective_final = state.final_target;
            if is_maturity {
                check_final_target(state, ctx, effective_final)?;
                // The closing balance already reflects every prepayment.
                payoff_to(effective_final, funded_today)?
            } else {
                let base = (prior_funded - *final_notional * state.pro_rata_scale)
                    .max(Decimal::ZERO)
                    / Decimal::from(*total_boundaries as u64);
                let available = payoff_to(effective_final, funded_today)?;
                apply_forward_credit(generated_principal(base), state).min(available)
            }
        }
        PreparedAmortization::StepRemaining(map) => {
            if let Some(target) = map.get(&d) {
                let target = target.amount_decimal();
                if target > state.outstanding {
                    if target - state.outstanding <= state.unapplied_prepaid {
                        state.unapplied_prepaid = target - state.outstanding;
                        Decimal::ZERO
                    } else {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "StepRemaining target {target} exceeds outstanding principal {} on {d}",
                            state.outstanding
                        )));
                    }
                } else {
                    state.unapplied_prepaid = Decimal::ZERO;
                    payoff_to(target, Decimal::ZERO)?
                }
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::OriginalPercent { fraction } if on_boundary => {
            let base = Money::from_decimal(prior_funded, ccy)
                .checked_mul(*fraction)?
                .amount_decimal();
            apply_forward_credit(generated_principal(base), state)
        }
        PreparedAmortization::RemainingPercent { fraction } if on_boundary => {
            let available = payoff_to(Decimal::ZERO, funded_today)?;
            let raw = Money::from_decimal(available, ccy)
                .checked_mul(*fraction)?
                .amount_decimal();
            apply_forward_credit(generated_principal(raw), state)
        }
        PreparedAmortization::LinearBetween { boundaries } => {
            if let Some(idx) = advance_boundary(boundaries, boundary_cursor, d) {
                let remaining_boundaries = boundaries.len() - idx;
                let raw = if remaining_boundaries == 1 {
                    (state.outstanding + state.prepayment_credit_pool).max(Decimal::ZERO)
                } else {
                    let denom = Decimal::from(remaining_boundaries as u64);
                    generated_principal(
                        (state.outstanding + state.inverse_prepaid + state.prepayment_credit_pool)
                            / denom,
                    )
                };
                apply_forward_credit(raw, state)
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::DatedInstallments(map) => {
            if let Some(amount) = map.get(&d).map(Money::amount_decimal) {
                if amount < Decimal::ZERO {
                    return apply_negative_amortization(ctx, -amount, state);
                }
                if amount > state.outstanding
                    && amount - state.outstanding > state.unapplied_prepaid
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CustomPrincipal repayment {amount} exceeds outstanding principal {} on {d}",
                        state.outstanding
                    )));
                }
                let installment =
                    apply_forward_credit(pro_rated(amount, state), state).min(state.outstanding);
                // A reduction of the scheduled amount uses up the corresponding
                // prepayment. Later installments cannot claim the same credit.
                state.unapplied_prepaid =
                    (state.unapplied_prepaid - (amount - installment)).max(Decimal::ZERO);
                if !installment.is_zero() {
                    opening.checked_sum_exact([Money::from_decimal(-installment, ccy)])?;
                }
                installment
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::WeightedSchedule {
            boundaries,
            normalized_weights,
            last_positive_idx,
            final_notional,
        } => {
            if let Some(idx) = advance_boundary(boundaries, boundary_cursor, d) {
                let effective_final = state.final_target;
                if idx == *last_positive_idx {
                    check_final_target(state, ctx, effective_final)?;
                    payoff_to(effective_final, funded_today)?
                } else {
                    let amortizable =
                        (prior_funded - *final_notional * state.pro_rata_scale).max(Decimal::ZERO);
                    let base = generated_principal(amortizable * normalized_weights[idx]);
                    let available = payoff_to(effective_final, funded_today)?;
                    apply_forward_credit(base, state).min(available)
                }
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::LevelPayment {
            boundaries,
            final_notional,
            tail,
            reset_policy,
        } => {
            if let Some(idx) = advance_boundary(boundaries, boundary_cursor, d) {
                let Some(current_period) = ctx.active_rates.get(idx) else {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "LevelPayment missing projected coupon period for boundary {d}"
                    )));
                };

                let current_rate = current_period.rate;
                let effective_final = state.final_target;
                let (interest, cash_interest) = installment_interest(state, ctx)?;
                // Today's draw starts its own installments on the next boundary.
                let available = payoff_to(Decimal::ZERO, funded_today)?;

                let needs_solve = match state.level_payment_runtime {
                    None => true,
                    Some(rt) => {
                        rt.needs_recalc
                            || (*reset_policy == LevelPaymentResetPolicy::ReamortizeOnReset
                                && (current_rate - rt.last_rate).abs() > 1e-12)
                    }
                };

                if needs_solve {
                    let capitalized = ctx.coupon.map_or(Decimal::ZERO, |c| c.pik_interest);
                    let opening = (available - capitalized).max(Decimal::ZERO);
                    let credited = state.inverse_prepaid + state.prepayment_credit_pool;
                    let (due, target) =
                        if state.level_payment_runtime.is_none() && credited > Decimal::ZERO {
                            // These orders leave the payment as it was before the
                            // prepayment, so solve on the balance without it.
                            let balance = (opening + credited).as_f64();
                            (
                                balance + balance * current_rate * current_period.year_fraction,
                                *final_notional * state.pro_rata_scale,
                            )
                        } else if opening.is_zero() {
                            (0.0, Decimal::ZERO)
                        } else {
                            (opening.as_f64() + interest.as_f64(), effective_final)
                        };
                    let hold_current_rate = *reset_policy
                        == LevelPaymentResetPolicy::ReamortizeOnReset
                        || current_period.is_floating();
                    let growth = later_growth(
                        current_period,
                        &ctx.active_rates[idx + 1..],
                        tail.as_ref(),
                        hold_current_rate,
                    );
                    state.level_payment_runtime = Some(LevelPaymentRuntime {
                        current_pmt: solve_level_payment(due, target.as_f64(), growth)?,
                        last_rate: current_rate,
                        needs_recalc: false,
                    });
                }

                let current_pmt = state
                    .level_payment_runtime
                    .map_or(Decimal::ZERO, |rt| rt.current_pmt);

                let settle_target = idx + 1 == boundaries.len()
                    && tail.is_none()
                    && *reset_policy == LevelPaymentResetPolicy::ReamortizeOnReset;
                let result_pay = if settle_target {
                    check_final_target(state, ctx, effective_final)?;
                    payoff_to(effective_final, funded_today)?
                } else if available.is_zero() {
                    Decimal::ZERO
                } else if cash_interest > current_pmt {
                    match reset_policy {
                        LevelPaymentResetPolicy::FixedPaymentNegativeAmort => {
                            let shortfall = generated_principal(cash_interest - current_pmt);
                            if !shortfall.is_zero() {
                                apply_negative_amortization(ctx, shortfall, state)?;
                            }
                            Decimal::ZERO
                        }
                        LevelPaymentResetPolicy::FixedPaymentCapZero
                        | LevelPaymentResetPolicy::ReamortizeOnReset => Decimal::ZERO,
                    }
                } else {
                    let raw_pay = generated_principal(current_pmt - cash_interest);
                    apply_forward_credit(raw_pay, state).min(available)
                };

                if funded_today > Decimal::ZERO
                    && let Some(rt) = &mut state.level_payment_runtime
                {
                    rt.needs_recalc = true;
                }
                result_pay
            } else {
                Decimal::ZERO
            }
        }
        _ => Decimal::ZERO,
    };

    if pay <= Decimal::ZERO {
        return Ok(());
    }
    let payment_date = boundary_payment_date.unwrap_or(d);
    emit_principal_repayment(
        d,
        payment_date,
        ccy,
        &mut state.outstanding,
        pay,
        &mut state.flows,
    )?;
    state.end_prepayment_credits(&setup.rule);
    Ok(())
}
