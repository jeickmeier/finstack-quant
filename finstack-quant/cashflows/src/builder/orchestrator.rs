//! `CashFlowBuilder` orchestration: validation, schedule compilation, and
//! emission into a [`CashFlowSchedule`].
//!
//! Fluent builder methods live in `coupon_api`.

use super::pipeline::{CachedFloatProjections, CompiledCashFlowPlan};
use super::schedule::CashFlowSchedule;
use super::specs::{
    CouponType, FeeSpec, LevelPaymentResetPolicy, PrepaymentApplicationOrder, PrincipalEventSpec,
};
use crate::builder::{AmortizationSpec, Notional, PrincipalExchange};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::money::Money;
use finstack_quant_core::{FxHashMap, InputError};
use rust_decimal::Decimal;

use super::compiler::{
    CompiledSchedules, CouponProgramPiece, FeeSchedules, FixedSchedule, FloatSchedule,
    PaymentProgramPiece, build_fee_schedules, compute_coupon_schedules,
};
use super::date_generation::{CompiledPeriod, continue_grid};
use super::emission::generated_principal;
use super::periods::regular_accrual;
use tracing::debug;

/// Runtime state for [`PreparedAmortization::LevelPayment`].
#[derive(Debug, Clone, Copy)]
pub(super) struct LevelPaymentRuntime {
    /// Current periodic total debt service target (principal + cash interest).
    pub(super) current_pmt: Decimal,
    /// Effective annual rate at which `current_pmt` was last solved.
    pub(super) last_rate: f64,
    /// Whether the next active boundary must re-solve `current_pmt` after a draw.
    pub(super) needs_recalc: bool,
}

/// Internal state accumulated during schedule building.
#[derive(Debug)]
pub(super) struct BuildState {
    pub(super) overnight_coupons: Vec<super::OvernightCoupon>,
    pub(super) flows: Vec<CashFlow>,
    pub(super) projected_fixings: Vec<crate::fixings::ProjectedFixing>,
    /// Economic balances in ascending effective-date order for accrual scans.
    pub(super) outstanding_history: Vec<(Date, Decimal)>,
    /// Economic principal balance, in the instrument currency.
    pub(super) outstanding: Decimal,
    /// Funded principal that original-balance installments are sized on:
    /// `initial` plus every draw, each reduced by the `ProRata` prepayments made
    /// after it. A draw therefore starts its own installments at full size.
    pub(super) installment_base: Decimal,
    /// Unscheduled repayments still available to offset dated principal obligations.
    pub(super) unapplied_prepaid: Decimal,
    /// Cumulative unscheduled prepayments applied in [`PrepaymentApplicationOrder::InverseOrder`].
    pub(super) inverse_prepaid: Decimal,
    /// Remaining credit pool for [`PrepaymentApplicationOrder::ForwardOrder`].
    pub(super) prepayment_credit_pool: Decimal,
    /// Cumulative multiplicative scale for [`PrepaymentApplicationOrder::ProRata`],
    /// applied to supplied amounts, which no draw can be matched to.
    pub(super) pro_rata_scale: Decimal,
    /// Each `ProRata` prepayment's effective date and scale. A level payment
    /// scales the interest accrued before the prepayment with the installment.
    pub(super) pro_rata_prepayments: Vec<(Date, Decimal)>,
    /// Balloon still due after the last installment: the rule's
    /// `final_notional` less the prepayments credited to it.
    pub(super) final_target: Decimal,
    /// Lazily initialized runtime state for [`PreparedAmortization::LevelPayment`].
    pub(super) level_payment_runtime: Option<LevelPaymentRuntime>,
}

#[derive(Debug)]
pub(super) struct AmortizationSetup {
    pub(super) final_amortization_date: Option<Date>,
    pub(super) payment_dates: FxHashMap<Date, Date>,
    pub(super) rule: PreparedAmortization,
}

