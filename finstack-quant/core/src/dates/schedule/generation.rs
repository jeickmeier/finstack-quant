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

/// Each roll is measured from the same anchor so short months cannot shift later rolls.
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
    tenor: Tenor,
    roll: GridMode,
    kind: RollStepperKind,
}

impl RollStepper {
    fn new(anchor: Date, tenor: Tenor, roll: GridMode) -> crate::Result<Self> {
        let kind = if let Some(months) = tenor.months() {
            RollStepperKind::Months {
                anchor_month_index: month_index(anchor),
                anchor_day: anchor.day(),
                step_months: i32::try_from(months).map_err(|_| tenor_overflow(tenor))?,
            }
        } else {
            let origin = i64::from(anchor.to_julian_day());
            RollStepperKind::Days {
                anchor_jdn: origin,
                min_delta: i64::from(Date::MIN.to_julian_day()) - origin,
                max_delta: i64::from(Date::MAX.to_julian_day()) - origin,
                step_days: i64::from(tenor.days().ok_or_else(|| tenor_overflow(tenor))?),
            }
        };
        Ok(Self { tenor, roll, kind })
    }

    #[inline]
    fn nth(&self, n: i32) -> crate::Result<Option<Date>> {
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
                let day = match self.roll {
                    GridMode::Natural => anchor_day.min(new_month.length(new_year)),
                    GridMode::EndOfMonth => new_month.length(new_year),
                    GridMode::QuarterlyImm => {
                        return crate::dates::third_wednesday(new_month, new_year).map(Some);
                    }
                };
                Date::from_calendar_date(new_year, new_month, day)
                    .map(Some)
                    .map_err(|_| {
                        crate::Error::Validation(
                            "month offset exceeds the supported date range".into(),
                        )
                    })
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
                // Only a natural grid accepts day and week tenors.
                Date::from_julian_day((anchor_jdn + days) as i32)
                    .map(Some)
                    .map_err(|_| {
                        crate::Error::Validation(
                            "day offset exceeds the supported date range".into(),
                        )
                    })
            }
        }
    }
}

impl GridMode {
    /// Reject a frequency this grid cannot carry: EOM needs a month/year
    /// tenor, quarterly IMM a whole number of quarters.
    fn check_frequency(self, frequency: Tenor) -> crate::Result<()> {
        match self {
            Self::Natural => Ok(()),
            Self::EndOfMonth => {
                if frequency.months().is_some() {
                    Ok(())
                } else {
                    Err(crate::Error::Validation(
                        "an end-of-month grid requires a month or year frequency".to_string(),
                    ))
                }
            }
            Self::QuarterlyImm => {
                if frequency
                    .months()
                    .is_some_and(|months| months.is_multiple_of(3))
                {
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

impl ScheduleSpec {
    fn estimated_date_count(&self) -> usize {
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
    fn is_front_stub(&self) -> bool {
        matches!(self.stub, StubKind::ShortFront | StubKind::LongFront)
    }

    /// Require the regular anchor side to lie on the selected grid
    /// (record CORE-CONVENTIONS-008 #5-#6): `start` for no-stub and back-stub
    /// policies, `end` for front-stub policies, and both for `None`. Only the
    /// declared stub side may be off-grid; no replacement anchor is searched.
    pub(super) fn check_grid_anchor(&self) -> crate::Result<()> {
        self.grid.check_frequency(self.frequency)?;
        let (name, on_grid): (&str, fn(Date) -> bool) = match self.grid {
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

    /// Generate regular rolls from the anchor toward the opposite endpoint.
    /// Front stubs start at maturity, so only the completed grid needs reversing.
    pub(super) fn generate_dates(&self) -> crate::Result<Vec<Date>> {
        let front = self.is_front_stub();
        let (anchor, endpoint, direction) = if front {
            (self.end, self.start, -1_i32)
        } else {
            (self.start, self.end, 1_i32)
        };
        let stepper = RollStepper::new(anchor, self.frequency, self.grid)?;
        let mut dates = Vec::with_capacity(self.estimated_date_count());
        dates.push(anchor);
        let mut index = direction;
        let aligned = loop {
            match stepper.nth(index)? {
                Some(date) if self.start < date && date < self.end => {
                    dates.push(date);
                    check_working_count(dates.len())?;
                }
                last => break last == Some(endpoint),
            }
            index = index
                .checked_add(direction)
                .ok_or_else(schedule_too_large_error)?;
        };

        if !aligned {
            match self.stub {
                StubKind::None => return Err(crate::InputError::NonIntegerScheduleTenor.into()),
                // Merge the partial period with its neighbour if one exists.
                StubKind::LongFront | StubKind::LongBack if dates.len() > 1 => {
                    dates.pop();
                }
                _ => {}
            }
        }
        dates.push(endpoint);
        check_final_count(dates.len())?;
        if front {
            dates.reverse();
        }
        Ok(dates)
    }
}
