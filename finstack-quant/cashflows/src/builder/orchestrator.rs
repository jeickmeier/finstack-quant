//! `CashFlowBuilder` orchestration: validation, schedule compilation, and
//! emission into a [`CashFlowSchedule`].
//!
//! Fluent builder methods live in `coupon_api`.

use super::pipeline::CompiledCashFlowPlan;
use super::schedule::CashFlowSchedule;
use super::specs::{LevelPaymentResetPolicy, PrepaymentApplicationOrder, PrincipalEventSpec};
use crate::builder::{AmortizationSpec, Notional, PrincipalExchange};
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use super::compiler::{
    CompiledSchedules, CouponProgramPiece, FeeSchedules, FixedSchedule, FloatSchedule,
    PaymentProgramPiece, build_fee_schedules, compute_coupon_schedules,
};
use super::date_generation::CompiledPeriod;
use super::specs::FeeSpec;
use tracing::debug;

/// Runtime state for [`PreparedAmortization::LevelPayment`].
#[derive(Debug, Clone, Copy)]
pub(super) struct LevelPaymentRuntime {
    /// Current periodic total debt service target (principal + cash interest).
    pub(super) current_pmt: Decimal,
    /// Effective annual rate at which `current_pmt` was last solved.
    pub(super) last_rate: f64,
    /// Whether the next active boundary must re-solve `current_pmt`
    /// (e.g., after a DDTL draw or a `ProRata` prepayment).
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
    /// Outstanding balance tracked as `Decimal` for accounting-grade precision.
    ///
    /// Using `Decimal` eliminates f64 accumulation drift that can exceed 1 bp
    /// relative error on very long-dated instruments with many small cashflows
    /// (e.g., 600+ period amortizers). Converted to f64 only at API boundaries
    /// when passing to emission functions that operate in f64 space.
    pub(super) outstanding: Decimal,
    /// Cumulative contractual principal funded so far (`initial` plus positive
    /// `CFKind::Notional` events), used by original-balance amortization rules
    /// so DDTL and plain loans share one canonical builder path.
    pub(super) cumulative_funded: Decimal,
    /// Whether any unscheduled `CFKind::PrePayment` reduction has occurred.
    pub(super) had_unscheduled_prepayment: bool,
    /// Cumulative unscheduled prepayment reductions (`-delta` on `CFKind::PrePayment`).
    pub(super) cumulative_prepaid: Decimal,
    /// Cumulative unscheduled prepayments applied in [`PrepaymentApplicationOrder::InverseOrder`].
    pub(super) inverse_prepaid: Decimal,
    /// Remaining credit pool for [`PrepaymentApplicationOrder::ForwardOrder`].
    pub(super) prepayment_credit_pool: Decimal,
    /// Cumulative multiplicative scale for [`PrepaymentApplicationOrder::ProRata`].
    pub(super) pro_rata_scale: Decimal,
    /// Lazily initialized runtime state for [`PreparedAmortization::LevelPayment`].
    pub(super) level_payment_runtime: Option<LevelPaymentRuntime>,
}

#[derive(Debug)]
pub(super) struct AmortizationSetup {
    pub(super) final_amortization_date: Option<Date>,
    pub(super) payment_dates: finstack_quant_core::FxHashMap<Date, Date>,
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
    StepRemaining(finstack_quant_core::FxHashMap<Date, Money>),
    OriginalPercent {
        fraction: Decimal,
    },
    RemainingPercent {
        fraction: Decimal,
    },
    LinearBetween {
        boundaries: Vec<Date>,
    },
    CustomPrincipal(finstack_quant_core::FxHashMap<Date, Money>),
    LevelPayment {
        boundaries: Vec<Date>,
        final_notional: Decimal,
        amortization_periods: Option<u32>,
        reset_policy: LevelPaymentResetPolicy,
    },
    WeightedSchedule {
        boundaries: Vec<Date>,
        normalized_weights: Vec<Decimal>,
        last_positive_idx: usize,
        final_notional: Decimal,
    },
}