/// Exactly one prepared rule is active for a compiled instrument.
#[derive(Debug)]
pub(super) enum PreparedAmortization {
    None,
    LinearTo {
        total_boundaries: usize,
        final_notional: Decimal,
    },
    StepRemaining(FxHashMap<Date, Money>),
    OriginalPercent {
        fraction: Decimal,
    },
    RemainingPercent {
        fraction: Decimal,
    },
    LinearBetween {
        boundaries: Vec<Date>,
    },
    DatedInstallments(FxHashMap<Date, Money>),
    LevelPayment {
        boundaries: Vec<Date>,
        final_notional: Decimal,
        /// Periods that `amortization_periods` adds after the last boundary.
        tail: Option<LevelTail>,
        reset_policy: LevelPaymentResetPolicy,
    },
    WeightedSchedule {
        boundaries: Vec<Date>,
        normalized_weights: Vec<Decimal>,
        last_positive_idx: usize,
        final_notional: Decimal,
    },
}

impl PreparedAmortization {
    /// Contractual balloon left after the last installment, before prepayments.
    fn final_notional(&self) -> Decimal {
        match self {
            Self::LinearTo { final_notional, .. }
            | Self::LevelPayment { final_notional, .. }
            | Self::WeightedSchedule { final_notional, .. } => *final_notional,
            _ => Decimal::ZERO,
        }
    }

    /// Whether installments divide the live balance, so that prepayment credits
    /// belong to the balance that was prepaid and end with it.
    pub(super) fn uses_live_balance(&self) -> bool {
        matches!(
            self,
            Self::RemainingPercent { .. } | Self::LinearBetween { .. } | Self::LevelPayment { .. }
        )
    }
}

/// Accrual of the amortization periods that a loan maturing early never reaches.
#[derive(Debug)]
pub(super) struct LevelTail {
    /// Full accrual of the last coupon period when maturity cuts it short.
    pub(super) full_last_period: Option<f64>,
    /// Accrual of each period after it.
    pub(super) periods: Vec<f64>,
}

/// Continue a coupon leg's regular grid past the period ending at `last_boundary`.
fn level_payment_tail(
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
    last_boundary: Date,
    count: usize,
) -> finstack_quant_core::Result<Option<LevelTail>> {
    if count == 0 {
        return Ok(None);
    }
    let legs = fixed_schedules
        .iter()
        .map(|leg| {
            (
                &leg.spec.schedule,
                leg.calendar,
                leg.grid_anchor,
                &leg.periods,
            )
        })
        .chain(float_schedules.iter().map(|leg| {
            (
                &leg.spec.schedule,
                leg.calendar,
                leg.grid_anchor,
                &leg.periods,
            )
        }));
    for (schedule, calendar, grid_anchor, periods) in legs {
        let Some(last) = periods
            .iter()
            .find(|entry| entry.period.accrual_end == last_boundary)
        else {
            continue;
        };
        let (start, is_cut) = last.grid_resume(schedule);
        let dates = continue_grid(grid_anchor, start, schedule, count + usize::from(is_cut))?;
        let mut fractions = dates
            .windows(2)
            .map(|dates| regular_accrual(schedule, calendar, dates[0], dates[1]))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let full_last_period = is_cut.then(|| fractions.remove(0));
        return Ok(Some(LevelTail {
            full_last_period,
            periods: fractions,
        }));
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "LevelPayment has no coupon period ending on {last_boundary}"
    )))
}

fn validate_core_inputs(
    b: &CashFlowBuilder,
) -> finstack_quant_core::Result<(Notional, Date, Date)> {
    let initial = b.initial_principal.ok_or_else(|| InputError::NotFound {
        id: "notional (call principal() first)".into(),
    })?;
    let issue = b.issue.ok_or_else(|| InputError::NotFound {
        id: "issue date (call principal() first)".into(),
    })?;
    let maturity = b.maturity.ok_or_else(|| InputError::NotFound {
        id: "maturity date (call principal() first)".into(),
    })?;

    if issue >= maturity {
        return Err(finstack_quant_core::Error::Validation(format!(
            "issue date {} must be strictly before maturity date {}",
            issue, maturity
        )));
    }

    let notional = Notional::new(initial, b.amortization.clone())?;

    validate_installment_dates(&notional.amort, issue, maturity)?;
    Ok((notional, issue, maturity))
}

fn validate_installment_dates(
    amort: &AmortizationSpec,
    issue: Date,
    maturity: Date,
) -> finstack_quant_core::Result<()> {
    let out_of_range = amort
        .dated_amounts()
        .iter()
        .find(|(date, _)| *date < issue || *date > maturity)
        .map(|(date, _)| *date);
    if let Some(date) = out_of_range {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Date {date} is outside the allowed range [{issue} to {maturity}]"
        )));
    }

    Ok(())
}

