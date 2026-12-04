//! Cashflow generation for Term Loans using the shared cashflow builder.
//!
//! Builds deterministic schedules (including DDTL draws, OID handling, PIK toggles,
//! amortization, and fees) via the unified `CashFlowBuilder` so date logic and
//! floating-rate conventions stay consistent across instruments.

use crate::term_loan::types::TermLoan;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_cashflows::builder::{CashFlowSchedule, merge_cashflow_schedules};
use finstack_quant_cashflows::builder::{
    CouponType, FeeBase, FeeSpec, FloatingCouponSpec, FloatingRateSpec, PrincipalEventSpec,
    StepUpCouponSpec,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use std::collections::BTreeMap;

fn loan_schedule_params(loan: &TermLoan) -> ScheduleParams {
    ScheduleParams {
        frequency: loan.frequency,
        day_count: loan.day_count,
        business_day_convention: loan.business_day_convention,
        calendar_id: loan
            .calendar_id
            .clone()
            .unwrap_or_else(|| finstack_quant_core::dates::WEEKENDS_ONLY_ID.into()),
        stub: loan.stub,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: finstack_quant_cashflows::builder::RollRule::None,
    }
}

/// Generate the full crate-internal cashflow schedule for a term loan.
pub(crate) fn generate_cashflows(
    loan: &TermLoan,
    market: &MarketContext,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    generate_cashflows_with_adjustments(
        loan,
        market,
        &crate::loan_terms::LoanScheduleAdjustments::default(),
    )
}

/// Unadjusted start date of each coupon period of `loan`, in order.
pub(crate) fn coupon_period_starts(loan: &TermLoan) -> finstack_quant_core::Result<Vec<Date>> {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    let schedule = loan_schedule_params(loan);
    let periods = build_periods(BuildPeriodsParams::from_schedule(
        &schedule,
        loan.issue_date,
        loan.maturity,
        None,
    ))?;
    Ok(periods.iter().map(|period| period.accrual_start).collect())
}

/// Generate the schedule of a term loan with dynamic schedule adjustments applied.
///
/// Each posting is a zero-cash `PrePayment` principal row on its effective
/// date. Coupons and balance-based fees accrue on the changed principal from
/// that date, dynamic margin steps and PIK spread premiums update contractual
/// rates, draw stops halt later DDTL draws, and an accelerated maturity
/// truncates the schedule and redeems remaining principal early.
pub(crate) fn generate_cashflows_with_adjustments(
    loan: &TermLoan,
    market: &MarketContext,
    adjustments: &crate::loan_terms::LoanScheduleAdjustments<'_>,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    build_schedule(loan, market, adjustments)
}

/// Build the contractual (and optionally adjustment-recompiled) cashflow
/// schedule for a term loan in one canonical pass through [`CashFlowSchedule::builder`].
fn build_schedule(
    loan: &TermLoan,
    market: &MarketContext,
    adjustments: &crate::loan_terms::LoanScheduleAdjustments<'_>,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    let effective_maturity = adjustments
        .accelerated_maturity
        .map_or(loan.maturity, |m| m.min(loan.maturity));
    if effective_maturity <= loan.issue_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "term loan '{}': accelerated maturity {effective_maturity} must be after issue_date {}",
            loan.id, loan.issue_date
        )));
    }

    let mut principal_events: Vec<PrincipalEventSpec> = Vec::new();
    for posting in adjustments.postings {
        if posting.delta.currency() != loan.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "term loan '{}': a principal posting effective {} is in {}, not the loan \
                 currency {}",
                loan.id,
                posting.effective_date,
                posting.delta.currency(),
                loan.currency
            )));
        }
        if posting.effective_date <= loan.issue_date || posting.effective_date > effective_maturity
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "term loan '{}': a principal posting effective {} is outside the life of the \
                 loan ({} to {})",
                loan.id, posting.effective_date, loan.issue_date, effective_maturity
            )));
        }
        // The posting's cash settled outside the schedule.
        principal_events.push(PrincipalEventSpec {
            date: posting.effective_date,
            payment_date: posting.effective_date,
            delta: posting.delta,
            cash: Some(Money::from((0_i64, loan.currency))),
            kind: CFKind::PrePayment,
            cap_to_outstanding: false,
            application_order: None,
        });
    }
    let mut fees: Vec<FeeSpec> = Vec::new();

    // Draw stop date (earliest of contractual and dynamic)
    let draw_stop = match (effective_draw_stop(loan), adjustments.draw_stop) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };

    // DDTL draws or upfront funding
    if let Some(ddtl) = &loan.ddtl {
        let valid_draws: Vec<&crate::loan_terms::DrawEvent> = ddtl
            .draws
            .iter()
            .filter(|ev| {
                ev.date >= ddtl.availability_start
                    && ev.date <= ddtl.availability_end
                    && ev.date <= effective_maturity
                    && draw_stop.is_none_or(|ds| ev.date < ds)
            })
            .collect();
        // Fixed-amount OID policies apply ONCE per facility, pro-rated across
        // the valid draws by draw size. Applying the full amount to every draw
        // would withhold (or charge) N× the contractual OID on a multi-draw
        // facility.
        let total_drawn: f64 = valid_draws.iter().map(|ev| ev.amount.amount()).sum();
        for ev in valid_draws {
            let draw_share = if total_drawn > 0.0 {
                ev.amount.amount() / total_drawn
            } else {
                0.0
            };

            // Apply OID policy to determine cash inflow
            let mut cash_inflow = ev.amount;
            if let Some(oid) = &ddtl.oid_policy {
                match oid {
                    super::spec::OidPolicy::WithheldBp(bp) => {
                        let pct = bp.as_f64() * 1e-4;
                        cash_inflow =
                            Money::new(ev.amount.amount() * (1.0 - pct), ev.amount.currency())?;
                    }
                    super::spec::OidPolicy::WithheldAmount(m) => {
                        cash_inflow = ev
                            .amount
                            .checked_sub(Money::new(m.amount() * draw_share, m.currency())?)?;
                    }
                    super::spec::OidPolicy::SeparateBp(bp) => {
                        let pct = bp.as_f64() * 1e-4;
                        let fee_amt = Money::new(ev.amount.amount() * pct, ev.amount.currency())?;
                        if fee_amt.amount() > 0.0 {
                            fees.push(FeeSpec::Fixed {
                                date: ev.date,
                                amount: fee_amt,
                            });
                        }
                    }
                    super::spec::OidPolicy::SeparateAmount(m) => {
                        let fee_amt = Money::new(m.amount() * draw_share, m.currency())?;
                        if fee_amt.amount() > 0.0 {
                            fees.push(FeeSpec::Fixed {
                                date: ev.date,
                                amount: fee_amt,
                            });
                        }
                    }
                }
            }

            principal_events.push(PrincipalEventSpec {
                date: ev.date,
                payment_date: ev.date,
                delta: ev.amount,
                cash: Some(cash_inflow),
                kind: CFKind::Notional,
                cap_to_outstanding: false,
                application_order: None,
            });
        }
    } else if loan.notional_limit.amount() != 0.0 {
        principal_events.push(PrincipalEventSpec {
            date: loan.issue_date,
            payment_date: loan.issue_date,
            delta: loan.notional_limit,
            cash: Some(loan.notional_limit),
            kind: CFKind::Notional,
            cap_to_outstanding: false,
            application_order: None,
        });
    }

    // Upfront fee
    if let Some(upfront) = &loan.upfront_fee {
        let commitment = loan
            .ddtl
            .as_ref()
            .map_or(loan.notional_limit, |ddtl| ddtl.commitment);
        let fee = upfront.amount(commitment)?;
        if fee.amount() > 0.0 {
            fees.push(FeeSpec::Fixed {
                date: loan.issue_date,
                amount: fee,
            });
        }
    }

    // Cash sweeps and event-driven proceeds sweeps (capped live to remaining balance)
    if let Some(cov) = &loan.covenants {
        for sweep in &cov.cash_sweeps {
            if sweep.amount.amount() > 0.0 && sweep.date <= effective_maturity {
                principal_events.push(PrincipalEventSpec {
                    date: sweep.date,
                    payment_date: sweep.date,
                    delta: Money::new(-sweep.amount.amount(), sweep.amount.currency())?,
                    cash: Some(sweep.amount),
                    kind: CFKind::PrePayment,
                    cap_to_outstanding: true,
                    application_order: None,
                });
            }
        }
        for event in &cov.proceeds_events {
            if let Some(rule) = cov.proceeds_rules.iter().find(|r| r.source == event.source) {
                let sweep =
                    rule.compute_sweep_amount(event.net_proceeds, event.reinvested_amount)?;
                if sweep.amount() > 0.0 {
                    let due = rule.due_date(event.date)?.min(effective_maturity);
                    if due > loan.issue_date && due <= effective_maturity {
                        principal_events.push(PrincipalEventSpec {
                            date: due,
                            payment_date: due,
                            delta: sweep.checked_neg(),
                            cash: Some(sweep),
                            kind: CFKind::PrePayment,
                            cap_to_outstanding: true,
                            application_order: rule.application_order,
                        });
                    }
                }
            }
        }
    }

    // Accrual-period start grid used to snap floating margin steps and validate
    // coupon elections.
    let accrual_starts: Vec<Date> = {
        use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};

        let schedule = loan_schedule_params(loan);
        build_periods(BuildPeriodsParams::from_schedule(
            &schedule,
            loan.issue_date,
            effective_maturity,
            None,
        ))?
        .into_iter()
        .map(|period| period.accrual_start)
        .collect()
    };

    // Payment split windows for PIK toggles and dynamic coupon elections,
    // together with paired PIK margin premiums (+bp on entry, -bp on reversion).
    let mut toggle_events = BTreeMap::<Date, (CouponType, Decimal)>::new();
    if let Some(cov) = &loan.covenants {
        for t in &cov.pik_toggles {
            if t.date < effective_maturity {
                toggle_events.insert(
                    t.date,
                    (
                        if t.enable_pik {
                            CouponType::Pik
                        } else {
                            CouponType::Cash
                        },
                        Decimal::ZERO,
                    ),
                );
            }
        }
    }
    // A dated election starts at a coupon-period boundary and replaces a
    // contractual toggle of the same date.
    for election in adjustments.elections {
        if election.effective_date >= effective_maturity {
            continue;
        }
        if !accrual_starts.contains(&election.effective_date) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "term loan '{}': a coupon election effective {} does not start a coupon period",
                loan.id, election.effective_date
            )));
        }
        toggle_events.insert(
            election.effective_date,
            (election.coupon_type, election.pik_margin_step_bp),
        );
    }

    let mut pik_margin_deltas = BTreeMap::<Date, Decimal>::new();
    let mut active_pik_bp = Decimal::ZERO;
    for (&date, &(_, pik_bp)) in &toggle_events {
        let delta = pik_bp - active_pik_bp;
        if !delta.is_zero() {
            *pik_margin_deltas.entry(date).or_default() += delta;
            active_pik_bp = pik_bp;
        }
    }

    // A posting was made at the prior day's close, so it precedes contractual
    // events sharing its effective date.
    principal_events
        .sort_by_key(|e| (e.date, e.kind != CFKind::PrePayment || e.cap_to_outstanding));

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((0_i64, loan.currency)),
            loan.issue_date,
            effective_maturity,
        )
        .amortization(loan.amortization.clone())
        .prepayment_application_order(loan.prepayment_application_order);
    for event in &principal_events {
        let _ = builder.add_principal_event_spec(event.clone());
    }

    // Merge static covenant margin steps, dynamic adjustment margin steps
    // (which may be negative on cure), and paired PIK spread deltas.
    let mut combined_margin_deltas = BTreeMap::<Date, Decimal>::new();
    if let Some(cov) = &loan.covenants {
        for step in &cov.margin_steps {
            if step.date <= effective_maturity {
                *combined_margin_deltas.entry(step.date).or_default() += step.delta_bp;
            }
        }
    }
    for step in adjustments.margin_steps {
        if step.date <= effective_maturity {
            *combined_margin_deltas.entry(step.date).or_default() += step.delta_bp;
        }
    }
    for (date, delta_bp) in pik_margin_deltas {
        *combined_margin_deltas.entry(date).or_default() += delta_bp;
    }

    match &loan.rate {
        finstack_quant_cashflows::builder::RateSpec::Fixed { rate } => {
            let initial_rate = finstack_quant_core::decimal::f64_to_decimal(*rate)?;
            let mut running_rate = initial_rate;
            let mut step_schedule = Vec::with_capacity(combined_margin_deltas.len());
            for (date, delta_bp) in combined_margin_deltas {
                running_rate += delta_bp / Decimal::from(10_000);
                step_schedule.push((date, running_rate));
            }

            let spec = StepUpCouponSpec {
                coupon_type: loan.coupon_type,
                initial_rate,
                step_schedule,
                schedule: loan_schedule_params(loan),
            };
            let _ = builder.step_up_cf(spec);
        }
        finstack_quant_cashflows::builder::RateSpec::Floating(spec) => {
            // LSTA convention: a margin change takes effect from the start of
            // the NEXT interest period on or after its effective date, never
            // mid-period. Snap each step date to the accrual-period grid
            // (the first accrual start >= the step date) before building the
            // effective-from program.
            let mut snapped_deltas = BTreeMap::<Date, Decimal>::new();
            for (date, delta_bp) in combined_margin_deltas {
                let effective = accrual_starts
                    .iter()
                    .copied()
                    .find(|start| *start >= date)
                    .unwrap_or(effective_maturity);
                *snapped_deltas.entry(effective).or_default() += delta_bp;
            }

            // Effective-from steps: the base spread applies until the first
            // step, each step's cumulative spread applies from its date.
            let mut steps: Vec<(Date, Decimal)> = Vec::with_capacity(snapped_deltas.len());
            let mut running = spec.spread_bp;
            for (date, delta) in snapped_deltas {
                running += delta;
                steps.push((date, running));
            }

            let base_spec = FloatingCouponSpec {
                coupon_type: loan.coupon_type,
                rate_spec: FloatingRateSpec {
                    index_id: spec.index_id.clone(),
                    forward_curve_id: spec.forward_curve_id.clone(),
                    spread_bp: spec.spread_bp,
                    gearing: spec.gearing,
                    gearing_includes_spread: spec.gearing_includes_spread,
                    index_floor_bp: spec.index_floor_bp,
                    all_in_cap_bp: spec.all_in_cap_bp,
                    all_in_floor_bp: spec.all_in_floor_bp,
                    index_cap_bp: spec.index_cap_bp,
                    overnight_index_constraints: spec.overnight_index_constraints,
                    reset_frequency: spec.reset_frequency,
                    index_tenor: spec.index_tenor,
                    reset_lag_days: spec.reset_lag_days,
                    fixing_calendar_id: spec.fixing_calendar_id.clone(),
                    compounding: spec.compounding,
                    overnight_basis: spec.overnight_basis,
                    fallback: spec.fallback.clone(),
                },
                schedule: loan_schedule_params(loan),
            };
            let _ = builder.float_margin_steps(&steps, base_spec);
        }
    }

    if !toggle_events.is_empty() {
        // `payment_split_program` consumes end-dated windows, whereas PIK
        // toggles are effective-dated state transitions. Close each preceding
        // window with the state that applied before the transition, then carry
        // the final state to effective maturity.
        let mut payment_steps = Vec::with_capacity(toggle_events.len() + 1);
        let mut active_coupon_type = loan.coupon_type;
        for (date, (coupon_type, _)) in toggle_events {
            if date > loan.issue_date {
                payment_steps.push((date, active_coupon_type));
            }
            active_coupon_type = coupon_type;
        }
        if payment_steps
            .last()
            .is_none_or(|(date, _)| *date < effective_maturity)
        {
            payment_steps.push((effective_maturity, active_coupon_type));
        }
        let _ = builder.payment_split_program(&payment_steps);
    }

    for fee in fees {
        let _ = builder.fee(fee);
    }
    if let Some(ddtl) = &loan.ddtl
        && !ddtl.usage_fee_bp.is_zero()
    {
        let _ = builder.fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: ddtl.usage_fee_bp,
            frequency: loan.frequency,
            day_count: loan.day_count,
            business_day_convention: loan.business_day_convention,
            calendar_id: loan
                .calendar_id
                .as_deref()
                .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                .to_string(),
            stub: loan.stub,
            accrual_basis: finstack_quant_cashflows::builder::FeeAccrualBasis::TimeWeightedAverage,
        });
    }

    // Build via shared builder (use market for forwards)
    let mut schedule = builder.build(Some(market))?;

    if let Some(ddtl) = &loan.ddtl
        && !ddtl.commitment_fee_bp.is_zero()
    {
        let commitment_fees =
            build_commitment_fee_flows(loan, ddtl, draw_stop, effective_maturity, &schedule)?;
        if !commitment_fees.is_empty() {
            let notional = schedule.get_notional().clone();
            let day_count = schedule.get_day_count();
            let fee_schedule = finstack_quant_cashflows::schedule_from_classified_flows(
                commitment_fees,
                day_count,
                finstack_quant_cashflows::ScheduleBuildOpts {
                    notional_hint: Some(notional.initial),
                    meta: schedule.get_meta().clone(),
                },
            )
            .with_notional(notional.clone());
            schedule = merge_cashflow_schedules([schedule, fee_schedule], notional, day_count);
        }
    }

    // Keep the full engine schedule here; `TermLoan::cashflow_schedule()` applies
    // the public signed canonical schedule projection on top of this internal representation.
    Ok(schedule)
}

