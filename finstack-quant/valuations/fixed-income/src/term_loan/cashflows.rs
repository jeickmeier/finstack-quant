//! Cashflow generation for Term Loans using the shared cashflow builder.
//!
//! Builds deterministic schedules (including DDTL draws, OID handling, PIK toggles,
//! amortization, and fees) via the unified `CashFlowBuilder` so date logic and
//! floating-rate conventions stay consistent across instruments.

use crate::term_loan::types::TermLoan;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CashflowRepresentation, CouponType, FeeBase,
    FeeSpec, PrincipalEventSpec, ScheduleParams,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn loan_schedule_params(loan: &TermLoan) -> ScheduleParams {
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
    as_of: Date,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    generate_cashflows_with_adjustments(
        loan,
        market,
        as_of,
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
/// Each posting is a zero-cash principal row on its effective
/// date. Coupons and balance-based fees accrue on the changed principal from
/// that date, dynamic margin steps and PIK spread premiums update contractual
/// rates, draw stops halt later DDTL draws, and an accelerated maturity
/// truncates the schedule and redeems remaining principal early.
pub(crate) fn generate_cashflows_with_adjustments(
    loan: &TermLoan,
    market: &MarketContext,
    as_of: Date,
    adjustments: &crate::loan_terms::LoanScheduleAdjustments<'_>,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    build_schedule(loan, market, as_of, adjustments)
}

/// Repayments of a loan that ends early on `end`.
///
/// An early end does not change the instalments before it. A plan whose dates or
/// instalment sizes depend on the maturity therefore becomes the balances that the
/// full loan reaches on its instalment dates before `end`.
fn amortization_until(
    loan: &TermLoan,
    market: &MarketContext,
    as_of: Date,
    adjustments: &crate::loan_terms::LoanScheduleAdjustments<'_>,
    end: Date,
) -> finstack_quant_core::Result<AmortizationSpec> {
    match &loan.amortization {
        spec @ (AmortizationSpec::None
        | AmortizationSpec::PercentOfOriginalPerPeriod { .. }
        | AmortizationSpec::PercentOfRemainingPerPeriod { .. }) => return Ok(spec.clone()),
        // A negative instalment defers a coupon, which a balance cannot express.
        AmortizationSpec::Sculpted { items } => {
            return Ok(AmortizationSpec::Sculpted {
                items: items
                    .iter()
                    .filter(|(date, _)| *date < end)
                    .copied()
                    .collect(),
            });
        }
        _ => {}
    }
    let full = build_schedule(
        loan,
        market,
        as_of,
        &crate::loan_terms::LoanScheduleAdjustments {
            accelerated_maturity: None,
            ..*adjustments
        },
    )?;
    let instalments: BTreeSet<Date> = full
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization)
        .filter_map(CashFlow::get_balance_date)
        .filter(|date| *date < end)
        .collect();
    Ok(AmortizationSpec::StepRemaining {
        schedule: full
            .outstanding_by_date()?
            .into_iter()
            .filter(|(date, _)| instalments.contains(date))
            .collect(),
    })
}

/// Build the contractual (and optionally adjustment-recompiled) cashflow
/// schedule for a term loan in one canonical pass through [`CashFlowSchedule::builder`].
fn build_schedule(
    loan: &TermLoan,
    market: &MarketContext,
    as_of: Date,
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

    if !adjustments.fee_steps.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "term loan '{}': running-fee steps apply to revolving credit facilities only",
            loan.id
        )));
    }

    let amortization = if effective_maturity < loan.maturity {
        amortization_until(loan, market, as_of, adjustments, effective_maturity)?
    } else {
        loan.amortization.clone()
    };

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
        principal_events.push(posting.principal_event());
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
                settlement_cash: Some(cash_inflow.checked_neg()),
                kind: CFKind::Notional,
                cap_to_outstanding: false,
                application_order: None,
            });
        }
    } else if loan.notional_limit.amount() != 0.0 {
        principal_events.push(PrincipalEventSpec::new(
            loan.issue_date,
            loan.issue_date,
            loan.notional_limit,
            CFKind::Notional,
        ));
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
                    delta: sweep.amount.checked_neg(),
                    settlement_cash: None,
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
                            settlement_cash: None,
                            kind: CFKind::PrePayment,
                            cap_to_outstanding: true,
                            application_order: rule.application_order,
                        });
                    }
                }
            }
        }
    }

    // Accrual-period start grid used to validate coupon elections.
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

    // PIK toggles and dynamic coupon elections, together with paired PIK margin premiums (+bp on entry, -bp on reversion).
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

    // Postings were appended first. The builder preserves their priority
    // over contractual events sharing the same effective date.
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((0_i64, loan.currency)),
            loan.issue_date,
            effective_maturity,
        )
        .amortization(amortization)
        .prepayment_application_order(loan.prepayment_application_order);
    for event in principal_events {
        let _ = builder.add_principal_event(event);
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

    crate::loan_terms::apply_rate_and_margin_steps(
        &mut builder,
        &loan.rate,
        loan.coupon_type,
        loan_schedule_params(loan),
        Decimal::ZERO,
        combined_margin_deltas,
    )?;

    if !toggle_events.is_empty() {
        let _ = builder.coupon_type_steps(
            toggle_events
                .into_iter()
                .map(|(date, (coupon_type, _))| (date, coupon_type))
                .collect(),
        );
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
    let schedule = builder.build(Some(market), Some(as_of))?;
    let commitment_fees = match &loan.ddtl {
        Some(ddtl) if !ddtl.commitment_fee_bp.is_zero() => {
            build_commitment_fee_flows(loan, ddtl, draw_stop, effective_maturity, &schedule)?
        }
        _ => Vec::new(),
    };
    let (mut flows, notional, day_count, meta) = schedule.into_parts();
    flows.extend(commitment_fees);
    CashFlowSchedule::from_flows(
        flows,
        notional,
        day_count,
        CashFlowMeta {
            representation: CashflowRepresentation::Projected,
            ..meta
        },
    )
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

use crate::loan_quotes::{OidEirSchedule, OidSchedule};

/// Amortization of the loan's withheld discount and one-time fees, read from
/// its contractual `schedule`.
///
/// Withheld discount is the principal of a funding row beyond its cash. A
/// one-time fee is a fee row without an accrual period.
pub(crate) fn build_oid_schedule(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
) -> finstack_quant_core::Result<OidSchedule> {
    let include_fees = loan.oid_eir.clone().unwrap_or_default().include_fees;
    let mut flows = BTreeMap::<Date, f64>::new();
    let mut discounts = BTreeMap::<Date, f64>::new();
    let mut first_funding: Option<Date> = None;
    for flow in schedule.get_flows() {
        let kind = flow.get_kind();
        let is_fee = matches!(kind, CFKind::Fee | CFKind::CommitmentFee);
        if !kind.is_cash_settlement() || (is_fee && !include_fees) {
            continue;
        }
        let (date, cash) = (flow.get_date(), flow.get_amount().amount());
        *flows.entry(date).or_default() += cash;
        let principal = flow
            .get_principal_delta()
            .map_or(0.0, |delta| delta.amount());
        let discount = if kind == CFKind::Notional && principal > 0.0 {
            first_funding = Some(first_funding.map_or(date, |first| first.min(date)));
            principal + cash
        } else if kind == CFKind::Fee && flow.get_accrual().is_none() {
            cash
        } else {
            0.0
        };
        if discount > 0.0 {
            *discounts.entry(date).or_default() += discount;
        }
    }
    match first_funding {
        Some(first) => {
            OidSchedule::effective(&flows, &discounts, first, loan.yield_basis, loan.currency)
        }
        None => Ok(OidSchedule::ratable(
            &discounts,
            loan.issue_date,
            loan.maturity,
            loan.currency,
        )),
    }
}

/// Build an effective interest rate (EIR) amortization schedule from cashflows.
pub(crate) fn build_oid_eir_schedule(
    loan: &TermLoan,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<OidEirSchedule> {
    let schedule = generate_cashflows(loan, market, as_of)?;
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
        let schedule = generate_cashflows(&loan, &MarketContext::new(), loan.issue_date)
            .expect("DDTL schedule");
        let fees: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::CommitmentFee)
            .collect();
        assert_eq!(fees.len(), 2);
        assert_eq!(fees[0].get_date(), date!(2024 - 03 - 01));
        assert_eq!(fees[1].get_date(), date!(2025 - 03 - 01));
        // USD at 100 bp. The leap-year coupon includes 183 days on
        // $1m and 91 days on $500k. The next includes 92 days on $500k.
        let expected_first = 6_243.169_398_907_104;
        let expected_second = 1_260.273_972_602_739_8;
        assert!((fees[0].get_amount().amount() - expected_first).abs() < 1e-8);
        assert!((fees[1].get_amount().amount() - expected_second).abs() < 1e-8);
    }
}
