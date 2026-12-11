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
use super::specs::{LevelPaymentResetPolicy, PrepaymentApplicationOrder, PrincipalEventSpec};
use crate::builder::{Notional, PrincipalExchange};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::{FIXING_PREFIX, fixing_series_id};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::{FxHashMap, InputError};
use rust_decimal::Decimal;
use std::sync::Arc;
use tracing::debug;

pub(in crate::builder) type ResolvedFloatPair<'a> =
    (Option<Arc<ForwardCurve>>, Option<&'a ScalarTimeSeries>);

/// Monotonic cursor across a slice of chronologically ordered coupon schedules.
#[derive(Debug, Default, Clone, Copy)]
pub(in crate::builder) struct ScheduleCursor {
    pub(in crate::builder) schedule_idx: usize,
    pub(in crate::builder) period_idx: usize,
}

/// Per-date context passed into fixed and floating coupon emission.
#[derive(Debug, Clone, Copy)]
pub(in crate::builder) struct CouponEmitCtx {
    pub(in crate::builder) date: Date,
    pub(in crate::builder) ccy: Currency,
    pub(in crate::builder) track_neg_amort: bool,
}

/// Pre-projected single-component rate data cached during `LevelPayment` setup
/// so `emit_float_coupons_on` reuses Pass-1 results without re-projecting.
#[derive(Debug, Clone, Copy)]
pub(in crate::builder) struct CachedFloatComponent {
    pub(in crate::builder) reset_date: Date,
    pub(in crate::builder) is_overnight: bool,
    pub(in crate::builder) component_fraction: f64,
    /// `(constrained_index_rate, projected_index_rate)` for the full component `[start, end)`.
    pub(in crate::builder) single_segment_rates: (f64, f64),
}

/// Flat-slice reference for one pre-projected floating coupon period.
#[derive(Debug, Clone, Copy)]
pub(in crate::builder) struct CachedFloatPeriod {
    pub(in crate::builder) parent_year_fraction: f64,
    pub(in crate::builder) comp_start: usize,
    pub(in crate::builder) comp_len: usize,
}

/// Flat arena of Pass-1 floating projections indexed by `(schedule_idx, period_idx)`.
#[derive(Debug, Default)]
pub(in crate::builder) struct CachedFloatProjections {
    pub(in crate::builder) schedule_period_bases: Vec<usize>,
    pub(in crate::builder) periods: Vec<CachedFloatPeriod>,
    pub(in crate::builder) components: Vec<CachedFloatComponent>,
}

impl CachedFloatProjections {
    #[inline]
    pub(in crate::builder) fn period_and_components(
        &self,
        sched_idx: usize,
        period_idx: usize,
    ) -> Option<(f64, &[CachedFloatComponent])> {
        let base = *self.schedule_period_bases.get(sched_idx)?;
        let period = self.periods.get(base + period_idx)?;
        let comps = self
            .components
            .get(period.comp_start..period.comp_start + period.comp_len)?;
        Some((period.parent_year_fraction, comps))
    }
}

struct PipelineCursors {
    fixed: ScheduleCursor,
    float: ScheduleCursor,
    principal: usize,
    amort_boundary: usize,
    fee_inline: [usize; 4],
    fee_overflow: Vec<usize>,
    fee_len: usize,
}

impl PipelineCursors {
    fn new(principal_start: usize, fee_count: usize) -> Self {
        let fee_overflow = if fee_count > 4 {
            vec![0; fee_count]
        } else {
            Vec::new()
        };
        Self {
            fixed: ScheduleCursor::default(),
            float: ScheduleCursor::default(),
            principal: principal_start,
            amort_boundary: 0,
            fee_inline: [0; 4],
            fee_overflow,
            fee_len: fee_count,
        }
    }

    #[inline]
    fn fee_cursors_mut(&mut self) -> &mut [usize] {
        if self.fee_len <= 4 {
            &mut self.fee_inline[..self.fee_len]
        } else {
            self.fee_overflow.as_mut_slice()
        }
    }
}

enum FloatInputs<'a> {
    Empty,
    Single([ResolvedFloatPair<'a>; 1]),
    Multi {
        entries: Vec<ResolvedFloatPair<'a>>,
        schedule_to_entry: Vec<usize>,
    },
}

impl<'a> FloatInputs<'a> {
    #[inline]
    fn as_slices(&self) -> (&[ResolvedFloatPair<'a>], &[usize]) {
        match self {
            Self::Empty => (&[], &[]),
            Self::Single(one) => (one.as_slice(), &[]),
            Self::Multi {
                entries,
                schedule_to_entry,
            } => (entries.as_slice(), schedule_to_entry.as_slice()),
        }
    }
}

fn lookup_fixing_series<'a>(
    ctx: &'a MarketContext,
    index_id: &str,
) -> Option<&'a ScalarTimeSeries> {
    let prefix = FIXING_PREFIX.as_bytes();
    let total = prefix.len() + index_id.len();
    if total <= 128 {
        let mut buf = [0u8; 128];
        buf[..prefix.len()].copy_from_slice(prefix);
        buf[prefix.len()..total].copy_from_slice(index_id.as_bytes());
        if let Ok(key) = std::str::from_utf8(&buf[..total]) {
            return ctx.get_series(key).ok();
        }
    }
    ctx.get_series(fixing_series_id(index_id)).ok()
}

fn align_level_payment_rates(
    boundaries: &[Date],
    projected_rates: &[ProjectedPeriodRate],
) -> finstack_quant_core::Result<Vec<ProjectedPeriodRate>> {
    let mut active_rates = Vec::with_capacity(boundaries.len());
    let mut j = 0;
    for &b in boundaries {
        while j < projected_rates.len() && projected_rates[j].accrual_end < b {
            j += 1;
        }
        if let Some(&rate) = projected_rates.get(j).filter(|p| p.accrual_end == b) {
            active_rates.push(rate);
        } else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LevelPayment missing projected coupon period for boundary {b}"
            )));
        }
    }
    Ok(active_rates)
}

