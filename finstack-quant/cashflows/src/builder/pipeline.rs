//! Internal date-by-date build pipeline and the compiled plan it runs.
//!
//! [`CompiledCashFlowPlan`] is produced by `CashFlowBuilder::compile_plan`
//! and projected here into a [`CashFlowSchedule`].

use super::coupon_api::reserve;
use super::date_generation::CompiledPeriod;
use super::emission::{
    AmortizationContext, Coupon, IndexSource, ProjectedCoupons, ProjectedPeriodRate,
    emit_amortization_on, emit_coupon, emit_fees_on, project_coupons,
};
use super::legs::{CouponLeg, PeriodicFee};
use super::orchestrator::{AmortizationSetup, BuildState, PreparedAmortization, coupon_periods};
use super::schedule::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening};
use super::specs::{PrepaymentApplicationOrder, PrincipalEventSpec};
use crate::builder::{Notional, PrincipalExchange};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use smallvec::{SmallVec, smallvec};
use tracing::debug;

#[derive(Default)]
struct PipelineCursors {
    principal: usize,
    sweep: usize,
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
    /// Final date of the original grid, even when early termination shortens the plan.
    pub(super) contractual_maturity: Date,
    /// Coupon legs in date order.
    pub(super) coupon_legs: Vec<CouponLeg>,
    /// Coupon legs of the full term, whose rates size the level payment of an
    /// instrument that ends early.
    pub(super) contractual_legs: Option<Vec<CouponLeg>>,
    pub(super) periodic_fees: Vec<PeriodicFee>,
    pub(super) fixed_fees: Vec<(Date, Money)>,
    pub(super) principal_events: Vec<PrincipalEventSpec>,
    pub(super) sweeps: Vec<(Date, Money, Option<PrepaymentApplicationOrder>)>,
    pub(super) dates: Vec<Date>,
    pub(super) amort_setup: AmortizationSetup,
    pub(super) redemption_date: Date,
    pub(super) redemption_effective_date: Date,
    pub(super) principal_exchange: PrincipalExchange,
    pub(super) prepayment_application_order: PrepaymentApplicationOrder,
}

impl CompiledCashFlowPlan {
    /// Apply a product's explicit publication adjustment to term resets.
    ///
    /// # Arguments
    ///
    /// * `convention` - Adjustment on the joint fixing and publication calendar
    ///   after the business-day lag. It leaves accrual and settlement dates unchanged.
    ///   Every coupon in this plan must be a simple term coupon.
    pub fn with_term_fixing_convention(
        mut self,
        convention: finstack_quant_core::dates::BusinessDayConvention,
    ) -> finstack_quant_core::Result<Self> {
        for leg in self
            .coupon_legs
            .iter_mut()
            .chain(self.contractual_legs.iter_mut().flatten())
        {
            match &mut leg.rate {
                super::legs::CouponRate::Floating(terms) if terms.overnight().is_none() => {
                    terms.fixing_convention = Some(convention);
                }
                _ => {
                    return Err(finstack_quant_core::Error::Validation(
                        "a term fixing convention requires simple term coupons".into(),
                    ));
                }
            }
        }
        Ok(self)
    }

