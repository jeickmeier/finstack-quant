//! Cashflow schedule compiler: transforms high-level programs into concrete schedules.
//!
//! This module takes the cashflow builder inputs (fixed/floating coupon specs,
//! optional coupon/payment programs, fees, and notional behavior) and produces
//! deterministic, validated schedules that downstream cashflow generation uses.
//!
//! Responsibilities:
//! - Partition the `[issue, maturity]` horizon into windows using coupon/payment
//!   program boundaries.
//! - For each window, derive an **independent** date schedule according to
//!   frequency, stub, BDC, calendar, and day‑count conventions. Coupon and
//!   payment program boundaries both cut the horizon. A front stub rolls each
//!   piece back from its end, so an off-cycle cut moves the earlier coupon
//!   dates of that piece; a back stub rolls forward from its start. A
//!   mid-horizon conversion does not continue the pre-switch roll.
//! - Materialize per‑window coupon specs (fixed or floating) and selected
//!   payment split (Cash | PIK | Split) with precise coverage semantics.
//! - Compile fee specifications into periodic and fixed fee schedules.
//! - Retain ordered accrual and payment periods with their stub metadata.
//!   The orchestrator collects these boundaries, principal events and the
//!   lagged redemption date into the complete build-date grid.
//!
//! Determinism and validation follow the project invariants: windows must be
//! within `[issue, maturity]`. Coupon pieces must not overlap at all. Payment
//! pieces may nest (the innermost wins) but must not partially overlap. Every
//! produced schedule must contain at least two dates.

use finstack_quant_core::InputError;
use finstack_quant_core::dates::{Date, StubKind};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use std::cmp::Reverse;

use super::ScheduleParamsInput;
use super::coupon_api::reserve;
use super::date_generation::{CompiledPeriod, generate_compiled_periods};
use super::legs::{AccrualGrid, CouponLeg, CouponRate, FloatingTerms, PeriodicFee};
use super::periods::BuildPeriodsParams;
use super::specs::{
    CouponType, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingRateSpec,
    ScheduleParams,
};
use finstack_quant_core::dates::GridMode;
use finstack_quant_core::dates::calendar_by_id_strict;