/// Immutable contractual periods, principal events and payment dates.
///
/// Compile once with [`CashFlowBuilder::compile_plan`](super::CashFlowBuilder::compile_plan)
/// and project fresh amounts for each market and observation date.
pub struct CompiledCashFlowPlan {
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
    fn process_issue_amortization(
        &self,
        active_rates: &[ProjectedPeriodRate],
        boundary_cursor: &mut usize,
        state: &mut BuildState,
    ) -> finstack_quant_core::Result<()> {
        if matches!(self.amort_setup.rule, PreparedAmortization::None) {
            return Ok(());
        }
        let empty_summary = PeriodCouponSummary::default();
        let ctx = AmortizationContext {
            date: self.issue,
            ccy: self.notional.initial.currency(),
            setup: &self.amort_setup,
            funded_today: Decimal::ZERO,
            coupon_summary: &empty_summary,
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
        while *cursor < self.principal_events.len() && self.principal_events[*cursor].date < d {
            *cursor += 1;
        }
        while let Some(ev) = self.principal_events.get(*cursor) {
            if ev.date != d {
                break;
            }
            *cursor += 1;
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

    /// Process all stages for a single economic action date.
    fn process_date(
        &self,
        d: Date,
        state: &mut BuildState,
        cursors: &mut PipelineCursors,
        market: ResolvedFloatMarket<'_>,
        active_rates: &[ProjectedPeriodRate],
    ) -> finstack_quant_core::Result<()> {
        let ccy = self.notional.initial.currency();
        let has_fixed = !self.fixed_schedules.is_empty();
        let has_float = !self.float_schedules.is_empty();
        let track_neg_amort = matches!(
            self.amort_setup.rule,
            PreparedAmortization::LevelPayment {
                reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
                ..
            }
        );
        let coupon_summary = if has_fixed || has_float {
            let mut stock = Money::from_decimal(state.outstanding, ccy);
            let emit_ctx = CouponEmitCtx {
                date: d,
                ccy,
                track_neg_amort,
            };
            let summary = match (has_fixed, has_float) {
                (true, false) => emit_fixed_coupons_on(
                    emit_ctx,
                    &self.fixed_schedules,
                    &mut cursors.fixed,
                    &mut stock,
                    state,
                )?,
                (false, true) => emit_float_coupons_on(
                    emit_ctx,
                    &self.float_schedules,
                    &mut cursors.float,
                    market,
                    &mut stock,
                    state,
                )?,
                (true, true) => {
                    let mut combined = emit_fixed_coupons_on(
                        emit_ctx,
                        &self.fixed_schedules,
                        &mut cursors.fixed,
                        &mut stock,
                        state,
                    )?;
                    combined.merge(emit_float_coupons_on(
                        emit_ctx,
                        &self.float_schedules,
                        &mut cursors.float,
                        market,
                        &mut stock,
                        state,
                    )?)?;
                    combined
                }
                (false, false) => PeriodCouponSummary::default(),
            };
            state.outstanding = stock.amount_decimal();
            summary
        } else {
            PeriodCouponSummary::default()
        };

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
                coupon_summary: &coupon_summary,
                active_rates,
            };
            emit_amortization_on(&ctx, &mut cursors.amort_boundary, state)?;
        }
        if !self.periodic_fees.is_empty() {
            emit_fees_on(
                d,
                &self.periodic_fees,
                cursors.fee_cursors_mut(),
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
        let estimated_periods: usize = self
            .fixed_schedules
            .iter()
            .map(|s| s.periods.len())
            .chain(self.float_schedules.iter().map(|s| s.periods.len()))
            .chain(self.periodic_fees.iter().map(|s| s.periods.len()))
            .sum();
        let dated_amort = self.notional.amort.dated_amounts();
        let mut dates = Vec::with_capacity(
            2 + estimated_periods + dated_amort.len() + self.principal_events.len(),
        );
        dates.push(self.issue);
        for entry in self.all_periods() {
            dates.push(entry.period.accrual_end);
        }
        for &(date, _) in dated_amort {
            if date > self.issue {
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

    fn floating_market_inputs<'a>(&self, market: Option<&'a MarketContext>) -> FloatInputs<'a> {
        let Some(first_schedule) = self.float_schedules.first() else {
            return FloatInputs::Empty;
        };
        let Some(ctx) = market else {
            return FloatInputs::Single([(None, None)]);
        };
        let first_spec = &first_schedule.spec.rate_spec;
        let first_curve_id = first_spec.forward_curve_id.as_str();
        let first_index_id = first_spec.index_id.as_str();
        let first_pair = (
            ctx.get_forward(first_curve_id).ok(),
            lookup_fixing_series(ctx, first_index_id),
        );
        let all_same = self.float_schedules[1..].iter().all(|s| {
            s.spec.rate_spec.forward_curve_id.as_str() == first_curve_id
                && s.spec.rate_spec.index_id.as_str() == first_index_id
        });
        if all_same {
            return FloatInputs::Single([first_pair]);
        }

        let mut entries = Vec::with_capacity(self.float_schedules.len().min(8));
        let mut schedule_to_entry = Vec::with_capacity(self.float_schedules.len());
        let mut seen: FxHashMap<(&str, &str), usize> = FxHashMap::default();
        entries.push(first_pair);
        seen.insert((first_curve_id, first_index_id), 0);
        schedule_to_entry.push(0);

        for schedule in &self.float_schedules[1..] {
            let spec = &schedule.spec.rate_spec;
            let key = (spec.forward_curve_id.as_str(), spec.index_id.as_str());
            if let Some(&idx) = seen.get(&key) {
                schedule_to_entry.push(idx);
            } else {
                let idx = entries.len();
                entries.push((
                    ctx.get_forward(key.0).ok(),
                    lookup_fixing_series(ctx, key.1),
                ));
                seen.insert(key, idx);
                schedule_to_entry.push(idx);
            }
        }
        FloatInputs::Multi {
            entries,
            schedule_to_entry,
        }
    }

    /// Project exact `(year_fraction, rate)` for every coupon period of this compiled plan.
    pub(super) fn project_period_rates(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
        observation_date: Option<Date>,
    ) -> finstack_quant_core::Result<Vec<ProjectedPeriodRate>> {
        let float_inputs = self.floating_market_inputs(curves);
        let (entries, schedule_to_entry) = float_inputs.as_slices();
        let market_view = ResolvedFloatMarket {
            snapshot: curves,
            observation_date,
            entries,
            schedule_to_entry,
            cached_projections: None,
        };
        project_coupon_period_rates(&self.fixed_schedules, &self.float_schedules, market_view)
    }

    /// Project contractual cashflows using the same fixing policy as
    /// [`CashFlowBuilder::build_as_of`](super::CashFlowBuilder::build_as_of).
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
        self.project(Some(curves), Some(as_of))
    }

    pub(super) fn project(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
        observation_date: Option<Date>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        // A market declaring its fixings known through a later date moves the
        // publication cutoff there (period-cash replay at the horizon).
        let observation_date = observation_date.map(|as_of| {
            curves
                .and_then(|market| market.get_fixings_known_through())
                .map_or(as_of, |known| known.max(as_of))
        });
        let accrual_start = self
            .fixed_schedules
            .iter()
            .filter_map(|s| s.periods.first())
            .chain(
                self.float_schedules
                    .iter()
                    .filter_map(|s| s.periods.first()),
            )
            .chain(self.periodic_fees.iter().filter_map(|s| s.periods.first()))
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

        let float_inputs = self.floating_market_inputs(curves);
        let (entries, schedule_to_entry) = float_inputs.as_slices();
        let base_market = ResolvedFloatMarket {
            snapshot: curves,
            observation_date,
            entries,
            schedule_to_entry,
            cached_projections: None,
        };
        let (active_rates, cached_float) =
            if let PreparedAmortization::LevelPayment { boundaries, .. } = &self.amort_setup.rule {
                let (projected_rates, cached) = base_market.project_rates_with_cache(
                    &self.fixed_schedules,
                    &self.float_schedules,
                    &mut state.projected_fixings,
                )?;
                let aligned = align_level_payment_rates(boundaries, &projected_rates)?;
                (aligned, cached)
            } else {
                (Vec::new(), None)
            };
        let market_view = ResolvedFloatMarket {
            cached_projections: cached_float.as_ref(),
            ..base_market
        };

        let principal_start = self
            .principal_events
            .partition_point(|ev| ev.date <= self.issue);
        let mut cursors = PipelineCursors::new(principal_start, self.periodic_fees.len());

        self.process_issue_amortization(&active_rates, &mut cursors.amort_boundary, &mut state)?;
        for &d in self.dates.iter().filter(|&&d| d > self.issue) {
            self.process_date(d, &mut state, &mut cursors, market_view, &active_rates)?;
        }

        let flows = state.flows;
        let (mut meta, out_day_count) = finalize_flows(
            &self.fixed_schedules,
            &self.float_schedules,
            self.issue,
            self.maturity,
            state.projected_fixings,
        );
        meta.overnight_coupons = state.overnight_coupons;
        debug!(flows = flows.len(), "cashflow schedule: project complete");
        CashFlowSchedule::from_flows(flows, self.notional.clone(), out_day_count, meta)
    }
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

    let mut cal_strs: Vec<&str> = Vec::with_capacity(fixed.len() + floating.len());
    for schedule in fixed {
        cal_strs.push(schedule.spec.schedule.calendar_id.as_ref());
    }
    for schedule in floating {
        cal_strs.push(schedule.spec.schedule.calendar_id.as_ref());
    }
    if cal_strs.len() > 1 {
        cal_strs.sort_unstable();
        cal_strs.dedup();
    }
    let cals: Vec<String> = cal_strs.into_iter().map(str::to_owned).collect();

    let meta = CashFlowMeta {
        untracked_principal: false,
        overnight_coupons: Vec::new(),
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