fn derive_amortization_setup(
    notional: &Notional,
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
) -> finstack_quant_core::Result<AmortizationSetup> {
    // Rate groups and fixed/float switches partition coupon windows, not amortization cadence.
    let mut payment_dates = FxHashMap::default();
    for period in coupon_periods(fixed_schedules, float_schedules).map(|entry| &entry.period) {
        if let Some(previous) = payment_dates.insert(period.accrual_end, period.payment_date)
            && previous != period.payment_date
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ambiguous amortization payment dates for accrual boundary {}",
                period.accrual_end
            )));
        }
    }
    let rule =
        prepare_amortization_rule(notional, &payment_dates, fixed_schedules, float_schedules)?;
    let final_amortization_date = payment_dates.keys().max().copied();

    Ok(AmortizationSetup {
        final_amortization_date,
        payment_dates,
        rule,
    })
}

fn prepare_amortization_rule(
    notional: &Notional,
    payment_dates: &FxHashMap<Date, Date>,
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
) -> finstack_quant_core::Result<PreparedAmortization> {
    if payment_dates.is_empty()
        && matches!(
            notional.amort,
            AmortizationSpec::LinearTo { .. }
                | AmortizationSpec::PercentOfOriginalPerPeriod { .. }
                | AmortizationSpec::PercentOfRemainingPerPeriod { .. }
                | AmortizationSpec::LinearBetween { .. }
                | AmortizationSpec::LevelPayment { .. }
                | AmortizationSpec::WeightedSchedule { .. }
        )
    {
        return Err(finstack_quant_core::Error::Validation("schedule-based amortization needs at least one accrual boundary, but the schedule produced none".to_string()));
    }

    let collect_window_boundaries = |rule_name: &str,
                                     start: Option<Date>,
                                     end: Option<Date>|
     -> finstack_quant_core::Result<Vec<Date>> {
        if let Some(end_date) = end
            && !payment_dates.contains_key(&end_date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{rule_name} end {end_date} must be a coupon accrual boundary"
            )));
        }
        let mut boundaries: Vec<Date> = payment_dates
            .keys()
            .copied()
            .filter(|date| start.is_none_or(|s| *date > s) && end.is_none_or(|e| *date <= e))
            .collect();
        boundaries.sort_unstable();
        if boundaries.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{rule_name} window contains no coupon accrual boundary"
            )));
        }
        Ok(boundaries)
    };

    let rule = match &notional.amort {
        AmortizationSpec::None => PreparedAmortization::None,
        AmortizationSpec::StepRemaining { schedule } => {
            PreparedAmortization::StepRemaining(schedule.iter().copied().collect())
        }
        AmortizationSpec::Sculpted { items } => {
            if let Some((date, _)) = items
                .iter()
                .find(|(date, _)| !payment_dates.contains_key(date))
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Sculpted installment on {date} must fall on a coupon accrual boundary"
                )));
            }
            PreparedAmortization::DatedInstallments(items.iter().copied().collect())
        }
        AmortizationSpec::CustomPrincipal { items } => {
            let mut map =
                FxHashMap::<Date, Money>::with_capacity_and_hasher(items.len(), Default::default());
            for (date, money) in items
                .iter()
                .filter(|(_, money)| money.amount_decimal() > Decimal::ZERO)
            {
                let total = match map.get(date).copied() {
                    Some(existing) => existing.checked_add(*money)?,
                    None => *money,
                };
                map.insert(*date, total);
            }
            PreparedAmortization::DatedInstallments(map)
        }
        AmortizationSpec::LinearTo { final_notional } => PreparedAmortization::LinearTo {
            total_boundaries: payment_dates.len(),
            final_notional: final_notional.amount_decimal(),
        },
        AmortizationSpec::PercentOfOriginalPerPeriod { fraction } => {
            PreparedAmortization::OriginalPercent {
                fraction: *fraction,
            }
        }
        AmortizationSpec::PercentOfRemainingPerPeriod { fraction } => {
            PreparedAmortization::RemainingPercent {
                fraction: *fraction,
            }
        }
        AmortizationSpec::LinearBetween { start, end } => PreparedAmortization::LinearBetween {
            boundaries: collect_window_boundaries("LinearBetween", Some(*start), Some(*end))?,
        },
        AmortizationSpec::LevelPayment {
            start,
            end,
            final_notional,
            amortization_periods,
            reset_policy,
        } => {
            let boundaries = collect_window_boundaries("LevelPayment", *start, *end)?;
            if let Some(periods) = amortization_periods
                && (*periods as usize) < boundaries.len()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LevelPayment amortization_periods ({periods}) must be at least the number \
                     of active coupon boundaries ({})",
                    boundaries.len()
                )));
            }
            let tail_count = amortization_periods
                .map_or(0, |periods| periods as usize)
                .saturating_sub(boundaries.len());
            let tail = level_payment_tail(
                fixed_schedules,
                float_schedules,
                boundaries[boundaries.len() - 1],
                tail_count,
            )?;
            PreparedAmortization::LevelPayment {
                boundaries,
                final_notional: final_notional
                    .as_ref()
                    .map(Money::amount_decimal)
                    .unwrap_or(Decimal::ZERO),
                tail,
                reset_policy: *reset_policy,
            }
        }
        AmortizationSpec::WeightedSchedule {
            start,
            end,
            weights,
            final_notional,
        } => {
            let boundaries = collect_window_boundaries("WeightedSchedule", *start, *end)?;
            if weights.len() != boundaries.len() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "WeightedSchedule weight count ({}) must match active coupon boundary count ({})",
                    weights.len(),
                    boundaries.len()
                )));
            }
            let mut dec_weights = Vec::with_capacity(weights.len());
            let mut weight_sum = Decimal::ZERO;
            let mut last_positive_idx = 0;
            for (idx, &w) in weights.iter().enumerate() {
                let d = f64_to_decimal(w)?;
                if d > Decimal::ZERO {
                    last_positive_idx = idx;
                }
                weight_sum = weight_sum.checked_add(d).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "WeightedSchedule weights exceed Decimal range".into(),
                    )
                })?;
                dec_weights.push(d);
            }
            if weight_sum <= Decimal::ZERO {
                return Err(finstack_quant_core::Error::Validation(
                    "WeightedSchedule weights must have a strictly positive sum".into(),
                ));
            }
            let normalized_weights = dec_weights.into_iter().map(|w| w / weight_sum).collect();
            PreparedAmortization::WeightedSchedule {
                boundaries,
                normalized_weights,
                last_positive_idx,
                final_notional: final_notional
                    .as_ref()
                    .map(Money::amount_decimal)
                    .unwrap_or(Decimal::ZERO),
            }
        }
    };

    Ok(rule)
}

