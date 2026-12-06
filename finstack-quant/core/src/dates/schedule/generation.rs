//! Schedule anchor generation.

use super::*;
use crate::dates::imm::is_imm_date;
use crate::dates::{Date, DateExt, Tenor, TenorUnit};
use time::Month;

/// Most final grid dates a schedule may hold, both endpoints included
/// (record CORE-CONVENTIONS-008 #11). A resource limit, not a financial rule.
pub(super) const MAX_SCHEDULE_DATES: usize = 100_000;

fn schedule_too_large_error() -> crate::Error {
    crate::Error::Validation(format!(
        "schedule exceeds {MAX_SCHEDULE_DATES} grid dates; check date range and tenor frequency"
    ))
}

/// Bound a working buffer during generation. A long stub may hold one
/// boundary it later merges away, which must not consume final capacity.
fn check_working_count(len: usize) -> crate::Result<()> {
    if len > MAX_SCHEDULE_DATES + 1 {
        return Err(schedule_too_large_error());
    }
    Ok(())
}

/// Enforce the ceiling on the final grid.
pub(super) fn check_final_count(len: usize) -> crate::Result<()> {
    if len > MAX_SCHEDULE_DATES {
        return Err(schedule_too_large_error());
    }
    Ok(())
}

fn next_roll_index(i: i32) -> crate::Result<i32> {
    i.checked_add(1).ok_or_else(schedule_too_large_error)
}

#[inline]
const fn month_index(date: Date) -> i64 {
    (date.year() as i64) * 12 + (date.month() as u8 as i64) - 1
}

const MIN_MONTH_INDEX: i64 = month_index(Date::MIN);
const MAX_MONTH_INDEX: i64 = month_index(Date::MAX);

fn tenor_overflow(tenor: Tenor) -> crate::Error {
    crate::Error::from(crate::InputError::InvalidTenor {
        tenor: tenor.to_string(),
        reason: "tenor multiplication overflowed while generating schedule".to_string(),
    })
}

/// Precomputed anchor stepper hoisting calendar decode, JDN bounds, and fused
/// [`GridMode`] date construction out of the per-roll schedule loop.
#[derive(Clone, Copy)]
enum RollStepperKind {
    Months {
        anchor_month_index: i64,
        anchor_day: u8,
        step_months: i32,
    },
    Days {
        anchor_jdn: i64,
        min_delta: i64,
        max_delta: i64,
        step_days: i64,
    },
}

#[derive(Clone, Copy)]
struct RollStepper {
    anchor: Date,
    tenor: Tenor,
    roll: GridMode,
    kind: RollStepperKind,
}

impl RollStepper {
    fn new(anchor: Date, tenor: Tenor, roll: GridMode) -> crate::Result<Self> {
        // `Tenor::new` bounds the count (at most 73,200 days), so the cast is exact.
        let count_i32 = tenor.count() as i32;
        let kind = match tenor.unit() {
            TenorUnit::Months => {
                let (y, m, d) = anchor.to_calendar_date();
                RollStepperKind::Months {
                    anchor_month_index: i64::from(y) * 12 + (m as u8 as i64) - 1,
                    anchor_day: d,
                    step_months: count_i32,
                }
            }
            TenorUnit::Years => {
                let step_months = count_i32
                    .checked_mul(12)
                    .ok_or_else(|| tenor_overflow(tenor))?;
                let (y, m, d) = anchor.to_calendar_date();
                RollStepperKind::Months {
                    anchor_month_index: i64::from(y) * 12 + (m as u8 as i64) - 1,
                    anchor_day: d,
                    step_months,
                }
            }
            TenorUnit::Weeks => {
                let step_days = i64::from(tenor.count())
                    .checked_mul(7)
                    .ok_or_else(|| tenor_overflow(tenor))?;
                let origin = i64::from(anchor.to_julian_day());
                RollStepperKind::Days {
                    anchor_jdn: origin,
                    min_delta: i64::from(Date::MIN.to_julian_day()) - origin,
                    max_delta: i64::from(Date::MAX.to_julian_day()) - origin,
                    step_days,
                }
            }
            TenorUnit::Days => {
                let origin = i64::from(anchor.to_julian_day());
                RollStepperKind::Days {
                    anchor_jdn: origin,
                    min_delta: i64::from(Date::MIN.to_julian_day()) - origin,
                    max_delta: i64::from(Date::MAX.to_julian_day()) - origin,
                    step_days: i64::from(tenor.count()),
                }
            }
        };
        Ok(Self {
            anchor,
            tenor,
            roll,
            kind,
        })
    }