    /// Attach a product-resolved grid of distinct term coupons that settle together.
    /// Each coupon takes one observation and retains the common payment period for quotation.
    ///
    /// # Arguments
    ///
    /// * `starts` - Strictly increasing actual earning starts from issue up to, excluding,
    ///   maturity. Every contractual payment period must begin on this grid.
    pub fn with_term_observation_starts(
        mut self,
        starts: Vec<Date>,
    ) -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::Error;
        if starts.first() != Some(&self.issue)
            || starts
                .last()
                .is_some_and(|last| *last >= self.contractual_maturity)
            || starts.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(Error::Validation(
                "term observations require an increasing grid from issue to before maturity".into(),
            ));
        }
        let starts: std::sync::Arc<[Date]> = starts.into();
        for leg in self
            .coupon_legs
            .iter_mut()
            .chain(self.contractual_legs.iter_mut().flatten())
        {
            let super::legs::CouponRate::Floating(terms) = &mut leg.rate else {
                return Err(Error::Validation(
                    "term observations require a floating coupon".into(),
                ));
            };
            if terms.overnight().is_some()
                || leg
                    .grid
                    .periods
                    .iter()
                    .any(|entry| starts.binary_search(&entry.period.accrual_start).is_err())
            {
                return Err(Error::Validation(
                    "term observation grid must partition every original term payment period"
                        .into(),
                ));
            }
            terms.observation_starts = std::sync::Arc::clone(&starts);
        }
        Ok(self)
    }

    /// Every coupon and periodic-fee period, in schedule order.
    fn all_periods(&self) -> impl Iterator<Item = &CompiledPeriod> {
        coupon_periods(&self.coupon_legs)
            .chain(self.periodic_fees.iter().flat_map(|fee| &fee.grid.periods))
    }

    /// Explicit movements have no intraday sequence. Product sweeps are
    /// separately sized from the remaining balance in contractual priority.
    fn process_principal_events(
        &self,
        d: Date,
        cursors: &mut PipelineCursors,
        state: &mut BuildState,
    ) -> finstack_quant_core::Result<Decimal> {
        let start = cursors.principal;
        while self
            .principal_events
            .get(cursors.principal)
            .is_some_and(|event| event.date == d)
        {
            cursors.principal += 1;
        }
        let mut funded = Decimal::ZERO;
        state.apply_principal_batch(
            &self.principal_events[start..cursors.principal],
            self,
            &mut funded,
        )?;
        while let Some(&(date, limit, order)) = self.sweeps.get(cursors.sweep) {
            if date != d {
                break;
            }
            cursors.sweep += 1;
            let amount = limit.amount_decimal().min(state.outstanding);
            if !amount.is_zero() {
                let cash = Money::from_decimal(amount, limit.currency());
                let event =
                    PrincipalEventSpec::new(d, d, cash.checked_neg(), cash, CFKind::PrePayment)?
                        .with_application_order(order)?;
                state.apply_principal_batch(&[event], self, &mut funded)?;
            }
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

        let funded = self.process_principal_events(d, cursors, state)?;
        if d >= self.issue
            && d <= self.redemption_effective_date
            && !matches!(self.amort_setup.rule, PreparedAmortization::None)
        {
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
                &state.outstanding_history,
                ccy,
                &mut state.flows,
            )?;
        }
        self.handle_maturity(d, state)?;

        state.outstanding_history.push((d, state.outstanding));
        Ok(())
    }

    /// The upper bound includes two rows per coupon, one per fee or
    /// scheduled principal date, two exchanges and all supplied instructions.
    pub(super) fn row_capacity(&self) -> finstack_quant_core::Result<usize> {
        let periods = self.all_periods().count();
        checked_size(&[
            periods,
            periods,
            self.dates.len(),
            self.principal_events.len(),
            self.sweeps.len(),
            self.fixed_fees.len(),
            2,
        ])
    }

    /// One entry for each distinct date, independent of coincident instructions.
    pub(super) fn collect_all_dates(&self) -> finstack_quant_core::Result<Vec<Date>> {
        let periods = self.all_periods().count();
        let events = self.principal_events.len();
        let dated_amort = self.notional.amort.dated_amounts();
        let mut dates = Vec::new();
        reserve(
            &mut dates,
            checked_size(&[
                5,
                periods,
                periods,
                periods,
                dated_amort.len(),
                events,
                events,
                self.sweeps.len(),
                self.fixed_fees.len(),
            ])?,
        )?;
        dates.extend([
            self.notional.opening_date,
            self.issue,
            self.maturity,
            self.redemption_date,
            self.redemption_effective_date,
        ]);
        for entry in self.all_periods() {
            dates.extend([
                entry.period.accrual_start,
                entry.period.accrual_end,
                entry.period.payment_date,
            ]);
        }
        dates.extend(
            dated_amort
                .iter()
                .map(|entry| entry.0)
                .filter(|date| *date <= self.redemption_effective_date),
        );
        dates.extend(self.fixed_fees.iter().map(|fee| fee.0));
        dates.extend(self.sweeps.iter().map(|sweep| sweep.0));
        for event in &self.principal_events {
            dates.extend([event.date, event.payment_date]);
        }
        dates.sort_unstable();
        dates.dedup();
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
            .map(|leg| IndexSource::new(leg, market, as_of, self.notional.initial.currency()))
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
    ) -> finstack_quant_core::Result<&'a [ProjectedPeriodRate]> {
        let PreparedAmortization::LevelPayment { boundaries, .. } = &self.amort_setup.rule else {
            return Ok(&[]);
        };
        let start = boundaries.first().ok_or(InputError::TooFewPoints)?;
        let first = projected.partition_point(|coupon| coupon.accrual_end < *start);
        projected[first..]
            .get(..boundaries.len())
            .filter(|rates| {
                rates
                    .iter()
                    .map(|rate| rate.accrual_end)
                    .eq(boundaries.iter().copied())
            })
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "level payment requires all contractual coupon rates".into(),
                )
            })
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
        let mut state = BuildState::opening(self)?;
        // Fixed fees have no economic effect and are emitted only once.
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
                    .map(|leg| {
                        IndexSource::new(leg, curves, as_of, self.notional.initial.currency())
                    })
                    .collect();
                Some(project_coupons(legs, &sources)?)
            }
            None => None,
        };
        let active_rates =
            self.level_payment_rates(&contractual.as_ref().unwrap_or(&projected).periods)?;
        if projected.periods.len() != coupon_periods(&self.coupon_legs).count() {
            return Err(finstack_quant_core::Error::Validation(
                "expected one projection per coupon period".into(),
            ));
        }
        let mut coupons = self
            .coupon_legs
            .iter()
            .flat_map(|leg| leg.grid.periods.iter().map(move |entry| (leg, entry)))
            .zip(&projected.periods)
            .map(|((leg, entry), projected)| Coupon {
                leg,
                entry,
                projected,
            })
            .peekable();

        let mut cursors = PipelineCursors {
            fees: smallvec![0; self.periodic_fees.len()],
            ..PipelineCursors::default()
        };

        for &d in self
            .dates
            .iter()
            .filter(|&&d| d >= self.notional.opening_date)
        {
            let coupon = coupons.next_if(|coupon| coupon.projected.accrual_end == d);
            self.process_date(d, coupon, &mut state, &mut cursors, active_rates)?;
        }

        if coupons.next().is_some()
            || cursors.principal != self.principal_events.len()
            || cursors.sweep != self.sweeps.len()
            || self
                .periodic_fees
                .iter()
                .zip(&cursors.fees)
                .any(|(fee, count)| fee.grid.periods.len() != *count)
        {
            return Err(finstack_quant_core::Error::Validation(
                "incomplete economic processing dates".into(),
            ));
        }
        let mut meta = finalize_flows(
            &self.coupon_legs,
            self.issue,
            self.maturity,
            projected.fixings,
        );
        meta.overnight_coupons = state.overnight_coupons;
        meta.coupon_calculations = state.coupon_calculations;
        let through_date = self
            .all_periods()
            .map(|entry| entry.period.accrual_end)
            .fold(self.redemption_effective_date.max(self.maturity), Date::max);
        let opening = Opening {
            opening_date: self.notional.opening_date,
            balance: self.notional.initial,
            through_date,
        };
        debug!(
            flows = state.flows.len(),
            "cashflow schedule: project complete"
        );
        CashFlowSchedule::from_flows(state.flows, Some(opening), meta)
    }
}

fn checked_size(counts: &[usize]) -> finstack_quant_core::Result<usize> {
    counts
        .iter()
        .try_fold(0usize, |sum, count| sum.checked_add(*count))
        .ok_or_else(|| InputError::ConversionOverflow.into())
}

/// Build the schedule metadata. The day count belongs to each accrual.
fn finalize_flows(
    legs: &[CouponLeg],
    issue_date: Date,
    maturity_date: Date,
    mut projected_fixings: Vec<ProjectedFixing>,
) -> CashFlowMeta {
    crate::fixings::normalize_projected_fixings(&mut projected_fixings);

    let mut calendar_ids: Vec<String> = legs
        .iter()
        .filter_map(|leg| leg.grid.schedule.get_calendar_id().map(ToString::to_string))
        .collect();
    calendar_ids.sort_unstable();
    calendar_ids.dedup();

    let representation = if projected_fixings.is_empty() {
        CashflowRepresentation::Contractual
    } else {
        CashflowRepresentation::Projected
    };
    CashFlowMeta {
        projected_fixings,
        calendar_ids,
        issue_date: Some(issue_date),
        maturity: Some(maturity_date),
        ..CashFlowMeta::new(representation)
    }
}