impl CompiledCashFlowPlan {
    /// Size an existing coupon grid without rebuilding it. The solver only
    /// supplies installments at coupon boundaries already in the action grid.
    pub(crate) fn project_installments(
        mut self,
        initial: Money,
        amort: AmortizationSpec,
        projections: CachedFloatProjections,
        market: Option<&finstack_quant_core::market_data::context::MarketContext>,
        as_of: Option<Date>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        validate_installment_dates(&amort, self.issue, self.maturity)?;
        if amort
            .dated_amounts()
            .iter()
            .any(|(date, _)| !self.amort_setup.payment_dates.contains_key(date))
        {
            return Err(finstack_quant_core::Error::Validation(
                "sculpted installments must fall on coupon boundaries".into(),
            ));
        }
        self.notional = Notional::new(initial, amort)?;
        self.amort_setup.rule = prepare_amortization_rule(
            &self.notional,
            &self.amort_setup.payment_dates,
            &self.fixed_schedules,
            &self.float_schedules,
        )?;
        self.project(market, as_of, Some(projections))
    }
}

fn add_principal(
    total: &mut Decimal,
    delta: Decimal,
    label: &str,
) -> finstack_quant_core::Result<()> {
    *total = total.checked_add(delta).ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "{label} exceeds the supported decimal range"
        ))
    })?;
    Ok(())
}