fn effective_draw_stop(loan: &TermLoan) -> Option<Date> {
    loan.covenants
        .as_ref()
        .and_then(|c| c.draw_stop_dates.iter().min().copied())
}

fn build_commitment_fee_flows(
    loan: &TermLoan,
    ddtl: &super::spec::DdtlSpec,
    draw_stop: Option<Date>,
    effective_maturity: Date,
    schedule: &CashFlowSchedule,
) -> finstack_quant_core::Result<Vec<CashFlow>> {
    let fee_start = ddtl.availability_start;
    let mut fee_end = ddtl.availability_end.min(effective_maturity);
    if let Some(ds) = draw_stop
        && ds < fee_end
    {
        fee_end = ds;
    }
    if fee_start >= fee_end {
        return Ok(Vec::new());
    }

    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods, period_accrual};

    // Fees accrue on the loan's own period grid and are paid once per period
    // on its payment date; the availability window may start and end off it.
    let schedule_params = loan_schedule_params(loan);
    let period_params = BuildPeriodsParams::from_schedule(
        &schedule_params,
        loan.issue_date,
        effective_maturity,
        None,
    );
    let periods = build_periods(period_params)?;
    let mut dates: Vec<Date> = vec![fee_start, fee_end];
    dates.extend(
        periods
            .iter()
            .map(|period| period.accrual_end)
            .filter(|end| *end > fee_start && *end < fee_end),
    );
    for sd in &ddtl.commitment_steps {
        if sd.date > fee_start && sd.date < fee_end {
            dates.push(sd.date);
        }
    }
    // Add draw dates as breakpoints so the fee base is prorated correctly
    // when draws occur mid-period (the undrawn amount changes at each draw).
    for ev in &ddtl.draws {
        if ev.date > fee_start && ev.date < fee_end {
            if let Some(ds) = draw_stop
                && ev.date >= ds
            {
                continue;
            }
            dates.push(ev.date);
        }
    }
    dates.sort();
    dates.dedup();

    let out_path = schedule.outstanding_by_date()?;
    let outstanding_at = |target: Date| -> Money {
        let mut last = Money::from((0_i64, loan.currency));
        for (d, amt) in &out_path {
            if *d <= target {
                last = *amt;
            } else {
                break;
            }
        }
        last
    };

    let fee_rate = ddtl.commitment_fee_bp.as_f64() * 1e-4;
    let mut by_payment_date = std::collections::BTreeMap::<Date, f64>::new();
    let mut prev = dates[0];
    for &d in dates.iter().skip(1) {
        let period = periods
            .iter()
            .find(|period| period.accrual_start <= prev && d <= period.accrual_end)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "TermLoan '{}' commitment-fee interval [{prev}, {d}) lies outside a \
                     single loan period [{}, {})",
                    loan.id, loan.issue_date, loan.maturity
                ))
            })?;
        let yf = period_accrual(period, prev, d, &period_params)?;
        // The sub-period is [prev, d), so a step-down effective on `d` must not
        // reduce the commitment base for the interval that ends on `d`.
        let limit = ddtl.limit_in_force_at(prev);
        if limit.currency() != loan.currency {
            return Err(finstack_quant_core::Error::Validation(
                "delayed-draw commitment currency must match the loan currency".to_string(),
            ));
        }

        let base = match ddtl.fee_base {
            super::spec::CommitmentFeeBase::Undrawn => {
                // Use drawn amount at period start (prev) so that the fee
                // for a sub-period before a draw uses the pre-draw undrawn base.
                let drawn = cumulative_drawn_at(ddtl, draw_stop, prev);
                (limit.amount() - drawn).max(0.0)
            }
            super::spec::CommitmentFeeBase::CommitmentMinusOutstanding => {
                (limit.amount() - outstanding_at(prev).amount()).max(0.0)
            }
        };
        let fee_amt = base * fee_rate * yf;
        if fee_amt > 0.0 {
            let payment_date = period.payment_date;
            *by_payment_date.entry(payment_date).or_default() += fee_amt;
        }
        prev = d;
    }

    by_payment_date
        .into_iter()
        .map(|(date, amount)| {
            CashFlowParams::new(
                date,
                None,
                Money::new(amount, loan.currency)?,
                CFKind::CommitmentFee,
                0.0,
                Some(fee_rate),
            )
            .build()
        })
        .collect()
}

