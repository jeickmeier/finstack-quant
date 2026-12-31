//! `CashFlowBuilder` orchestration: validation, schedule compilation, and
//! emission into a [`CashFlowSchedule`].
//!
//! Fluent builder methods live in `coupon_api`.

use super::coupon_api::reserve;
use super::pipeline::CompiledCashFlowPlan;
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
    CouponSpec, FeeSchedules, ProgramWindow, build_fee_schedules, compute_coupon_schedules,
};
use super::date_generation::{CompiledPeriod, continue_grid};
use super::emission::{ProjectedCoupons, generated_principal};
use super::legs::CouponLeg;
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
    pub(super) coupon_calculations: Vec<super::CouponCalculation>,
    pub(super) overnight_coupons: Vec<super::OvernightCoupon>,
    pub(super) flows: Vec<CashFlow>,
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
        installment: Decimal,
        final_notional: Decimal,
    },
    StepRemaining(FxHashMap<Date, Money>),
    OriginalPercent {
        installment: Decimal,
    },
    FundedPercent {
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
    legs: &[CouponLeg],
    last_boundary: Date,
    count: usize,
) -> finstack_quant_core::Result<Option<LevelTail>> {
    if count == 0 {
        return Ok(None);
    }
    let last = legs.iter().find_map(|leg| {
        let mut periods = leg.grid.periods.iter();
        periods
            .find(|entry| entry.period.accrual_end == last_boundary)
            .map(|entry| (&leg.grid, entry))
    });
    let Some((grid, last)) = last else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LevelPayment has no coupon period ending on {last_boundary}"
        )));
    };
    let schedule = &grid.schedule;
    let (start, is_cut) = last.grid_resume(schedule);
    let dates = continue_grid(grid.anchor, start, schedule, count + usize::from(is_cut))?;
    let mut fractions = dates
        .windows(2)
        .map(|dates| regular_accrual(schedule, grid.calendar, dates[0], dates[1]))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    let full_last_period = is_cut.then(|| fractions.remove(0));
    Ok(Some(LevelTail {
        full_last_period,
        periods: fractions,
    }))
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

    let opening_date = b.opening_date.ok_or_else(|| InputError::NotFound {
        id: "opening date (call principal() first)".into(),
    })?;
    let amort = b.amortization.clone().ok_or_else(|| {
        finstack_quant_core::Error::Validation("amortization must be specified".into())
    })?;
    let notional = Notional::new(initial, opening_date, amort)?;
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

fn amortization_map<T>(count: usize) -> finstack_quant_core::Result<FxHashMap<Date, T>> {
    let mut map = FxHashMap::default();
    map.try_reserve(count).map_err(|error| {
        finstack_quant_core::Error::Validation(format!(
            "cannot reserve amortization dates: {error}"
        ))
    })?;
    Ok(map)
}

