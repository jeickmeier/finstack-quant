//! Internal date-by-date build pipeline and the compiled plan it runs.
//!
//! [`CompiledCashFlowPlan`] is produced by `CashFlowBuilder::compile_plan`
//! and projected here into a [`CashFlowSchedule`].

use super::compiler::{FixedSchedule, FloatSchedule, PeriodicFee};
use super::date_generation::CompiledPeriod;
use super::emission::{
    AmortizationContext, PeriodCouponSummary, ProjectedPeriodRate, ResolvedFloatMarket,
    emit_amortization_on, emit_fees_on, emit_fixed_coupons_on, emit_float_coupons_on,
    project_coupon_period_rates,
};
use super::orchestrator::{
    AmortizationSetup, BuildState, PreparedAmortization, apply_principal_event, coupon_periods,
    initialize_build_state,
};
use super::schedule::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use super::specs::{PrepaymentApplicationOrder, PrincipalEventSpec};
use crate::builder::{Notional, PrincipalExchange};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use std::sync::Arc;
use tracing::debug;

pub(super) struct CompiledCashFlowPlan {
    pub(super) notional: Notional,
    pub(super) issue: Date,
    pub(super) maturity: Date,
    pub(super) fixed_schedules: Vec<FixedSchedule>,
    pub(super) float_schedules: Vec<FloatSchedule>,
    pub(super) periodic_fees: Vec<PeriodicFee>,
    pub(super) fixed_fees: Vec<(Date, Money)>,
    pub(super) principal_events: Vec<PrincipalEventSpec>,
    pub(super) dates: Vec<Date>,
    pub(super) amort_setup: AmortizationSetup,
    pub(super) redemption_date: Date,
    pub(super) redemption_effective_date: Date,
    pub(super) principal_exchange: PrincipalExchange,
    pub(super) prepayment_application_order: PrepaymentApplicationOrder,
}

impl CompiledCashFlowPlan {
    /// Every fixed, floating and periodic-fee period, in schedule order.
    fn all_periods(&self) -> impl Iterator<Item = &CompiledPeriod> {
        coupon_periods(&self.fixed_schedules, &self.float_schedules)
            .chain(self.periodic_fees.iter().flat_map(|s| &s.periods))
    }

    /// Emit amortization scheduled exactly on the issue date.
    pub(super) fn process_issue_amortization(
        &self,
        projected_rates: &[ProjectedPeriodRate],
        state: &mut BuildState,
    ) -> finstack_quant_core::Result<()> {
        let empty_summary = PeriodCouponSummary::default();
        let ctx = AmortizationContext {
            date: self.issue,
            ccy: self.notional.initial.currency(),
            setup: &self.amort_setup,
            funded_today: Decimal::ZERO,
            coupon_summary: &empty_summary,
            projected_rates,
        };
        emit_amortization_on(&ctx, state)?;
        if let Some((_, balance)) = state.outstanding_history.last_mut() {
            *balance = state.outstanding;
        }
        Ok(())
    }

