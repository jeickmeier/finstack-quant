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
use std::collections::BTreeMap;

pub(super) fn loan_schedule_params(loan: &TermLoan) -> finstack_quant_core::Result<ScheduleParams> {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: loan.frequency,
        day_count: loan.day_count,
        business_day_convention: loan.business_day_convention,
        calendar_id: Some(
            loan.calendar_id
                .clone()
                .unwrap_or_else(|| finstack_quant_core::dates::WEEKENDS_ONLY_ID.into()),
        ),
        stub: loan.stub,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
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
    crate::loan_terms::loan_period_starts(
        &loan_schedule_params(loan)?,
        loan.frequency,
        loan.issue_date,
        loan.maturity,
    )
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
        principal_events.push(posting.principal_event()?);
    }
    let mut fees: Vec<FeeSpec> = Vec::new();

    // Draw stop date (earliest of contractual and dynamic)
    let draw_stop = match (effective_draw_stop(loan), adjustments.draw_stop) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };

    // DDTL draws or upfront funding
    if let Some(ddtl) = &loan.ddtl {
        let contractual_stop = effective_draw_stop(loan);
        let contractual_draws: Vec<&crate::loan_terms::DrawEvent> = ddtl
            .draws
            .iter()
            .filter(|ev| {
                ev.date >= ddtl.availability_start
                    && ev.date <= ddtl.availability_end
                    && ev.date <= loan.maturity
                    && contractual_stop.is_none_or(|ds| ev.date < ds)
            })
            .collect();
        let active_draws: Vec<&crate::loan_terms::DrawEvent> = contractual_draws
            .iter()
            .copied()
            .filter(|ev| {
                ev.date <= effective_maturity && adjustments.draw_stop.is_none_or(|ds| ev.date < ds)
            })
            .collect();
        // Fixed-amount OID policies apply ONCE across the contractual eligible
        // draw scenario (Rec 07 §3): settled/earlier draws retain their fixed
        // per-draw OID when a dynamic `draw_stop` or acceleration cancels later
        // draws, and an empty active draw set cannot absorb nonzero fixed OID.
        let fixed_oid_by_date: BTreeMap<Date, Money> = match &ddtl.oid_policy {
            Some(
                super::spec::OidPolicy::WithheldAmount(m)
                | super::spec::OidPolicy::SeparateAmount(m),
            ) if m.amount_decimal() > Decimal::ZERO => {
                if active_draws.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "term loan '{}': cannot allocate nonzero fixed-amount OID ({m}) with no active eligible DDTL draws",
                        loan.id
                    )));
                }
                let mut total_contractual = Decimal::ZERO;
                for ev in &contractual_draws {
                    total_contractual = total_contractual
                        .checked_add(ev.amount.amount_decimal())
                        .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "DDTL contractual draw total overflow".into(),
                        )
                    })?;
                }
                if total_contractual <= Decimal::ZERO || m.amount_decimal() > total_contractual {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "term loan '{}': fixed-amount OID ({m}) exceeds total eligible DDTL draws ({total_contractual})",
                        loan.id
                    )));
                }
                let mut allocated = BTreeMap::new();
                let mut remaining_oid = m.amount_decimal();
                let last_idx = contractual_draws.len() - 1;
                for (idx, ev) in contractual_draws.iter().enumerate() {
                    let draw_oid = if idx == last_idx {
                        remaining_oid
                    } else {
                        let share = (m.amount_decimal() * ev.amount.amount_decimal()
                            / total_contractual)
                            .round_dp(12);
                        remaining_oid -= share;
                        share
                    };
                    if draw_oid < Decimal::ZERO || draw_oid > ev.amount.amount_decimal() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "term loan '{}': allocated OID ({draw_oid}) on {} violates per-draw bounds [0, {}]",
                            loan.id,
                            ev.date,
                            ev.amount.amount_decimal()
                        )));
                    }
                    allocated.insert(ev.date, Money::from_decimal(draw_oid, m.currency()));
                }
                allocated
            }
            _ => BTreeMap::new(),
        };

        for ev in active_draws {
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
                        if let Some(&alloc) = fixed_oid_by_date.get(&ev.date) {
                            cash_inflow = ev.amount.checked_sub(alloc)?;
                        } else if m.amount_decimal() > Decimal::ZERO {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "term loan '{}': missing fixed OID allocation for draw on {}",
                                loan.id, ev.date
                            )));
                        }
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
                        if let Some(&fee_amt) = fixed_oid_by_date.get(&ev.date) {
                            if fee_amt.amount() > 0.0 {
                                fees.push(FeeSpec::Fixed {
                                    date: ev.date,
                                    amount: fee_amt,
                                });
                            }
                        } else if m.amount_decimal() > Decimal::ZERO {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "term loan '{}': missing fixed OID fee allocation for draw on {}",
                                loan.id, ev.date
                            )));
                        }
                    }
                }
            }

            principal_events.push(PrincipalEventSpec::new(
                ev.date,
                ev.date,
                ev.amount,
                cash_inflow.checked_neg(),
                CFKind::Notional,
            )?);
        }
    } else if loan.notional_limit.amount() != 0.0 {
        principal_events.push(PrincipalEventSpec::new(
            loan.issue_date,
            loan.issue_date,
            loan.notional_limit,
            loan.notional_limit.checked_neg(),
            CFKind::Notional,
        )?);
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

    let mut sweeps = Vec::new();
    // Cash sweeps and event-driven proceeds sweeps (capped live to remaining balance)
    if let Some(cov) = &loan.covenants {
        for sweep in &cov.cash_sweeps {
            if sweep.amount.amount() > 0.0 && sweep.date <= effective_maturity {
                sweeps.push((sweep.date, sweep.amount, None));
            }
        }
        for event in &cov.proceeds_events {
            if let Some(rule) = cov.proceeds_rules.iter().find(|r| r.source == event.source) {
                let sweep =
                    rule.compute_sweep_amount(event.net_proceeds, event.reinvested_amount)?;
                if sweep.amount() > 0.0 {
                    let due = rule.due_date(event.date)?.min(effective_maturity);
                    if due > loan.issue_date && due <= effective_maturity {
                        sweeps.push((due, sweep, rule.application_order));
                    }
                }
            }
        }
    }

    // Accrual-period start grid used to validate coupon elections.
    let accrual_starts = coupon_period_starts(loan)?;

    // PIK toggles and dynamic coupon elections, together with paired PIK margin premiums (+bp on entry, -bp on reversion).
    let mut toggle_events = BTreeMap::<Date, (CouponType, Decimal)>::new();
    if let Some(cov) = &loan.covenants {
        for t in &cov.pik_toggles {
            if t.date < loan.maturity {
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
        if election.effective_date >= loan.maturity {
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

    // Term loans fund through explicit draws, so their opening stock is zero.
    // Straight-line repayments divide the funded face above the balloon equally
    // across the original grid, even when acceleration shortens the loan.
    let amortization = match &loan.amortization {
        AmortizationSpec::LinearTo { final_notional } => AmortizationSpec::WeightedSchedule {
            start: None,
            end: None,
            weights: vec![1.0; accrual_starts.len()],
            final_notional: Some(*final_notional),
        },
        terms => terms.clone(),
    };

    // Postings and draws share one exact same-date principal batch.
    // Contractual sweeps use the remaining balance after that batch.
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((0_i64, loan.currency)),
            loan.issue_date,
            loan.issue_date,
            loan.maturity,
        )?
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)?
        .early_end(effective_maturity)?
        .amortization(amortization)?
        .prepayment_application_order(loan.prepayment_application_order)?;
    for event in principal_events {
        builder.add_principal_event(event)?;
    }
    for (date, limit, order) in sweeps {
        builder.add_prepayment_sweep(date, limit, order)?;
    }

    // Merge static covenant margin steps, dynamic adjustment margin steps
    // (which may be negative on cure), and paired PIK spread deltas. Under the
    // supported whole-parent profile (Rec 07 §5), every margin step must match
    // an original coupon parent start rather than silently snapping forward
    // onto the base accrual grid or dropping unmatched changes.
    let mut combined_margin_deltas = BTreeMap::<Date, Decimal>::new();
    if let Some(cov) = &loan.covenants {
        for step in &cov.margin_steps {
            if !accrual_starts.contains(&step.date) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "term loan '{}': covenant margin step effective {} does not start an \
                     original coupon period (undisclosed forward grid snapping is rejected)",
                    loan.id, step.date
                )));
            }
            *combined_margin_deltas.entry(step.date).or_default() += step.delta_bp;
        }
    }
    let mut adj_signs = BTreeMap::<Date, i8>::new();
    for step in adjustments.margin_steps {
        if !accrual_starts.contains(&step.date) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "term loan '{}': dynamic margin step effective {} does not start an \
                 original coupon period (undisclosed forward grid snapping is rejected)",
                loan.id, step.date
            )));
        }
        let sign = if step.delta_bp > Decimal::ZERO {
            1
        } else if step.delta_bp < Decimal::ZERO {
            -1
        } else {
            0
        };
        if sign != 0 {
            if let Some(&prev_sign) = adj_signs.get(&step.date)
                && prev_sign != sign
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "term loan '{}': contradictory opposite-sign dynamic margin steps on {}",
                    loan.id, step.date
                )));
            }
            adj_signs.insert(step.date, sign);
        }
        *combined_margin_deltas.entry(step.date).or_default() += step.delta_bp;
    }
    for (date, delta_bp) in pik_margin_deltas {
        *combined_margin_deltas.entry(date).or_default() += delta_bp;
    }

    crate::loan_terms::apply_rate_and_margin_steps(
        &mut builder,
        &loan.rate,
        loan.coupon_type,
        loan_schedule_params(loan)?,
        Decimal::ZERO,
        combined_margin_deltas,
    )?;

    if !toggle_events.is_empty() {
        let _ = builder.coupon_type_steps(
            toggle_events
                .into_iter()
                .map(|(date, (coupon_type, _))| (date, coupon_type))
                .collect(),
        )?;
    }

    for fee in fees {
        let _ = builder.fee(fee)?;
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
            accrual_basis: finstack_quant_cashflows::builder::FeeAccrualBasis::Integrated,
        })?;
    }

    // Loan principal enters through draws. A boundary draw first participates
    // in original-base payments on the next coupon boundary.
    let mut plan = builder.compile_plan()?;
    // A floating loan observes the registered publication day. This roll is
    // independent of the unadjusted interest period and payment calendar.
    if let finstack_quant_cashflows::builder::RateSpec::Floating(spec) = &loan.rate
        && !spec.compounding.is_overnight()
        && let Some(convention) = spec.get_term_market_convention()?
    {
        plan = plan.with_term_fixing_convention(convention)?;
    }
    if let Some(cadence) = loan.reset_frequency {
        plan = plan.with_term_observation_starts(crate::loan_terms::loan_period_starts(
            &loan_schedule_params(loan)?,
            cadence,
            loan.issue_date,
            loan.maturity,
        )?)?;
    }
    if matches!(
        loan.amortization,
        AmortizationSpec::PercentOfOriginalPerPeriod { .. }
    ) {
        plan = plan.with_funded_installments()?;
    }
    let schedule = plan.project_as_of(market, as_of)?;
    // Reject contractual cash sweeps whose combined requested amount on a date
    // exceeds the actual emitted prepayment (covers both same-date amortization
    // reducing available balance and multiple sweeps sharing a date; Rec 07).
    if let Some(cov) = &loan.covenants {
        let mut requested_by_date = BTreeMap::<Date, f64>::new();
        for sweep in &cov.cash_sweeps {
            if sweep.amount.amount() > 0.0 && sweep.date <= effective_maturity {
                *requested_by_date.entry(sweep.date).or_insert(0.0) += sweep.amount.amount();
            }
        }
        for (sweep_date, total_requested) in requested_by_date {
            let actual_prepay: f64 = schedule
                .get_flows()
                .iter()
                .filter(|cf| {
                    cf.get_date() == sweep_date
                        && cf.get_kind() == finstack_quant_core::cashflow::CFKind::PrePayment
                })
                .map(|cf| cf.get_amount().amount())
                .sum();
            let scheduled_amort_shortfall = match &loan.amortization {
                AmortizationSpec::CustomPrincipal { items }
                | AmortizationSpec::Sculpted { items } => {
                    let expected: f64 = items
                        .iter()
                        .filter(|(d, a)| *d == sweep_date && a.amount() > 0.0)
                        .map(|(_, a)| a.amount())
                        .sum();
                    if expected > 0.0 {
                        let actual_amort: f64 = schedule
                            .get_flows()
                            .iter()
                            .filter(|cf| {
                                cf.get_date() == sweep_date
                                    && cf.get_kind()
                                        == finstack_quant_core::cashflow::CFKind::Amortization
                            })
                            .map(|cf| cf.get_amount().amount())
                            .sum();
                        actual_amort + 1e-6 < expected
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if actual_prepay + 1e-6 < total_requested || scheduled_amort_shortfall {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Term loan '{}': cash sweep(s) totaling {total_requested} on {sweep_date} exceed live available balance (only {actual_prepay} prepaid; over-repaying sweeps are rejected)",
                    loan.id
                )));
            }
        }
    }
    let commitment_fees = match &loan.ddtl {
        Some(ddtl) if !ddtl.commitment_fee_bp.is_zero() => {
            build_commitment_fee_flows(loan, ddtl, draw_stop, effective_maturity, &schedule)?
        }
        _ => Vec::new(),
    };
    let (mut flows, opening, meta) = schedule.into_parts();
    flows.extend(commitment_fees);
    CashFlowSchedule::from_flows(
        flows,
        opening,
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

    use finstack_quant_cashflows::builder::{
        BuildPeriodsParams, build_periods_until, period_accrual,
    };

    // Fees accrue on the loan's own period grid and are paid once per period
    // on its payment date; the availability window may start and end off it.
    let schedule_params = loan_schedule_params(loan)?;
    let period_params = BuildPeriodsParams::from_schedule(
        &schedule_params,
        loan.issue_date,
        loan.maturity,
        None,
        None,
        Some(true),
    );
    let periods = build_periods_until(period_params, effective_maturity)?;
    let mut dates: Vec<Date> = vec![fee_start, fee_end];
    dates.extend(
        periods
            .iter()
            .map(|period| period.get_accrual_end())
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
    // Include off-grid repayments, cash sweeps, and PIK capitalizations so the
    // commitment fee base tracks every balance change inside the window.
    for cf in schedule.get_flows() {
        if let Some(balance_date) = cf.get_balance_date()
            && balance_date > fee_start
            && balance_date < fee_end
            && cf
                .get_principal_delta()
                .is_some_and(|delta| !delta.amount_decimal().is_zero())
        {
            dates.push(balance_date);
        }
    }
    dates.sort();
    dates.dedup();

    let outstanding = schedule.outstanding_at_dates(&dates[..dates.len() - 1])?;
    let fee_rate = ddtl.commitment_fee_bp.as_f64() * 1e-4;
    let mut by_payment_date = std::collections::BTreeMap::<Date, f64>::new();
    let mut prev = dates[0];
    for (&d, balance) in dates.iter().skip(1).zip(outstanding) {
        let period = periods
            .iter()
            .find(|period| period.get_accrual_start() <= prev && d <= period.get_accrual_end())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "TermLoan '{}' commitment-fee interval [{prev}, {d}) lies outside a \
                     single loan period [{}, {})",
                    loan.id, loan.issue_date, loan.maturity
                ))
            })?;
        let yf = period_accrual(period, prev, d)?;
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
                (limit.amount() - balance.amount()).max(0.0)
            }
        };
        let fee_amt = base * fee_rate * yf;
        if fee_amt > 0.0 {
            let payment_date = period.get_payment_date();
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
    let spec = loan.oid_eir.clone().unwrap_or_default();
    let mut flows = BTreeMap::<Date, f64>::new();
    let mut discounts = BTreeMap::<Date, f64>::new();
    let mut draws = BTreeMap::<Date, f64>::new();
    for flow in schedule.get_flows() {
        let kind = flow.get_kind();
        let is_fee = matches!(
            kind,
            CFKind::Fee
                | CFKind::CommitmentFee
                | CFKind::UsageFee
                | CFKind::FacilityFee
                | CFKind::LcFee
                | CFKind::FrontingFee
        );
        if !kind.is_cash_settlement() || (is_fee && !spec.includes_kind(kind)) {
            continue;
        }
        let (date, cash) = (flow.get_date(), flow.get_amount().amount());
        *flows.entry(date).or_default() += cash;
        let principal = flow
            .get_principal_delta()
            .map_or(0.0, |delta| delta.amount());
        let discount = if kind == CFKind::Notional && principal > 0.0 {
            *draws.entry(date).or_default() += principal;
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
    if draws.is_empty() {
        return Ok(OidSchedule::ratable(
            &discounts,
            loan.issue_date,
            loan.maturity,
            loan.currency,
        ));
    }
    OidSchedule::effective(&flows, &discounts, &draws, loan.yield_basis, loan.currency)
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
        &spec,
        crate::loan_quotes::DEFAULT_EIR_TERMINAL_TOLERANCE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loan_terms::DrawEvent;
    use crate::term_loan::{CommitmentFeeBase, DdtlSpec};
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
        loan.rate = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        };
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

    #[test]
    fn over_repaying_sweeps_reject_same_date_amort_and_duplicates() {
        use super::super::spec::{CashSweepEvent, TermLoanCovenantEvents};

        // Case A: scheduled amort (400k) + sweep (700k) sharing one date > 1M live balance.
        let mut loan = TermLoan::example().expect("example");
        loan.notional_limit = Money::from((1_000_000_i64, Currency::USD));
        loan.issue_date = date!(2025 - 01 - 01);
        loan.maturity = date!(2027 - 01 - 01);
        loan.business_day_convention = BusinessDayConvention::Unadjusted;
        let sweep_date = date!(2026 - 01 - 01);
        loan.amortization = AmortizationSpec::CustomPrincipal {
            items: vec![(sweep_date, Money::from((400_000_i64, Currency::USD)))],
        };
        loan.covenants = Some(TermLoanCovenantEvents {
            cash_sweeps: vec![CashSweepEvent {
                date: sweep_date,
                amount: Money::from((700_000_i64, Currency::USD)),
            }],
            ..Default::default()
        });
        let err = generate_cashflows(&loan, &MarketContext::new(), loan.issue_date)
            .expect_err("amort + sweep exceeding live balance must error");
        assert!(
            err.to_string().contains("exceed live available balance"),
            "{err}"
        );

        // Case B: two sweeps of 600k sharing the same date > 1M live balance.
        loan.amortization = AmortizationSpec::None;
        loan.covenants = Some(TermLoanCovenantEvents {
            cash_sweeps: vec![
                CashSweepEvent {
                    date: sweep_date,
                    amount: Money::from((600_000_i64, Currency::USD)),
                },
                CashSweepEvent {
                    date: sweep_date,
                    amount: Money::from((600_000_i64, Currency::USD)),
                },
            ],
            ..Default::default()
        });
        let err = generate_cashflows(&loan, &MarketContext::new(), loan.issue_date)
            .expect_err("duplicate same-date sweeps exceeding balance must error");
        assert!(
            err.to_string().contains("exceed live available balance"),
            "{err}"
        );
    }

    #[test]
    fn ddtl_custom_principal_cannot_exceed_cumulative_draws() {
        let mut loan = TermLoan::example().expect("example");
        loan.issue_date = date!(2025 - 01 - 01);
        loan.maturity = date!(2027 - 01 - 01);
        loan.notional_limit = Money::from((1_000_000_i64, Currency::USD));
        loan.ddtl = Some(DdtlSpec {
            commitment: Money::from((1_000_000_i64, Currency::USD)),
            availability_start: date!(2025 - 01 - 01),
            availability_end: date!(2026 - 12 - 31),
            draws: vec![DrawEvent {
                date: date!(2025 - 06 - 01),
                amount: Money::from((300_000_i64, Currency::USD)),
            }],
            commitment_steps: vec![],
            usage_fee_bp: Decimal::ZERO,
            commitment_fee_bp: Decimal::ZERO,
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: None,
        });
        loan.amortization = AmortizationSpec::CustomPrincipal {
            items: vec![(
                date!(2025 - 09 - 01),
                Money::from((500_000_i64, Currency::USD)),
            )],
        };
        let err = loan
            .validate()
            .expect_err("DDTL amortization exceeding cumulative draws must fail validate()");
        assert!(err.to_string().contains("exceed funded principal"), "{err}");
    }
}
