//! Amortization cashflow emission.

use super::coupons::{PeriodCouponSummary, ProjectedPeriodRate};
use crate::builder::orchestrator::{
    AmortizationSetup, BuildState, LevelPaymentRuntime, PreparedAmortization,
};
use crate::builder::specs::LevelPaymentResetPolicy;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal_model_value;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// Context for emitting scheduled amortization on a single economic date.
pub(in crate::builder) struct AmortizationContext<'a> {
    pub(in crate::builder) date: Date,
    pub(in crate::builder) ccy: Currency,
    pub(in crate::builder) setup: &'a AmortizationSetup,
    pub(in crate::builder) funded_today: Decimal,
    pub(in crate::builder) coupon_summary: &'a PeriodCouponSummary,
    /// Pre-aligned 1-to-1 with `PreparedAmortization::LevelPayment::boundaries` (empty for other rules).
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

fn emit_principal_repayment(
    d: Date,
    payment_date: Date,
    ccy: Currency,
    outstanding: &mut Decimal,
    pay: Decimal,
    new_flows: &mut Vec<CashFlow>,
) -> finstack_quant_core::Result<()> {
    if pay <= Decimal::ZERO {
        return Ok(());
    }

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
            .with_principal_delta(movement)
            .with_principal_date(d)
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

/// Solve the exact accrual-factor level payment `A` from `balance` down to
/// `target_balloon` over `active_slice` plus `tail_periods` synthetic periods.
///
/// Uses `d_k = 1 / prod_{m=0..=k}(1 + g_m)` so non-uniform day counts
/// (`Act/360`, `Act/365F`) and stub periods pay off without residual drift.
fn solve_exact_level_payment(
    balance: Decimal,
    target_balloon: Decimal,
    active_slice: &[ProjectedPeriodRate],
    tail_periods: usize,
    hold_current_rate: bool,
) -> finstack_quant_core::Result<Decimal> {
    if balance <= Decimal::ZERO {
        return Ok(Decimal::ZERO);
    }
    let Some(first) = active_slice.first() else {
        return Err(finstack_quant_core::Error::Validation(
            "LevelPayment requires at least one remaining coupon period".into(),
        ));
    };
    let Some(last) = active_slice.last() else {
        return Err(finstack_quant_core::Error::Validation(
            "LevelPayment requires at least one remaining coupon period".into(),
        ));
    };
    let held_rate = first.rate;

    let mut d_k = 1.0_f64;
    let mut sum_d = 0.0_f64;
    for period in active_slice {
        let rate = if hold_current_rate {
            held_rate
        } else {
            period.rate
        };
        let g = rate * period.year_fraction;
        if !g.is_finite() || 1.0 + g <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LevelPayment period rate factor 1 + {g} must be finite and strictly positive on {}",
                period.accrual_end
            )));
        }
        d_k /= 1.0 + g;
        sum_d += d_k;
    }

    if tail_periods > 0 {
        let tail_rate = if hold_current_rate {
            held_rate
        } else {
            last.rate
        };
        let g_tail = tail_rate * last.year_fraction;
        if !g_tail.is_finite() || 1.0 + g_tail <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LevelPayment synthetic tail rate factor 1 + {g_tail} must be finite and strictly positive"
            )));
        }
        if g_tail.abs() < 1e-12 {
            sum_d += d_k * (tail_periods as f64);
        } else {
            let u = 1.0 / (1.0 + g_tail);
            let u_pow = u.powi(tail_periods as i32);
            sum_d += d_k * u * (1.0 - u_pow) / (1.0 - u);
            d_k *= u_pow;
        }
    }

    if !sum_d.is_finite() || sum_d <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "LevelPayment annuity discount factor sum must be strictly positive".into(),
        ));
    }

    let bal_f64 = balance.as_f64();
    let target_f64 = target_balloon.as_f64();
    let pmt_f64 = ((bal_f64 - target_f64 * d_k) / sum_d).max(0.0);
    f64_to_decimal_model_value(pmt_f64)
}

