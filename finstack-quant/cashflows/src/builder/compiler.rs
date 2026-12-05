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
use finstack_quant_core::dates::{Date, HolidayCalendar, StubKind};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use super::date_generation::{
    CompiledPeriod, compile_periods, generate_periods_with_adjustment, validate_accrual_grid,
};
use super::periods::BuildPeriodsParams;
use super::rate_helpers::FloatingRateParams;
use super::specs::{
    CouponType, FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec,
    ScheduleParams, StepUpCouponSpec,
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

    fn covers_range(self, start: Date, end: Date) -> bool {
        self.start <= start && end <= self.end
    }

    fn contains_window(self, other: DateWindow) -> bool {
        self.start <= other.start
            && other.end <= self.end
            && (self.start < other.start || other.end < self.end)
    }
}

/// Build periods and compiler metadata using the private date generator.
fn build_compiled_periods(
    window: DateWindow,
    params: &ScheduleParams,
) -> finstack_quant_core::Result<Vec<CompiledPeriod>> {
    validate_accrual_grid(
        window.start,
        window.end,
        params.stub,
        params.end_of_month,
        params.day_count,
        params.roll_rule,
    )?;
    let periods = generate_periods_with_adjustment(&BuildPeriodsParams::from_schedule(
        params,
        window.start,
        window.end,
        None,
    ))?;
    compile_periods(periods, params.frequency, params.roll_rule)
}

/// Adjusted accrual end of the instrument maturity period, if present.
/// Rate-group and coupon-window boundaries are not termination dates.
fn terminal_accrual_end(periods: &[CompiledPeriod], maturity: Date) -> Option<Date> {
    periods
        .iter()
        .map(|entry| &entry.period)
        .find(|period| period.unadjusted_end == maturity)
        .map(|period| period.accrual_end)
}

/// Compiled fixed-coupon schedule produced by [`compute_coupon_schedules`].
#[derive(Clone)]
pub(crate) struct FixedSchedule {
    /// Original nominal roll anchor, shared by all fixed rate groups in the window.
    pub(crate) grid_anchor: Date,
    pub(crate) spec: FixedCouponSpec,
    pub(crate) calendar: &'static dyn HolidayCalendar,
    pub(crate) periods: Vec<CompiledPeriod>,
    /// Terminal accrual end.
    pub(crate) terminal_accrual_end: Option<Date>,
}

/// Compiled floating-coupon schedule produced by [`compute_coupon_schedules`].
#[derive(Clone)]
pub(crate) struct FloatSchedule {
    pub(crate) grid_anchor: Date,
    pub(crate) spec: FloatingCouponSpec,
    pub(crate) calendar: &'static dyn HolidayCalendar,
    pub(crate) fixing_calendar: &'static dyn HolidayCalendar,
    pub(crate) rate_params: FloatingRateParams,
    /// Contractual starts of separately observed simple term components.
    pub(crate) term_reset_starts: Option<std::sync::Arc<[Date]>>,
    pub(crate) periods: Vec<CompiledPeriod>,
    /// Terminal accrual end.
    pub(crate) terminal_accrual_end: Option<Date>,
}

/// Periodic fee schedule compiled from a fee spec.
#[derive(Clone)]
pub(super) struct PeriodicFee {
    pub(super) grid_anchor: Date,
    /// Accrual conventions shared with the coupon paths.
    pub(super) schedule: ScheduleParams,
    pub(super) base: FeeBase,
    pub(super) bp: Decimal,
    pub(super) calendar: &'static dyn HolidayCalendar,
    pub(super) periods: Vec<CompiledPeriod>,
    pub(super) accrual_basis: FeeAccrualBasis,
    /// Terminal accrual end.
    pub(super) terminal_accrual_end: Option<Date>,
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
                let periods = build_compiled_periods(DateWindow::new(issue, maturity), &schedule)?;
                if periods.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "periodic fee ({bp} bp, {frequency} on '{calendar_id}') produced an empty \
                         schedule over [{issue}, {maturity}]"
                    )));
                }
                let calendar = calendar_by_id_strict(calendar_id)?;
                let terminal = terminal_accrual_end(&periods, maturity);
                periodic_fees.push(PeriodicFee {
                    grid_anchor: match stub {
                        StubKind::ShortFront | StubKind::LongFront => maturity,
                        _ => issue,
                    },
                    schedule,
                    base: base.clone(),
                    bp: *bp,
                    calendar,
                    periods,
                    accrual_basis: accrual_basis.clone(),
                    terminal_accrual_end: terminal,
                });
            }
        }
    }
    Ok(FeeSchedules {
        periodic_fees,
        fixed_fees,
    })
}