fn derive_amortization_setup(
    notional: &Notional,
    legs: &[CouponLeg],
) -> finstack_quant_core::Result<AmortizationSetup> {
    // Rate groups and fixed/float switches partition coupon windows, not amortization cadence.
    let mut payment_dates = amortization_map(coupon_periods(legs).count())?;
    for entry in coupon_periods(legs) {
        let period = &entry.period;
        if let Some(previous) = payment_dates.insert(period.accrual_end, period.payment_date)
            && previous != period.payment_date
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "conflicting payment dates for amortization boundary {}",
                period.accrual_end
            )));
        }
    }
    let rule = prepare_amortization_rule(notional, &payment_dates, legs)?;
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
    legs: &[CouponLeg],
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
        let mut boundaries = Vec::new();
        reserve(&mut boundaries, payment_dates.len())?;
        boundaries.extend(
            payment_dates
                .keys()
                .copied()
                .filter(|date| start.is_none_or(|s| *date > s) && end.is_none_or(|e| *date <= e)),
        );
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
            let mut targets = amortization_map(schedule.len())?;
            targets.extend(schedule.iter().copied());
            PreparedAmortization::StepRemaining(targets)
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
            let mut payments = amortization_map(items.len())?;
            payments.extend(items.iter().copied());
            PreparedAmortization::DatedInstallments(payments)
        }
        AmortizationSpec::CustomPrincipal { items } => {
            let mut dated = Vec::new();
            reserve(&mut dated, items.len())?;
            dated.extend(
                items
                    .iter()
                    .copied()
                    .filter(|(_, money)| !money.amount_decimal().is_zero()),
            );
            dated.sort_unstable_by_key(|(date, _)| *date);
            let mut totals = amortization_map(dated.len())?;
            for group in dated.chunk_by(|a, b| a.0 == b.0) {
                let total = Money::zero(notional.currency())
                    .checked_sum_exact(group.iter().map(|(_, amount)| *amount))?;
                totals.insert(group[0].0, total);
            }
            PreparedAmortization::DatedInstallments(totals)
        }
        AmortizationSpec::LinearTo { final_notional } => PreparedAmortization::LinearTo {
            installment: notional
                .initial
                .checked_sum_exact([final_notional.checked_neg()])?
                .checked_div(Decimal::from(payment_dates.len() as u64))?
                .amount_decimal(),
            final_notional: final_notional.amount_decimal(),
        },
        AmortizationSpec::PercentOfOriginalPerPeriod { fraction } => {
            PreparedAmortization::OriginalPercent {
                installment: notional.initial.checked_mul(*fraction)?.amount_decimal(),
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
            let tail = level_payment_tail(legs, boundaries[boundaries.len() - 1], tail_count)?;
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
            let mut dec_weights = Vec::new();
            reserve(&mut dec_weights, weights.len())?;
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
    /// Elect the term-loan funded-base profile for original-percentage repayments.
    ///
    /// This profile requires a zero opening balance. Each installment uses gross
    /// draws strictly before its accrual end.
    ///
    /// # Errors
    ///
    /// Rejects any other repayment rule or nonzero opening stock.
    pub fn with_funded_installments(mut self) -> finstack_quant_core::Result<Self> {
        if !self.notional.initial.amount_decimal().is_zero() {
            return Err(finstack_quant_core::Error::Validation(
                "funded installments require a zero opening balance and explicit draws".into(),
            ));
        }
        let AmortizationSpec::PercentOfOriginalPerPeriod { fraction } = &self.notional.amort else {
            return Err(finstack_quant_core::Error::Validation(
                "funded installments require an original percentage".into(),
            ));
        };
        self.amort_setup.rule = PreparedAmortization::FundedPercent {
            fraction: *fraction,
        };
        Ok(self)
    }

    /// Size an existing coupon grid without rebuilding it. The solver only
    /// supplies installments at coupon boundaries already in the action grid.
    pub(crate) fn project_installments(
        mut self,
        initial: Money,
        amort: AmortizationSpec,
        projected: ProjectedCoupons,
        market: Option<&finstack_quant_core::market_data::context::MarketContext>,
        as_of: Option<Date>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        validate_installment_dates(&amort, self.issue, self.redemption_effective_date)?;
        if amort
            .dated_amounts()
            .iter()
            .any(|(date, _)| !self.amort_setup.payment_dates.contains_key(date))
        {
            return Err(finstack_quant_core::Error::Validation(
                "sculpted installments must fall on coupon boundaries".into(),
            ));
        }
        self.notional = Notional::new(initial, self.notional.opening_date, amort)?;
        self.amort_setup.rule = prepare_amortization_rule(
            &self.notional,
            &self.amort_setup.payment_dates,
            &self.coupon_legs,
        )?;
        self.project(market, as_of, Some(projected))
    }
}

impl BuildState {
    /// Opening stock is the balance before any movement on the first date.
    pub(super) fn opening(plan: &CompiledCashFlowPlan) -> finstack_quant_core::Result<Self> {
        let mut flows = Vec::new();
        reserve(&mut flows, plan.row_capacity()?)?;
        let mut outstanding_history = Vec::new();
        reserve(&mut outstanding_history, plan.dates.len())?;
        let issue = plan.issue;
        let initial = plan.notional.initial;
        let mut state = Self {
            overnight_coupons: Vec::new(),
            coupon_calculations: Vec::new(),
            flows,
            outstanding_history,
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

        Ok(state)
    }

    /// The stock check includes the opening balance in the exact sum. No
    /// prefix or separately materialized net movement needs to fit Decimal.
    pub(super) fn apply_principal_batch(
        &mut self,
        events: &[PrincipalEventSpec],
        plan: &CompiledCashFlowPlan,
        funded_today: &mut Decimal,
    ) -> finstack_quant_core::Result<()> {
        let Some(first) = events.first() else {
            return Ok(());
        };
        let ccy = plan.notional.initial.currency();
        let closing = Money::from_decimal(self.outstanding, ccy)
            .checked_sum_exact(events.iter().map(|event| event.delta))?;
        if closing.amount_decimal() < Decimal::ZERO {
            return Err(finstack_quant_core::Error::Validation(format!(
                "net repayment on {} exceeds outstanding principal and would make outstanding balance negative ({closing})",
                first.date
            )));
        }
        for event in events {
            self.flows.push(event.flow()?);
        }
        self.outstanding = closing.amount_decimal();
        let rule = &plan.amort_setup.rule;
        if matches!(rule, PreparedAmortization::None) {
            return Ok(());
        }

        // Future installment credits are owner amounts. Group by instruction
        // before scaling so input order cannot select a different installment.
        let zero = Money::zero(ccy);
        let draws = events
            .iter()
            .filter(|event| {
                matches!(event.kind, CFKind::Notional | CFKind::RevolvingDraw)
                    && event.delta.amount_decimal() > Decimal::ZERO
            })
            .map(|event| event.delta);
        let installment_funding = matches!(
            rule,
            PreparedAmortization::FundedPercent { .. }
                | PreparedAmortization::WeightedSchedule { .. }
        );
        let funded =
            if installment_funding || matches!(rule, PreparedAmortization::LevelPayment { .. }) {
                zero.checked_sum_exact(draws)?.amount_decimal()
            } else {
                Decimal::ZERO
            };
        if !funded.is_zero() {
            if installment_funding {
                self.installment_base = Money::from_decimal(self.installment_base, ccy)
                    .checked_sum_exact([Money::from_decimal(funded, ccy)])?
                    .amount_decimal();
            }
            *funded_today = funded;
            if let Some(rt) = &mut self.level_payment_runtime {
                rt.needs_recalc = true;
            }
        }

        let prepayments = events.iter().filter(|event| {
            event.kind == CFKind::PrePayment && event.delta.amount_decimal() < Decimal::ZERO
        });
        let amount = |order| {
            zero.checked_sum_exact(
                prepayments
                    .clone()
                    .filter(|event| {
                        event
                            .application_order
                            .unwrap_or(plan.prepayment_application_order)
                            == order
                    })
                    .map(|event| event.delta.checked_neg()),
            )
        };
        let inverse = amount(PrepaymentApplicationOrder::InverseOrder)?;
        let forward = amount(PrepaymentApplicationOrder::ForwardOrder)?;
        let pro_rata = amount(PrepaymentApplicationOrder::ProRata)?;
        self.unapplied_prepaid = Money::from_decimal(self.unapplied_prepaid, ccy)
            .checked_sum_exact([inverse, forward, pro_rata])?
            .amount_decimal();
        self.inverse_prepaid = Money::from_decimal(self.inverse_prepaid, ccy)
            .checked_sum_exact([inverse])?
            .amount_decimal();
        self.prepayment_credit_pool = Money::from_decimal(self.prepayment_credit_pool, ccy)
            .checked_sum_exact([forward])?
            .amount_decimal();
        self.final_target = Money::from_decimal(self.final_target, ccy)
            .checked_sum_exact([inverse.checked_neg()])?
            .amount_decimal()
            .max(Decimal::ZERO);
        if !pro_rata.amount_decimal().is_zero() {
            let before = closing.checked_sum_exact([pro_rata])?.amount_decimal();
            let scale = self
                .outstanding
                .checked_div(before)
                .ok_or(InputError::ConversionOverflow)?;
            let scaled = |value: Decimal| {
                value
                    .checked_mul(scale)
                    .ok_or(InputError::ConversionOverflow)
            };
            self.pro_rata_scale = scaled(self.pro_rata_scale)?;
            self.installment_base = scaled(self.installment_base)?;
            self.final_target = generated_principal(scaled(self.final_target)?);
            *funded_today = generated_principal(scaled(*funded_today)?);
            if let Some(rt) = &mut self.level_payment_runtime {
                rt.current_pmt = scaled(rt.current_pmt)?;
            }
            reserve(&mut self.pro_rata_prepayments, 1)?;
            self.pro_rata_prepayments.push((first.date, scale));
        }
        self.end_prepayment_credits(rule);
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

/// Every coupon period, in date order.
pub(super) fn coupon_periods(legs: &[CouponLeg]) -> impl Iterator<Item = &CompiledPeriod> {
    legs.iter().flat_map(|leg| &leg.grid.periods)
}

/// Redemption follows the payment date of the coupon ending at maturity.
/// With no coupon leg, principal is paid on the raw maturity date.
fn compute_redemption_dates(
    maturity: Date,
    legs: &[CouponLeg],
) -> finstack_quant_core::Result<(Date, Date)> {
    if legs.is_empty() {
        return Ok((maturity, maturity));
    }
    let mut terminal = coupon_periods(legs)
        .map(|entry| &entry.period)
        .filter(|period| period.unadjusted_end == maturity);
    match (terminal.next(), terminal.next()) {
        (Some(period), None) => Ok((period.payment_date, period.accrual_end)),
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "expected exactly one coupon period ending at raw maturity {maturity}"
        ))),
    }
}

/// Builder for constructing cashflow schedules with validation.
///
/// Each setter validates its local terms before changing the builder. Supply
/// principal, exchange and amortization explicitly. The final build checks the
/// complete horizon, compiles every grid and projects the scheduled rows.
///
/// # Window boundaries
///
/// Coupon windows (`add_fixed_window`, `add_floating_window`,
/// `fixed_to_float`, `float_margin_steps`) and payment windows
/// (`add_payment_window`, `payment_splits_until`) all add their dates to one
/// set of horizon cut points. Coupon dates are then generated independently
/// between each pair of adjacent cut points with that piece's
/// `ScheduleParams`; one issue-anchored grid is not split. With the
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
/// `step_up_cf`, `floating_step_cf` and `coupon_type_steps` sample the resulting
/// grid. Each step applies from the first raw period starting on or after its
/// date. The steps themselves add no cuts.
#[derive(Debug, Clone, Default)]
pub struct CashFlowBuilder {
    pub(super) initial_principal: Option<Money>,
    pub(super) opening_date: Option<Date>,
    pub(super) amortization: Option<AmortizationSpec>,
    pub(super) issue: Option<Date>,
    pub(super) maturity: Option<Date>,
    /// Date on which the instrument ends before its maturity.
    pub(super) early_end: Option<Date>,
    pub(super) fees: Vec<FeeSpec>,
    pub(super) principal_events: Vec<PrincipalEventSpec>,
    pub(super) sweeps: Vec<(Date, Money, Option<PrepaymentApplicationOrder>)>,
    pub(super) coupon_program: Vec<(ProgramWindow, CouponSpec)>,
    pub(super) payment_program: Vec<(ProgramWindow, CouponType)>,
    pub(super) coupon_type_steps: Vec<(Date, CouponType)>,
    /// Whether to emit issue funding and maturity redemption notionals.
    pub(super) principal_exchange: Option<PrincipalExchange>,
    /// Policy controlling how unscheduled prepayments reduce future scheduled amortization.
    pub(super) prepayment_application_order: PrepaymentApplicationOrder,
}

/// One-line summary of what has been configured so far, for host `repr`s.
impl std::fmt::Display for CashFlowBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CashFlowBuilder(principal=")?;
        match self.initial_principal {
            Some(principal) => {
                write!(f, "{} {}", principal.amount_decimal(), principal.currency())?
            }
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
    /// Schedule a product's contractual prepayment sweep at par, after
    /// explicit movements and before scheduled installments on the same day.
    /// Multiple sweeps draw on the remaining balance in contractual priority.
    ///
    /// # Arguments
    ///
    /// * `date` - Economic and settlement date of the sweep.
    /// * `limit` - Nonnegative funds available in the principal currency.
    ///   The actual repayment cannot exceed the balance at the sweep.
    /// * `order` - Allocation of the repayment against future installments,
    ///   or `None` to use the builder's prepayment policy.
    pub fn add_prepayment_sweep(
        &mut self,
        date: Date,
        limit: Money,
        order: Option<PrepaymentApplicationOrder>,
    ) -> finstack_quant_core::Result<&mut Self> {
        if limit.amount_decimal() < Decimal::ZERO {
            return Err(finstack_quant_core::Error::Validation(
                "prepayment sweep limit must be nonnegative".into(),
            ));
        }
        reserve(&mut self.sweeps, 1)?;
        self.sweeps.push((date, limit, order));
        Ok(self)
    }

    /// Build the cashflow schedule.
    ///
    /// Floating rate coupons use observed fixings and forward rates:
    /// `coupon = outstanding * calculate_floating_rate(index, params) * year_fraction`,
    /// which by default is `(index + spread_bp * 1e-4) * gearing` within any
    /// floors and caps (see [`calculate_floating_rate`](crate::builder::calculate_floating_rate)).
    ///
    /// A fully observed coupon requires only its fixing series and `as_of`.
    /// An unpublished observation requires its associated projection curve.
    ///
    /// The builder compiles dates, coupon programs, fees, and principal events
    /// into a canonical ordered [`CashFlowSchedule`]. `market` and `as_of` are
    /// used only for floating-rate projection; fixed coupons and deterministic
    /// fees need neither.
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
    ///   `end` must be an actual boundary. Each installment divides the live
    ///   principal after PIK and explicit movements by the remaining boundary count.
    ///   Original-based installments use opening stock before those movements.
    ///
    /// # Errors
    ///
    /// Returns an error for missing instructions, invalid core input or
    /// schedule/coupon/fee/principal-event error, or a floating-rate projection
    /// failure. In particular, a floating coupon
    /// fails without `market` and `as_of`, or when a required curve or fixing is missing.
    /// Returns a validation error for a principal event after the effective
    /// terminal accrual boundary, even if it falls before raw maturity.
    /// Dated amortization is subject to the same effective terminal boundary;
    /// a `LinearBetween` start before issue or an end without a coupon accrual
    /// boundary is also rejected. With an [early end](Self::early_end) the
    /// amortization is still checked against the full term.
    ///
    /// # Arguments
    ///
    /// * `market` - Projection curves and exact-date historical fixings under
    ///   `FIXING:{index_id}` for floating coupons. Pass `None` when there are none.
    /// * `as_of` - Valuation date that separates observed fixings from
    ///   projections. Earlier releases require exact fixings. On this date the
    ///   benchmark must be marked released in the market to consume its fixing.
    ///   A market declaring its fixings known through a later date
    ///   ([`MarketContext::with_fixings_known_through`](finstack_quant_core::market_data::context::MarketContext::with_fixings_known_through))
    ///   moves this publication cutoff to that date. Pass `None` when there are
    ///   no floating coupons.
    pub fn build(
        &self,
        market: Option<&finstack_quant_core::market_data::context::MarketContext>,
        as_of: Option<Date>,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let plan = self.compile_plan()?;
        if as_of.is_none()
            && let Some(index) = plan.coupon_legs.iter().find_map(|leg| match &leg.rate {
                super::legs::CouponRate::Floating(terms) => Some(&terms.spec.index_id),
                super::legs::CouponRate::Fixed(_) => None,
            })
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "floating coupon on {index} needs a market and an as_of date"
            )));
        }
        plan.project(market, as_of, None)
    }

    /// Validate the terms and compile market-independent dates and events.
    ///
    /// The returned plan owns its terms. Later changes to this builder do
    /// not alter the plan or any projections made from it.
    pub fn compile_plan(&self) -> finstack_quant_core::Result<CompiledCashFlowPlan> {
        let (notional, issue, maturity) = validate_core_inputs(self)?;
        let principal_exchange = self.principal_exchange.ok_or_else(|| {
            finstack_quant_core::Error::Validation("principal_exchange must be specified".into())
        })?;

        let mut coupon_legs = compute_coupon_schedules(self, issue, maturity)?;
        let FeeSchedules {
            periodic_fees,
            fixed_fees,
        } = build_fee_schedules(issue, maturity, &self.fees)?;

        let mut principal_events = self.principal_events.clone();
        principal_events.sort_unstable_by_key(|ev| ev.date);
        let mut sweeps = self.sweeps.clone();
        sweeps.sort_by_key(|sweep| sweep.0);
        for event in &principal_events {
            event.validate()?;
        }
        let expected_currency = notional.initial.currency();
        for movement in principal_events
            .iter()
            .map(|e| e.delta)
            .chain(sweeps.iter().map(|s| s.1))
        {
            if movement.currency() != expected_currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: expected_currency,
                    actual: movement.currency(),
                });
            }
        }

        let (mut redemption_date, mut redemption_effective_date) =
            compute_redemption_dates(maturity, &coupon_legs)?;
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
        validate_installment_dates(&notional.amort, issue, redemption_effective_date)?;
        let amort_setup = derive_amortization_setup(&notional, &coupon_legs)?;
        if matches!(
            notional.amort,
            AmortizationSpec::LinearTo { .. }
                | AmortizationSpec::PercentOfOriginalPerPeriod { .. }
                | AmortizationSpec::PercentOfRemainingPerPeriod { .. }
        ) && amort_setup
            .payment_dates
            .keys()
            .any(|date| *date < issue || *date > redemption_effective_date)
        {
            return Err(finstack_quant_core::Error::Validation(
                "generated amortization boundary outside the economic term".into(),
            ));
        }

        let mut end = maturity;
        let mut contractual_legs = None;
        if let Some(early) = self.early_end.filter(|early| *early < maturity) {
            if early <= issue {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "early end {early} must be after the issue date {issue}"
                )));
            }
            end = early;
            if matches!(amort_setup.rule, PreparedAmortization::LevelPayment { .. }) {
                contractual_legs = Some(coupon_legs.clone());
            }
            for leg in &mut coupon_legs {
                leg.grid.end_early(end)?;
            }
            coupon_legs.retain(|leg| !leg.grid.periods.is_empty());
            (redemption_date, redemption_effective_date) =
                compute_redemption_dates(end, &coupon_legs)?;
        }

        let opening = notional.opening_date;
        if opening > issue
            || opening > redemption_effective_date
            || coupon_periods(&coupon_legs)
                .chain(periodic_fees.iter().flat_map(|fee| &fee.grid.periods))
                .any(|entry| entry.period.accrual_start < opening)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "opening date {opening} must cover issue, all accrual intervals and the terminal balance"
            )));
        }
        for date in principal_events
            .iter()
            .map(|ev| ev.date)
            .chain(sweeps.iter().map(|s| s.0))
        {
            if date < opening {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "principal event on {date} is before opening date {opening}"
                )));
            }
            if date > redemption_effective_date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "principal event on {date} is after the effective terminal accrual date {redemption_effective_date}"
                )));
            }
        }

        let mut plan = CompiledCashFlowPlan {
            notional,
            issue,
            maturity: end,
            contractual_maturity: maturity,
            coupon_legs,
            contractual_legs,
            periodic_fees,
            fixed_fees,
            principal_events,
            sweeps,
            dates: Vec::new(),
            amort_setup,
            redemption_date,
            redemption_effective_date,
            principal_exchange,
            prepayment_application_order: self.prepayment_application_order,
        };
        plan.dates = plan.collect_all_dates()?;
        debug!(
            dates = plan.dates.len(),
            %issue,
            maturity = %end,
            %redemption_date,
            "cashflow schedule: dates collected"
        );
        Ok(plan)
    }
}