/// Cap emitted cash coupon flows at `target_cash` and capitalize the shortfall
/// as `CFKind::Pik` (negative amortization).
fn apply_negative_amortization(
    d: Date,
    ccy: Currency,
    shortfall: Decimal,
    summary: &PeriodCouponSummary,
    state: &mut BuildState,
) -> finstack_quant_core::Result<()> {
    let (closing, capitalized) = super::post_modelled_principal(
        Money::from_decimal(state.outstanding, ccy),
        Money::from_decimal(shortfall, ccy),
    )?;
    let mut remaining = capitalized;
    for &idx in summary.cash_flow_indices.iter().rev() {
        if remaining.amount_decimal().is_zero() {
            break;
        }
        let flow = &state.flows[idx];
        let current = flow.get_amount();
        if current.amount_decimal() <= Decimal::ZERO {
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
        summary.year_fraction.unwrap_or(0.0),
        summary.effective_rate,
    )
    .with_principal_delta(capitalized)
    .with_principal_date(d);
    if let Some(accrual) = &summary.last_accrual {
        params = params.with_accrual(accrual.clone());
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
    let prior_funded = (state.cumulative_funded - funded_today).max(Decimal::ZERO);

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
            let effective_final =
                (*final_notional * state.pro_rata_scale - state.inverse_prepaid).max(Decimal::ZERO);
            let base_installment = (prior_funded - *final_notional).max(Decimal::ZERO)
                / Decimal::from(*total_boundaries as u64);
            let scaled = base_installment * state.pro_rata_scale;
            let raw_pay = if is_maturity {
                if !state.had_unscheduled_prepayment && state.outstanding < *final_notional {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "LinearTo maturity balance {} on {d} is below target final_notional {final_notional}",
                        state.outstanding
                    )));
                }
                if state.prepayment_credit_pool > Decimal::ZERO {
                    scaled
                } else {
                    payoff_to(effective_final, funded_today)?
                }
            } else if state.prepayment_credit_pool > Decimal::ZERO {
                scaled
            } else {
                scaled.min(payoff_to(effective_final, funded_today)?)
            };
            apply_forward_credit(raw_pay, state)
        }
        PreparedAmortization::StepRemaining(map) => {
            if let Some(target) = map.get(&d) {
                let target = target.amount_decimal();
                if target > state.outstanding {
                    if state.had_unscheduled_prepayment {
                        Decimal::ZERO
                    } else {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "StepRemaining target {target} exceeds outstanding principal {} on {d}",
                            state.outstanding
                        )));
                    }
                } else {
                    payoff_to(target, Decimal::ZERO)?
                }
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::OriginalPercent { fraction } if on_boundary => {
            let base = (prior_funded * *fraction).max(Decimal::ZERO) * state.pro_rata_scale;
            apply_forward_credit(base, state)
        }
        PreparedAmortization::RemainingPercent { fraction } if on_boundary => {
            let raw = (state.outstanding - funded_today).max(Decimal::ZERO) * *fraction;
            apply_forward_credit(raw, state)
        }
        PreparedAmortization::LinearBetween { boundaries } => {
            if let Some(idx) = advance_boundary(boundaries, boundary_cursor, d) {
                let remaining_boundaries = boundaries.len() - idx;
                let raw = if remaining_boundaries == 1 {
                    (state.outstanding + state.prepayment_credit_pool).max(Decimal::ZERO)
                } else {
                    let denom = Decimal::from(remaining_boundaries as u64);
                    (state.outstanding + state.inverse_prepaid + state.prepayment_credit_pool)
                        / denom
                };
                apply_forward_credit(raw, state)
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::CustomPrincipal(map) => {
            if let Some(amount) = map.get(&d).map(Money::amount_decimal) {
                if !state.had_unscheduled_prepayment && amount > state.outstanding {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CustomPrincipal repayment {amount} exceeds outstanding principal {} on {d}",
                        state.outstanding
                    )));
                }
                let installment = apply_forward_credit(amount * state.pro_rata_scale, state)
                    .min(state.outstanding);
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
                let effective_final = (*final_notional * state.pro_rata_scale
                    - state.inverse_prepaid)
                    .max(Decimal::ZERO);
                let amortizable = (prior_funded - *final_notional).max(Decimal::ZERO);
                let base = amortizable * normalized_weights[idx];
                let raw_pay = if idx == *last_positive_idx
                    && !state.had_unscheduled_prepayment
                    && prior_funded >= *final_notional
                {
                    payoff_to(*final_notional, funded_today)?
                } else if idx == *last_positive_idx && state.pro_rata_scale < Decimal::ONE {
                    payoff_to(effective_final, funded_today)?
                } else {
                    base * state.pro_rata_scale
                };
                apply_forward_credit(raw_pay, state)
            } else {
                Decimal::ZERO
            }
        }
        PreparedAmortization::LevelPayment {
            boundaries,
            final_notional,
            amortization_periods,
            reset_policy,
        } => {
            if let Some(idx) = advance_boundary(boundaries, boundary_cursor, d) {
                let Some(&current_period) = ctx.active_rates.get(idx) else {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "LevelPayment missing projected coupon period for boundary {d}"
                    )));
                };

                let n_active = boundaries.len();
                let total_periods = amortization_periods.map_or(n_active, |m| m as usize);
                let tail_periods = total_periods.saturating_sub(n_active);
                let current_rate = current_period.rate;
                let cash_interest = ctx.coupon_summary.cash_interest;
                let effective_final = (*final_notional * state.pro_rata_scale
                    - state.inverse_prepaid)
                    .max(Decimal::ZERO);

                let needs_solve = match state.level_payment_runtime {
                    None => true,
                    Some(rt) => {
                        rt.needs_recalc
                            || (*reset_policy == LevelPaymentResetPolicy::ReamortizeOnReset
                                && (current_rate - rt.last_rate).abs() > 1e-12)
                    }
                };

                if needs_solve {
                    let b_open_live =
                        (state.outstanding - funded_today - ctx.coupon_summary.pik_interest)
                            .max(Decimal::ZERO);
                    let non_prorata_prepaid = state.inverse_prepaid + state.prepayment_credit_pool;
                    let b_open = if state.level_payment_runtime.is_none()
                        && non_prorata_prepaid > Decimal::ZERO
                    {
                        b_open_live + non_prorata_prepaid
                    } else {
                        b_open_live
                    };
                    let solve_target = if state.level_payment_runtime.is_none()
                        && non_prorata_prepaid > Decimal::ZERO
                    {
                        *final_notional * state.pro_rata_scale
                    } else {
                        effective_final
                    };
                    let hold_current_rate = *reset_policy
                        == LevelPaymentResetPolicy::ReamortizeOnReset
                        || current_period.is_floating;
                    let pmt = solve_exact_level_payment(
                        b_open,
                        solve_target,
                        &ctx.active_rates[idx..],
                        tail_periods,
                        hold_current_rate,
                    )?;
                    state.level_payment_runtime = Some(LevelPaymentRuntime {
                        current_pmt: pmt,
                        last_rate: current_rate,
                        needs_recalc: false,
                    });
                }

                let current_pmt = state
                    .level_payment_runtime
                    .map_or(Decimal::ZERO, |rt| rt.current_pmt);

                let result_pay = if cash_interest > current_pmt {
                    match reset_policy {
                        LevelPaymentResetPolicy::FixedPaymentNegativeAmort => {
                            apply_negative_amortization(
                                d,
                                ccy,
                                cash_interest - current_pmt,
                                ctx.coupon_summary,
                                state,
                            )?;
                            Decimal::ZERO
                        }
                        LevelPaymentResetPolicy::FixedPaymentCapZero
                        | LevelPaymentResetPolicy::ReamortizeOnReset => Decimal::ZERO,
                    }
                } else {
                    let raw_pay = if idx + 1 == n_active
                        && tail_periods == 0
                        && *reset_policy == LevelPaymentResetPolicy::ReamortizeOnReset
                        && state.prepayment_credit_pool <= Decimal::ZERO
                    {
                        payoff_to(effective_final, funded_today)?
                    } else {
                        (current_pmt - cash_interest).max(Decimal::ZERO)
                    };
                    apply_forward_credit(raw_pay, state)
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
    )
}