/// Apply an event's cash leg and checked economic balance movement, returning
/// the effective principal delta actually applied (which may be smaller in
/// magnitude when `event.cap_to_outstanding` is set).
///
/// The caller enforces non-negativity once all events sharing a date are
/// applied so same-day draws and repayments net atomically.
pub(super) fn apply_principal_event(
    event: &PrincipalEventSpec,
    outstanding: &mut Decimal,
    flows: &mut Vec<CashFlow>,
) -> finstack_quant_core::Result<Decimal> {
    let raw_delta = event.delta.amount_decimal();
    let raw_cash = event.resolved_cash();
    let (eff_delta, eff_cash) = if event.cap_to_outstanding && raw_delta < Decimal::ZERO {
        let requested = -raw_delta;
        let capped = requested.min((*outstanding).max(Decimal::ZERO));
        if capped <= Decimal::ZERO {
            return Ok(Decimal::ZERO);
        }
        let cash_dec = if raw_cash.amount_decimal() == Decimal::ZERO {
            Decimal::ZERO
        } else {
            capped.min(raw_cash.amount_decimal())
        };
        (-capped, Money::from_decimal(cash_dec, raw_cash.currency()))
    } else {
        (raw_delta, raw_cash)
    };
    if eff_delta == Decimal::ZERO && eff_cash.amount_decimal() == Decimal::ZERO {
        return Ok(Decimal::ZERO);
    }
    let flow_amount = if matches!(event.kind, CFKind::Amortization | CFKind::PrePayment) {
        eff_cash.amount_decimal()
    } else {
        -eff_cash.amount_decimal()
    };
    flows.push(
        CashFlowParams::new(
            event.payment_date,
            None,
            Money::from_decimal(flow_amount, eff_cash.currency()),
            event.kind,
            0.0,
            None,
        )
        .with_principal_delta(Money::from_decimal(eff_delta, event.delta.currency()))
        .with_principal_date(event.date)
        .build()?,
    );
    *outstanding = outstanding.checked_add(eff_delta).ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "outstanding principal exceeds the supported decimal range".into(),
        )
    })?;
    Ok(eff_delta)
}

fn validate_core_inputs(
    b: &CashFlowBuilder,
) -> finstack_quant_core::Result<(Notional, Date, Date)> {
    let initial = b.initial_principal.ok_or_else(|| InputError::NotFound {
        id: "notional (call principal() first)".into(),
    })?;
    let notional = Notional {
        initial,
        amort: b.amortization.clone(),
    };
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

    let has_funding_events = b
        .principal_events
        .iter()
        .any(|ev| ev.kind == CFKind::Notional && ev.delta.amount() > 0.0);
    notional.validate_with_funding(has_funding_events)?;

    let out_of_range = notional
        .amort
        .dated_amounts()
        .iter()
        .find(|(date, _)| *date < issue || *date > maturity)
        .map(|(date, _)| *date);
    if let Some(date) = out_of_range {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Date {date} is outside the allowed range [{issue} to {maturity}]"
        )));
    }

    Ok((notional, issue, maturity))
}

fn derive_amortization_setup(
    notional: &Notional,
    fixed_schedules: &[FixedSchedule],
    float_schedules: &[FloatSchedule],
) -> finstack_quant_core::Result<AmortizationSetup> {
    // Rate groups and fixed/float switches partition coupon windows, not amortization cadence.
    let mut payment_dates = finstack_quant_core::FxHashMap::default();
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
        AmortizationSpec::CustomPrincipal { items } => {
            let mut map = finstack_quant_core::FxHashMap::<Date, Money>::default();
            for (date, money) in items.iter().filter(|(_, money)| money.amount() > 0.0) {
                let total = match map.get(date).copied() {
                    Some(existing) => existing.checked_add(*money)?,
                    None => *money,
                };
                map.insert(*date, total);
            }
            PreparedAmortization::CustomPrincipal(map)
        }
        AmortizationSpec::LinearTo { final_notional } => PreparedAmortization::LinearTo {
            total_boundaries: payment_dates.len(),
            final_notional: final_notional.amount_decimal(),
        },
        AmortizationSpec::PercentOfOriginalPerPeriod { pct } => {
            PreparedAmortization::OriginalPercent {
                fraction: f64_to_decimal(*pct)?.max(Decimal::ZERO),
            }
        }
        AmortizationSpec::PercentOfRemainingPerPeriod { pct } => {
            PreparedAmortization::RemainingPercent {
                fraction: f64_to_decimal(*pct)?.max(Decimal::ZERO),
            }
        }
        AmortizationSpec::LinearBetween { start, end } => {
            if !payment_dates.contains_key(end) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LinearBetween end {end} must be a coupon accrual boundary"
                )));
            }
            let mut boundaries: Vec<Date> = payment_dates
                .keys()
                .copied()
                .filter(|date| *date > *start && *date <= *end)
                .collect();
            boundaries.sort_unstable();
            if boundaries.is_empty() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LinearBetween window ({start}, {end}] contains no coupon accrual boundary"
                )));
            }
            PreparedAmortization::LinearBetween { boundaries }
        }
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
            PreparedAmortization::LevelPayment {
                boundaries,
                final_notional: final_notional
                    .as_ref()
                    .map(Money::amount_decimal)
                    .unwrap_or(Decimal::ZERO),
                amortization_periods: *amortization_periods,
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

    let final_amortization_date = payment_dates.keys().max().copied();

    Ok(AmortizationSetup {
        final_amortization_date,
        payment_dates,
        rule,
    })
}