    #[inline]
    fn nth(&self, n: i32) -> crate::Result<Option<Date>> {
        if n == 0 {
            return self.roll.apply(self.anchor).map(Some);
        }
        match self.kind {
            RollStepperKind::Months {
                anchor_month_index,
                anchor_day,
                step_months,
            } => {
                let months = n
                    .checked_mul(step_months)
                    .ok_or_else(|| tenor_overflow(self.tenor))?;
                let target = anchor_month_index + i64::from(months);
                if !(MIN_MONTH_INDEX..=MAX_MONTH_INDEX).contains(&target) {
                    return Ok(None);
                }
                let new_year = target.div_euclid(12) as i32;
                let new_month = Month::January.nth_next(target.rem_euclid(12) as u8);
                let date = match self.roll {
                    GridMode::Natural => {
                        let day = anchor_day.min(new_month.length(new_year));
                        Date::from_calendar_date(new_year, new_month, day).map_err(|_| {
                            crate::Error::Validation(
                                "month offset exceeds the supported date range".into(),
                            )
                        })?
                    }
                    GridMode::EndOfMonth => {
                        Date::from_calendar_date(new_year, new_month, new_month.length(new_year))
                            .map_err(|_| {
                                crate::Error::Validation(
                                    "month offset exceeds the supported date range".into(),
                                )
                            })?
                    }
                    GridMode::QuarterlyImm => crate::dates::third_wednesday(new_month, new_year)?,
                };
                Ok(Some(date))
            }
            RollStepperKind::Days {
                anchor_jdn,
                min_delta,
                max_delta,
                step_days,
            } => {
                let days = i64::from(n)
                    .checked_mul(step_days)
                    .ok_or_else(|| tenor_overflow(self.tenor))?;
                if !(min_delta..=max_delta).contains(&days) {
                    return Ok(None);
                }
                let raw = Date::from_julian_day((anchor_jdn + days) as i32).map_err(|_| {
                    crate::Error::Validation("day offset exceeds the supported date range".into())
                })?;
                self.roll.apply(raw).map(Some)
            }
        }
    }
}

impl GridMode {
    /// Snap a computed roll to this grid.
    fn apply(self, d: Date) -> crate::Result<Date> {
        match self {
            Self::Natural => Ok(d),
            Self::EndOfMonth => Ok(d.end_of_month()),
            Self::QuarterlyImm => crate::dates::third_wednesday(d.month(), d.year()),
        }
    }

    /// Reject a frequency this grid cannot carry: EOM needs a month/year
    /// tenor, quarterly IMM a whole number of quarters.
    pub(super) fn check_frequency(self, frequency: Tenor) -> crate::Result<()> {
        match self {
            Self::Natural => Ok(()),
            Self::EndOfMonth => {
                if matches!(frequency.unit(), TenorUnit::Months | TenorUnit::Years) {
                    Ok(())
                } else {
                    Err(crate::Error::Validation(
                        "an end-of-month grid requires a month or year frequency".to_string(),
                    ))
                }
            }
            Self::QuarterlyImm => {
                let whole_quarters = match frequency.unit() {
                    TenorUnit::Months => frequency.count().is_multiple_of(3),
                    TenorUnit::Years => true,
                    TenorUnit::Weeks | TenorUnit::Days => false,
                };
                if whole_quarters {
                    Ok(())
                } else {
                    Err(crate::InputError::InvalidTenor {
                        tenor: frequency.to_string(),
                        reason: "IMM schedules roll on the quarterly IMM cycle, so the \
                                 frequency must be a whole number of quarters"
                            .to_string(),
                    }
                    .into())
                }
            }
        }
    }
}

