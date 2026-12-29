//! Internal date-by-date build pipeline and the compiled plan it runs.
//!
//! [`CompiledCashFlowPlan`] is produced by `CashFlowBuilder::compile_plan`
//! and projected here into a [`CashFlowSchedule`].

use super::date_generation::CompiledPeriod;
use super::emission::{
    AmortizationContext, Coupon, IndexSource, ProjectedCoupons, ProjectedPeriodRate,
    emit_amortization_on, emit_coupon, emit_fees_on, project_coupons,
};
use super::legs::{CouponLeg, CouponRate, PeriodicFee};
use super::orchestrator::{AmortizationSetup, BuildState, PreparedAmortization, coupon_periods};
use super::schedule::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use super::specs::{PrepaymentApplicationOrder, PrincipalEventSpec};
use crate::builder::{Notional, PrincipalExchange};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use smallvec::{SmallVec, smallvec};
use tracing::debug;

#[derive(Default)]
struct PipelineCursors {
    principal: usize,
    amort_boundary: usize,
    fees: SmallVec<[usize; 4]>,
}

/// Immutable contractual periods, principal events and payment dates.
///
/// Compile once with [`CashFlowBuilder::compile_plan`](super::CashFlowBuilder::compile_plan)
/// and project fresh amounts for each market and observation date.
pub struct CompiledCashFlowPlan {
    pub(super) notional: Notional,
    pub(super) issue: Date,
    pub(super) maturity: Date,
    /// Coupon legs in date order.
    pub(super) coupon_legs: Vec<CouponLeg>,
    /// Coupon legs of the full term, whose rates size the level payment of an
    /// instrument that ends early.
    pub(super) contractual_legs: Option<Vec<CouponLeg>>,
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
    /// Every coupon and periodic-fee period, in schedule order.
    fn all_periods(&self) -> impl Iterator<Item = &CompiledPeriod> {
        coupon_periods(&self.coupon_legs)
            .chain(self.periodic_fees.iter().flat_map(|fee| &fee.grid.periods))
    }

    /// Emit amortization scheduled exactly on the issue date.
    fn process_issue_amortization(
        &self,
        active_rates: &[ProjectedPeriodRate],
        boundary_cursor: &mut usize,
        state: &mut BuildState,
    ) -> finstack_quant_core::Result<()> {
        if matches!(self.amort_setup.rule, PreparedAmortization::None) {
            return Ok(());
        }
        let ctx = AmortizationContext {
            date: self.issue,
            ccy: self.notional.initial.currency(),
            setup: &self.amort_setup,
            funded_today: Decimal::ZERO,
            coupon: None,
            coupon_rows: 0..0,
            active_rates,
        };
        emit_amortization_on(&ctx, boundary_cursor, state)?;
        if let Some((_, balance)) = state.outstanding_history.last_mut() {
            *balance = state.outstanding;
        }
        Ok(())
    }