impl BuildState {
    /// Seed accrual history with the initial balance and all events through issue.
    pub(super) fn at_issue(
        plan: &CompiledCashFlowPlan,
        accrual_start: Date,
        opening_events: &[PrincipalEventSpec],
    ) -> finstack_quant_core::Result<Self> {
        let issue = plan.issue;
        let initial = plan.notional.initial;
        let mut state = Self {
            overnight_coupons: Vec::new(),
            projected_fixings: Vec::new(),
            flows: Vec::with_capacity(plan.dates.len() * 3),
            outstanding_history: Vec::with_capacity(plan.dates.len()),
            outstanding: initial.amount_decimal(),
            installment_base: initial.amount_decimal(),
            unapplied_prepaid: Decimal::ZERO,
            inverse_prepaid: Decimal::ZERO,
            prepayment_credit_pool: Decimal::ZERO,
            pro_rata_scale: Decimal::ONE,
            pro_rata_prepayments: Vec::new(),
            final_target: plan.amort_setup.rule.final_notional(),
            level_payment_runtime: None,
        };

        if plan.principal_exchange == PrincipalExchange::InitialAndFinal
            && !state.outstanding.is_zero()
        {
            // The opening balance already includes this funding.
            state.flows.push(
                CashFlowParams::new(
                    issue,
                    None,
                    initial.checked_neg(),
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(Money::zero(initial.currency()), issue)
                .build()?,
            );
        }

        let history_start = opening_events
            .first()
            .map_or(issue, |event| event.date)
            .min(accrual_start);
        state
            .outstanding_history
            .push((history_start, state.outstanding));
        for events in opening_events.chunk_by(|a, b| a.date == b.date) {
            let date = events[0].date;
            for event in events {
                state.apply_principal_event(event, plan, None)?;
            }
            match state.outstanding_history.last_mut() {
                Some((last_date, balance)) if *last_date == date => *balance = state.outstanding,
                _ => state.outstanding_history.push((date, state.outstanding)),
            }
            // Same-day draws and repayments net before the balance is checked.
            if state.outstanding < Decimal::ZERO {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "principal event on {date} would make outstanding balance negative ({})",
                    state.outstanding
                )));
            }
        }
        if state
            .outstanding_history
            .last()
            .is_none_or(|(date, _)| *date < issue)
        {
            state.outstanding_history.push((issue, state.outstanding));
        }
        Ok(state)
    }

    /// Apply cash and economic principal on their respective dates. Only draws after
    /// issue count towards the same-day funding reserve for scheduled amortization.
    pub(super) fn apply_principal_event(
        &mut self,
        event: &PrincipalEventSpec,
        plan: &CompiledCashFlowPlan,
        funded_today: Option<&mut Decimal>,
    ) -> finstack_quant_core::Result<()> {
        let opening = self.outstanding;
        let (delta, cash) = event.settlement(opening);
        if delta.is_zero() && cash.amount_decimal().is_zero() {
            return Ok(());
        }
        self.flows.push(
            CashFlowParams::new(event.payment_date, None, cash, event.kind, 0.0, None)
                .with_principal(
                    Money::from_decimal(delta, event.delta.currency()),
                    event.date,
                )
                .build()?,
        );
        add_principal(&mut self.outstanding, delta, "outstanding principal")?;

        if matches!(event.kind, CFKind::Notional | CFKind::RevolvingDraw) && delta > Decimal::ZERO {
            if let Some(funded) = funded_today {
                add_principal(funded, delta, "funding")?;
            }
            add_principal(&mut self.installment_base, delta, "cumulative funding")?;
            if let Some(rt) = &mut self.level_payment_runtime {
                rt.needs_recalc = true;
            }
        } else if event.kind == CFKind::PrePayment && delta < Decimal::ZERO {
            let prepay = -delta;
            add_principal(&mut self.unapplied_prepaid, prepay, "cumulative prepayment")?;
            match event
                .application_order
                .unwrap_or(plan.prepayment_application_order)
            {
                PrepaymentApplicationOrder::InverseOrder => {
                    add_principal(
                        &mut self.inverse_prepaid,
                        prepay,
                        "inverse prepayment total",
                    )?;
                    self.final_target = (self.final_target - prepay).max(Decimal::ZERO);
                }
                PrepaymentApplicationOrder::ForwardOrder => {
                    add_principal(
                        &mut self.prepayment_credit_pool,
                        prepay,
                        "prepayment credit pool",
                    )?;
                }
                PrepaymentApplicationOrder::ProRata => {
                    if opening > Decimal::ZERO {
                        let scale = self.outstanding.max(Decimal::ZERO) / opening;
                        self.pro_rata_scale *= scale;
                        self.installment_base *= scale;
                        self.final_target = generated_principal(self.final_target * scale);
                        if let Some(funded) = funded_today {
                            *funded = generated_principal(*funded * scale);
                        }
                        if let Some(rt) = &mut self.level_payment_runtime {
                            rt.current_pmt *= scale;
                        }
                        self.pro_rata_prepayments.push((event.date, scale));
                    }
                }
            }
            self.end_prepayment_credits(&plan.amort_setup.rule);
        }
        Ok(())
    }

    /// A repaid balance has no installments left to reduce, so its prepayment
    /// credits must not reach the installments of a later draw.
    pub(super) fn end_prepayment_credits(&mut self, rule: &PreparedAmortization) {
        if self.outstanding.is_zero() && rule.uses_live_balance() {
            self.inverse_prepaid = Decimal::ZERO;
            self.prepayment_credit_pool = Decimal::ZERO;
            self.final_target = Decimal::ZERO;
        }
    }
}