#[inline]
fn push_if_new(buf: &mut Vec<Date>, d: Date) {
    if buf.last().copied() != Some(d) {
        buf.push(d);
    }
}

/// Reject a generated grid that is not strictly increasing, naming the first
/// duplicate or backward pair.
pub(super) fn require_strictly_increasing(dates: &[Date]) -> crate::Result<()> {
    match dates.windows(2).find(|pair| pair[1] <= pair[0]) {
        Some(pair) => Err(crate::Error::Validation(format!(
            "generated schedule is not strictly increasing: {} is followed by {}",
            pair[0], pair[1]
        ))),
        None => Ok(()),
    }
}

// BuilderInternal – raw date sequence generator

#[derive(Clone, Copy)]
pub(super) struct BuilderInternal {
    pub start: Date,
    pub end: Date,
    pub frequency: Tenor,
    pub stub: StubKind,
    pub roll: GridMode,
}

impl From<&ScheduleSpec> for BuilderInternal {
    fn from(spec: &ScheduleSpec) -> Self {
        Self {
            start: spec.start,
            end: spec.end,
            frequency: spec.frequency,
            stub: spec.stub,
            roll: spec.grid,
        }
    }
}

impl BuilderInternal {
    pub(super) fn generate(self) -> crate::Result<Vec<Date>> {
        let dates = match self.stub {
            StubKind::ShortFront => self.gen_short_front(),
            StubKind::LongFront => self.gen_long_front(),
            StubKind::LongBack => self.gen_long_back(),
            StubKind::None => self.gen_forward(true),
            StubKind::ShortBack => self.gen_forward(false),
        }?;
        check_final_count(dates.len())?;
        Ok(dates)
    }

    fn estimated_date_count(self) -> usize {
        let count = i64::from(self.frequency.count()).max(1);
        let est = match self.frequency.unit() {
            TenorUnit::Months => {
                let years = i64::from(self.end.year() - self.start.year()).max(0);
                (years * 12 + 12) / count + 2
            }
            TenorUnit::Years => {
                let years = i64::from(self.end.year() - self.start.year()).max(0);
                years / count + 3
            }
            TenorUnit::Weeks => {
                let days = (self.end - self.start).whole_days().max(0);
                days / (count * 7) + 3
            }
            TenorUnit::Days => {
                let days = (self.end - self.start).whole_days().max(0);
                days / count + 3
            }
        };
        usize::try_from(est).unwrap_or(16_384).clamp(4, 16_384)
    }

    /// Whether the stub policy generates backward from `end`.
    fn is_front_stub(self) -> bool {
        matches!(self.stub, StubKind::ShortFront | StubKind::LongFront)
    }

    /// Require the regular anchor side to lie on the selected grid
    /// (record CORE-CONVENTIONS-008 #5-#6): `start` for no-stub and back-stub
    /// policies, `end` for front-stub policies, and both for `None`. Only the
    /// declared stub side may be off-grid; no replacement anchor is searched.
    pub(super) fn check_grid_anchor(self) -> crate::Result<()> {
        self.roll.check_frequency(self.frequency)?;
        let (name, on_grid): (&str, fn(Date) -> bool) = match self.roll {
            GridMode::Natural => return Ok(()),
            GridMode::EndOfMonth => ("calendar month-end", |date: Date| {
                date == date.end_of_month()
            }),
            GridMode::QuarterlyImm => (
                "quarterly IMM (third Wednesday of Mar/Jun/Sep/Dec)",
                is_imm_date,
            ),
        };
        let front = self.is_front_stub();
        let anchors = [
            ("start", self.start, !front),
            ("end", self.end, front || self.stub == StubKind::None),
        ];
        for (side, date, required) in anchors {
            if required && !on_grid(date) {
                return Err(crate::Error::Validation(format!(
                    "schedule {side} {date} is not a {name} date; with stub {} the {side} \
                     anchors the regular grid",
                    self.stub
                )));
            }
        }
        Ok(())
    }