fn cumulative_drawn_at(ddtl: &super::spec::DdtlSpec, draw_stop: Option<Date>, date: Date) -> f64 {
    let mut total = 0.0;
    for ev in &ddtl.draws {
        if ev.date < ddtl.availability_start || ev.date > ddtl.availability_end {
            continue;
        }
        if let Some(ds) = draw_stop
            && ev.date >= ds
        {
            continue;
        }
        if ev.date <= date {
            total += ev.amount.amount();
        }
    }
    total
}

use crate::loan_quotes::OidEirSchedule;

/// Build an effective interest rate (EIR) amortization schedule from cashflows.
pub(crate) fn build_oid_eir_schedule(
    loan: &TermLoan,
    market: &MarketContext,
) -> finstack_quant_core::Result<OidEirSchedule> {
    let schedule = generate_cashflows(loan, market)?;
    let spec = loan.oid_eir.clone().unwrap_or_default();
    crate::loan_quotes::oid_eir_schedule_from_flows(
        &schedule,
        &[],
        None,
        loan.yield_basis,
        loan.currency,
        spec.include_fees,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loan_terms::DrawEvent;
    use crate::term_loan::{CommitmentFeeBase, DdtlSpec};
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use time::macros::date;

    #[test]
    fn act365l_ddtl_fees_use_each_enclosing_loan_coupon_across_availability_slices() {
        let mut loan = TermLoan::example().expect("example loan");
        loan.issue_date = date!(2023 - 03 - 01);
        loan.maturity = date!(2025 - 03 - 01);
        loan.notional_limit = Money::from((1_000_000_i64, Currency::USD));
        loan.currency = Currency::USD;
        loan.rate = RateSpec::Fixed { rate: 0.05 };
        loan.frequency = Tenor::annual();
        loan.day_count = DayCount::Act365L;
        loan.stub = StubKind::None;
        loan.business_day_convention = BusinessDayConvention::Unadjusted;
        loan.amortization = AmortizationSpec::None;
        loan.ddtl = Some(DdtlSpec {
            commitment: loan.notional_limit,
            availability_start: date!(2023 - 06 - 01),
            availability_end: date!(2024 - 06 - 01),
            draws: vec![DrawEvent {
                date: date!(2023 - 12 - 01),
                amount: Money::from((500_000_i64, Currency::USD)),
            }],
            commitment_steps: vec![],
            usage_fee_bp: Decimal::ZERO,
            commitment_fee_bp: Decimal::from(100),
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: None,
        });
        let schedule = generate_cashflows(&loan, &MarketContext::new()).expect("DDTL schedule");
        let fees: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::CommitmentFee)
            .collect();
        assert_eq!(fees.len(), 2);
        assert_eq!(fees[0].get_date(), date!(2024 - 03 - 01));
        assert_eq!(fees[1].get_date(), date!(2025 - 03 - 01));
        let expected_first = (10_000.0 * 183.0 + 5_000.0 * 91.0) / 366.0;
        let expected_second = 5_000.0 * 92.0 / 365.0;
        assert!((fees[0].get_amount().amount() - expected_first).abs() < 1e-8);
        assert!((fees[1].get_amount().amount() - expected_second).abs() < 1e-8);
    }
}