#[derive(Debug, Clone, Copy)]
pub(super) enum WindowBound {
    Issue,
    Date(Date),
    Maturity,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ProgramWindow {
    pub(super) start: WindowBound,
    pub(super) end: WindowBound,
}

impl ProgramWindow {
    pub(super) fn explicit(start: Date, end: Date) -> finstack_quant_core::Result<Self> {
        if start >= end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "explicit window [{start}, {end}) must have positive length"
            )));
        }
        Ok(Self {
            start: WindowBound::Date(start),
            end: WindowBound::Date(end),
        })
    }

    pub(super) fn full_horizon() -> Self {
        Self {
            start: WindowBound::Issue,
            end: WindowBound::Maturity,
        }
    }

    fn resolve(self, issue: Date, maturity: Date) -> DateWindow {
        let resolve_bound = |bound| match bound {
            WindowBound::Issue => issue,
            WindowBound::Date(date) => date,
            WindowBound::Maturity => maturity,
        };
        DateWindow::new(resolve_bound(self.start), resolve_bound(self.end))
    }

    /// Resolve a program window, dropping the empty edge pieces that dated
    /// programs produce: a tail `[maturity, Maturity)` or a head
    /// `[Issue, issue)` (a step dated on maturity or on issue).
    fn resolve_piece(self, issue: Date, maturity: Date) -> Option<DateWindow> {
        let window = self.resolve(issue, maturity);
        if (matches!(self.end, WindowBound::Maturity) && window.start == maturity)
            || (matches!(self.start, WindowBound::Issue) && window.end == issue)
        {
            None
        } else {
            Some(window)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct DateWindow {
    start: Date,
    end: Date, // exclusive
}

impl DateWindow {
    fn new(start: Date, end: Date) -> Self {
        Self { start, end }
    }

    fn is_within(self, issue: Date, maturity: Date) -> bool {
        self.start >= issue && self.end <= maturity && self.start < self.end
    }

    fn contains_window(self, other: DateWindow) -> bool {
        self.start <= other.start
            && other.end <= self.end
            && (self.start < other.start || other.end < self.end)
    }
}

/// The contractual roll anchor of an independent coupon window.
fn grid_anchor(schedule: &ScheduleParams, start: Date, end: Date) -> Date {
    match schedule.get_stub() {
        StubKind::ShortFront | StubKind::LongFront => end,
        _ => start,
    }
}

/// Compiled fee legs, retaining periodic accrual rules separately from dated payments.
pub(super) struct FeeSchedules {
    pub(super) periodic_fees: Vec<PeriodicFee>,
    pub(super) fixed_fees: Vec<(Date, Money)>,
}

pub(super) fn build_fee_schedules(
    issue: Date,
    maturity: Date,
    fees: &[FeeSpec],
) -> finstack_quant_core::Result<FeeSchedules> {
    let mut periodic_fees = Vec::new();
    let mut fixed_fees = Vec::new();
    reserve(&mut fixed_fees, fees.len())?;
    for fee in fees {
        match fee {
            FeeSpec::Fixed { date, amount } => fixed_fees.push((*date, *amount)),
            FeeSpec::PeriodicBp {
                base,
                bp,
                frequency,
                day_count,
                business_day_convention,
                calendar_id,
                stub,
                accrual_basis,
            } => {
                if let FeeBase::Undrawn { commitment } = base
                    && commitment.amount_decimal() < Decimal::ZERO
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "undrawn fee commitment must be nonnegative, got {commitment}"
                    )));
                }
                let schedule = ScheduleParams::new(ScheduleParamsInput {
                    frequency: *frequency,
                    day_count: *day_count,
                    business_day_convention: *business_day_convention,
                    calendar_id: Some(calendar_id.clone().into()),
                    stub: *stub,
                    grid: GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                })?;
                let periods = generate_compiled_periods(&BuildPeriodsParams::from_schedule(
                    &schedule,
                    issue,
                    maturity,
                    None,
                    None,
                    Some(true),
                ))?;
                let calendar = Some(calendar_by_id_strict(calendar_id.as_str())?);
                if periods.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "periodic fee ({bp} bp, {frequency} on '{calendar_id}') produced an empty \
                         schedule over [{issue}, {maturity}]"
                    )));
                }
                reserve(&mut periodic_fees, 1)?;
                periodic_fees.push(PeriodicFee {
                    grid: AccrualGrid {
                        anchor: grid_anchor(&schedule, issue, maturity),
                        cut: None,
                        schedule,
                        calendar,
                        periods,
                    },
                    base: base.clone(),
                    bp: *bp,
                    accrual_basis: accrual_basis.clone(),
                });
            }
        }
    }
    Ok(FeeSchedules {
        periodic_fees,
        fixed_fees,
    })
}

/// Coupon terms of a program piece, and the dated quotes (fixed rates or floating
/// spreads) that replace the base one from their dates.
#[derive(Debug, Clone)]
pub(super) enum CouponSpec {
    Fixed(FixedCouponSpec, Vec<(Date, Decimal)>),
    Float(FloatingCouponSpec, Vec<(Date, Decimal)>),
}

impl CouponSpec {
    pub(super) fn validate(&self) -> finstack_quant_core::Result<()> {
        self.coupon_type().validate()?;
        self.schedule().validate()?;
        if let Self::Float(spec, _) = self {
            spec.rate_spec.validate()?;
        }
        Ok(())
    }

    fn steps(&self) -> &[(Date, Decimal)] {
        match self {
            Self::Fixed(_, steps) | Self::Float(_, steps) => steps,
        }
    }

    fn schedule(&self) -> &ScheduleParams {
        match self {
            Self::Fixed(spec, _) => &spec.schedule,
            Self::Float(spec, _) => &spec.schedule,
        }
    }

    fn coupon_type(&self) -> CouponType {
        match self {
            Self::Fixed(spec, _) => spec.coupon_type,
            Self::Float(spec, _) => spec.coupon_type,
        }
    }
}

/// Value of the last step dated on or before a period's start.
fn effective<T: Copy>(base: T, steps: &[(Date, T)], period: &CompiledPeriod) -> T {
    let started = steps.partition_point(|(date, _)| *date <= period.period.unadjusted_start);
    started.checked_sub(1).map_or(base, |last| steps[last].1)
}

