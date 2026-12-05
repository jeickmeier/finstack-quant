//! Deterministic draw/repay cashflow schedule builder for [`CashflowEngine`].

use std::collections::BTreeMap;

use super::super::types::{DrawRepayEvent, DrawRepaySpec, RevolverTermOutSpec};
use super::CashflowEngine;
use super::fees::{FeeAccrual, FeeBalances};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingRateSpec, PrincipalEventSpec,
    PrincipalExchange, RateSpec, RollRule, ScheduleParams, StepUpCouponSpec,
};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::config::{RoundingContext, ZeroKind};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

impl<'a> CashflowEngine<'a> {
    /// Build deterministic cashflow schedule from draw/repay events.
    ///
    /// This is the core deterministic cashflow generation logic, migrated from
    /// the original `cashflows.rs::generate_deterministic_cashflows_internal`.
    pub(super) fn build_deterministic_schedule(&self) -> Result<CashFlowSchedule> {
        let mut projected_fixings = Vec::new();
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
            let mut balance = self.facility.drawn.amount();
            for (_, is_contract, index) in dated {
                if !is_contract {
                    balance += phase1_postings[index].delta.amount();
                    continue;
                }
                let event = &mut phase1_contract_events[index];
                if event.is_draw {
                    let limit = self.facility.effective_limit_at(event.date).amount();
                    let lc = self.facility.lc_outstanding_at(event.date).amount();
                    let headroom = (limit - lc - balance).max(0.0);
                    let capped = event.amount.amount().min(headroom);
                    if capped < event.amount.amount() {
                        event.amount = Money::new(capped, ccy)?;
                    }
                    balance += capped;
                } else {
                    let capped = event.amount.amount().min(balance.max(0.0));
                    if capped < event.amount.amount() {
                        event.amount = Money::new(capped, ccy)?;
                    }
                    balance -= capped;
                }
            }
            phase1_contract_events.retain(|event| event.amount.amount() > 0.0);
        }
        let mut draw_repay_events =
            Vec::with_capacity(phase1_postings.len() + phase1_contract_events.len());
        for posting in &phase1_postings {
            draw_repay_events.push(DrawRepayEvent {
                date: posting.effective_date,
                amount: posting.delta.abs(),
                is_draw: posting.delta.amount() > 0.0,
            });
        }
        draw_repay_events.extend(phase1_contract_events.iter().cloned());
        draw_repay_events.sort_by_key(|event| event.date);