/// Every fixed and floating coupon period, in schedule order.
pub(super) fn coupon_periods<'a>(
    fixed: &'a [FixedSchedule],
    float: &'a [FloatSchedule],
) -> impl Iterator<Item = &'a CompiledPeriod> {
    fixed
        .iter()
        .flat_map(|s| &s.periods)
        .chain(float.iter().flat_map(|s| &s.periods))
}

/// Redemption follows the payment date of the coupon ending at maturity.
/// With no coupon leg, principal is paid on the raw maturity date.
fn compute_redemption_dates(
    maturity: Date,
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
) -> (Date, Date) {
    coupon_periods(fixed_schedules, float_schedules)
        .map(|entry| &entry.period)
        .filter(|period| period.unadjusted_end == maturity)
        .map(|period| (period.payment_date, period.accrual_end))
        .reduce(|previous, dates| (previous.0.max(dates.0), previous.1.max(dates.1)))
        .unwrap_or((maturity, maturity))
}

/// Builder for constructing cashflow schedules with validation.
///
/// Fluent methods live in `coupon_api`; build orchestration lives in this
/// module.
///
/// # Window boundaries
///
/// Coupon windows (`add_fixed_window`, `add_floating_window`,
/// `fixed_to_float`, `float_margin_steps`) and payment windows
/// (`add_payment_window`, `payment_split_program`) all add their dates to one
/// set of horizon cut points. Coupon dates are then generated independently
/// between each pair of adjacent cut points with that piece's
/// `ScheduleParams`; one issue-anchored grid is not split. With the default
/// `ShortFront` stub a piece's regular dates roll back from its end, so an
/// off-cycle boundary moves every earlier coupon date of that piece onto the
/// boundary's roll and puts the stub at the piece's start. With
/// `StubKind::None` a boundary that does not leave whole periods is rejected.
/// At a shared boundary the two windows must produce the same actual accrual
/// date after their individual adjustments. Their payment dates may differ.
/// Snapping a window date onto the coupon grid does not keep the other dates in
/// place: the piece before it still takes its roll day from that date, which is
/// the 30th rather than the 31st after June, for example.
///
/// `step_up_cf`, `floating_step_cf` and `coupon_type_steps` keep one full-horizon
/// grid instead: each step applies from the first period starting on or after its
/// date. Use them when coupon dates must not move.
#[derive(Debug, Clone, Default)]
pub struct CashFlowBuilder {
    pub(super) initial_principal: Option<Money>,
    pub(super) amortization: AmortizationSpec,
    pub(super) issue: Option<Date>,
    pub(super) maturity: Option<Date>,
    pub(super) fees: Vec<FeeSpec>,
    pub(super) principal_events: Vec<PrincipalEventSpec>,
    pub(super) coupon_program: Vec<CouponProgramPiece>,
    pub(super) term_reset_starts: Option<std::sync::Arc<[Date]>>,
    pub(super) payment_program: Vec<PaymentProgramPiece>,
    pub(super) coupon_type_steps: Vec<(Date, CouponType)>,
    /// Whether to emit issue funding and maturity redemption notionals.
    pub(super) principal_exchange: PrincipalExchange,
    /// Policy controlling how unscheduled prepayments reduce future scheduled amortization.
    pub(super) prepayment_application_order: PrepaymentApplicationOrder,
    pub(super) pending_error: Option<finstack_quant_core::Error>,
}