    /// The `n`-th roll date from `anchor` with the roll-day rule applied.
    ///
    /// Only these COMPUTED intermediate dates move to month-end or the third
    /// Wednesday. The user-provided `start` and `end` dates are contractual
    /// and are emitted verbatim (QuantLib-style); snapping them silently moves
    /// the effective date and maturity.
    pub(super) fn nth_rolled(self, anchor: Date, n: i32) -> crate::Result<Option<Date>> {
        if n == 0 {
            return self.roll.apply(anchor).map(Some);
        }
        RollStepper::new(anchor, self.frequency, self.roll)?.nth(n)
    }

    /// Forward roll grid from `start`, closed by `end`; with `aligned`
    /// (`StubKind::None`), a grid that overshoots or runs out before `end` is
    /// an error. Alignment is against the actual roll grid, including EOM; a
    /// contractual maturity between grid points needs an explicit stub.
    fn gen_forward(self, aligned: bool) -> crate::Result<Vec<Date>> {
        let stepper = RollStepper::new(self.start, self.frequency, self.roll)?;
        let mut dates = Vec::with_capacity(self.estimated_date_count());
        dates.push(self.start);
        let mut i = 1_i32;
        loop {
            let dt = match stepper.nth(i)? {
                Some(dt) if dt < self.end => dt,
                last => {
                    if aligned && last != Some(self.end) {
                        return Err(crate::InputError::NonIntegerScheduleTenor.into());
                    }
                    push_if_new(&mut dates, self.end);
                    check_working_count(dates.len())?;
                    break;
                }
            };
            push_if_new(&mut dates, dt);
            check_working_count(dates.len())?;
            i = next_roll_index(i)?;
        }
        Ok(dates)
    }

    pub(super) fn gen_short_front(self) -> crate::Result<Vec<Date>> {
        let stepper = RollStepper::new(self.end, self.frequency, self.roll)?;
        let mut dates = Vec::with_capacity(self.estimated_date_count());
        dates.push(self.end);
        let mut i = 1_i32;
        loop {
            let dt = match stepper.nth(-i)? {
                Some(dt) if dt > self.start => dt,
                _ => {
                    push_if_new(&mut dates, self.start);
                    check_working_count(dates.len())?;
                    break;
                }
            };
            if dt < self.end {
                push_if_new(&mut dates, dt);
                check_working_count(dates.len())?;
            }
            i = next_roll_index(i)?;
        }
        dates.reverse();
        Ok(dates)
    }

    pub(super) fn gen_long_front(self) -> crate::Result<Vec<Date>> {
        // Regular anchors backward from `end` in a single pre-sized Vec;
        // `aligned` records whether the lowest anchor lands exactly on `start`.
        let stepper = RollStepper::new(self.end, self.frequency, self.roll)?;
        let mut dates = Vec::with_capacity(self.estimated_date_count());
        dates.push(self.end);
        let mut i = 1_i32;
        let aligned = loop {
            let Some(dt) = stepper.nth(-i)? else {
                break false;
            };
            if dt <= self.start {
                break dt == self.start;
            }
            if dt < self.end {
                push_if_new(&mut dates, dt);
                check_working_count(dates.len())?;
            }
            i = next_roll_index(i)?;
        };
        // Long front stub: merge the residual short stub with the first
        // regular period by dropping the lowest anchor.
        if !aligned && dates.len() > 1 {
            dates.pop();
        }
        push_if_new(&mut dates, self.start);
        check_working_count(dates.len())?;
        dates.reverse();
        Ok(dates)
    }

    pub(super) fn gen_long_back(self) -> crate::Result<Vec<Date>> {
        // Single forward pass from `start`, popping the final interior roll when
        // the contractual `end` does not align with the roll grid.
        let stepper = RollStepper::new(self.start, self.frequency, self.roll)?;
        let mut dates = Vec::with_capacity(self.estimated_date_count());
        dates.push(self.start);
        let mut i = 1_i32;
        let aligned = loop {
            match stepper.nth(i)? {
                Some(dt) if dt < self.end => {
                    push_if_new(&mut dates, dt);
                    check_working_count(dates.len())?;
                }
                last => break last == Some(self.end),
            }
            i = next_roll_index(i)?;
        };
        if !aligned && dates.len() > 1 {
            dates.pop();
        }
        push_if_new(&mut dates, self.end);
        check_working_count(dates.len())?;
        Ok(dates)
    }
}
