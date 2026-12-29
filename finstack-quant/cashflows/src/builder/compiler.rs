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

use super::date_generation::{CompiledPeriod, generate_compiled_periods};
use super::index_conventions::is_overnight_index;
use super::legs::{AccrualGrid, CouponLeg, CouponRate, FloatingTerms, PeriodicFee};
use super::periods::{BuildPeriodsParams, term_reset_starts};
use super::specs::{
    CouponType, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingRateSpec,
    ScheduleParams,
};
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
    pub(super) fn explicit(start: Date, end: Date) -> Self {
        Self {
            start: WindowBound::Date(start),
            end: WindowBound::Date(end),
        }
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

/// Adjusted accrual end of the instrument maturity period, if present.
/// Rate-group and coupon-window boundaries are not termination dates.
fn terminal_accrual_end(periods: &[CompiledPeriod], maturity: Date) -> Option<Date> {
    periods
        .last()
        .filter(|entry| entry.period.unadjusted_end == maturity)
        .map(|entry| entry.period.accrual_end)
}

/// Regular date that carries the roll day of a window: its end for a front stub, else its start.
fn grid_anchor(schedule: &ScheduleParams, start: Date, end: Date) -> Date {
    match schedule.stub {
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
                let schedule = ScheduleParams {
                    frequency: *frequency,
                    day_count: *day_count,
                    business_day_convention: *business_day_convention,
                    calendar_id: calendar_id.clone().into(),
                    stub: *stub,
                    end_of_month: false,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                    roll_rule: crate::builder::specs::RollRule::None,
                };
                let periods = generate_compiled_periods(&BuildPeriodsParams::from_schedule(
                    &schedule, issue, maturity, None,
                ))?;
                let calendar = calendar_by_id_strict(calendar_id.as_str())?;
                if periods.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "periodic fee ({bp} bp, {frequency} on '{calendar_id}') produced an empty \
                         schedule over [{issue}, {maturity}]"
                    )));
                }
                periodic_fees.push(PeriodicFee {
                    grid: AccrualGrid {
                        anchor: grid_anchor(&schedule, issue, maturity),
                        terminal_accrual_end: terminal_accrual_end(&periods, maturity),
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
) -> Vec<(K, Vec<CompiledPeriod>)> {
    let mut groups: Vec<(K, Vec<CompiledPeriod>)> = Vec::new();
    for entry in periods {
        let terms = terms(entry);
        match groups.last_mut() {
            Some((current, group)) if *current == terms => group.push(*entry),
            _ => groups.push((terms, vec![*entry])),
        }
    }
    groups
}

pub(super) fn compute_coupon_schedules(
    builder: &crate::builder::orchestrator::CashFlowBuilder,
    issue: Date,
    maturity: Date,
) -> finstack_quant_core::Result<Vec<CouponLeg>> {
    let mut coupon_pieces: Vec<_> = builder
        .coupon_program
        .iter()
        .filter_map(|(window, coupon)| Some((window.resolve_piece(issue, maturity)?, coupon)))
        .collect();

    if coupon_pieces.is_empty() && builder.payment_program.is_empty() {
        return Ok(Vec::new());
    }

    let mut payment_pieces: Vec<_> = builder
        .payment_program
        .iter()
        .filter_map(|(window, split)| Some((window.resolve_piece(issue, maturity)?, split)))
        .collect();

    let mut grid = vec![issue, maturity];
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

    let mut legs = Vec::new();
    let mut previous_accrual_end = None;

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
        let (coupon_window, coupon) = active_coupon.ok_or_else(|| {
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
        let schedule = coupon.schedule();

        let periods =
            generate_compiled_periods(&BuildPeriodsParams::from_schedule(schedule, s, e, None))?;
        let calendar = calendar_by_id_strict(schedule.calendar_id.as_ref())?;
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
                let is_overnight = rate_spec.compounding.is_some_and(|c| c.is_overnight());
                if !is_overnight {
                    let index_id = rate_spec.index_id.as_str();
                    if is_overnight_index(index_id)? {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{index_id} is an overnight index: set `compounding` to an overnight \
                             method such as `compounded_in_arrears`; one fixing cannot set the \
                             rate of a whole period"
                        )));
                    }
                }
                // The grid spans the coupon's whole window, so that a payment
                // window inside it does not move the resets.
                let reset_starts =
                    term_reset_starts(rate_spec, schedule, coupon_window.start, coupon_window.end)?;
                if let Some(starts) = &reset_starts
                    && let Some(missing) = periods
                        .iter()
                        .map(|entry| entry.period.accrual_start)
                        .find(|start| starts.binary_search(start).is_err())
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "term reset grid is missing coupon start {missing}"
                    )));
                }
                let fixing_calendar_id = rate_spec.get_fixing_calendar_id()?;
                let fixing_calendar = if fixing_calendar_id == schedule.calendar_id.as_ref() {
                    calendar
                } else {
                    calendar_by_id_strict(fixing_calendar_id)?
                };
                (
                    rate_spec.spread_bp,
                    steps,
                    Some((rate_spec, fixing_calendar, reset_starts)),
                )
            }
        };
        if steps.windows(2).any(|w| w[0].0 >= w[1].0) {
            return Err(finstack_quant_core::Error::Validation(
                "StepUp coupon schedule requires finite rates and strictly increasing effective dates".into(),
            ));
        }
        let groups = group_periods(&periods, |period| {
            (
                effective(split, &builder.coupon_type_steps, period),
                effective(quote, steps, period),
            )
        });
        for ((coupon_type, quote), periods) in groups {
            let rate = match &floating {
                None => CouponRate::Fixed(quote),
                Some((rate_spec, fixing_calendar, reset_starts)) => {
                    let mut rate_spec = FloatingRateSpec::clone(rate_spec);
                    rate_spec.spread_bp = quote;
                    CouponRate::Floating(Box::new(FloatingTerms::new(
                        rate_spec,
                        coupon_type,
                        *fixing_calendar,
                        reset_starts.clone(),
                    )?))
                }
            };
            legs.push(CouponLeg {
                grid: AccrualGrid {
                    anchor: grid_anchor(schedule, s, e),
                    schedule: schedule.clone(),
                    calendar,
                    terminal_accrual_end: terminal_accrual_end(&periods, maturity),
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

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), day)
            .expect("valid date")
    }

    /// Annual fixed coupon over the full `[issue, maturity]` horizon.
    fn annual_fixed() -> FixedCouponSpec {
        FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal_macros::dec!(0.05),
            schedule: ScheduleParams {
                frequency: Tenor::annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: crate::builder::specs::RollRule::None,
            },
        }
    }

    fn builder_with_full_horizon_fixed(issue: Date, maturity: Date) -> CashFlowBuilder {
        let mut builder = crate::builder::CashFlowSchedule::builder();
        let _ = builder.principal(
            finstack_quant_core::money::Money::from((1_000_000_i64, Currency::USD)),
            issue,
            maturity,
        );
        let _ = builder.fixed_cf(annual_fixed());
        builder
    }

    #[test]
    fn no_payment_windows_default_all_cash() {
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
        let mut builder = builder_with_full_horizon_fixed(issue, maturity);
        let _ = builder.add_payment_window(d(2026, 1, 1), d(2028, 1, 1), CouponType::Pik);

        let compiled =
            compute_coupon_schedules(&builder, issue, maturity).expect("nested window compiles");

        let splits: Vec<CouponType> = compiled.iter().map(|leg| leg.coupon_type).collect();
        assert_eq!(
            splits,
            vec![CouponType::Cash, CouponType::Pik, CouponType::Cash]
        );
    }

    #[test]
    fn non_nested_overlapping_payment_windows_rejected() {
        let issue = d(2025, 1, 1);
        let maturity = d(2029, 1, 1);
        let mut builder = builder_with_full_horizon_fixed(issue, maturity);
        let _ = builder.add_payment_window(issue, d(2027, 1, 1), CouponType::Pik);
        let _ = builder.add_payment_window(d(2026, 1, 1), maturity, CouponType::Cash);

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
        let _ = builder.add_payment_window(issue, d(2030, 1, 1), CouponType::Pik);

        let Err(err) = compute_coupon_schedules(&builder, issue, maturity) else {
            panic!("payment window beyond maturity must be rejected");
        };
        assert!(
            err.to_string().contains("horizon"),
            "error should name the instrument horizon: {err}"
        );
    }
}