/// One-line summary of what has been configured so far, for host `repr`s.
impl std::fmt::Display for CashFlowBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CashFlowBuilder(principal=")?;
        match self.initial_principal {
            Some(principal) => write!(f, "{} {}", principal.amount(), principal.currency())?,
            None => f.write_str("None")?,
        }
        f.write_str(", horizon=")?;
        match (self.issue, self.maturity) {
            (Some(issue), Some(maturity)) => write!(f, "'{issue}'..'{maturity}'")?,
            _ => f.write_str("None")?,
        }
        write!(
            f,
            ", coupon_legs={}, fees={}, principal_events={})",
            self.coupon_program.len(),
            self.fees.len(),
            self.principal_events.len()
        )
    }
}

impl CashFlowBuilder {
    /// Supply the economic starts of term-index components resolved by the instrument.
    ///
    /// Each component fixes once and settles on its parent coupon's payment or
    /// capitalization date. Principal installments keep the parent payment grid.
    ///
    /// # Arguments
    ///
    /// * `starts` - Strictly increasing contractual starts including the first
    ///   accrual start of every term coupon. The compiler rejects a missing
    ///   parent start or a date outside the instrument horizon.
    pub fn term_reset_starts(&mut self, starts: Vec<Date>) -> &mut Self {
        self.term_reset_starts = Some(starts.into());
        self
    }

    /// Build the cashflow schedule with optional market curves for floating rate projection.
    ///
    /// When curves are provided, floating rate coupons use forward rates:
    /// `coupon = outstanding * calculate_floating_rate(index, params) * year_fraction`,
    /// which by default is `(index + spread_bp * 1e-4) * gearing` within any
    /// floors and caps (see [`calculate_floating_rate`](crate::builder::calculate_floating_rate)).
    ///
    /// Without `as_of`, each forward curve's base date is the observation
    /// cutoff: resets before it need exact fixings under `FIXING:{index_id}`.
    /// Use [`build_as_of`](Self::build_as_of) to set the cutoff explicitly.
    ///
    /// A fully observed coupon requires only its fixing series and valuation cutoff.
    /// An unpublished observation requires its associated projection curve.
    ///
    /// The builder compiles dates, coupon programs, fees, and principal events
    /// into a canonical ordered [`CashFlowSchedule`]. `curves` is used only for
    /// floating-rate projection; fixed coupons and deterministic fees do not
    /// require a market context.
    ///
    /// # Conventions
    ///
    /// - **Interest base:** coupons accrue on each constant-balance interval;
    ///   principal events change interest from their economic effective date,
    ///   independently of adjusted cash payment dates.
    /// - **Redemption conventions:** business-day adjustment and payment lag
    ///   follow the coupon window ending at maturity. Principal events must
    ///   occur on or before its effective terminal accrual boundary; when
    ///   accrual dates are adjusted with Preceding, this can precede raw maturity.
    /// - **Amortization cadence:** `LinearTo` and both per-period percentage
    ///   rules use all contractual coupon windows, including rate steps and
    ///   fixed/float switches. An exact fraction of `0.05` repays 5% of the
    ///   applicable principal at each distinct coupon accrual boundary.
    ///   `LinearBetween` uses economic coupon accrual boundaries in `(start, end]`;
    ///   `end` must be an actual boundary. Its equal installment is fixed from the
    ///   outstanding balance after all movements effective on `start`, including PIK.
    ///   PIK and explicit principal events apply before scheduled amortization.
    /// - **Reporting day count:** the schedule's representative day count is
    ///   taken from the first fixed coupon leg, else the first floating leg;
    ///   schedules with no coupon leg default to Act/365F.
    ///
    /// # Errors
    ///
    /// Returns any deferred builder-configuration error, invalid core input or
    /// schedule/coupon/fee/principal-event error, or a floating-rate projection
    /// failure. In particular, a floating coupon
    /// fails when its required market data is unavailable.
    /// Returns a validation error for a principal event after the effective
    /// terminal accrual boundary, even if it falls before raw maturity.
    /// Dated amortization is subject to the same effective terminal boundary;
    /// a `LinearBetween` start before issue or an end without a coupon accrual
    /// boundary is also rejected.
    ///
    /// # Arguments
    ///
    /// * `curves` - Optional market context used to project floating legs.
    ///   Pass `None` for fixed-only schedules.
    pub fn build(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.build_with_cutoff(curves, None)
    }