/// Split one coupon grid into runs of periods that share the same terms.
fn group_periods<K: PartialEq>(
    periods: &[CompiledPeriod],
    terms: impl Fn(&CompiledPeriod) -> K,
) -> finstack_quant_core::Result<Vec<(K, Vec<CompiledPeriod>)>> {
    let mut groups: Vec<(K, Vec<CompiledPeriod>)> = Vec::new();
    for entry in periods {
        let terms = terms(entry);
        match groups.last_mut() {
            Some((current, group)) if *current == terms => {
                reserve(group, 1)?;
                group.push(*entry);
            }
            _ => {
                reserve(&mut groups, 1)?;
                let mut group = Vec::new();
                reserve(&mut group, 1)?;
                group.push(*entry);
                groups.push((terms, group));
            }
        }
    }
    Ok(groups)
}

pub(super) fn compute_coupon_schedules(
    builder: &crate::builder::orchestrator::CashFlowBuilder,
    issue: Date,
    maturity: Date,
) -> finstack_quant_core::Result<Vec<CouponLeg>> {
    let steps = builder
        .coupon_program
        .iter()
        .flat_map(|(_, coupon)| coupon.steps().iter().map(|(date, _)| *date));
    for date in steps.chain(builder.coupon_type_steps.iter().map(|(date, _)| *date)) {
        if date < issue || date > maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "step date {date} is outside the instrument horizon [{issue}, {maturity}]"
            )));
        }
    }
    let mut coupon_pieces = Vec::new();
    reserve(&mut coupon_pieces, builder.coupon_program.len())?;
    for (window, coupon) in &builder.coupon_program {
        if let CouponSpec::Float(spec, _) = coupon
            && let Some(initial) = builder.initial_principal
        {
            spec.rate_spec.validate_currency(initial.currency())?;
        }
        if let Some(window) = window.resolve_piece(issue, maturity) {
            coupon_pieces.push((window, coupon));
        }
    }
    let mut payment_pieces = Vec::new();
    reserve(&mut payment_pieces, builder.payment_program.len())?;
    for (window, split) in &builder.payment_program {
        if let Some(window) = window.resolve_piece(issue, maturity) {
            payment_pieces.push((window, split));
        }
    }
    if coupon_pieces.is_empty() && payment_pieces.is_empty() && builder.coupon_type_steps.is_empty()
    {
        return Ok(Vec::new());
    }
    let cuts = coupon_pieces
        .len()
        .checked_add(payment_pieces.len())
        .and_then(|count| count.checked_add(1))
        .and_then(|count| count.checked_mul(2))
        .ok_or_else(|| finstack_quant_core::Error::Validation("too many program cuts".into()))?;
    let mut grid = Vec::new();
    reserve(&mut grid, cuts)?;
    grid.extend([issue, maturity]);
    let windows = coupon_pieces.iter().map(|(window, _)| ("coupon", window));
    for (kind, window) in windows.chain(payment_pieces.iter().map(|(w, _)| ("payment", w))) {
        if !window.is_within(issue, maturity) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{kind} window [{}, {}) is outside the instrument horizon [{issue}, {maturity}] \
                 or empty",
                window.start, window.end
            )));
        }
        grid.extend([window.start, window.end]);
    }
    grid.sort_unstable();
    grid.dedup();
    if grid.len() < 2 {
        return Err(InputError::TooFewPoints.into());
    }

    coupon_pieces.sort_unstable_by_key(|(window, _)| (window.start, window.end));
    payment_pieces.sort_unstable_by_key(|(window, _)| (window.start, Reverse(window.end)));
    let mut coupon_idx: usize = 0;
    let mut active_coupon: Option<(DateWindow, &CouponSpec)> = None;
    let mut payment_idx: usize = 0;
    let mut payment_stack: Vec<(DateWindow, &CouponType)> = Vec::new();

    reserve(&mut payment_stack, payment_pieces.len())?;
    let mut intervals = Vec::new();
    reserve(&mut intervals, grid.len() - 1)?;

    for w in grid.windows(2) {
        let s = w[0];
        let e = w[1];

        if active_coupon.is_some_and(|(window, _)| window.end <= s) {
            active_coupon = None;
        }
        while let Some(&piece) = coupon_pieces.get(coupon_idx) {
            if piece.0.start > s {
                break;
            }
            coupon_idx += 1;
            if active_coupon.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "ambiguous coupon coverage: more than one coupon window covers [{s}, {e})"
                )));
            }
            active_coupon = Some(piece);
        }
        let (_, coupon) = active_coupon.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "no coupon window covers [{s}, {e}); coupon program must cover the \
                 full [issue, maturity] horizon"
            ))
        })?;

        while payment_stack.last().is_some_and(|(top, _)| top.end <= s) {
            payment_stack.pop();
        }
        while let Some(&piece) = payment_pieces.get(payment_idx) {
            if piece.0.start > s {
                break;
            }
            payment_idx += 1;
            if let Some((top, _)) = payment_stack.last()
                && !top.contains_window(piece.0)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "overlapping payment windows [{}, {}) and [{}, {}) cover [{s}, {e}) \
                     without containment; nest payment windows or make them disjoint",
                    top.start, top.end, piece.0.start, piece.0.end
                )));
            }
            payment_stack.push(piece);
        }
        let split = payment_stack
            .last()
            .map_or_else(|| coupon.coupon_type(), |(_, split)| **split);
        intervals.push((s, e, coupon, split));
    }

    let mut legs = Vec::new();
    let mut previous_accrual_end = None;
    for (s, e, coupon, split) in intervals {
        let schedule = coupon.schedule();
        let periods = generate_compiled_periods(&BuildPeriodsParams::from_schedule(
            schedule,
            s,
            e,
            None,
            None,
            Some(e == maturity),
        ))?;
        let calendar = schedule
            .get_calendar_id()
            .map(|id| calendar_by_id_strict(id.as_ref()))
            .transpose()?;
        let (Some(first), Some(last)) = (periods.first(), periods.last()) else {
            return Err(InputError::TooFewPoints.into());
        };
        let accrual_start = first.period.accrual_start;
        if let Some(previous_end) = previous_accrual_end
            && previous_end != accrual_start
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "discontinuous coupon accrual at window boundary {s}: preceding accrual ends \
                 {previous_end}, next accrual starts {accrual_start}"
            )));
        }
        previous_accrual_end = Some(last.period.accrual_end);

        let (quote, steps, floating) = match coupon {
            CouponSpec::Fixed(spec, steps) => (spec.rate, steps, None),
            CouponSpec::Float(spec, steps) => {
                let rate_spec = &spec.rate_spec;
                let fixing_calendar = calendar_by_id_strict(rate_spec.get_fixing_calendar_id()?)?;
                (
                    rate_spec.spread_bp,
                    steps,
                    Some((rate_spec, fixing_calendar)),
                )
            }
        };
        let groups = group_periods(&periods, |period| {
            (
                effective(split, &builder.coupon_type_steps, period),
                effective(quote, steps, period),
            )
        })?;
        reserve(&mut legs, groups.len())?;
        for ((coupon_type, quote), periods) in groups {
            let rate = match &floating {
                None => CouponRate::Fixed(quote),
                Some((rate_spec, fixing_calendar)) => {
                    let mut rate_spec = FloatingRateSpec::clone(rate_spec);
                    rate_spec.spread_bp = quote;
                    CouponRate::Floating(Box::new(FloatingTerms::new(rate_spec, *fixing_calendar)?))
                }
            };
            legs.push(CouponLeg {
                grid: AccrualGrid {
                    anchor: grid_anchor(schedule, s, e),
                    schedule: schedule.clone(),
                    calendar,
                    cut: None,
                    periods,
                },
                coupon_type,
                rate,
            });
        }
    }

    Ok(legs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::orchestrator::CashFlowBuilder;
    use crate::builder::specs::{CouponType, FixedCouponSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use time::Month;

    const WINDOW_ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), day)
            .expect("valid date")
    }

    /// Annual fixed coupon over the full `[issue, maturity]` horizon.
    fn annual_fixed() -> FixedCouponSpec {
        FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal_macros::dec!(0.05),
            schedule: ScheduleParams::new(ScheduleParamsInput {
                frequency: Tenor::annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule"),
        }
    }

    fn builder_with_full_horizon_fixed(issue: Date, maturity: Date) -> CashFlowBuilder {
        let mut builder = crate::builder::CashFlowSchedule::builder();
        let _ = builder
            .principal(
                finstack_quant_core::money::Money::from((1_000_000_i64, Currency::USD)),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(crate::builder::PrincipalExchange::InitialAndFinal)
            .expect("valid principal exchange")
            .amortization(crate::builder::AmortizationSpec::None)
            .expect("valid amortization");
        let _ = builder.fixed_cf(annual_fixed()).expect("valid fixed cf");
        builder
    }

    #[test]
    fn no_payment_windows_preserve_explicit_base_cash() {
        let issue = d(2025, 1, 1);
        let maturity = d(2029, 1, 1);
        let builder = builder_with_full_horizon_fixed(issue, maturity);

        let compiled =
            compute_coupon_schedules(&builder, issue, maturity).expect("schedule compiles");

        assert_eq!(compiled.len(), 1);
        assert!(matches!(compiled[0].rate, CouponRate::Fixed(_)));
        assert_eq!(compiled[0].coupon_type, CouponType::Cash);
    }

    #[test]
    fn nested_payment_window_override_wins() {
        let issue = d(2025, 1, 1);
        let maturity = d(2029, 1, 1);
        // Nested first and last endpoints are both legal. All three cuts
        // survive, even when adjacent intervals have the same settlement.
        let windows = [
            (issue, d(2028, 1, 1), CouponType::Pik),
            (d(2026, 1, 1), d(2028, 1, 1), CouponType::Cash),
            (d(2026, 1, 1), d(2027, 1, 1), CouponType::Pik),
        ];
        for order in WINDOW_ORDERS {
            let mut builder = builder_with_full_horizon_fixed(issue, maturity);
            for index in order {
                let (start, until, split) = windows[index];
                builder
                    .add_payment_window(start, until, split)
                    .expect("valid window");
            }
            let compiled =
                compute_coupon_schedules(&builder, issue, maturity).expect("nested program");
            let splits: Vec<_> = compiled.iter().map(|leg| leg.coupon_type).collect();
            assert_eq!(
                splits,
                [
                    CouponType::Pik,
                    CouponType::Pik,
                    CouponType::Cash,
                    CouponType::Cash
                ],
                "insertion order {order:?}"
            );
        }
    }

    #[test]
    fn non_nested_overlapping_payment_windows_rejected() {
        let issue = d(2025, 1, 1);
        let maturity = d(2029, 1, 1);
        let mut builder = builder_with_full_horizon_fixed(issue, maturity);
        let _ = builder
            .add_payment_window(issue, d(2027, 1, 1), CouponType::Pik)
            .expect("valid add payment window");
        let _ = builder
            .add_payment_window(d(2026, 1, 1), maturity, CouponType::Cash)
            .expect("valid add payment window");

        let Err(err) = compute_coupon_schedules(&builder, issue, maturity) else {
            panic!("overlapping non-nested payment windows must be rejected");
        };
        assert!(
            err.to_string().contains("payment windows"),
            "error should name the overlapping payment windows: {err}"
        );
    }

    #[test]
    fn payment_window_outside_horizon_rejected() {
        let issue = d(2025, 1, 1);
        let maturity = d(2029, 1, 1);
        let mut builder = builder_with_full_horizon_fixed(issue, maturity);
        let _ = builder
            .add_payment_window(issue, d(2030, 1, 1), CouponType::Pik)
            .expect("valid add payment window");

        let Err(err) = compute_coupon_schedules(&builder, issue, maturity) else {
            panic!("payment window beyond maturity must be rejected");
        };
        assert!(
            err.to_string().contains("horizon"),
            "error should name the instrument horizon: {err}"
        );
    }

    #[test]
    fn masked_crossings_fail_in_every_insertion_order() {
        let issue = d(2025, 1, 1);
        let end = d(2026, 1, 1);
        let apr = d(2025, 4, 1);
        let jul = d(2025, 7, 1);
        let windows = [(issue, jul), (apr, end), (apr, jul)];
        // CASHFLOWS-002: C is the exact intersection of crossing A and B.
        for order in WINDOW_ORDERS {
            let mut builder = builder_with_full_horizon_fixed(issue, end);
            for index in order {
                let (start, until) = windows[index];
                builder
                    .add_payment_window(start, until, CouponType::Cash)
                    .expect("valid individual instruction");
            }
            let error = builder.build(None, None).expect_err("crossing overrides");
            assert!(
                error.to_string().contains("overlapping payment windows"),
                "{error}"
            );
        }
    }

    #[test]
    fn redundant_cut_reanchors_the_grid_and_changes_raw_start_step_activation() {
        use crate::builder::StepUpCouponSpec;
        use rust_decimal_macros::dec;
        let issue = d(2025, 1, 15);
        let cut = d(2025, 5, 1);
        let end = d(2026, 1, 15);
        let mut schedule = annual_fixed().schedule;
        schedule
            .update(|params| {
                params.stub = StubKind::ShortFront;
                params.frequency = Tenor::quarterly();
            })
            .expect("quarterly short front");
        let mut builder = CashFlowBuilder::default();
        builder
            .step_up_cf(StepUpCouponSpec {
                coupon_type: CouponType::Cash,
                initial_rate: dec!(0.05),
                step_schedule: vec![(cut, dec!(0.03))],
                schedule,
            })
            .expect("valid step");
        let uncut = compute_coupon_schedules(&builder, issue, end).expect("uncut grid");
        assert_eq!(
            uncut[0].grid.periods[0].period.unadjusted_end,
            d(2025, 4, 15)
        );
        assert_eq!(
            uncut[1].grid.periods[0].period.unadjusted_start,
            d(2025, 7, 15)
        );
        builder
            .payment_splits_until(&[(cut, CouponType::Cash)])
            .expect("same split");
        let cut_grid = compute_coupon_schedules(&builder, issue, end).expect("cut grid");
        let ends: Vec<_> = cut_grid
            .iter()
            .flat_map(|leg| leg.grid.periods.iter().map(|p| p.period.unadjusted_end))
            .collect();
        // Independent quarterly natural-roll examples in CASHFLOWS-002.
        assert_eq!(
            ends,
            [d(2025, 2, 1), cut, d(2025, 7, 15), d(2025, 10, 15), end]
        );
        assert_eq!(cut_grid[1].grid.periods[0].period.unadjusted_start, cut);
        assert!(matches!(cut_grid[1].rate, CouponRate::Fixed(rate) if rate == dec!(0.03)));
    }

    #[test]
    fn omitted_helper_head_is_couponless_but_explicit_empty_window_fails() {
        use crate::builder::{AmortizationSpec, PrincipalExchange};
        let issue = d(2025, 1, 1);
        let end = d(2026, 1, 1);
        let mut builder = CashFlowBuilder::default();
        builder
            .payment_splits_until(&[(issue, CouponType::Pik)])
            .expect("symbolic head");
        assert!(
            builder
                .add_payment_window(issue, issue, CouponType::Cash)
                .is_err()
        );
        builder
            .principal(Money::from((100_i64, Currency::USD)), issue, issue, end)
            .expect("horizon");
        assert!(builder.build(None, None).is_err());
        builder
            .amortization(AmortizationSpec::None)
            .expect("bullet");
        assert!(
            builder
                .build(None, None)
                .expect_err("missing exchange")
                .to_string()
                .contains("principal_exchange")
        );
        builder
            .principal_exchange(PrincipalExchange::InitialAndFinal)
            .expect("exchange");
        assert!(
            builder
                .principal(Money::zero(Currency::USD), end, end, issue)
                .is_err()
        );
        let schedule = builder.build(None, None).expect("prior horizon retained");
        assert_eq!(schedule.get_flows().len(), 2);
    }

    #[test]
    fn step_dates_are_rechecked_against_the_final_literal_horizon() {
        use crate::builder::StepUpCouponSpec;
        use rust_decimal_macros::dec;
        let mut builder = CashFlowBuilder::default();
        builder
            .step_up_cf(StepUpCouponSpec {
                coupon_type: CouponType::Cash,
                initial_rate: dec!(0.05),
                step_schedule: vec![(d(2027, 1, 1), dec!(0.04))],
                schedule: annual_fixed().schedule,
            })
            .expect("locally valid");
        assert!(compute_coupon_schedules(&builder, d(2025, 1, 1), d(2026, 1, 1)).is_err());
        assert!(compute_coupon_schedules(&builder, d(2025, 1, 1), d(2027, 1, 1)).is_ok());
    }
}