    /// Process custom principal events (draws/repays) for this date.
    fn process_principal_events(
        &self,
        d: Date,
        cursor: &mut usize,
        state: &mut BuildState,
    ) -> finstack_quant_core::Result<Decimal> {
        let mut funded = Decimal::ZERO;
        // Each post-issue event date is included in the sorted action grid.
        while let Some(event) = self.principal_events.get(*cursor) {
            debug_assert!(event.date >= d);
            if event.date != d {
                break;
            }
            state.apply_principal_event(event, self, Some(&mut funded))?;
            *cursor += 1;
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
                .with_principal(cash.checked_neg(), d)
                .build()?,
            );
            state.outstanding = Decimal::ZERO;
        }
        Ok(())
    }

    /// Process all stages for a single economic action date.
    fn process_date(
        &self,
        d: Date,
        coupon: Option<Coupon<'_>>,
        state: &mut BuildState,
        cursors: &mut PipelineCursors,
        active_rates: &[ProjectedPeriodRate],
    ) -> finstack_quant_core::Result<()> {
        let ccy = self.notional.initial.currency();
        let first_coupon_row = state.flows.len();
        let coupon = coupon
            .map(|coupon| emit_coupon(&coupon, ccy, state))
            .transpose()?;
        let coupon_rows = first_coupon_row..state.flows.len();

        let funded = if self.principal_events.is_empty() {
            Decimal::ZERO
        } else {
            self.process_principal_events(d, &mut cursors.principal, state)?
        };
        if !matches!(self.amort_setup.rule, PreparedAmortization::None) {
            let ctx = AmortizationContext {
                date: d,
                ccy,
                setup: &self.amort_setup,
                funded_today: funded,
                coupon: coupon.as_ref(),
                coupon_rows,
                active_rates,
            };
            emit_amortization_on(&ctx, &mut cursors.amort_boundary, state)?;
        }
        if !self.periodic_fees.is_empty() {
            emit_fees_on(
                d,
                &self.periodic_fees,
                &mut cursors.fees,
                state.outstanding,
                &state.outstanding_history,
                ccy,
                &mut state.flows,
            )?;
        }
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
            Some((_, last_value)) if *last_value == state.outstanding => {}
            _ => state.outstanding_history.push((d, state.outstanding)),
        }

        Ok(())
    }

    /// Every economic action date the build loop visits, sorted and deduplicated.
    pub(super) fn collect_all_dates(&self) -> finstack_quant_core::Result<Vec<Date>> {
        let estimated_periods = self.all_periods().count();
        let dated_amort = self.notional.amort.dated_amounts();
        let mut dates = Vec::with_capacity(
            2 + estimated_periods + dated_amort.len() + self.principal_events.len(),
        );
        dates.push(self.issue);
        for entry in self.all_periods() {
            dates.push(entry.period.accrual_end);
        }
        for &(date, _) in dated_amort {
            if date > self.issue && date <= self.redemption_effective_date {
                dates.push(date);
            }
        }
        for ev in &self.principal_events {
            if ev.date > self.issue {
                dates.push(ev.date);
            }
        }
        // Push redemption_effective_date last so single-leg schedules remain pre-sorted for driftsort O(N).
        dates.push(self.redemption_effective_date);
        dates.sort_unstable();
        dates.dedup();
        if dates.len() < 2 {
            return Err(InputError::TooFewPoints.into());
        }
        Ok(dates)
    }

    /// Market data of each coupon leg. Sizing and emission share its cutoff.
    fn index_sources<'a>(
        &self,
        market: Option<&'a MarketContext>,
        as_of: Option<Date>,
    ) -> Vec<IndexSource<'a>> {
        self.coupon_legs
            .iter()
            .map(|leg| IndexSource::new(leg, market, as_of))
            .collect()
    }

    /// Project every coupon rate and the fixings behind it.
    pub(crate) fn project_coupons(
        &self,
        curves: Option<&MarketContext>,
        as_of: Option<Date>,
    ) -> finstack_quant_core::Result<ProjectedCoupons> {
        project_coupons(&self.coupon_legs, &self.index_sources(curves, as_of))
    }

    /// Coupons of the level-payment window, whose boundaries are consecutive coupon ends.
    fn level_payment_rates<'a>(
        &self,
        projected: &'a [ProjectedPeriodRate],
    ) -> &'a [ProjectedPeriodRate] {
        let PreparedAmortization::LevelPayment { boundaries, .. } = &self.amort_setup.rule else {
            return &[];
        };
        let first = projected.partition_point(|coupon| coupon.accrual_end < boundaries[0]);
        &projected[first..first + boundaries.len()]
    }

    /// Project contractual cashflows using the same fixing policy as
    /// [`CashFlowBuilder::build`](super::CashFlowBuilder::build).
    ///
    /// # Arguments
    ///
    /// * `curves` - Scenario curves, histories and benchmark publication states.
    /// * `as_of` - Observation cutoff. Earlier publications require exact fixings,
    ///   and same-day fixings are used only after release. A market declaring its
    ///   fixings known through a later date
    ///   (`MarketContext::with_fixings_known_through`) moves the cutoff there.
    pub fn project_as_of(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.project(Some(curves), Some(as_of), None)
    }

    pub(super) fn project(
        &self,
        curves: Option<&MarketContext>,
        as_of: Option<Date>,
        projected: Option<ProjectedCoupons>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let accrual_start = self
            .all_periods()
            .map(|entry| entry.period.accrual_start)
            .min()
            .unwrap_or(self.issue);
        let principal_start = self
            .principal_events
            .partition_point(|ev| ev.date <= self.issue);
        let mut state = BuildState::at_issue(
            self,
            accrual_start,
            &self.principal_events[..principal_start],
        )?;
        // Fixed fees are emitted once, here. The final canonical sort places
        // them by date, so they need no entries in the date grid.
        for (fee_date, amount) in &self.fixed_fees {
            state.flows.push(
                CashFlowParams::new(*fee_date, None, *amount, CFKind::Fee, 0.0, None).build()?,
            );
        }

        let sources = self.index_sources(curves, as_of);
        let projected = match projected {
            Some(projected) => projected,
            None => project_coupons(&self.coupon_legs, &sources)?,
        };
        let contractual = match &self.contractual_legs {
            Some(legs) => {
                let sources: Vec<_> = legs
                    .iter()
                    .map(|leg| IndexSource::new(leg, curves, as_of))
                    .collect();
                Some(project_coupons(legs, &sources)?)
            }
            None => None,
        };
        let active_rates =
            self.level_payment_rates(&contractual.as_ref().unwrap_or(&projected).periods);
        let mut coupons = self
            .coupon_legs
            .iter()
            .zip(&sources)
            .flat_map(|(leg, source)| {
                let periods = leg.grid.periods.iter();
                periods.map(move |entry| (leg, source, entry))
            })
            .zip(&projected.periods)
            .map(|((leg, source, entry), projected)| Coupon {
                leg,
                source,
                entry,
                projected,
            })
            .peekable();

        let mut cursors = PipelineCursors {
            principal: principal_start,
            fees: smallvec![0; self.periodic_fees.len()],
            ..PipelineCursors::default()
        };

        self.process_issue_amortization(active_rates, &mut cursors.amort_boundary, &mut state)?;
        for &d in self.dates.iter().filter(|&&d| d > self.issue) {
            let coupon = coupons.next_if(|coupon| coupon.projected.accrual_end == d);
            self.process_date(d, coupon, &mut state, &mut cursors, active_rates)?;
        }

        let flows = state.flows;
        let (mut meta, out_day_count) = finalize_flows(
            &self.coupon_legs,
            self.issue,
            self.maturity,
            projected.fixings,
        );
        meta.overnight_coupons = state.overnight_coupons;
        debug!(flows = flows.len(), "cashflow schedule: project complete");
        CashFlowSchedule::from_flows(flows, self.notional.clone(), out_day_count, meta)
    }
}

/// Build the metadata and representative day count of a compiled schedule.
fn finalize_flows(
    legs: &[CouponLeg],
    issue_date: Date,
    maturity_date: Date,
    mut projected_fixings: Vec<ProjectedFixing>,
) -> (CashFlowMeta, DayCount) {
    crate::fixings::normalize_projected_fixings(&mut projected_fixings);

    let mut calendar_ids: Vec<String> = legs
        .iter()
        .map(|leg| leg.grid.schedule.calendar_id.to_string())
        .collect();
    calendar_ids.sort_unstable();
    calendar_ids.dedup();

    let meta = CashFlowMeta {
        untracked_principal: false,
        overnight_coupons: Vec::new(),
        projected_fixings,
        calendar_ids,
        commitment: None,
        issue_date: Some(issue_date),
        maturity: Some(maturity_date),
        representation: CashflowRepresentation::default(),
    };

    let out_day_count = legs
        .iter()
        .find(|leg| matches!(leg.rate, CouponRate::Fixed(_)))
        .or(legs.first())
        .map_or(DayCount::Act365F, |leg| leg.grid.schedule.day_count);
    (meta, out_day_count)
}