    /// Build cashflows using the valuation date to distinguish historical fixings
    /// from projections, independently of the forward curves' base dates.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context supplying projection curves and exact-date
    ///   historical fixings under `FIXING:{index_id}`. Required floating
    ///   inputs must be present for every observation.
    /// * `as_of` - Valuation date for publication qualification. Earlier releases
    ///   require exact fixings. On this date the benchmark must be marked released
    ///   in the market to consume its fixing. A market declaring its fixings
    ///   known through a later date
    ///   ([`MarketContext::with_fixings_known_through`](finstack_quant_core::market_data::context::MarketContext::with_fixings_known_through))
    ///   moves this publication cutoff to that date.
    pub fn build_as_of(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.build_with_cutoff(Some(curves), Some(as_of))
    }

    /// Build with an optional publication cutoff; the plan's projection moves
    /// it to the market's fixings-known-through date when that is later.
    pub(crate) fn build_with_cutoff(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
        observation_date: Option<Date>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.compile_plan()?.project(curves, observation_date, None)
    }

    /// Validate the terms and compile market-independent dates and events.
    ///
    /// The returned plan owns its terms. Later changes to this builder do
    /// not alter the plan or any projections made from it.
    pub fn compile_plan(&self) -> finstack_quant_core::Result<CompiledCashFlowPlan> {
        if let Some(err) = &self.pending_error {
            return Err(err.clone());
        }
        let (notional, issue, maturity) = validate_core_inputs(self)?;

        let CompiledSchedules {
            fixed_schedules,
            float_schedules,
        } = compute_coupon_schedules(self, issue, maturity)?;
        let FeeSchedules {
            periodic_fees,
            fixed_fees,
        } = build_fee_schedules(issue, maturity, &self.fees)?;

        let mut principal_events = self.principal_events.clone();
        // Reserve uncapped changes first. The stable sort preserves the caller's
        // priority among competing sweeps of the same available balance.
        principal_events.sort_by_key(|ev| (ev.date, ev.is_capped_repayment()));

        let expected_currency = notional.initial.currency();
        if let Some(ev) = principal_events
            .iter()
            .find(|ev| ev.delta.currency() != expected_currency)
        {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: expected_currency,
                actual: ev.delta.currency(),
            });
        }

        if let Some(ev) = principal_events.iter().find(|ev| ev.date > maturity) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Date {} is outside the allowed range [{issue} to {maturity}]",
                ev.date
            )));
        }

        let (redemption_date, redemption_effective_date) =
            compute_redemption_dates(maturity, &fixed_schedules, &float_schedules);
        let (win_start, win_end) = notional.amort.window_bounds();
        if let Some(start) = win_start
            && start < issue
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Date {start} is outside the allowed range [{issue} to {redemption_effective_date}]"
            )));
        }
        let late_amortization = if let Some(end) = win_end {
            (end > redemption_effective_date).then_some(end)
        } else {
            notional
                .amort
                .dated_amounts()
                .iter()
                .find(|(date, _)| *date > redemption_effective_date)
                .map(|(date, _)| *date)
        };
        if let Some(date) = late_amortization {
            return Err(finstack_quant_core::Error::Validation(format!(
                "amortization on {date} is after the effective terminal accrual date \
                 {redemption_effective_date}; amortization must occur before or on the \
                 final economic balance boundary"
            )));
        }
        if let Some(event) = principal_events
            .iter()
            .find(|event| event.date > redemption_effective_date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "principal event on {} is after the effective terminal accrual date {}; \
                 principal events must occur before or on the final economic balance boundary",
                event.date, redemption_effective_date
            )));
        }
        let amort_setup = derive_amortization_setup(&notional, &fixed_schedules, &float_schedules)?;

        let mut plan = CompiledCashFlowPlan {
            notional,
            issue,
            maturity,
            fixed_schedules,
            float_schedules,
            periodic_fees,
            fixed_fees,
            principal_events,
            dates: Vec::new(),
            amort_setup,
            redemption_date,
            redemption_effective_date,
            principal_exchange: self.principal_exchange,
            prepayment_application_order: self.prepayment_application_order,
        };
        plan.dates = plan.collect_all_dates()?;
        debug!(
            dates = plan.dates.len(),
            %issue,
            %maturity,
            %redemption_date,
            "cashflow schedule: dates collected"
        );
        Ok(plan)
    }
}