pub(super) fn initialize_build_state(
    issue: Date,
    accrual_start: Date,
    notional: &Notional,
    estimated_dates: usize,
    principal_events: &[PrincipalEventSpec],
    principal_exchange: PrincipalExchange,
    default_prepayment_order: PrepaymentApplicationOrder,
) -> finstack_quant_core::Result<BuildState> {
    let estimated_flows = estimated_dates * 3;
    let mut flows: Vec<CashFlow> = Vec::with_capacity(estimated_flows);

    if principal_exchange == PrincipalExchange::InitialAndFinal && notional.initial.amount() != 0.0
    {
        // The opening notional already holds the funded principal, so the
        // funding cash carries an explicit zero delta (record
        // CORE-CONVENTIONS-015 #5).
        flows.push(
            CashFlowParams::new(
                issue,
                None,
                notional.initial.checked_neg(),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal_delta(Money::zero(notional.initial.currency()))
            .with_principal_date(issue)
            .build()?,
        );
    }

    let mut outstanding = notional.initial.amount_decimal();
    let mut cumulative_funded = notional.initial.amount_decimal();
    let mut had_unscheduled_prepayment = false;
    let mut cumulative_prepaid = Decimal::ZERO;
    let mut inverse_prepaid = Decimal::ZERO;
    let mut prepayment_credit_pool = Decimal::ZERO;
    let mut pro_rata_scale = Decimal::ONE;
    // Preserve the opening balance and every pre-issue movement over the
    // actual accrual interval.
    let history_start = principal_events
        .first()
        .map_or(accrual_start.min(issue), |event| {
            event.date.min(accrual_start).min(issue)
        });
    let mut outstanding_history = Vec::with_capacity(estimated_dates);
    outstanding_history.push((history_start, outstanding));

    let mut prev_date: Option<Date> = None;
    for ev in principal_events.iter().filter(|ev| ev.date <= issue) {
        if let Some(prev) = prev_date
            && ev.date != prev
            && outstanding < Decimal::ZERO
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "principal event on {prev} would make outstanding balance negative ({outstanding})"
            )));
        }
        if ev.delta.amount_decimal() != Decimal::ZERO
            || ev.resolved_cash().amount_decimal() != Decimal::ZERO
        {
            let bal_before = outstanding;
            let delta = apply_principal_event(ev, &mut outstanding, &mut flows)?;
            if ev.kind == CFKind::Notional && delta > Decimal::ZERO {
                cumulative_funded = cumulative_funded.checked_add(delta).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "cumulative funding exceeds the supported decimal range".into(),
                    )
                })?;
            } else if ev.kind == CFKind::PrePayment && delta < Decimal::ZERO {
                let prepay = -delta;
                had_unscheduled_prepayment = true;
                cumulative_prepaid = cumulative_prepaid.checked_add(prepay).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "cumulative prepayment exceeds the supported decimal range".into(),
                    )
                })?;
                match ev.application_order.unwrap_or(default_prepayment_order) {
                    PrepaymentApplicationOrder::InverseOrder => {
                        inverse_prepaid = inverse_prepaid.checked_add(prepay).ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "inverse prepayment total exceeds the supported decimal range"
                                    .into(),
                            )
                        })?;
                    }
                    PrepaymentApplicationOrder::ForwardOrder => {
                        prepayment_credit_pool =
                            prepayment_credit_pool.checked_add(prepay).ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "prepayment credit pool exceeds the supported decimal range"
                                        .into(),
                                )
                            })?;
                    }
                    PrepaymentApplicationOrder::ProRata => {
                        if bal_before > Decimal::ZERO {
                            pro_rata_scale *= (bal_before - prepay).max(Decimal::ZERO) / bal_before;
                        }
                    }
                }
            }
            match outstanding_history.last_mut() {
                Some((last_date, balance)) if *last_date == ev.date => *balance = outstanding,
                _ => outstanding_history.push((ev.date, outstanding)),
            }
        }
        prev_date = Some(ev.date);
    }
    if let Some(prev) = prev_date
        && outstanding < Decimal::ZERO
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "principal event on {prev} would make outstanding balance negative ({outstanding})"
        )));
    }

    if outstanding_history
        .last()
        .is_none_or(|(date, _)| *date < issue)
    {
        outstanding_history.push((issue, outstanding));
    }

    Ok(BuildState {
        overnight_coupons: Vec::new(),
        projected_fixings: Vec::new(),
        flows,
        outstanding_history,
        outstanding,
        cumulative_funded,
        had_unscheduled_prepayment,
        cumulative_prepaid,
        inverse_prepaid,
        prepayment_credit_pool,
        pro_rata_scale,
        level_payment_runtime: None,
    })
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
/// `step_up_cf` keeps one full-horizon grid instead: each step applies from
/// the first period starting on or after its date. Snap off-cycle dates onto
/// the accrual grid first when coupon dates must not move.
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
    /// - **Amortization cadence:** `LinearTo` / `PercentOfOriginalPerPeriod`
    ///   use all contractual coupon windows, including rate steps and fixed/float switches.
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
        self.compile_plan()?.project(curves, observation_date)
    }

    /// Compile the coupon schedule and project exact `(year_fraction, rate)` per period.
    pub(crate) fn project_period_rates(
        &self,
        curves: Option<&finstack_quant_core::market_data::context::MarketContext>,
        observation_date: Option<Date>,
    ) -> finstack_quant_core::Result<Vec<super::emission::ProjectedPeriodRate>> {
        self.compile_plan()?
            .project_period_rates(curves, observation_date)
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
        principal_events.sort_by_key(|ev| ev.date);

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