    /// Process custom principal events (draws/repays) for this date.
    fn process_principal_events(
        &self,
        d: Date,
        state: &mut BuildState,
    ) -> finstack_quant_core::Result<Decimal> {
        let first = self.principal_events.partition_point(|ev| ev.date < d);
        let mut funded = Decimal::ZERO;
        for ev in self.principal_events[first..]
            .iter()
            .take_while(|ev| ev.date == d)
        {
            let bal_before = state.outstanding;
            let delta = apply_principal_event(ev, &mut state.outstanding, &mut state.flows)?;
            if ev.kind == CFKind::Notional && delta > Decimal::ZERO {
                funded = funded.checked_add(delta).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "funding exceeds the supported decimal range".into(),
                    )
                })?;
                state.cumulative_funded =
                    state.cumulative_funded.checked_add(delta).ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "cumulative funding exceeds the supported decimal range".into(),
                        )
                    })?;
                if let Some(rt) = &mut state.level_payment_runtime {
                    rt.needs_recalc = true;
                }
            } else if ev.kind == CFKind::PrePayment && delta < Decimal::ZERO {
                let prepay = -delta;
                state.had_unscheduled_prepayment = true;
                state.cumulative_prepaid = state
                    .cumulative_prepaid
                    .checked_add(prepay)
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "cumulative prepayment exceeds the supported decimal range".into(),
                        )
                    })?;
                match ev
                    .application_order
                    .unwrap_or(self.prepayment_application_order)
                {
                    PrepaymentApplicationOrder::InverseOrder => {
                        state.inverse_prepaid =
                            state.inverse_prepaid.checked_add(prepay).ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "inverse prepayment total exceeds the supported decimal range"
                                        .into(),
                                )
                            })?;
                    }
                    PrepaymentApplicationOrder::ForwardOrder => {
                        state.prepayment_credit_pool = state
                            .prepayment_credit_pool
                            .checked_add(prepay)
                            .ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "prepayment credit pool exceeds the supported decimal range"
                                        .into(),
                                )
                            })?;
                    }
                    PrepaymentApplicationOrder::ProRata => {
                        if bal_before > Decimal::ZERO {
                            state.pro_rata_scale *=
                                (bal_before - prepay).max(Decimal::ZERO) / bal_before;
                        }
                        if let Some(rt) = &mut state.level_payment_runtime {
                            rt.needs_recalc = true;
                        }
                    }
                }
            }
        }
        if state.outstanding < Decimal::ZERO {
            return Err(finstack_quant_core::Error::Validation(format!(
                "principal events on {d} exceeds the principal outstanding (would make outstanding balance negative: {})",
                state.outstanding
            )));
        }
        Ok(funded)
    }

    /// Handle maturity redemption: emit final principal repayment if outstanding > 0.
    ///
    /// Computes at the terminal accrual boundary after PIK capitalization.
    /// Cash settles on the independently adjusted redemption payment date.
    fn handle_maturity(&self, d: Date, state: &mut BuildState) -> finstack_quant_core::Result<()> {
        if d == self.redemption_effective_date
            && self.principal_exchange == PrincipalExchange::InitialAndFinal
            && state.outstanding > Decimal::ZERO
        {
            // Redemption cash is the outstanding par it extinguishes.
            let cash = Money::from_decimal(state.outstanding, self.notional.initial.currency());
            state.flows.push(
                CashFlowParams::new(
                    self.redemption_date,
                    None,
                    cash,
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal_delta(cash.checked_neg())
                .with_principal_date(d)
                .build()?,
            );
            state.outstanding = Decimal::ZERO;
        }
        Ok(())
    }

    /// Process all stages for a single date.
    pub(super) fn process_date(
        &self,
        d: Date,
        state: &mut BuildState,
        market: ResolvedFloatMarket<'_>,
        projected_rates: &[ProjectedPeriodRate],
    ) -> finstack_quant_core::Result<()> {
        let ccy = self.notional.initial.currency();
        let mut coupon_summary = emit_fixed_coupons_on(d, &self.fixed_schedules, ccy, state)?;
        let float_summary = emit_float_coupons_on(d, &self.float_schedules, ccy, market, state)?;
        coupon_summary.merge(float_summary)?;
        if coupon_summary.pik_interest > rust_decimal::Decimal::ZERO {
            state.outstanding = state
                .outstanding
                .checked_add(coupon_summary.pik_interest)
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "outstanding principal exceeds the supported decimal range".into(),
                    )
                })?;
        }
        let funded = self.process_principal_events(d, state)?;
        let ctx = AmortizationContext {
            date: d,
            ccy,
            setup: &self.amort_setup,
            funded_today: funded,
            coupon_summary: &coupon_summary,
            projected_rates,
        };
        emit_amortization_on(&ctx, state)?;
        emit_fees_on(
            d,
            &self.periodic_fees,
            state.outstanding,
            &state.outstanding_history,
            ccy,
            &mut state.flows,
        )?;
        self.handle_maturity(d, state)?;

        debug_assert!(
            state
                .outstanding_history
                .last()
                .is_none_or(|(last, _)| *last <= d),
            "outstanding_history requires ascending build dates"
        );
        match state.outstanding_history.last_mut() {
            Some((last_date, last_value)) if *last_date == d => *last_value = state.outstanding,
            _ => state.outstanding_history.push((d, state.outstanding)),
        }

        Ok(())
    }

    /// Every date the build loop visits, sorted and deduplicated.
    pub(super) fn collect_all_dates(&self) -> finstack_quant_core::Result<Vec<Date>> {
        let estimated_periods: usize = self
            .fixed_schedules
            .iter()
            .map(|s| s.periods.len())
            .chain(self.float_schedules.iter().map(|s| s.periods.len()))
            .chain(self.periodic_fees.iter().map(|s| s.periods.len()))
            .sum();
        let mut dates = Vec::with_capacity(3 + estimated_periods * 3 + self.principal_events.len());
        dates.extend([self.issue, self.maturity, self.redemption_date]);
        for entry in self.all_periods() {
            let period = &entry.period;
            dates.extend([
                period.accrual_start,
                period.accrual_end,
                period.payment_date,
            ]);
        }
        dates.extend(
            self.notional
                .amort
                .dated_amounts()
                .iter()
                .map(|(date, _)| *date),
        );
        for ev in &self.principal_events {
            dates.push(ev.date);
        }
        let (win_start, win_end) = self.notional.amort.window_bounds();
        if let Some(start) = win_start {
            dates.push(start);
        }
        if let Some(end) = win_end {
            dates.push(end);
        }
        dates.sort_unstable();
        dates.dedup();
        if dates.len() < 2 {
            return Err(InputError::TooFewPoints.into());
        }
        Ok(dates)
    }

    /// Project exact `(year_fraction, rate)` for every coupon period of this compiled plan.
    pub(super) fn project_period_rates(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
        observation_date: Option<Date>,
    ) -> finstack_quant_core::Result<Vec<ProjectedPeriodRate>> {
        let (resolved_curves, resolved_fixings): (
            Vec<Option<Arc<ForwardCurve>>>,
            Vec<Option<&ScalarTimeSeries>>,
        ) = if let Some(mkt) = curves {
            self.float_schedules
                .iter()
                .map(|schedule| {
                    let forward_curve_id = schedule.spec.rate_spec.forward_curve_id.as_str();
                    (
                        mkt.get_forward(forward_curve_id).ok(),
                        mkt.get_series(fixing_series_id(schedule.spec.rate_spec.index_id.as_str()))
                            .ok(),
                    )
                })
                .unzip()
        } else {
            (
                vec![None; self.float_schedules.len()],
                vec![None; self.float_schedules.len()],
            )
        };
        for (schedule, resolved_curve) in self.float_schedules.iter().zip(&resolved_curves) {
            let Some(curve) = resolved_curve.as_deref() else {
                continue;
            };
            if schedule
                .spec
                .rate_spec
                .compounding
                .is_some_and(|c| c.is_overnight())
            {
                continue;
            }
            validate_index_tenor_match(
                schedule.spec.rate_spec.index_tenor,
                curve,
                schedule.spec.rate_spec.forward_curve_id.as_str(),
            )?;
        }
        let market_view = ResolvedFloatMarket {
            curves: &resolved_curves,
            observation_date,
            fixings: &resolved_fixings,
        };
        project_coupon_period_rates(&self.fixed_schedules, &self.float_schedules, market_view)
    }

    pub(super) fn project(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
        observation_date: Option<Date>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let accrual_start = self
            .all_periods()
            .map(|entry| entry.period.accrual_start)
            .min()
            .unwrap_or(self.issue);
        let mut state = initialize_build_state(
            self.issue,
            accrual_start,
            &self.notional,
            self.dates.len(),
            &self.principal_events,
            self.principal_exchange,
            self.prepayment_application_order,
        )?;
        // Fixed fees are emitted once, here. The final canonical sort places
        // them by date, so they need no entries in the date grid.
        for (fee_date, amount) in &self.fixed_fees {
            state.flows.push(
                CashFlowParams::new(*fee_date, None, *amount, CFKind::Fee, 0.0, None).build()?,
            );
        }

        let (resolved_curves, resolved_fixings): (
            Vec<Option<Arc<ForwardCurve>>>,
            Vec<Option<&ScalarTimeSeries>>,
        ) = if let Some(mkt) = curves {
            self.float_schedules
                .iter()
                .map(|schedule| {
                    let forward_curve_id = schedule.spec.rate_spec.forward_curve_id.as_str();
                    (
                        mkt.get_forward(forward_curve_id).ok(),
                        mkt.get_series(fixing_series_id(schedule.spec.rate_spec.index_id.as_str()))
                            .ok(),
                    )
                })
                .unzip()
        } else {
            (
                vec![None; self.float_schedules.len()],
                vec![None; self.float_schedules.len()],
            )
        };

        for (schedule, resolved_curve) in self.float_schedules.iter().zip(&resolved_curves) {
            let Some(curve) = resolved_curve.as_deref() else {
                continue;
            };
            if schedule
                .spec
                .rate_spec
                .compounding
                .is_some_and(|c| c.is_overnight())
            {
                continue;
            }
            validate_index_tenor_match(
                schedule.spec.rate_spec.index_tenor,
                curve,
                schedule.spec.rate_spec.forward_curve_id.as_str(),
            )?;
        }

        let market_view = ResolvedFloatMarket {
            curves: &resolved_curves,
            observation_date,
            fixings: &resolved_fixings,
        };
        let projected_rates = if matches!(
            self.amort_setup.rule,
            PreparedAmortization::LevelPayment { .. }
        ) {
            project_coupon_period_rates(&self.fixed_schedules, &self.float_schedules, market_view)?
        } else {
            Vec::new()
        };

        self.process_issue_amortization(&projected_rates, &mut state)?;
        for &d in self.dates.iter().filter(|&&d| d > self.issue) {
            self.process_date(d, &mut state, market_view, &projected_rates)?;
        }

        let flows = state.flows;
        let (meta, out_day_count) = finalize_flows(
            &self.fixed_schedules,
            &self.float_schedules,
            self.issue,
            self.maturity,
            state.projected_fixings,
        );
        debug!(flows = flows.len(), "cashflow schedule: project complete");
        let schedule =
            CashFlowSchedule::from_flows(flows, self.notional.clone(), out_day_count, meta);
        schedule.validate()?;
        Ok(schedule)
    }
}

