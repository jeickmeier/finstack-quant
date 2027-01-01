//! Deterministic draw/repay cashflow schedule builder for [`CashflowEngine`].

use std::collections::BTreeMap;

use super::super::types::{DrawRepayEvent, DrawRepaySpec, RevolverTermOutSpec};
use super::CashflowEngine;
use super::fees::{FeeAccrual, FeeBalances};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, PrincipalExchange, RateSpec, ScheduleParams,
};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::Date;

use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

impl<'a> CashflowEngine<'a> {
    /// Build deterministic cashflow schedule from draw/repay events.
    ///
    /// This is the core deterministic cashflow generation logic, migrated from
    /// the original `cashflows.rs::generate_deterministic_cashflows_internal`.
    pub(super) fn build_deterministic_schedule(&self) -> Result<CashFlowSchedule> {
        let mut metadata = self.schedule_meta();
        let mut retained = std::collections::BTreeSet::new();
        let draw_repay_events = match &self.facility.draw_repay_spec {
            DrawRepaySpec::Deterministic(events) => events.clone(),
            DrawRepaySpec::Stochastic(_) => {
                return Err(finstack_quant_core::Error::Validation(
                    "Deterministic cashflows require DrawRepaySpec::Deterministic".to_string(),
                ));
            }
        };
        // Postings move the drawn balance like the facility's own events; only
        // the facility's events are cash rows. A posting was made at the
        // prior day's close, so it precedes the facility's events of its
        // effective date: postings go first and the date sort is stable.
        let term_out = self
            .facility
            .term_out
            .as_ref()
            .filter(|spec| spec.conversion_date < self.effective_maturity);
        let revolving_end = term_out.map_or(self.effective_maturity, |spec| spec.conversion_date);

        let mut contract_events = draw_repay_events;
        // Truncate events after effective maturity and drop contractual draws
        // on or after an active draw stop or after term-out conversion.
        contract_events.retain(|event| {
            event.date <= self.effective_maturity
                && (!event.is_draw
                    || (event.date <= revolving_end
                        && self.adjustments.draw_stop.is_none_or(|ds| event.date < ds)))
        });
        let (mut phase1_contract_events, phase2_contract_events): (Vec<_>, Vec<_>) =
            contract_events
                .into_iter()
                .partition(|event| event.date <= revolving_end);

        let ccy = self.facility.commitment.currency();
        let all_postings = self.adjustments.postings;
        for posting in all_postings {
            if posting.delta.currency() != ccy {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': a principal posting effective {} is in {}, not the \
                     facility currency {ccy}",
                    self.facility.id,
                    posting.effective_date,
                    posting.delta.currency()
                )));
            }
            if posting.effective_date > self.effective_maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': a principal posting effective {} exceeds effective maturity {}",
                    self.facility.id, posting.effective_date, self.effective_maturity
                )));
            }
        }
        let phase1_postings: Vec<_> = all_postings
            .iter()
            .filter(|p| p.effective_date <= revolving_end)
            .copied()
            .collect();
        let phase2_postings: Vec<_> = all_postings
            .iter()
            .filter(|p| p.effective_date > revolving_end)
            .copied()
            .collect();

        if !phase1_postings.is_empty() {
            // After a posting, a facility repayment repays what is left of
            // the drawn balance and a future contractual draw is capped to
            // remaining headroom (effective_limit - LC - balance) so dynamic
            // waterfall draws or sweeps cannot turn scheduled events into
            // overpayments or overdraws. A posting that itself exceeds
            // capacity is still refused by the validated replay below.
            let mut dated: Vec<(Date, bool, usize)> = phase1_postings
                .iter()
                .enumerate()
                .map(|(index, posting)| (posting.effective_date, false, index))
                .chain(
                    phase1_contract_events
                        .iter()
                        .enumerate()
                        .map(|(index, event)| (event.date, true, index)),
                )
                .collect();
            dated.sort_by_key(|(date, is_contract, _)| (*date, *is_contract));
            let mut balance = self.facility.drawn.amount_decimal();
            for (_, is_contract, index) in dated {
                if !is_contract {
                    balance += phase1_postings[index].delta.amount_decimal();
                    continue;
                }
                let event = &mut phase1_contract_events[index];
                if event.is_draw {
                    let limit = self
                        .facility
                        .effective_limit_at(event.date)
                        .amount_decimal();
                    let lc = self
                        .facility
                        .lc_outstanding_at(event.date)?
                        .amount_decimal();
                    let headroom = (limit - lc - balance).max(Decimal::ZERO);
                    let capped = event.amount.amount_decimal().min(headroom);
                    if capped < event.amount.amount_decimal() {
                        event.amount = Money::from_decimal(capped, ccy);
                    }
                    balance += capped;
                } else {
                    let capped = event
                        .amount
                        .amount_decimal()
                        .min(balance.max(Decimal::ZERO));
                    if capped < event.amount.amount_decimal() {
                        event.amount = Money::from_decimal(capped, ccy);
                    }
                    balance -= capped;
                }
            }
            phase1_contract_events.retain(|event| event.amount.amount_decimal() > Decimal::ZERO);
        }
        let mut draw_repay_events =
            Vec::with_capacity(phase1_postings.len() + phase1_contract_events.len());
        for posting in &phase1_postings {
            draw_repay_events.push(DrawRepayEvent {
                date: posting.effective_date,
                amount: posting.delta.abs(),
                is_draw: posting.delta.amount_decimal() > Decimal::ZERO,
            });
        }
        draw_repay_events.extend(phase1_contract_events.iter().cloned());
        draw_repay_events.sort_by_key(|event| event.date);

        let anchor = self.facility.issue_date.max(self.as_of);
        // Dynamic valuation-time principal postings must occur strictly after
        // the valuation anchor.
        if let Some(posting) = all_postings.iter().find(|p| p.effective_date <= anchor) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit principal posting dated {} is on or before the simulation anchor \
                 {} (the later of the commitment date {} and the valuation date {})",
                posting.effective_date, anchor, self.facility.issue_date, self.as_of
            )));
        }
        // Contractual draw/repay events must occur strictly after issue_date;
        // historical movements in (issue_date, as_of] are replayed to establish
        // the elapsed balance path in open periods and the opening balance at
        // as_of (Record 10 §1).
        if let Some(event) = phase1_contract_events
            .iter()
            .chain(phase2_contract_events.iter())
            .find(|e| e.date <= self.facility.issue_date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit draw/repay event dated {} is on or before the commitment date \
                 {}; date events strictly after issue_date",
                event.date, self.facility.issue_date
            )));
        }

        self.check_anchor_capacity(self.facility.issue_date, self.facility.drawn)?;

        // Replay the revolving phase trajectory from issue_date so elapsed
        // historical utilization in (issue_date, as_of] is faithfully tracked.
        let (revolving_end_balance, auto_cures) = self.facility.replay_deterministic_trajectory(
            &draw_repay_events,
            self.facility.issue_date,
            revolving_end,
        )?;
        let (balance_at_as_of, _) = if self.as_of > self.facility.issue_date {
            self.facility.replay_deterministic_trajectory(
                &draw_repay_events,
                self.facility.issue_date,
                self.as_of.min(revolving_end),
            )?
        } else {
            (self.facility.drawn, Vec::new())
        };
        if self.as_of > self.facility.issue_date && self.as_of <= revolving_end {
            self.check_anchor_capacity(self.as_of, balance_at_as_of)?;
        }
        let phase1_periods = if term_out.is_some() {
            super::super::schedule_projection::build_payment_periods_to(
                self.facility,
                revolving_end,
                revolving_end,
            )?
        } else {
            self.payment_periods.clone()
        };
        let mut step_dates = self.facility.step_dates();
        step_dates.extend(self.adjustments.margin_steps.iter().map(|step| step.date));
        step_dates.extend(auto_cures.iter().map(|(d, _)| *d));
        step_dates.sort_unstable();
        step_dates.dedup();
        let mut flows = Vec::new();

        // Add initial draw at issue_date (from lender perspective: negative cashflow)
        if (self.facility.issue_date > self.as_of || self.include_origination_flows)
            && !self.facility.drawn.amount_decimal().is_zero()
        {
            flows.push(Self::notional_flow(
                self.facility.issue_date,
                self.facility.drawn.checked_neg(),
            )?);
        }

        // Generate interest and fee cashflows with intra-period event slicing
        flows.reserve(phase1_periods.len() * 4 + draw_repay_events.len() + auto_cures.len() + 2);

        // A fully observed term facility has no projection dependency.
        let forward = |spec: &finstack_quant_cashflows::builder::FloatingRateSpec| {
            let market = self.market.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "projecting {} requires a market context",
                    spec.index_id
                ))
            })?;
            market.get_forward(spec.get_forward_curve_id()?)
        };

        // Term-index facilities re-fix the coupon at every reset date, so the
        // sub-period timeline must also be sliced on resets that fall inside
        // an accrual period (reset frequency shorter than payment frequency).
        // Overnight facilities compound daily fixings over the whole window.
        // Resolve floating-rate params and overnight convention once outside
        // the period and sub-period loops.
        let floating_setup = match &self.facility.rate {
            RateSpec::Floating(spec) => {
                let params = finstack_quant_cashflows::builder::RateControls::try_from(spec)?;
                let overnight =
                    super::super::schedule_projection::resolved_overnight_compounding(spec)?;
                Some((params, overnight))
            }
            RateSpec::Fixed { .. } => None,
        };
        let slice_on_resets = floating_setup
            .as_ref()
            .is_some_and(|(_, overnight)| overnight.is_none());
        let mut period_start_balance = self.facility.drawn;
        let mut event_cursor = 0usize;
        let mut cure_cursor = 0usize;

        for (i, period) in phase1_periods.iter().enumerate() {
            let period_start = period.get_accrual_start();
            let period_end = period.get_accrual_end();
            // Advance the running balance through all events and auto-cures up
            // to and including `period_start` in date order (events before cures
            // on the same date, matching `replay_deterministic_trajectory`).
            if i > 0 {
                while event_cursor < draw_repay_events.len() || cure_cursor < auto_cures.len() {
                    let next_event = draw_repay_events
                        .get(event_cursor)
                        .map(|e| e.date)
                        .filter(|&d| d <= period_start);
                    let next_cure = auto_cures
                        .get(cure_cursor)
                        .map(|&(d, _)| d)
                        .filter(|&d| d <= period_start);
                    let date = match (next_event, next_cure) {
                        (Some(ed), Some(cd)) => ed.min(cd),
                        (Some(ed), None) => ed,
                        (None, Some(cd)) => cd,
                        (None, None) => break,
                    };
                    let limit = self.facility.effective_limit_at(date);
                    let lc = self.facility.lc_outstanding_at(date)?;
                    while event_cursor < draw_repay_events.len()
                        && draw_repay_events[event_cursor].date == date
                    {
                        period_start_balance =
                            super::super::schedule_projection::apply_draw_repay_event(
                                period_start_balance,
                                &draw_repay_events[event_cursor],
                                limit,
                                lc,
                            )?;
                        event_cursor += 1;
                    }
                    while cure_cursor < auto_cures.len() && auto_cures[cure_cursor].0 == date {
                        period_start_balance =
                            period_start_balance.checked_sub(auto_cures[cure_cursor].1)?;
                        cure_cursor += 1;
                    }
                }
            }
            let original = period.accrual(period_start, period_end, None)?;
            let payment_date = period.get_payment_date();

            // Apply as_of filtering for non-principal cashflows
            if payment_date <= self.as_of {
                continue;
            }

            // Build sub-period timeline with events
            // Events at period_end are excluded - they happen AFTER interest calculation
            let mut timeline = vec![period_start];
            for event in draw_repay_events.iter() {
                if event.date > period_start && event.date < period_end {
                    timeline.push(event.date);
                }
            }
            if slice_on_resets && let Some(ref reset_grid) = self.reset_dates {
                timeline.extend(
                    reset_grid
                        .iter()
                        .copied()
                        .filter(|&reset| reset > period_start && reset < period_end),
                );
            }
            // Commitment, margin and fee steps change the accrual inputs.
            timeline.extend(
                step_dates
                    .iter()
                    .copied()
                    .filter(|&step| step > period_start && step < period_end),
            );
            timeline.push(period_end);
            timeline.sort();
            timeline.dedup();

            // Start this period from the running validated balance at `period_start`.
            let mut current_balance = period_start_balance;

            // Accumulators for aggregated accruals
            let mut total_interest = Money::from((0_i64, ccy));
            let mut fees = FeeAccrual::new(ccy);
            let mut total_accrual = 0.0;
            let mut reset_date_opt: Option<Date> = None;

            // Track weighted average rates for this period
            let mut weighted_interest_rate = 0.0;
            // The coupon remains one full payment. Effective-dated principal
            // postings retain the balance path for the separate earning calculation.
            let mut could_have_earned_interest = false;
            let interest_kind = match &self.facility.rate {
                RateSpec::Fixed { .. } => CFKind::Fixed,
                RateSpec::Floating(_) => CFKind::Floating,
            };
            let full_period_dt = finstack_quant_cashflows::builder::period_accrual(
                period,
                period_start,
                period_end,
            )?;
            let mut overnight_parent = match (&self.facility.rate, &floating_setup) {
                (RateSpec::Floating(spec), Some((_, Some(compounding)))) => {
                    let fwd = forward(spec)?;
                    Some(
                        super::super::schedule_projection::OvernightParentAccrual::prepare(
                            super::super::schedule_projection::RevolverOvernightProjection {
                                compounding: *compounding,
                                published_today: self.market.is_some_and(|market| {
                                    market.get_fixing_published(spec.index_id.as_str(), self.as_of)
                                }),
                                accrual_start: period_start,
                                accrual_end: period_end,
                                as_of: self.as_of,
                                spec,
                                fwd: fwd.as_ref(),
                                margin_delta_bp: 0.0,
                                fixings: self.fixing_series,
                            },
                            full_period_dt,
                            Some((&mut metadata.projected_fixings, &mut retained)),
                        )?,
                    )
                }
                _ => None,
            };
            let mut uniform_overnight_state: Option<(Money, f64)> = None;
            let mut overnight_state_varied = false;

            for window in timeline.windows(2) {
                let sub_start = window[0];
                let sub_end = window[1];

                let dt =
                    finstack_quant_cashflows::builder::period_accrual(period, sub_start, sub_end)?;
                total_accrual += dt;

                let commitment = self.facility.commitment_at(sub_start);
                let effective_limit = self.facility.effective_limit_at(sub_start);
                let lc_outstanding = self.facility.lc_outstanding_at(sub_start)?;
                let usage = current_balance.checked_sum_exact([lc_outstanding])?;
                if usage.amount_decimal() > effective_limit.amount_decimal() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit drawn balance {} plus letters of credit {} exceeds the \
                         effective limit {} in force on {sub_start}; schedule a repayment on or \
                         before the limit reduction",
                        current_balance, lc_outstanding, effective_limit
                    )));
                }
                // Market ABL convention: commitment and facility fees accrue on
                // contractual commitment, while borrowing availability uses
                // `effective_limit`.
                let current_undrawn = commitment.checked_sum_exact([usage.checked_neg()])?;
                let utilization = if commitment.amount_decimal() > Decimal::ZERO {
                    Some(usage.amount() / commitment.amount())
                } else {
                    None
                };

                // Determine reset date for floating rates
                let sub_reset_effective_date = match &self.facility.rate {
                    RateSpec::Floating(_) => {
                        if let Some(ref reset_grid) = self.reset_dates {
                            reset_grid
                                .iter()
                                .rev()
                                .find(|&&d| d <= sub_start)
                                .copied()
                                .or(Some(period_start))
                        } else {
                            Some(period_start)
                        }
                    }
                    RateSpec::Fixed { .. } => None,
                };

                if reset_date_opt.is_none() {
                    reset_date_opt = match (&self.facility.rate, sub_reset_effective_date) {
                        (RateSpec::Floating(spec), Some(date)) => {
                            Some(super::super::schedule_projection::floating_fixing_date(
                                spec,
                                date,
                                self.facility,
                            )?)
                        }
                        _ => None,
                    };
                }

                let interest_rate = match &self.facility.rate {
                    RateSpec::Fixed { rate } => {
                        let rate =
                            rate.as_f64() + self.effective_margin_delta_bp_at(sub_start) * 1e-4;
                        let interest = current_balance.checked_mul_f64(rate * dt)?;
                        total_interest = total_interest.checked_add(interest)?;
                        rate
                    }
                    RateSpec::Floating(spec) => {
                        let (base_params, _) = floating_setup.as_ref().ok_or_else(|| {
                            finstack_quant_core::Error::Internal(
                                "floating rate setup missing".into(),
                            )
                        })?;
                        let margin_delta_bp = self.effective_margin_delta_bp_at(sub_start);

                        if let Some(parent) = overnight_parent.as_mut() {
                            match uniform_overnight_state {
                                None => {
                                    uniform_overnight_state =
                                        Some((current_balance, margin_delta_bp));
                                }
                                Some((bal, marg))
                                    if bal != current_balance
                                        || marg.to_bits() != margin_delta_bp.to_bits() =>
                                {
                                    overnight_state_varied = true;
                                }
                                _ => {}
                            }
                            if parent.has_period_nonlinear_bounds() {
                                if overnight_state_varied {
                                    return Err(finstack_quant_core::Error::Validation(
                                        "overnight revolver with intra-period balance or margin \
                                         changes cannot apply whole-period nonlinear rate bounds"
                                            .into(),
                                    ));
                                }
                                // Full-period interest is applied once after the loop when
                                // balance and margin stay uniform across all slices.
                                parent.full_period_all_in_rate(margin_delta_bp)?
                            } else {
                                let (per_unit, annualized) =
                                    parent.advance_slice(sub_end, dt, margin_delta_bp)?;
                                let interest = current_balance.checked_mul_f64(per_unit)?;
                                total_interest = total_interest.checked_add(interest)?;
                                annualized
                            }
                        } else {
                            let mut params = *base_params;
                            params.spread_bp = params
                                .spread_bp
                                .checked_add(finstack_quant_core::decimal::f64_to_decimal(
                                    margin_delta_bp,
                                )?)
                                .ok_or_else(|| {
                                    finstack_quant_core::Error::Validation(
                                        "margin step overflows Decimal".into(),
                                    )
                                })?;
                            let reset_effective = sub_reset_effective_date.unwrap_or(period_start);
                            let fixing_date =
                                super::super::schedule_projection::floating_fixing_date(
                                    spec,
                                    reset_effective,
                                    self.facility,
                                )?;
                            let index_rate = match self.observed_fixing(spec, fixing_date)? {
                                Some(fixing_rate) => {
                                    retained.insert(fixing_date);
                                    fixing_rate
                                }
                                None => {
                                    let fwd = forward(spec)?;
                                    let raw =
                                        self.term_index_rate(spec, fwd.as_ref(), reset_effective)?;
                                    metadata.projected_fixings.push(
                                        finstack_quant_cashflows::fixings::ProjectedFixing::new(
                                            spec.index_id.as_str(),
                                            fixing_date,
                                            raw,
                                            self.as_of,
                                            fwd.id().as_str(),
                                        )?,
                                    );
                                    raw
                                }
                            };
                            let coupon_rate =
                                finstack_quant_cashflows::builder::calculate_floating_rate(
                                    index_rate, &params,
                                )?
                                .as_f64();
                            let interest = current_balance.checked_mul_f64(coupon_rate * dt)?;
                            total_interest = total_interest.checked_add(interest)?;
                            coupon_rate
                        }
                    }
                };
                // A drawn segment can earn interest before later observations or
                // negative-rate segments reduce the net payment to zero.
                let overnight =
                    matches!(&self.facility.rate, RateSpec::Floating(_)) && !slice_on_resets;
                could_have_earned_interest |= !current_balance.amount_decimal().is_zero()
                    && (overnight || (interest_rate != 0.0 && dt != 0.0));
                weighted_interest_rate += interest_rate * dt;

                fees.accrue(
                    self.facility,
                    utilization,
                    sub_start,
                    &FeeBalances {
                        drawn: current_balance,
                        undrawn: current_undrawn,
                        commitment,
                        lc_outstanding,
                    },
                    dt,
                )?;

                // Apply events and any mandatory overadvance paydowns at sub_end
                // (but not at period_end - those happen after interest).
                if sub_end != period_end {
                    let sub_end_limit = self.facility.effective_limit_at(sub_end);
                    let sub_end_lc = self.facility.lc_outstanding_at(sub_end)?;
                    for event in draw_repay_events.iter() {
                        if event.date == sub_end {
                            current_balance =
                                super::super::schedule_projection::apply_draw_repay_event(
                                    current_balance,
                                    event,
                                    sub_end_limit,
                                    sub_end_lc,
                                )?;
                        }
                    }
                    for &(cure_date, cure_amt) in &auto_cures {
                        if cure_date == sub_end {
                            current_balance = current_balance.checked_sub(cure_amt)?;
                        }
                    }
                }
            }
            if let (Some(parent), Some((bal, marg))) =
                (overnight_parent.as_ref(), uniform_overnight_state)
                && parent.has_period_nonlinear_bounds()
            {
                let rate = parent.full_period_all_in_rate(marg)?;
                total_interest = bal.checked_mul_f64(rate * full_period_dt)?;
            }

            // Post aggregated cashflows at period_end
            // For revolving credit with intra-period events, we use time-weighted average rates
            // The rate_base is the period start balance, so the formula amount = rate_base × rate × accrual
            // is approximate when there are draws/repays during the period
            emit_interest_row(
                &mut flows,
                InterestRow {
                    payment_date,
                    reset_date: reset_date_opt,
                    interest: total_interest,
                    kind: interest_kind,
                    accrual: total_accrual,
                    weighted_rate: weighted_interest_rate,
                    accrual_spec: original,
                    could_have_earned_interest,
                },
            )?;

            fees.emit(&mut flows, payment_date, total_accrual)?;
        }

        // A posting is a zero-cash principal row: its cash settled outside
        // the schedule.
        for posting in &phase1_postings {
            flows.push(
                CashFlowParams::new(
                    posting.effective_date,
                    None,
                    Money::from((0_i64, ccy)),
                    posting.get_kind(),
                    0.0,
                    None,
                )
                .with_principal(posting.delta, posting.effective_date)
                .build()?,
            );
        }

        // Add principal flows from revolving-phase draw/repay events
        for event in &phase1_contract_events {
            if event.date > self.as_of {
                let cash = if event.is_draw {
                    event.amount.checked_neg()
                } else {
                    event.amount
                };
                flows.push(Self::notional_flow(event.date, cash)?);
            }
        }

        // Emit mandatory overadvance paydowns under OveradvancePolicy::AutoPaydown
        for &(cure_date, cure_amt) in &auto_cures {
            if cure_date > self.as_of && !cure_amt.amount_decimal().is_zero() {
                flows.push(
                    CashFlowParams::new(cure_date, None, cure_amt, CFKind::PrePayment, 0.0, None)
                        .with_principal(cure_amt.checked_neg(), cure_date)
                        .build()?,
                );
            }
        }

        self.push_scheduled_fees(&mut flows)?;

        if let Some(term_out_spec) = term_out {
            if let Some(history) = self.append_term_out_leg(
                term_out_spec,
                revolving_end_balance,
                &phase2_postings,
                &phase2_contract_events,
                &mut flows,
                &mut metadata,
            )? {
                retained.extend(history.observations().into_iter().map(|(date, _)| date));
            }
        } else {
            self.push_terminal_repayment(&mut flows, revolving_end_balance)?;
        }

        if !retained.is_empty() {
            let series = self.fixing_series.ok_or_else(|| {
                finstack_quant_core::Error::Validation("missing retained revolver history".into())
            })?;
            metadata.retained_fixings = Some(series.select_exact(&retained)?);
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: self.as_of,
                balance: if self.facility.issue_date <= self.as_of
                    && !self.include_origination_flows
                {
                    balance_at_as_of
                } else {
                    Money::from((0_i64, self.facility.commitment.currency()))
                },
                through_date: self.facility.maturity.max(self.as_of),
            }),
            metadata,
        )
    }

    /// Append the post-conversion term-out leg (`[conversion_date, effective_maturity]`)
    /// by delegating amortization and coupons to [`CashFlowSchedule::builder`].
    fn append_term_out_leg(
        &self,
        term_out: &RevolverTermOutSpec,
        converted_balance: Money,
        phase2_postings: &[crate::loan_terms::PrincipalPosting],
        phase2_repays: &[DrawRepayEvent],
        flows: &mut Vec<finstack_quant_core::cashflow::CashFlow>,
        metadata: &mut finstack_quant_cashflows::builder::CashFlowMeta,
    ) -> Result<Option<finstack_quant_core::market_data::scalars::ScalarTimeSeries>> {
        let ccy = self.facility.commitment.currency();
        let conversion = term_out.conversion_date;

        if converted_balance.amount_decimal().is_zero() {
            return Ok(None);
        }

        let fee_bp = term_out.term_out_fee_bp.to_f64().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': term_out_fee_bp ({}) is not representable as f64",
                self.facility.id, term_out.term_out_fee_bp
            ))
        })?;
        if conversion > self.as_of && fee_bp > 0.0 {
            let fee = Money::new(converted_balance.amount() * fee_bp * 1e-4, ccy)?;
            if !fee.amount_decimal().is_zero() {
                flows.push(
                    CashFlowParams::new(conversion, None, fee, CFKind::Fee, 0.0, None).build()?,
                );
            }
        }

        // Accumulate contractual + dynamic margin steps through conversion_date
        // plus `term_out_margin_step_bp`, and carry forward any later margin steps.
        let mut base_delta_bp = term_out.term_out_margin_step_bp;
        let mut post_deltas = BTreeMap::<Date, Decimal>::new();
        for step in self
            .facility
            .margin_steps
            .iter()
            .chain(self.adjustments.margin_steps.iter())
        {
            if step.date <= conversion {
                base_delta_bp += step.delta_bp;
            } else if step.date <= self.facility.maturity {
                // Also after an early end: these rates size a level payment.
                *post_deltas.entry(step.date).or_default() += step.delta_bp;
            }
        }

        let schedule_params =
            ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: self.facility.frequency,
                day_count: self.facility.day_count,
                business_day_convention: self.facility.business_day_convention,
                calendar_id: Some(
                    self.facility
                        .calendar_id
                        .clone()
                        .unwrap_or_else(|| finstack_quant_core::dates::WEEKENDS_ONLY_ID.into()),
                ),
                stub: self.facility.stub,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: i32::try_from(self.facility.payment_lag_days).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit '{}': payment_lag_days ({}) exceeds i32 range",
                        self.facility.id, self.facility.payment_lag_days
                    ))
                })?,
                adjust_accrual_dates: false,
            })?;

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                converted_balance,
                conversion,
                conversion,
                self.facility.maturity,
            )?
            .early_end(self.effective_maturity)?
            .principal_exchange(PrincipalExchange::InitialAndFinal)?
            .amortization(term_out.amortization.clone())?;

        for posting in phase2_postings {
            builder.add_principal_event(posting.principal_event()?)?;
        }
        for event in phase2_repays {
            if !event.is_draw {
                builder.add_prepayment_sweep(event.date, event.amount, None)?;
            }
        }

        crate::loan_terms::apply_rate_and_margin_steps(
            &mut builder,
            &self.facility.rate,
            CouponType::Cash,
            schedule_params.clone(),
            base_delta_bp,
            post_deltas,
        )?;

        let term_schedule = if let RateSpec::Floating(spec) = &self.facility.rate
            && !spec.compounding.is_overnight()
        {
            let mut plan = builder
                .compile_plan()?
                .with_term_fixing_convention(self.facility.business_day_convention)?;
            if let Some(cadence) = self.facility.reset_frequency {
                let starts = crate::loan_terms::loan_period_starts(
                    &schedule_params,
                    cadence,
                    conversion,
                    self.facility.maturity,
                )?;
                plan = plan.with_term_observation_starts(starts)?;
            }
            let market = self.market.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "term reset grid requires market data".into(),
                )
            })?;
            plan.project_as_of(market, self.as_of)?
        } else {
            builder.build(self.market, Some(self.as_of))?
        };
        metadata
            .projected_fixings
            .extend(term_schedule.get_meta().projected_fixings.iter().cloned());
        metadata
            .coupon_calculations
            .extend(term_schedule.get_meta().coupon_calculations.iter().cloned());
        metadata
            .overnight_coupons
            .extend(term_schedule.get_meta().overnight_coupons.iter().cloned());
        let synthetic_init_draw = converted_balance.checked_neg();
        for flow in term_schedule.get_flows() {
            // Skip the synthetic opening funding row at conversion_date:
            // converted_balance was already funded during the revolving phase.
            if flow.get_kind() == CFKind::Notional
                && flow.get_date() == conversion
                && flow.get_amount() == synthetic_init_draw
            {
                continue;
            }
            if flow.get_date() > self.as_of {
                flows.push(flow.clone());
            }
        }
        Ok(term_schedule.get_meta().retained_fixings.clone())
    }
}

struct InterestRow {
    payment_date: Date,
    reset_date: Option<Date>,
    interest: Money,
    kind: CFKind,
    accrual: f64,
    weighted_rate: f64,
    accrual_spec: finstack_quant_core::cashflow::CashFlowAccrual,
    could_have_earned_interest: bool,
}

fn emit_interest_row(
    flows: &mut Vec<finstack_quant_core::cashflow::CashFlow>,
    row: InterestRow,
) -> Result<()> {
    if row.could_have_earned_interest || !row.interest.amount_decimal().is_zero() {
        flows.push(
            CashFlowParams::new(
                row.payment_date,
                row.reset_date,
                row.interest,
                row.kind,
                row.accrual,
                (row.accrual > 0.0).then(|| row.weighted_rate / row.accrual),
            )
            .with_accrual(row.accrual_spec)
            .build()?,
        );
    }
    Ok(())
}