/// The public coupon spec a program piece was added with.
#[derive(Debug, Clone)]
pub(super) enum CouponSpec {
    Fixed(FixedCouponSpec),
    Float(FloatingCouponSpec),
    StepUp(StepUpCouponSpec),
}

impl CouponSpec {
    fn schedule(&self) -> &ScheduleParams {
        match self {
            Self::Fixed(spec) => &spec.schedule,
            Self::Float(spec) => &spec.schedule,
            Self::StepUp(spec) => &spec.schedule,
        }
    }

    fn coupon_type(&self) -> CouponType {
        match self {
            Self::Fixed(spec) => spec.coupon_type,
            Self::Float(spec) => spec.coupon_type,
            Self::StepUp(spec) => spec.coupon_type,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct CouponProgramPiece {
    pub(super) window: ProgramWindow,
    pub(super) coupon: CouponSpec,
}

#[derive(Debug, Clone)]
pub(super) struct PaymentProgramPiece {
    pub(super) window: ProgramWindow,
    pub(super) split: CouponType, // Cash | PIK | Split
}

#[derive(Clone)]
pub(super) struct CompiledSchedules {
    pub(super) fixed_schedules: Vec<FixedSchedule>,
    pub(super) float_schedules: Vec<FloatSchedule>,
}

struct StepUpCompileInput<'a> {
    grid_anchor: Date,
    maturity: Date,
    split: CouponType,
    initial_rate: Decimal,
    step_schedule: &'a [(Date, Decimal)],
    schedule: &'a ScheduleParams,
    calendar: &'static dyn HolidayCalendar,
    periods: &'a [CompiledPeriod],
}

fn compile_step_up_schedules(input: StepUpCompileInput<'_>) -> Vec<FixedSchedule> {
    struct RateGroup {
        rate: Decimal,
        periods: Vec<CompiledPeriod>,
    }

    let rate_for = |period_start: Date| -> Decimal {
        let mut rate = input.initial_rate;
        for (step_date, step_rate) in input.step_schedule {
            if *step_date <= period_start {
                rate = *step_rate;
            } else {
                break;
            }
        }
        rate
    };

    let mut rate_groups: Vec<RateGroup> = Vec::new();
    for &entry in input.periods {
        let period_rate = rate_for(entry.period.unadjusted_start);
        if let Some(group) = rate_groups
            .last_mut()
            .filter(|group| group.rate == period_rate)
        {
            group.periods.push(entry);
        } else {
            rate_groups.push(RateGroup {
                rate: period_rate,
                periods: vec![entry],
            });
        }
    }
    rate_groups
        .into_iter()
        .map(|group| {
            let terminal = terminal_accrual_end(&group.periods, input.maturity);
            FixedSchedule {
                grid_anchor: input.grid_anchor,
                spec: FixedCouponSpec {
                    coupon_type: input.split,
                    rate: group.rate,
                    schedule: input.schedule.clone(),
                },
                calendar: input.calendar,
                periods: group.periods,
                terminal_accrual_end: terminal,
            }
        })
        .collect()
}

struct ResolvedCouponPiece<'a> {
    window: DateWindow,
    piece: &'a CouponProgramPiece,
}

struct ResolvedPaymentPiece<'a> {
    window: DateWindow,
    piece: &'a PaymentProgramPiece,
}

fn select_coupon_piece<'a>(
    pieces: &'a [ResolvedCouponPiece<'a>],
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<&'a CouponProgramPiece> {
    let mut chosen = None;
    for piece in pieces {
        if piece.window.covers_range(start, end) {
            if chosen.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "ambiguous coupon coverage: more than one coupon window covers \
                     [{start}, {end})"
                )));
            }
            chosen = Some(piece.piece);
        }
    }
    chosen.ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "no coupon window covers [{start}, {end}); coupon program must cover the \
             full [issue, maturity] horizon"
        ))
    })
}