        // `drawn` is the balance at the simulation anchor (the later of
        // the commitment and valuation dates) in both engines, so events are
        // future-only. An event dated on or before the anchor would be
        // replayed on top of a balance that already includes it: interest
        // accrued on 2X and 2X repaid at maturity.
        let anchor = self.facility.issue_date.max(self.as_of);
        if let Some(event) = draw_repay_events
            .iter()
            .chain(phase2_contract_events.iter())
            .find(|e| e.date <= anchor)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit draw/repay event dated {} is on or before the simulation anchor \
                 {} (the later of the commitment date {} and the valuation date {}); the drawn \
                 balance at the anchor is defined by drawn, so date events strictly after it",
                event.date, anchor, self.facility.issue_date, self.as_of
            )));
        }

        self.check_anchor_capacity(anchor)?;

        // Replay the revolving phase trajectory once to validate limits and
        // determine any mandatory overadvance paydowns under AutoPaydown.
        let (revolving_end_balance, auto_cures) = self.facility.replay_deterministic_trajectory(
            &draw_repay_events,
            anchor,
            revolving_end,
        )?;
        let phase1_periods = if term_out.is_some() {
            super::super::schedule_projection::build_payment_periods_to(
                self.facility,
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
        let rc = RoundingContext::default();

        // Add initial draw at issue_date (from lender perspective: negative cashflow)
        if self.facility.issue_date > self.as_of
            && !rc.is_effectively_zero(self.facility.drawn.amount(), ZeroKind::Money(ccy))
        {
            flows.push(Self::notional_flow(
                self.facility.issue_date,
                self.facility.drawn.checked_neg(),
            )?);
        }

        // Generate interest and fee cashflows with intra-period event slicing
        flows.reserve(phase1_periods.len() * 4 + draw_repay_events.len() + auto_cures.len() + 2);

        // Resolve forward curve once if floating rate (required for rate projection)
        let fwd_curve = match &self.facility.rate {
            RateSpec::Floating(spec) => {
                if let Some(market) = self.market {
                    Some(market.get_forward(&spec.forward_curve_id)?)
                } else {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Market context required for floating rate facility (index: {})",
                        spec.forward_curve_id
                    )));
                }
            }
            RateSpec::Fixed { .. } => None,
        };

        // Term-index facilities re-fix the coupon at every reset date, so the
        // sub-period timeline must also be sliced on resets that fall inside
        // an accrual period (reset frequency shorter than payment frequency).
        // Overnight facilities compound daily fixings over the whole window.
        let slice_on_resets = match &self.facility.rate {
            RateSpec::Floating(spec) => {
                super::super::schedule_projection::resolved_overnight_compounding(spec)?.is_none()
            }
            RateSpec::Fixed { .. } => false,
        };

        for (i, period) in phase1_periods.iter().enumerate() {
            let period_start = period.accrual_start;
            let period_end = period.accrual_end;
            let accrual_context = if self.day_count == DayCount::Act365L {
                DayCountContext {
                    frequency: Some(self.facility.frequency),
                    coupon_period: Some((period_start, period_end)),
                    ..Default::default()
                }
            } else {
                DayCountContext::default()
            };
            let payment_date = period.payment_date;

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

            // Track balance through sub-periods. The replay routes every
            // event through `apply_draw_repay_event` so limit validation
            // (draw ≤ commitment, repay ≤ balance) also covers events dated
            // exactly on a period boundary — the in-period loop below only
            // sees strictly-interior events, so boundary-dated events would
            // otherwise bypass validation and let the balance exceed the
            // commitment (negative undrawn fees).
            let mut current_balance = if i == 0 {
                self.facility.drawn
            } else {
                self.facility
                    .drawn_balance_at(&draw_repay_events, anchor, period_start)?
            };

            // Accumulators for aggregated accruals
            let mut total_interest = Money::from((0_i64, ccy));
            let mut fees = FeeAccrual::new(ccy);
            let mut total_accrual = 0.0;
            let mut reset_date_opt: Option<Date> = None;

            // Track weighted average rates for this period
            let mut weighted_interest_rate = 0.0;
            // A posting inside the period closes an interest row: what was
            // earned before it is a row of its own, with its own accrual
            // dates, so accrued interest at a later date keeps it whole.
            let mut stretch_start = period_start;
            let mut emitted = (Money::from((0_i64, ccy)), 0.0_f64, 0.0_f64);
            let interest_kind = match &self.facility.rate {
                RateSpec::Fixed { .. } => CFKind::Fixed,
                RateSpec::Floating(_) => CFKind::Floating,
            };

            for window in timeline.windows(2) {
                let sub_start = window[0];
                let sub_end = window[1];

                let dt = self
                    .day_count
                    .year_fraction(sub_start, sub_end, accrual_context)?;
                total_accrual += dt;

                let commitment = self.facility.commitment_at(sub_start);
                let effective_limit = self.facility.effective_limit_at(sub_start);
                let lc_outstanding = self.facility.lc_outstanding_at(sub_start);
                if current_balance.amount() + lc_outstanding.amount()
                    > effective_limit.amount() + 1e-9
                {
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
                let current_undrawn = Money::from_model_value(
                    (commitment.amount() - current_balance.amount() - lc_outstanding.amount())
                        .max(0.0),
                    ccy,
                )?;
                let utilization = if commitment.amount() > 0.0 {
                    (current_balance.amount() + lc_outstanding.amount()) / commitment.amount()
                } else {
                    0.0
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
                                self.facility.calendar_id.as_deref(),
                            )?)
                        }
                        _ => None,
                    };
                }

                let interest_rate = match &self.facility.rate {
                    RateSpec::Fixed { rate } => {
                        let rate = *rate + self.effective_margin_delta_bp_at(sub_start) * 1e-4;
                        let interest = current_balance.checked_mul_f64(rate * dt)?;
                        total_interest = total_interest.checked_add(interest)?;
                        rate
                    }
                    RateSpec::Floating(spec) => {
                        let mut params =
                            finstack_quant_cashflows::builder::FloatingRateParams::try_from(spec)?;
                        let margin_delta_bp = self.effective_margin_delta_bp_at(sub_start);
                        params.spread_bp += margin_delta_bp;
                        let reset_effective = sub_reset_effective_date.unwrap_or(period_start);
                        let fixing_date = super::super::schedule_projection::floating_fixing_date(
                            spec,
                            reset_effective,
                            self.facility.calendar_id.as_deref(),
                        )?;
                        let overnight =
                            super::super::schedule_projection::resolved_overnight_compounding(
                                spec,
                            )?;

                        let coupon_rate = if overnight.is_some() {
                            let fwd = fwd_curve.as_ref().ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "forward curve required for floating rate".into(),
                                )
                            })?;
                            super::super::schedule_projection::project_revolver_floating_rate(
                                super::super::schedule_projection::RevolverFloatingProjection {
                                    accrual_start: sub_start,
                                    accrual_end: sub_end,
                                    as_of: self.as_of,
                                    spec,
                                    fwd: fwd.as_ref(),
                                    day_count: self.day_count,
                                    coupon_frequency: self.facility.frequency,
                                    coupon_period: (period_start, period_end),
                                    currency: ccy,
                                    calendar_id: self.facility.calendar_id.as_deref(),
                                    margin_delta_bp,
                                    fixings: self.fixing_series,
                                },
                                Some(&mut projected_fixings),
                            )?
                        } else if fixing_date < self.as_of {
                            let fixing_rate =
                                finstack_quant_core::market_data::fixings::require_fixing_value_exact(
                                    self.fixing_series,
                                    spec.index_id.as_ref(),
                                    fixing_date,
                                )?;
                            projected_fixings.push(
                                finstack_quant_cashflows::fixings::ProjectedFixing {
                                    series_id: fixing_series_id(spec.index_id.as_str()),
                                    date: fixing_date,
                                    value: Some(fixing_rate),
                                },
                            );
                            finstack_quant_cashflows::builder::calculate_floating_rate(
                                fixing_rate,
                                &params,
                            )
                        } else {
                            let fwd = fwd_curve.as_ref().ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "forward curve required for floating rate".into(),
                                )
                            })?;
                            let (obs_start, obs_end, obs_accrual) =
                                self.term_reset_window(period, reset_effective)?;
                            let index_rate = finstack_quant_cashflows::builder::project_index_rate(
                                reset_effective,
                                fwd.as_ref(),
                                obs_start,
                                obs_end,
                                obs_accrual,
                            )?;
                            projected_fixings.push(
                                finstack_quant_cashflows::fixings::ProjectedFixing {
                                    series_id: fixing_series_id(spec.index_id.as_str()),
                                    date: fixing_date,
                                    value: Some(index_rate),
                                },
                            );
                            finstack_quant_cashflows::builder::calculate_floating_rate(
                                index_rate, &params,
                            )
                        };

                        let interest = current_balance.checked_mul_f64(coupon_rate * dt)?;
                        total_interest = total_interest.checked_add(interest)?;
                        coupon_rate
                    }
                };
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
                    let sub_end_lc = self.facility.lc_outstanding_at(sub_end);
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
                    if phase1_postings
                        .iter()
                        .any(|posting| posting.effective_date == sub_end)
                    {
                        let interest = total_interest.checked_sub(emitted.0)?;
                        let accrual = total_accrual - emitted.1;
                        let weighted = weighted_interest_rate - emitted.2;
                        if !rc.is_effectively_zero(interest.amount(), ZeroKind::Money(ccy)) {
                            flows.push(
                                CashFlowParams::new(
                                    payment_date,
                                    reset_date_opt,
                                    interest,
                                    interest_kind,
                                    accrual,
                                    (accrual > 0.0).then(|| weighted / accrual),
                                )
                                .with_accrual(finstack_quant_core::cashflow::CashFlowAccrual::new(
                                    stretch_start,
                                    sub_end,
                                    self.day_count,
                                    None,
                                    accrual_context.try_into()?,
                                )?)
                                .build()?,
                            );
                        }
                        emitted = (total_interest, total_accrual, weighted_interest_rate);
                        stretch_start = sub_end;
                    }
                }
            }

            // The interest row of a period no posting split is unchanged.
            if stretch_start != period_start {
                let interest = total_interest.checked_sub(emitted.0)?;
                let accrual = total_accrual - emitted.1;
                let weighted = weighted_interest_rate - emitted.2;
                if !rc.is_effectively_zero(interest.amount(), ZeroKind::Money(ccy)) {
                    flows.push(
                        CashFlowParams::new(
                            payment_date,
                            reset_date_opt,
                            interest,
                            interest_kind,
                            accrual,
                            (accrual > 0.0).then(|| weighted / accrual),
                        )
                        .with_accrual(finstack_quant_core::cashflow::CashFlowAccrual::new(
                            stretch_start,
                            period_end,
                            self.day_count,
                            None,
                            accrual_context.try_into()?,
                        )?)
                        .build()?,
                    );
                }
                fees.emit(&mut flows, payment_date, total_accrual, &rc)?;
                continue;
            }

            // Post aggregated cashflows at period_end
            // For revolving credit with intra-period events, we use time-weighted average rates
            // The rate_base is the period start balance, so the formula amount = rate_base × rate × accrual
            // is approximate when there are draws/repays during the period
            let avg_interest_rate = if total_accrual > 0.0 {
                Some(weighted_interest_rate / total_accrual)
            } else {
                None
            };
            let money_zero = finstack_quant_core::config::ZeroKind::Money(ccy);
            if !rc.is_effectively_zero(total_interest.amount(), money_zero) {
                flows.push(
                    CashFlowParams::new(
                        payment_date,
                        reset_date_opt,
                        total_interest,
                        match &self.facility.rate {
                            RateSpec::Fixed { .. } => CFKind::Fixed,
                            RateSpec::Floating(_) => CFKind::Floating,
                        },
                        total_accrual,
                        avg_interest_rate,
                    )
                    .build()?,
                );
            }

            fees.emit(&mut flows, payment_date, total_accrual, &rc)?;
        }

        // A posting is a zero-cash principal row: its cash settled outside
        // the schedule.
        for posting in &phase1_postings {
            flows.push(
                CashFlowParams::new(
                    posting.effective_date,
                    None,
                    Money::from((0_i64, ccy)),
                    CFKind::PrePayment,
                    0.0,
                    None,
                )
                .with_principal_delta(posting.delta)
                .with_principal_date(posting.effective_date)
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
            if cure_date > self.as_of
                && !rc.is_effectively_zero(cure_amt.amount(), ZeroKind::Money(ccy))
            {
                flows.push(
                    CashFlowParams::new(cure_date, None, cure_amt, CFKind::PrePayment, 0.0, None)
                        .with_principal_delta(cure_amt.checked_neg())
                        .with_principal_date(cure_date)
                        .build()?,
                );
            }
        }

        self.push_scheduled_fees(&mut flows)?;

        if let Some(term_out_spec) = term_out {
            self.append_term_out_leg(
                term_out_spec,
                revolving_end_balance,
                &phase2_postings,
                &phase2_contract_events,
                &mut flows,
                &mut projected_fixings,
            )?;
        } else {
            // Terminal repayment at maturity (or accelerated maturity).
            let terminal_payment_date = phase1_periods
                .last()
                .map(|period| period.payment_date)
                .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
            if terminal_payment_date > self.as_of
                && !rc.is_effectively_zero(revolving_end_balance.amount(), ZeroKind::Money(ccy))
            {
                flows.push(Self::notional_flow(
                    terminal_payment_date,
                    revolving_end_balance,
                )?);
            }
        }

        Ok(finstack_quant_cashflows::schedule_from_classified_flows(
            flows,
            self.facility.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: Some(if self.facility.issue_date <= self.as_of {
                    self.facility.drawn
                } else {
                    Money::from((0_i64, self.facility.commitment.currency()))
                }),
                meta: finstack_quant_cashflows::builder::CashFlowMeta {
                    projected_fixings,
                    ..self.schedule_meta()
                },
            },
        ))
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
        projected_fixings: &mut Vec<finstack_quant_cashflows::fixings::ProjectedFixing>,
    ) -> Result<()> {
        let ccy = self.facility.commitment.currency();
        let rc = RoundingContext::default();
        let conversion = term_out.conversion_date;

        if rc.is_effectively_zero(converted_balance.amount(), ZeroKind::Money(ccy)) {
            return Ok(());
        }

        let fee_bp = term_out.term_out_fee_bp.to_f64().unwrap_or_default();
        if conversion > self.as_of && fee_bp > 0.0 {
            let fee = Money::new(converted_balance.amount() * fee_bp * 1e-4, ccy)?;
            if !rc.is_effectively_zero(fee.amount(), ZeroKind::Money(ccy)) {
                flows.push(
                    CashFlowParams::new(conversion, None, fee, CFKind::Fee, 0.0, None).build()?,
                );
            }
        }

        let schedule_params = ScheduleParams {
            frequency: self.facility.frequency,
            day_count: self.facility.day_count,
            business_day_convention: self.facility.business_day_convention,
            calendar_id: self
                .facility
                .calendar_id
                .clone()
                .unwrap_or_else(|| finstack_quant_core::dates::WEEKENDS_ONLY_ID.into()),
            stub: self.facility.stub,
            end_of_month: false,
            payment_lag_days: self
                .facility
                .payment_lag_days
                .try_into()
                .unwrap_or(i32::MAX),
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(converted_balance, conversion, self.effective_maturity)
            .principal_exchange(PrincipalExchange::InitialAndFinal)
            .amortization(term_out.amortization.clone());

        for posting in phase2_postings {
            let _ = builder.add_principal_event_spec(PrincipalEventSpec {
                date: posting.effective_date,
                payment_date: posting.effective_date,
                delta: posting.delta,
                cash: Some(Money::from((0_i64, ccy))),
                kind: CFKind::PrePayment,
                cap_to_outstanding: false,
                application_order: None,
            });
        }
        for event in phase2_repays {
            if !event.is_draw {
                let _ = builder.add_principal_event_spec(PrincipalEventSpec {
                    date: event.date,
                    payment_date: event.date,
                    delta: event.amount.checked_neg(),
                    cash: Some(event.amount),
                    kind: CFKind::PrePayment,
                    cap_to_outstanding: true,
                    application_order: None,
                });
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
            } else if step.date <= self.effective_maturity {
                *post_deltas.entry(step.date).or_default() += step.delta_bp;
            }
        }

        match &self.facility.rate {
            RateSpec::Fixed { rate } => {
                let base_rate = finstack_quant_core::decimal::f64_to_decimal(*rate)?
                    + base_delta_bp / Decimal::from(10_000);
                let mut running_rate = base_rate;
                let mut step_schedule = Vec::with_capacity(post_deltas.len());
                for (date, delta_bp) in post_deltas {
                    running_rate += delta_bp / Decimal::from(10_000);
                    step_schedule.push((date, running_rate));
                }
                let _ = builder.step_up_cf(StepUpCouponSpec {
                    coupon_type: CouponType::Cash,
                    initial_rate: base_rate,
                    step_schedule,
                    schedule: schedule_params,
                });
            }
            RateSpec::Floating(spec) => {
                let base_spread = spec.spread_bp + base_delta_bp;
                let mut steps = Vec::with_capacity(post_deltas.len());
                let mut running = base_spread;
                for (date, delta_bp) in post_deltas {
                    running += delta_bp;
                    steps.push((date, running));
                }
                let mut rate_spec = FloatingRateSpec {
                    index_id: spec.index_id.clone(),
                    forward_curve_id: spec.forward_curve_id.clone(),
                    spread_bp: base_spread,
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
                };
                if steps.is_empty() {
                    let _ = builder.floating_cf(FloatingCouponSpec {
                        coupon_type: CouponType::Cash,
                        rate_spec,
                        schedule: schedule_params,
                    });
                } else {
                    rate_spec.spread_bp = base_spread;
                    let _ = builder.float_margin_steps(
                        &steps,
                        FloatingCouponSpec {
                            coupon_type: CouponType::Cash,
                            rate_spec,
                            schedule: schedule_params,
                        },
                    );
                }
            }
        }

        let term_schedule = builder.build(self.market)?;
        projected_fixings.extend(term_schedule.get_meta().projected_fixings.iter().cloned());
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
        Ok(())
    }
}