/// Reject term-index tenors that disagree with the resolved forward curve's metadata tenor by > 10%.
pub(crate) fn validate_index_tenor_match(
    index_tenor: Option<finstack_quant_core::dates::Tenor>,
    curve: &ForwardCurve,
    forward_curve_id: &str,
) -> finstack_quant_core::Result<()> {
    let (Some(spec_tenor), Some(curve_tenor)) = (index_tenor, curve.index_tenor()) else {
        return Ok(());
    };
    if spec_tenor == curve_tenor {
        return Ok(());
    }
    let spec_years = spec_tenor.to_years_approx();
    let curve_years = curve_tenor.to_years_approx();
    if curve_years > 0.0 && spec_years > 0.0 && (spec_years - curve_years).abs() / curve_years > 0.1
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "floating leg index_tenor {spec_tenor:?} ({spec_years:.6}y) disagrees with resolved \
             forward curve '{forward_curve_id}' tenor {curve_tenor:?} ({curve_years:.6}y)"
        )));
    }
    Ok(())
}

/// Build the metadata and representative day count of a compiled schedule.
fn finalize_flows(
    fixed: &[FixedSchedule],
    floating: &[FloatSchedule],
    issue_date: Date,
    maturity_date: Date,
    mut projected_fixings: Vec<ProjectedFixing>,
) -> (CashFlowMeta, DayCount) {
    crate::fixings::normalize_projected_fixings(&mut projected_fixings);

    let mut cals: Vec<String> = fixed
        .iter()
        .map(|schedule| schedule.spec.schedule.calendar_id.to_string())
        .chain(
            floating
                .iter()
                .map(|schedule| schedule.spec.schedule.calendar_id.to_string()),
        )
        .collect();
    cals.sort_unstable();
    cals.dedup();
    let meta = CashFlowMeta {
        projected_fixings,
        calendar_ids: cals,
        commitment: None,
        issue_date: Some(issue_date),
        maturity: Some(maturity_date),
        representation: CashflowRepresentation::default(),
    };

    let out_day_count = if let Some(schedule) = fixed.first() {
        schedule.spec.schedule.day_count
    } else if let Some(schedule) = floating.first() {
        schedule.spec.schedule.day_count
    } else {
        DayCount::Act365F
    };
    (meta, out_day_count)
}