fn select_payment_split(
    pieces: &[ResolvedPaymentPiece<'_>],
    start: Date,
    end: Date,
    default_split: CouponType,
) -> finstack_quant_core::Result<CouponType> {
    let mut chosen: Option<&ResolvedPaymentPiece<'_>> = None;

    for piece in pieces {
        if !piece.window.covers_range(start, end) {
            continue;
        }

        match chosen {
            None => chosen = Some(piece),
            Some(current) if current.window.contains_window(piece.window) => {
                chosen = Some(piece);
            }
            Some(current) if piece.window.contains_window(current.window) => {}
            Some(current) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "overlapping payment windows [{}, {}) and [{}, {}) cover [{start}, {end}) \
                     without containment; nest payment windows or make them disjoint",
                    current.window.start, current.window.end, piece.window.start, piece.window.end
                )));
            }
        }
    }

    Ok(chosen
        .map(|piece| piece.piece.split)
        .unwrap_or(default_split))
}

pub(super) fn compute_coupon_schedules(
    builder: &crate::builder::orchestrator::CashFlowBuilder,
    issue: Date,
    maturity: Date,
) -> finstack_quant_core::Result<CompiledSchedules> {
    if let Some(starts) = &builder.term_reset_starts
        && (starts.is_empty()
            || starts.windows(2).any(|dates| dates[0] >= dates[1])
            || starts.first().is_some_and(|start| *start < issue)
            || starts.last().is_some_and(|start| *start >= maturity))
    {
        return Err(finstack_quant_core::Error::Validation(
            "term reset starts must increase strictly within the instrument horizon".into(),
        ));
    }
    let coupon_pieces: Vec<_> = builder
        .coupon_program
        .iter()
        .filter_map(|piece| {
            piece
                .window
                .resolve_piece(issue, maturity)
                .map(|window| ResolvedCouponPiece { window, piece })
        })
        .collect();

    if coupon_pieces.is_empty() && builder.payment_program.is_empty() {
        return Ok(CompiledSchedules {
            fixed_schedules: Vec::new(),
            float_schedules: Vec::new(),
        });
    }

    let payment_pieces: Vec<_> = builder
        .payment_program
        .iter()
        .filter_map(|piece| {
            piece
                .window
                .resolve_piece(issue, maturity)
                .map(|window| ResolvedPaymentPiece { window, piece })
        })
        .collect();

    let mut bounds: Vec<Date> =
        Vec::with_capacity(2 + coupon_pieces.len() * 2 + payment_pieces.len() * 2);
    bounds.push(issue);
    bounds.push(maturity);
    for p in &coupon_pieces {
        if !p.window.is_within(issue, maturity) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "coupon window [{}, {}) is outside the instrument horizon [{issue}, {maturity}] \
                 or empty",
                p.window.start, p.window.end
            )));
        }
        bounds.push(p.window.start);
        bounds.push(p.window.end);
    }
    for p in &payment_pieces {
        if !p.window.is_within(issue, maturity) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "payment window [{}, {}) is outside the instrument horizon [{issue}, {maturity}] \
                 or empty",
                p.window.start, p.window.end
            )));
        }
        bounds.push(p.window.start);
        bounds.push(p.window.end);
    }
    bounds.sort_unstable();
    bounds.dedup();
    let grid: Vec<Date> = bounds;
    if grid.len() < 2 {
        return Err(InputError::TooFewPoints.into());
    }

    let mut fixed_schedules: Vec<FixedSchedule> = Vec::new();
    let mut float_schedules: Vec<FloatSchedule> = Vec::new();
    let mut previous_accrual_end = None;

    for w in grid.windows(2) {
        let s = w[0];
        let e = w[1];

        let chosen_coupon = select_coupon_piece(&coupon_pieces, s, e)?;
        let split =
            select_payment_split(&payment_pieces, s, e, chosen_coupon.coupon.coupon_type())?;
        let schedule = chosen_coupon.coupon.schedule().clone();

        let grid_anchor = match schedule.stub {
            StubKind::ShortFront | StubKind::LongFront => e,
            _ => s,
        };
        let periods = build_compiled_periods(DateWindow::new(s, e), &schedule)?;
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
        let calendar = calendar_by_id_strict(&schedule.calendar_id)?;

        match &chosen_coupon.coupon {
            CouponSpec::Fixed(fixed) => {
                let spec = FixedCouponSpec {
                    coupon_type: split,
                    rate: fixed.rate,
                    schedule: schedule.clone(),
                };
                let terminal = terminal_accrual_end(&periods, maturity);
                fixed_schedules.push(FixedSchedule {
                    grid_anchor,
                    spec,
                    calendar,
                    periods,
                    terminal_accrual_end: terminal,
                });
            }
            CouponSpec::StepUp(StepUpCouponSpec {
                initial_rate,
                step_schedule,
                ..
            }) => {
                if step_schedule.windows(2).any(|w| w[0].0 >= w[1].0) {
                    return Err(finstack_quant_core::Error::Validation(
                        "StepUp coupon schedule requires finite rates and strictly increasing effective dates".into(),
                    ));
                }
                fixed_schedules.extend(compile_step_up_schedules(StepUpCompileInput {
                    grid_anchor,
                    maturity,
                    split,
                    initial_rate: *initial_rate,
                    step_schedule,
                    schedule: &schedule,
                    calendar,
                    periods: &periods,
                }));
            }
            CouponSpec::Float(floating) => {
                let spec = FloatingCouponSpec {
                    rate_spec: floating.rate_spec.clone(),
                    coupon_type: split,
                    schedule: schedule.clone(),
                };
                if spec.rate_spec.compounding.unwrap_or_default()
                    == super::FloatingLegCompounding::Simple
                {
                    let reset = spec.rate_spec.reset_frequency;
                    let payment = schedule.frequency;
                    let same_cadence =
                        reset.months() == payment.months() && reset.days() == payment.days();
                    if let Some(starts) = &builder.term_reset_starts {
                        for entry in &periods {
                            if starts.binary_search(&entry.period.accrual_start).is_err() {
                                return Err(finstack_quant_core::Error::Validation(format!(
                                    "term reset grid is missing coupon start {}",
                                    entry.period.accrual_start
                                )));
                            }
                        }
                    } else if !same_cadence {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "term reset cadence {reset} differs from payment cadence {payment}; supply the instrument's resolved reset starts"
                        )));
                    }
                } else if builder.term_reset_starts.is_some() {
                    return Err(finstack_quant_core::Error::Validation(
                        "term reset components cannot be applied to an overnight coupon".into(),
                    ));
                }
                let rate_params = FloatingRateParams::try_from(&spec.rate_spec)?;
                let fixing_calendar_id = spec
                    .rate_spec
                    .fixing_calendar_id
                    .as_deref()
                    .unwrap_or(&spec.schedule.calendar_id);
                let fixing_calendar = calendar_by_id_strict(fixing_calendar_id)?;
                let terminal = terminal_accrual_end(&periods, maturity);
                float_schedules.push(FloatSchedule {
                    grid_anchor,
                    spec,
                    calendar,
                    fixing_calendar,
                    rate_params,
                    term_reset_starts: builder.term_reset_starts.clone(),
                    periods,
                    terminal_accrual_end: terminal,
                });
            }
        }
    }

    Ok(CompiledSchedules {
        fixed_schedules,
        float_schedules,
    })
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

        assert!(compiled.float_schedules.is_empty());
        assert_eq!(compiled.fixed_schedules.len(), 1);
        assert_eq!(
            compiled.fixed_schedules[0].spec.coupon_type,
            CouponType::Cash
        );
    }

    #[test]
    fn nested_payment_window_override_wins() {
        let issue = d(2025, 1, 1);
        let maturity = d(2029, 1, 1);
        let mut builder = builder_with_full_horizon_fixed(issue, maturity);
        let _ = builder.add_payment_window(d(2026, 1, 1), d(2028, 1, 1), CouponType::Pik);

        let compiled =
            compute_coupon_schedules(&builder, issue, maturity).expect("nested window compiles");

        assert_eq!(compiled.fixed_schedules.len(), 3);
        let splits: Vec<CouponType> = compiled
            .fixed_schedules
            .iter()
            .map(|s| s.spec.coupon_type)
            .collect();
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
