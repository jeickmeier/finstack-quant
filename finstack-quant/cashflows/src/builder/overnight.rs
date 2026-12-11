//! Reusable overnight observation schedules and rate replay.
//!
//! This module compiles the calendar part of an overnight coupon once. The
//! resulting schedule can then replay historical, projected, or simulated
//! observation rates for the full accrual period or for a partial accrual that
//! ends on an exercise date.
//!
//! This is the overnight engine of the cashflow builder (bonds, term loans,
//! structured coupons) and the bond LSMC pricer. Swap-style instruments (IRS,
//! basis, cross-currency, futures, cap/floor, TRS, revolver) compound through
//! `finstack_quant_valuations_core::instruments::pricing::overnight` instead,
//! which also implements lookback, observation shift and lockout. The two
//! differ in at least one convention: the IRS path snaps accrual endpoints to
//! business days before compounding, while this module carries a non-business
//! start as a leading slice. Mirror convention changes in both.

use finstack_quant_core::dates::{Date, DateExt, DayCount, HolidayCalendar};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::FIXING_PREFIX;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::{Error, FxHashMap, InputError, Result};
use std::sync::Arc;

use super::compiler::FloatSchedule;
use super::index_conventions::ResolvedTermConventions;
use super::periods::{SchedulePeriod, compute_reset_date};
use super::rate_helpers::{
    FloatingRateParams, apply_bp_bounds, calculate_floating_rate, observed_published_fixing,
    project_overnight_rate,
};
use super::specs::{FloatingLegCompounding, OvernightIndexConstraintApplication};
use crate::fixings::ProjectedFixing;

/// One dated observation and the calendar-day interval that it weights.
///
/// `observation_date` identifies the fixing supplied to the replay callback.
/// `weight_start..weight_end` identifies the half-open interval over which that
/// fixing accrues. These differ under lookback, and both weight dates move
/// under observation shift. The benchmark value interval ends at the next
/// fixing business day independently of the coupon weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OvernightObservationSlice {
    /// Business date whose overnight fixing or simulated rate is observed.
    pub observation_date: Date,
    /// Exclusive maturity of the benchmark loan, before any coupon clipping.
    pub observation_end: Date,
    /// Inclusive start of the interval weighted by this observation.
    pub weight_start: Date,
    /// Exclusive end of the interval weighted by this observation.
    pub weight_end: Date,
    /// Number of calendar days in `weight_start..weight_end`.
    pub weight_days: u32,
}

/// Annualization basis (days per year) of an overnight compounding day count.
///
/// # Arguments
///
/// * `day_count` - Overnight index day count; `Act360` and `Act365F` are the
///   only compounding conventions supported.
///
/// # Errors
///
/// Returns `Error::Validation` for any other day count.
pub fn overnight_day_count_basis(day_count: DayCount) -> Result<f64> {
    match day_count {
        DayCount::Act360 => Ok(360.0),
        DayCount::Act365F => Ok(365.0),
        other => Err(Error::Validation(format!(
            "overnight compounding requires Act360 or Act365F; got {other:?}"
        ))),
    }
}

/// Index-floor and index-cap policy applied during overnight replay.
///
/// Bounds are expressed in basis points and apply to the index component
/// before coupon spread, gearing, or all-in constraints. `Daily` constrains
/// every observed rate before aggregation; `Period` constrains the aggregated
/// period index rate once.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OvernightRateConstraints {
    /// Whether index bounds apply to each daily observation or to the final
    /// period index rate.
    pub application: OvernightIndexConstraintApplication,
    /// Optional index floor in basis points; `Some(300.0)` means 3%.
    pub index_floor_bp: Option<f64>,
    /// Optional index cap in basis points; `Some(500.0)` means 5%.
    pub index_cap_bp: Option<f64>,
}

/// Rates and weight returned by an overnight observation replay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OvernightRateReplay {
    /// Annualized period index rate before any daily or period index bounds,
    /// expressed as a decimal rate.
    pub projected_rate: f64,
    /// Annualized period index rate after the configured index bounds,
    /// expressed as a decimal rate.
    pub constrained_rate: f64,
    /// Calendar days in the replayed observation-weight window.
    pub weight_days: u32,
}

/// Stack-resident transactional state advanced by `advance()` and `replay()`.
#[derive(Debug, Clone, Copy)]
struct AccumulatorCore {
    accrued_through: Date,
    weight_end: Date,
    day_count_basis: f64,
    constraints: OvernightRateConstraints,
    is_simple: bool,
    daily_constraints: bool,
    projected_accumulator: f64,
    constrained_accumulator: f64,
    observed_any: bool,
    active_slice: Option<AccumulatedSlice>,
    next_slice_idx: usize,
}

/// Cloneable state for incremental overnight-rate replay.
///
/// The accumulator lets path-dependent pricers checkpoint a partially accrued
/// coupon and resume it without replaying earlier observations. It preserves
/// the exact simple-versus-compounded and daily-versus-period constraint
/// semantics of [`OvernightObservationSchedule::advance`].
#[derive(Debug, Clone)]
pub struct OvernightRateAccumulator {
    observations: Arc<[OvernightObservationSlice]>,
    accrual_start: Date,
    contractual_end: Date,
    observation_start: Date,
    core: AccumulatorCore,
}

#[derive(Debug, Clone, Copy)]
struct AccumulatedSlice {
    index: usize,
    projected_rate: f64,
    constrained_rate: f64,
    weight_days: u32,
}

/// Calendar-compiled overnight observations for one contractual accrual period.
///
/// The schedule encodes in-arrears, lookback, lockout, and observation-shift
/// date semantics. It contains no market data, so callers can reuse it across
/// deterministic projections and stochastic paths.
#[derive(Debug, Clone)]
pub struct OvernightObservationSchedule {
    method: FloatingLegCompounding,
    accrual_start: Date,
    accrual_end: Date,
    observation_start: Date,
    observations: Arc<[OvernightObservationSlice]>,
    observation_cutoffs: Option<Vec<Date>>,
}

impl OvernightObservationSchedule {
    /// Compile one accrual period into dated, weighted overnight observations.
    ///
    /// Lookback moves each fixing date while retaining accrual-date weights.
    /// Observation shift moves both the observation window and its weights.
    /// Lockout freezes the final observations at the preceding fixing. Its
    /// boundary belongs to the full contractual period, so partial replay
    /// does not introduce an earlier cut-off.
    ///
    /// # Arguments
    ///
    /// * `accrual_start` - Inclusive contractual accrual start date.
    /// * `accrual_end` - Exclusive contractual accrual end date; it must be on
    ///   or after `accrual_start`.
    /// * `method` - Overnight aggregation and observation-date convention.
    /// * `calendar` - Fixing calendar used for business-day lookback, lockout,
    ///   observation shift, and weekend or holiday carry.
    ///
    /// # Returns
    ///
    /// A market-data-independent schedule reusable for full and partial rate
    /// replay.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for reversed dates, convention day counts
    /// larger than `i32::MAX`, or a positive accrual period whose shifted
    /// observation endpoints coincide. The latter can occur when both accrual
    /// endpoints fall in the same weekend or holiday closure; no annualized
    /// rate is defined for that empty observation window. Calendar date errors
    /// propagate unchanged.
    pub fn compile(
        accrual_start: Date,
        accrual_end: Date,
        method: FloatingLegCompounding,
        calendar: &dyn HolidayCalendar,
    ) -> Result<Self> {
        if accrual_end < accrual_start {
            return Err(Error::Validation(format!(
                "overnight accrual end {accrual_end} precedes start {accrual_start}"
            )));
        }
        if !method.is_overnight() {
            return Err(Error::Validation(
                "overnight observation schedule requires an overnight compounding \
                 method, got simple"
                    .to_string(),
            ));
        }

        let observation_shift = match method {
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => {
                i32::try_from(shift_days).map_err(|_| {
                    Error::Validation(format!(
                        "observation shift_days = {shift_days} exceeds i32::MAX"
                    ))
                })?
            }
            _ => 0,
        };
        let observation_start = accrual_start.add_business_days(-observation_shift, calendar)?;
        let observation_end = accrual_end.add_business_days(-observation_shift, calendar)?;
        if accrual_end > accrual_start && observation_end <= observation_start {
            return Err(Error::Validation(format!(
                "positive overnight accrual period [{accrual_start}, {accrual_end}) has an empty \
                 shifted observation window [{observation_start}, {observation_end}); use \
                 accrual endpoints with a positive observation interval"
            )));
        }

        let lookback_days = match method {
            FloatingLegCompounding::CompoundedInArrears { lookback_days } => lookback_days,
            _ => 0,
        };
        let (mut observations, observation_cutoffs) = if observation_shift > 0 {
            let business_days =
                OvernightBusinessDays::build(observation_start, accrual_end, 1, calendar)?;
            let obs = compile_slices_from_days(
                &business_days,
                observation_start,
                observation_end,
                lookback_days,
                calendar,
            )?;
            let cutoffs = build_observation_cutoffs(
                &business_days,
                accrual_start,
                accrual_end,
                observation_shift,
            )?;
            (obs, Some(cutoffs))
        } else {
            let lead_days = lookback_days.saturating_add(1);
            let business_days = OvernightBusinessDays::build(
                observation_start,
                observation_end,
                lead_days,
                calendar,
            )?;
            let obs = compile_slices_from_days(
                &business_days,
                observation_start,
                observation_end,
                lookback_days,
                calendar,
            )?;
            let _ = non_negative_days(accrual_start, accrual_end, "accrual period")?;
            (obs, None)
        };

        if let FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } = method {
            apply_lockout(&mut observations, cutoff_days)?;
        }

        Ok(Self {
            method,
            accrual_start,
            accrual_end,
            observation_start,
            observations: observations.into(),
            observation_cutoffs,
        })
    }

    /// Return the full-period dated observation slices in ascending weight order.
    ///
    /// # Returns
    ///
    /// The compiled observations. A positive observation window containing no fixing
    /// business day carries the preceding business-day fixing. A zero-length
    /// accrual window returns an empty slice.
    pub fn observations(&self) -> &[OvernightObservationSlice] {
        &self.observations
    }

    pub(crate) fn accrual_period(&self) -> (Date, Date) {
        (self.accrual_start, self.accrual_end)
    }

    /// Start a cloneable incremental replay at the contractual accrual start.
    ///
    /// # Arguments
    ///
    /// * `day_count_basis` - Annual overnight basis in days, normally `360.0`
    ///   for SOFR or EURSTR and `365.0` for SONIA.
    /// * `constraints` - Index floor/cap bounds and their daily-versus-period
    ///   application convention; bound values are in basis points.
    ///
    /// # Returns
    ///
    /// An empty replay state that can be cloned at Monte Carlo checkpoints and
    /// advanced with [`Self::advance`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when the basis is not positive and finite
    /// or a supplied floor/cap is not finite.
    pub fn accumulator(
        &self,
        day_count_basis: f64,
        constraints: OvernightRateConstraints,
    ) -> Result<OvernightRateAccumulator> {
        validate_replay_config(day_count_basis, constraints)?;
        Ok(OvernightRateAccumulator {
            observations: Arc::clone(&self.observations),
            accrual_start: self.accrual_start,
            contractual_end: self.accrual_end,
            observation_start: self.observation_start,
            core: AccumulatorCore::new(
                self.accrual_start,
                self.observation_start,
                day_count_basis,
                constraints,
                matches!(self.method, FloatingLegCompounding::SimpleAverage),
            ),
        })
    }

    /// Advance a partial replay without revisiting completed observations.
    ///
    /// The update is transactional: if the callback or validation fails,
    /// `accumulator` retains its prior state. A clipped carry slice reuses its
    /// observed one-day fixing as its calendar weight grows; the callback is
    /// not invoked again for that slice.
    ///
    /// # Arguments
    ///
    /// * `accumulator` - State returned by [`Self::accumulator`] for this same
    ///   compiled schedule.
    /// * `accrual_end` - New inclusive replay endpoint. It must not precede the
    ///   endpoint already stored in `accumulator` or exceed the contractual end.
    /// * `observation_rate` - Callback returning the decimal annual rate for a
    ///   supplied dated observation slice.
    ///
    /// # Returns
    ///
    /// The projected and constrained annualized rates through `accrual_end`,
    /// plus the accumulated observation-weight days.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a mismatched accumulator, a reversed
    /// or out-of-period endpoint, or a positive accrued interval whose shifted
    /// observation window is empty. Callback errors propagate unchanged.
    pub fn advance<F>(
        &self,
        accumulator: &mut OvernightRateAccumulator,
        accrual_end: Date,
        mut observation_rate: F,
    ) -> Result<OvernightRateReplay>
    where
        F: FnMut(&OvernightObservationSlice) -> Result<f64>,
    {
        if accumulator.accrual_start != self.accrual_start
            || accumulator.contractual_end != self.accrual_end
            || !Arc::ptr_eq(&accumulator.observations, &self.observations)
        {
            return Err(Error::Validation(
                "overnight accumulator belongs to a different observation schedule".to_string(),
            ));
        }
        let mut next_core = accumulator.core;
        let result = self.advance_core(&mut next_core, accrual_end, &mut observation_rate)?;
        accumulator.core = next_core;
        Ok(result)
    }

    fn advance_core<F>(
        &self,
        core: &mut AccumulatorCore,
        accrual_end: Date,
        observation_rate: &mut F,
    ) -> Result<OvernightRateReplay>
    where
        F: FnMut(&OvernightObservationSlice) -> Result<f64>,
    {
        if accrual_end < core.accrued_through || accrual_end > self.accrual_end {
            return Err(Error::Validation(format!(
                "overnight incremental replay end {accrual_end} must lie in [{}, {}]",
                core.accrued_through, self.accrual_end
            )));
        }
        if accrual_end == core.accrued_through {
            return core.result(self.observation_start);
        }
        let new_weight_end = match &self.observation_cutoffs {
            None => accrual_end,
            Some(cutoffs) => {
                let offset_days =
                    non_negative_days(self.accrual_start, accrual_end, "partial accrual")?;
                let offset = usize::try_from(offset_days).map_err(|_| {
                    Error::Validation(format!(
                        "overnight partial accrual spans too many days: {offset_days}"
                    ))
                })?;
                cutoffs.get(offset).copied().ok_or_else(|| {
                    Error::Validation(format!(
                        "overnight replay end {accrual_end} is outside the compiled cutoff grid"
                    ))
                })?
            }
        };
        if accrual_end > self.accrual_start && new_weight_end <= self.observation_start {
            return Err(Error::Validation(format!(
                "positive overnight accrual through {accrual_end} has an empty shifted \
                 observation window; no annualized rate is defined"
            )));
        }
        let old_weight_end = core.weight_end;
        let first = core.next_slice_idx;
        for (index, full_slice) in self.observations.iter().enumerate().skip(first) {
            if full_slice.weight_start >= new_weight_end {
                break;
            }
            let clipped_end = full_slice.weight_end.min(new_weight_end);
            if clipped_end <= old_weight_end.max(full_slice.weight_start) {
                continue;
            }
            let continuing = core.active_slice.filter(|active| active.index == index);
            // One fixing contributes one simple-interest factor, including weekend carry.
            if let Some(active) = continuing {
                core.remove(active);
            }
            let is_full = clipped_end == full_slice.weight_end;
            let weight_days = if is_full {
                full_slice.weight_days
            } else {
                positive_days(full_slice.weight_start, clipped_end, "observation slice")?
            };
            let (rate, constrained) = if let Some(active) = continuing {
                (active.projected_rate, active.constrained_rate)
            } else {
                let rate = if is_full {
                    observation_rate(full_slice)?
                } else {
                    let mut slice = *full_slice;
                    slice.weight_end = clipped_end;
                    slice.weight_days = weight_days;
                    observation_rate(&slice)?
                };
                let constrained = if core.daily_constraints {
                    apply_bp_bounds(
                        rate,
                        core.constraints.index_floor_bp,
                        core.constraints.index_cap_bp,
                    )
                } else {
                    rate
                };
                if !rate.is_finite() {
                    return Err(Error::Validation(format!(
                        "overnight observation {} returned a non-finite rate",
                        full_slice.observation_date
                    )));
                }
                (rate, constrained)
            };
            core.add(rate, constrained, weight_days)?;
            if is_full {
                core.active_slice = None;
                core.next_slice_idx = index + 1;
            } else {
                core.active_slice = Some(AccumulatedSlice {
                    index,
                    projected_rate: rate,
                    constrained_rate: constrained,
                    weight_days,
                });
                core.next_slice_idx = index;
            }
        }

        core.accrued_through = accrual_end;
        core.weight_end = new_weight_end;
        core.result(self.observation_start)
    }
}

impl AccumulatorCore {
    #[inline]
    fn new(
        accrual_start: Date,
        observation_start: Date,
        day_count_basis: f64,
        constraints: OvernightRateConstraints,
        is_simple: bool,
    ) -> Self {
        let initial_acc = if is_simple { 0.0 } else { 1.0 };
        let daily_constraints = constraints.application
            == OvernightIndexConstraintApplication::Daily
            && (constraints.index_floor_bp.is_some() || constraints.index_cap_bp.is_some());
        Self {
            accrued_through: accrual_start,
            weight_end: observation_start,
            day_count_basis,
            constraints,
            is_simple,
            daily_constraints,
            projected_accumulator: initial_acc,
            constrained_accumulator: initial_acc,
            observed_any: false,
            active_slice: None,
            next_slice_idx: 0,
        }
    }

    #[inline]
    fn add(&mut self, projected_rate: f64, constrained_rate: f64, weight_days: u32) -> Result<()> {
        let weight = f64::from(weight_days);
        if self.is_simple {
            self.projected_accumulator += projected_rate * weight;
            if self.daily_constraints {
                self.constrained_accumulator += constrained_rate * weight;
            }
        } else {
            let projected_factor = 1.0 + projected_rate * weight / self.day_count_basis;
            if self.daily_constraints {
                let constrained_factor = 1.0 + constrained_rate * weight / self.day_count_basis;
                if !projected_factor.is_finite()
                    || !constrained_factor.is_finite()
                    || projected_factor <= 0.0
                    || constrained_factor <= 0.0
                {
                    return Err(Error::Validation(format!(
                        "overnight compounded observation factor must be positive and finite, got projected={projected_factor}, constrained={constrained_factor}"
                    )));
                }
                self.projected_accumulator *= projected_factor;
                self.constrained_accumulator *= constrained_factor;
            } else {
                if !projected_factor.is_finite() || projected_factor <= 0.0 {
                    return Err(Error::Validation(format!(
                        "overnight compounded observation factor must be positive and finite, got projected={projected_factor}, constrained={projected_factor}"
                    )));
                }
                self.projected_accumulator *= projected_factor;
            }
        }
        self.observed_any = true;
        Ok(())
    }

    #[inline]
    fn remove(&mut self, slice: AccumulatedSlice) {
        let weight = f64::from(slice.weight_days);
        if self.is_simple {
            self.projected_accumulator -= slice.projected_rate * weight;
            if self.daily_constraints {
                self.constrained_accumulator -= slice.constrained_rate * weight;
            }
        } else {
            self.projected_accumulator /=
                1.0 + slice.projected_rate * weight / self.day_count_basis;
            if self.daily_constraints {
                self.constrained_accumulator /=
                    1.0 + slice.constrained_rate * weight / self.day_count_basis;
            }
        }
    }

    fn result(&self, observation_start: Date) -> Result<OvernightRateReplay> {
        let weight_days = non_negative_days(
            observation_start,
            self.weight_end,
            "observation-weight period",
        )?;
        if weight_days == 0 {
            return Ok(OvernightRateReplay {
                projected_rate: 0.0,
                constrained_rate: 0.0,
                weight_days: 0,
            });
        }
        if !self.observed_any {
            return Err(Error::Validation(format!(
                "overnight replay through {} contains no business-day observations",
                self.accrued_through
            )));
        }
        let projected_rate = annualize(
            self.projected_accumulator,
            self.is_simple,
            weight_days,
            self.day_count_basis,
        );
        let constrained_rate = match self.constraints.application {
            OvernightIndexConstraintApplication::Daily if self.daily_constraints => annualize(
                self.constrained_accumulator,
                self.is_simple,
                weight_days,
                self.day_count_basis,
            ),
            OvernightIndexConstraintApplication::Daily => projected_rate,
            OvernightIndexConstraintApplication::Period => apply_bp_bounds(
                projected_rate,
                self.constraints.index_floor_bp,
                self.constraints.index_cap_bp,
            ),
        };
        if !projected_rate.is_finite() || !constrained_rate.is_finite() {
            return Err(Error::Validation(
                "overnight aggregation produced a non-finite period rate".into(),
            ));
        }
        Ok(OvernightRateReplay {
            projected_rate,
            constrained_rate,
            weight_days,
        })
    }
}

impl OvernightRateAccumulator {
    pub(crate) fn accrued_through(&self) -> Date {
        self.core.accrued_through
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.core.accrued_through == self.contractual_end
    }

    /// Return the replay result through the accumulator's current endpoint.
    ///
    /// # Returns
    ///
    /// The projected and constrained annualized rates plus accumulated
    /// observation-weight days. A newly created accumulator returns zero rates
    /// and zero weight.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if a non-empty accrued interval contains
    /// no compiled business-day observation.
    pub(crate) fn result(&self) -> Result<OvernightRateReplay> {
        self.core.result(self.observation_start)
    }
}

#[derive(Debug)]
struct OvernightBusinessDays {
    days: Vec<Date>,
}

impl OvernightBusinessDays {
    fn build(
        window_start: Date,
        window_end: Date,
        lead_business_days: u32,
        calendar: &dyn HolidayCalendar,
    ) -> Result<Self> {
        let lead = i32::try_from(lead_business_days).map_err(|_| {
            Error::Validation(format!(
                "lookback lead = {lead_business_days} exceeds i32::MAX"
            ))
        })?;
        let earliest = window_start.add_business_days(-lead, calendar)?;
        let span = non_negative_days(earliest, window_end, "overnight observation window")?;
        let capacity = usize::try_from(u64::from(span) * 5 / 7 + 8).unwrap_or(usize::MAX);
        let mut days = Vec::with_capacity(capacity);
        let mut cursor = earliest;
        while cursor < window_end {
            if calendar.is_business_day(cursor)? {
                days.push(cursor);
            }
            cursor += time::Duration::days(1);
        }
        Ok(Self { days })
    }

    fn cursor_at_or_after(&self, date: Date) -> usize {
        self.days.partition_point(|day| *day < date)
    }
}

fn build_observation_cutoffs(
    business_days: &OvernightBusinessDays,
    accrual_start: Date,
    accrual_end: Date,
    observation_shift: i32,
) -> Result<Vec<Date>> {
    let accrual_days = non_negative_days(accrual_start, accrual_end, "accrual period")?;
    let cutoff_capacity = usize::try_from(accrual_days)
        .unwrap_or(usize::MAX)
        .saturating_add(1);
    let shift = usize::try_from(observation_shift).map_err(|_| {
        Error::Validation(format!(
            "observation shift_days = {observation_shift} must be non-negative"
        ))
    })?;
    let mut observation_cutoffs = Vec::with_capacity(cutoff_capacity);
    let mut p = business_days.cursor_at_or_after(accrual_start);
    let mut cutoff = accrual_start;
    loop {
        let idx = p
            .checked_sub(shift)
            .ok_or_else(|| insufficient_lookback_window(shift, cutoff))?;
        let shifted = *business_days
            .days
            .get(idx)
            .ok_or_else(|| insufficient_lookback_window(shift, cutoff))?;
        observation_cutoffs.push(shifted);
        if cutoff == accrual_end {
            break;
        }
        if business_days.days.get(p).copied() == Some(cutoff) {
            p += 1;
        }
        cutoff += time::Duration::days(1);
    }
    Ok(observation_cutoffs)
}

fn compile_slices_from_days(
    business_days: &OvernightBusinessDays,
    window_start: Date,
    window_end: Date,
    lookback_days: u32,
    calendar: &dyn HolidayCalendar,
) -> Result<Vec<OvernightObservationSlice>> {
    let mut ordinal = business_days.cursor_at_or_after(window_start);
    let end_ordinal = if window_start < window_end {
        business_days.cursor_at_or_after(window_end)
    } else {
        ordinal
    };
    let lookback = usize::try_from(lookback_days).unwrap_or(usize::MAX);
    let has_leading =
        window_start < window_end && business_days.days.get(ordinal).copied() != Some(window_start);
    let obs_cap = end_ordinal
        .saturating_sub(ordinal)
        .saturating_add(usize::from(has_leading));
    let mut observations = Vec::with_capacity(obs_cap);

    if has_leading {
        let back = lookback.saturating_add(1);
        let obs_idx = ordinal
            .checked_sub(back)
            .ok_or_else(|| insufficient_lookback_window(back, window_start))?;
        let preceding = *business_days
            .days
            .get(obs_idx)
            .ok_or_else(|| insufficient_lookback_window(back, window_start))?;
        let observation_end = match business_days.days.get(obs_idx + 1).copied() {
            Some(next_bday) => next_bday,
            None => preceding.add_business_days(1, calendar)?,
        };
        let first_business = business_days
            .days
            .get(ordinal)
            .copied()
            .unwrap_or(window_end);
        let weight_end = first_business.min(window_end);
        observations.push(OvernightObservationSlice {
            observation_date: preceding,
            observation_end,
            weight_start: window_start,
            weight_end,
            weight_days: positive_days(
                window_start,
                weight_end,
                "leading overnight observation slice",
            )?,
        });
    }

    while ordinal < end_ordinal {
        let current = business_days.days[ordinal];
        let weight_end = business_days
            .days
            .get(ordinal + 1)
            .copied()
            .map_or(window_end, |next_bday| next_bday.min(window_end));
        let obs_idx = ordinal
            .checked_sub(lookback)
            .ok_or_else(|| insufficient_lookback_window(lookback, current))?;
        let observation_date = *business_days
            .days
            .get(obs_idx)
            .ok_or_else(|| insufficient_lookback_window(lookback, current))?;
        let observation_end = match business_days.days.get(obs_idx + 1).copied() {
            Some(next_bday) => next_bday,
            None => observation_date.add_business_days(1, calendar)?,
        };
        let weight_days = positive_days(current, weight_end, "overnight observation slice")?;
        observations.push(OvernightObservationSlice {
            observation_date,
            observation_end,
            weight_start: current,
            weight_end,
            weight_days,
        });
        ordinal += 1;
    }

    Ok(observations)
}

fn apply_lockout(observations: &mut [OvernightObservationSlice], lockout_days: u32) -> Result<()> {
    if lockout_days == 0 {
        return Ok(());
    }
    let lockout = usize::try_from(lockout_days).unwrap_or(usize::MAX);
    if lockout >= observations.len() {
        return Err(Error::Validation(
            "lockout must leave at least one preceding fixing".into(),
        ));
    }
    let lockout_start = observations.len() - lockout;
    let source = observations[lockout_start - 1];
    for observation in &mut observations[lockout_start..] {
        observation.observation_date = source.observation_date;
        observation.observation_end = source.observation_end;
    }
    Ok(())
}

fn non_negative_days(start: Date, end: Date, label: &str) -> Result<u32> {
    u32::try_from((end - start).whole_days()).map_err(|_| {
        Error::Validation(format!(
            "{label} end {end} must be on or after start {start} and fit in u32 days"
        ))
    })
}

fn positive_days(start: Date, end: Date, label: &str) -> Result<u32> {
    let days = non_negative_days(start, end, label)?;
    if days == 0 {
        return Err(Error::Validation(format!(
            "{label} [{start}, {end}) must have positive length"
        )));
    }
    Ok(days)
}

fn insufficient_lookback_window(back: usize, date: Date) -> Error {
    Error::Validation(format!(
        "overnight observation window lacks {back} business days of history before {date}"
    ))
}

fn validate_replay_config(
    day_count_basis: f64,
    constraints: OvernightRateConstraints,
) -> Result<()> {
    if !day_count_basis.is_finite() || day_count_basis <= 0.0 {
        return Err(Error::Validation(format!(
            "overnight replay day_count_basis must be positive and finite, got {day_count_basis}"
        )));
    }
    validate_constraints(constraints)
}

fn validate_constraints(constraints: OvernightRateConstraints) -> Result<()> {
    for (name, bound) in [
        ("index_floor_bp", constraints.index_floor_bp),
        ("index_cap_bp", constraints.index_cap_bp),
    ] {
        if bound.is_some_and(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "overnight replay {name} must be finite when supplied"
            )));
        }
    }
    if let (Some(floor), Some(cap)) = (constraints.index_floor_bp, constraints.index_cap_bp)
        && floor > cap
    {
        return Err(Error::Validation(format!(
            "overnight replay index floor {floor} bp exceeds index cap {cap} bp"
        )));
    }
    Ok(())
}

#[inline]
fn annualize(accumulator: f64, is_simple: bool, total_days: u32, basis: f64) -> f64 {
    if is_simple {
        accumulator / f64::from(total_days)
    } else {
        (accumulator - 1.0) * basis / f64::from(total_days)
    }
}

/// Consecutive-day factor cache for overnight forward curve projections.
///
/// Reuses `P(d_{k+1})` from slice `k` as `P(d_{k+1})` for slice `k + 1` on
/// strictly monotone actual-day clocks (`Act360`, `Act365F`, `ActAct`) while
/// preserving bit-exact `ForwardCurve::rate_between_dates` arithmetic.
pub(crate) struct OvernightCurveCache<'a> {
    curve: &'a ForwardCurve,
    fast_clock: bool,
    last: Option<(Date, f64)>,
}

impl<'a> OvernightCurveCache<'a> {
    pub(crate) fn new(curve: &'a ForwardCurve) -> Self {
        let fast_clock = matches!(
            curve.day_count(),
            DayCount::Act360 | DayCount::Act365F | DayCount::ActAct
        );
        Self {
            curve,
            fast_clock,
            last: None,
        }
    }

    #[inline]
    pub(crate) fn project_rate(
        &mut self,
        start: Date,
        end: Date,
        day_count_basis: f64,
    ) -> Result<f64> {
        if !self.fast_clock
            || end <= start
            || (day_count_basis.to_bits() != 360.0_f64.to_bits()
                && day_count_basis.to_bits() != 365.0_f64.to_bits())
        {
            return project_overnight_rate(self.curve, start, end, day_count_basis);
        }
        let alpha = (end - start).whole_days() as f64 / day_count_basis;
        if !alpha.is_finite() || alpha <= 0.0 {
            return project_overnight_rate(self.curve, start, end, day_count_basis);
        }
        let p1 = match self.last {
            Some((cached_date, cached_df)) if cached_date == start => cached_df,
            _ => self.curve.df_on_date(start)?,
        };
        let p2 = self.curve.df_on_date(end)?;
        self.last = Some((end, p2));
        if p1.to_bits() == p2.to_bits() {
            return Ok(0.0);
        }
        if p1 >= 1e-290 && p2 >= 1e-290 {
            let q = p1 / p2;
            if (0.5..=2.0).contains(&q) {
                let ell = ((p1 - p2) / p2).ln_1p();
                if ell.is_finite() {
                    if ell == 0.0 {
                        return Ok(0.0);
                    }
                    let expm1 = ell.exp_m1();
                    if expm1.is_finite() && !(ell < 0.0 && expm1 <= -1.0) {
                        let rate = expm1 / alpha;
                        if rate.is_finite()
                            && rate != 0.0
                            && !(rate < 0.0 && rate.mul_add(alpha, 1.0) <= 0.0)
                        {
                            return Ok(rate);
                        }
                    }
                }
            }
        }
        project_overnight_rate(self.curve, start, end, day_count_basis)
    }
}

/// Hoisted per-schedule overnight fixing and forward-projection resolver.
pub(crate) struct OvernightRateResolver<'a> {
    conventions: &'a ResolvedTermConventions,
    index_id: &'a str,
    day_count_basis: f64,
    as_of: Date,
    published_today: bool,
    raw_fixings: Option<&'a ScalarTimeSeries>,
    valid_fixings: Option<&'a ScalarTimeSeries>,
    curve_cache: Option<OvernightCurveCache<'a>>,
}

impl<'a> OvernightRateResolver<'a> {
    pub(crate) fn new(
        schedule: &'a FloatSchedule,
        day_count_basis: f64,
        resolved: (Option<&'a ForwardCurve>, Option<&'a ScalarTimeSeries>),
        cutoff: (Option<Date>, Option<&'a MarketContext>),
    ) -> Result<Self> {
        let (curve, _) = resolved;
        let forward_curve_id = schedule.spec.rate_spec.forward_curve_id.as_str();
        let index_id = schedule.spec.rate_spec.index_id.as_str();
        let as_of = cutoff
            .0
            .or_else(|| curve.map(ForwardCurve::base_date))
            .ok_or_else(|| InputError::NotFound {
                id: format!(
                    "valuation cutoff or forward curve '{forward_curve_id}' for {index_id}"
                ),
            })?;
        let published_today = cutoff
            .1
            .is_some_and(|market| market.get_fixing_published(index_id, as_of));
        Ok(Self::from_resolved(
            schedule,
            day_count_basis,
            resolved,
            as_of,
            published_today,
        ))
    }

    pub(crate) fn from_resolved(
        schedule: &'a FloatSchedule,
        day_count_basis: f64,
        resolved: (Option<&'a ForwardCurve>, Option<&'a ScalarTimeSeries>),
        as_of: Date,
        published_today: bool,
    ) -> Self {
        let (curve, fixings) = resolved;
        let index_id = schedule.spec.rate_spec.index_id.as_str();
        let valid_fixings = fixings.filter(|series| {
            !index_id.is_empty()
                && index_id.trim() == index_id
                && !index_id.starts_with(FIXING_PREFIX)
                && series.id().as_str() == schedule.term_conventions.fixing_series_id.as_str()
        });
        Self {
            conventions: &schedule.term_conventions,
            index_id,
            day_count_basis,
            as_of,
            published_today,
            raw_fixings: fixings,
            valid_fixings,
            curve_cache: curve.map(OvernightCurveCache::new),
        }
    }

    #[inline]
    fn series_id(&self) -> &'a str {
        self.conventions.fixing_series_id.as_str()
    }

    #[inline]
    pub(crate) fn resolve_rate(&mut self, value_date: Date, maturity: Date) -> Result<f64> {
        let publication = self.conventions.publication_date(value_date)?;
        if publication < self.as_of || (publication == self.as_of && self.published_today) {
            if let Some(series) = self.valid_fixings
                && let Ok(value) = series.get_value_exact(value_date)
            {
                return Ok(value);
            }
            if let Some(fixing) = observed_published_fixing(
                value_date,
                publication,
                self.raw_fixings,
                self.index_id,
                self.as_of,
                self.published_today,
            )? {
                return Ok(fixing);
            }
        }
        let cache = self
            .curve_cache
            .as_mut()
            .ok_or_else(|| InputError::NotFound {
                id: format!(
                    "forward curve for unpublished {} observation on {value_date}",
                    self.index_id
                ),
            })?;
        cache.project_rate(value_date, maturity, self.day_count_basis)
    }
}

#[inline]
fn overnight_period_rate_adjustment(
    final_index_rate: f64,
    application: OvernightIndexConstraintApplication,
    params: &FloatingRateParams,
) -> f64 {
    let has_period_index_bounds = application == OvernightIndexConstraintApplication::Period
        && (params.index_floor_bp.is_some() || params.index_cap_bp.is_some());
    let has_all_in_bounds = params.all_in_floor_bp.is_some() || params.all_in_cap_bp.is_some();
    if !has_period_index_bounds && !has_all_in_bounds {
        return 0.0;
    }
    let mut affine_params = params.clone();
    affine_params.index_floor_bp = None;
    affine_params.index_cap_bp = None;
    affine_params.all_in_floor_bp = None;
    affine_params.all_in_cap_bp = None;
    let mut final_params = params.clone();
    if application == OvernightIndexConstraintApplication::Daily {
        final_params.index_floor_bp = None;
        final_params.index_cap_bp = None;
    }
    (calculate_floating_rate(final_index_rate, &final_params)
        - calculate_floating_rate(final_index_rate, &affine_params))
        / params.gearing
}

/// Single-pass streaming projection for a single full-period overnight coupon.
///
/// Eliminates intermediate `OvernightObservationSchedule`, `Arc`, cutoff grid,
/// `FxHashMap`, and `OvernightRateAccumulator` allocations while preserving
/// exact 0-ULP arithmetic, validation precedence, and lockout deduplication.
pub(crate) fn project_single_overnight_period<'a>(
    schedule: &'a FloatSchedule,
    parent: &SchedulePeriod,
    segment_yf: f64,
    resolved: (Option<&'a ForwardCurve>, Option<&'a ScalarTimeSeries>),
    cutoff: (Option<Date>, Option<&'a MarketContext>),
    resolver_slot: &mut Option<OvernightRateResolver<'a>>,
    mut projected_fixings: Option<&mut Vec<ProjectedFixing>>,
) -> Result<(Date, f64, f64)> {
    let spec = &schedule.spec;
    let method = spec
        .rate_spec
        .compounding
        .filter(FloatingLegCompounding::is_overnight)
        .ok_or_else(|| {
            Error::Validation(
                "overnight observation schedule requires an overnight compounding \
                 method, got simple"
                    .to_string(),
            )
        })?;
    let reset_date = if spec.rate_spec.reset_lag_days == 0 {
        parent.accrual_start
    } else {
        compute_reset_date(
            parent.accrual_start,
            spec.rate_spec.reset_lag_days,
            spec.schedule.business_day_convention,
            schedule.fixing_calendar,
        )?
    };
    let basis = spec
        .rate_spec
        .overnight_basis
        .unwrap_or(spec.schedule.day_count);
    let day_count_basis = overnight_day_count_basis(basis)?;

    let accrual_start = parent.accrual_start;
    let accrual_end = parent.accrual_end;
    if accrual_end < accrual_start {
        return Err(Error::Validation(format!(
            "overnight accrual end {accrual_end} precedes start {accrual_start}"
        )));
    }
    let calendar = schedule.fixing_calendar;
    let observation_shift = match method {
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => {
            i32::try_from(shift_days).map_err(|_| {
                Error::Validation(format!(
                    "observation shift_days = {shift_days} exceeds i32::MAX"
                ))
            })?
        }
        _ => 0,
    };
    let observation_start = accrual_start.add_business_days(-observation_shift, calendar)?;
    let observation_end = accrual_end.add_business_days(-observation_shift, calendar)?;
    if accrual_end > accrual_start && observation_end <= observation_start {
        return Err(Error::Validation(format!(
            "positive overnight accrual period [{accrual_start}, {accrual_end}) has an empty \
             shifted observation window [{observation_start}, {observation_end}); use \
             accrual endpoints with a positive observation interval"
        )));
    }
    let _ = non_negative_days(accrual_start, accrual_end, "accrual period")?;

    let lookback_days = match method {
        FloatingLegCompounding::CompoundedInArrears { lookback_days } => lookback_days,
        _ => 0,
    };
    let business_days = OvernightBusinessDays::build(
        observation_start,
        observation_end,
        lookback_days.saturating_add(1),
        calendar,
    )?;
    let ordinal = business_days.cursor_at_or_after(observation_start);
    let end_ordinal = business_days.days.len();
    let has_leading = observation_start < observation_end
        && business_days.days.get(ordinal).copied() != Some(observation_start);
    let total_slices = usize::from(has_leading) + end_ordinal.saturating_sub(ordinal);

    let (lockout, lockout_start) = match method {
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } if cutoff_days > 0 => {
            let lockout = usize::try_from(cutoff_days).unwrap_or(usize::MAX);
            if lockout >= total_slices {
                return Err(Error::Validation(
                    "lockout must leave at least one preceding fixing".into(),
                ));
            }
            (lockout, total_slices - lockout)
        }
        _ => (0, total_slices),
    };

    let mut constraints = OvernightRateConstraints {
        application: spec.rate_spec.overnight_index_constraints,
        index_floor_bp: schedule.rate_params.index_floor_bp,
        index_cap_bp: schedule.rate_params.index_cap_bp,
    };
    if constraints.application == OvernightIndexConstraintApplication::Period {
        constraints.index_floor_bp = None;
        constraints.index_cap_bp = None;
    }

    let resolver = match resolver_slot {
        Some(existing) => existing,
        None => resolver_slot.insert(OvernightRateResolver::new(
            schedule,
            day_count_basis,
            resolved,
            cutoff,
        )?),
    };
    validate_replay_config(day_count_basis, constraints)?;

    if total_slices == 0 {
        return Err(Error::Validation(
            "overnight coupon needs a positive observation window".to_string(),
        ));
    }

    let is_simple = matches!(method, FloatingLegCompounding::SimpleAverage);
    let daily_constraints = constraints.application == OvernightIndexConstraintApplication::Daily
        && (constraints.index_floor_bp.is_some() || constraints.index_cap_bp.is_some());
    let lookback = usize::try_from(lookback_days).unwrap_or(usize::MAX);

    if let Some(dest) = projected_fixings.as_deref_mut() {
        dest.reserve(total_slices - lockout);
    }

    let mut projected_acc = if is_simple { 0.0 } else { 1.0 };
    let mut constrained_acc = projected_acc;
    let mut total_weight_days: u32 = 0;
    let mut frozen_obs: Option<(f64, f64)> = None;
    let mut deferred_rate_err: Option<Error> = None;

    for slice_idx in 0..total_slices {
        let is_leading = has_leading && slice_idx == 0;
        let (weight_days, rate, constrained_daily) = if slice_idx >= lockout_start {
            let b_idx = ordinal + slice_idx - usize::from(has_leading);
            let current = business_days.days[b_idx];
            let weight_end = business_days
                .days
                .get(b_idx + 1)
                .copied()
                .map_or(observation_end, |next_bday| next_bday.min(observation_end));
            let wd = positive_days(current, weight_end, "overnight observation slice")?;
            let (rate, constrained_daily) = frozen_obs.ok_or_else(|| {
                Error::Validation("lockout must leave at least one preceding fixing".into())
            })?;
            (wd, rate, constrained_daily)
        } else {
            let (wd, obs_idx) = if is_leading {
                let back = lookback.saturating_add(1);
                let obs_idx = ordinal
                    .checked_sub(back)
                    .ok_or_else(|| insufficient_lookback_window(back, observation_start))?;
                let first_business = business_days
                    .days
                    .get(ordinal)
                    .copied()
                    .unwrap_or(observation_end);
                let weight_end = first_business.min(observation_end);
                let wd = positive_days(
                    observation_start,
                    weight_end,
                    "leading overnight observation slice",
                )?;
                (wd, obs_idx)
            } else {
                let b_idx = ordinal + slice_idx - usize::from(has_leading);
                let current = business_days.days[b_idx];
                let weight_end = business_days
                    .days
                    .get(b_idx + 1)
                    .copied()
                    .map_or(observation_end, |next_bday| next_bday.min(observation_end));
                let wd = positive_days(current, weight_end, "overnight observation slice")?;
                let obs_idx = b_idx
                    .checked_sub(lookback)
                    .ok_or_else(|| insufficient_lookback_window(lookback, current))?;
                (wd, obs_idx)
            };
            let obs_date = *business_days
                .days
                .get(obs_idx)
                .ok_or_else(|| insufficient_lookback_window(lookback, observation_start))?;
            let obs_end = match business_days.days.get(obs_idx + 1).copied() {
                Some(next_bday) => next_bday,
                None => obs_date.add_business_days(1, calendar)?,
            };
            let rate = resolver.resolve_rate(obs_date, obs_end)?;
            if let Some(dest) = projected_fixings.as_deref_mut() {
                dest.push(ProjectedFixing {
                    series_id: resolver.series_id().to_owned(),
                    date: obs_date,
                    value: Some(rate),
                });
            }
            if !rate.is_finite() {
                if slice_idx + 1 == lockout_start {
                    frozen_obs = Some((rate, rate));
                }
                deferred_rate_err.get_or_insert_with(|| {
                    Error::Validation(format!(
                        "overnight observation {obs_date} returned a non-finite rate"
                    ))
                });
                continue;
            }
            let constrained_daily = if daily_constraints {
                apply_bp_bounds(rate, constraints.index_floor_bp, constraints.index_cap_bp)
            } else {
                rate
            };
            if slice_idx + 1 == lockout_start {
                frozen_obs = Some((rate, constrained_daily));
            }
            (wd, rate, constrained_daily)
        };

        let weight = f64::from(weight_days);
        if is_simple {
            projected_acc += rate * weight;
            if daily_constraints {
                constrained_acc += constrained_daily * weight;
            }
        } else {
            let projected_factor = 1.0 + rate * weight / day_count_basis;
            if daily_constraints {
                let constrained_factor = 1.0 + constrained_daily * weight / day_count_basis;
                if !projected_factor.is_finite()
                    || !constrained_factor.is_finite()
                    || projected_factor <= 0.0
                    || constrained_factor <= 0.0
                {
                    deferred_rate_err.get_or_insert_with(|| {
                        Error::Validation(format!(
                            "overnight compounded observation factor must be positive and finite, got projected={projected_factor}, constrained={constrained_factor}"
                        ))
                    });
                    continue;
                }
                projected_acc *= projected_factor;
                constrained_acc *= constrained_factor;
            } else {
                if !projected_factor.is_finite() || projected_factor <= 0.0 {
                    deferred_rate_err.get_or_insert_with(|| {
                        Error::Validation(format!(
                            "overnight compounded observation factor must be positive and finite, got projected={projected_factor}, constrained={projected_factor}"
                        ))
                    });
                    continue;
                }
                projected_acc *= projected_factor;
            }
        }
        total_weight_days = total_weight_days.saturating_add(weight_days);
    }

    if let Some(err) = deferred_rate_err {
        return Err(err);
    }

    if total_weight_days == 0 {
        return Err(Error::Validation(
            "overnight coupon needs a positive observation window".to_string(),
        ));
    }
    let projected_rate = annualize(projected_acc, is_simple, total_weight_days, day_count_basis);
    let constrained_rate = if daily_constraints {
        annualize(
            constrained_acc,
            is_simple,
            total_weight_days,
            day_count_basis,
        )
    } else {
        projected_rate
    };
    if !projected_rate.is_finite() || !constrained_rate.is_finite() {
        return Err(Error::Validation(
            "overnight aggregation produced a non-finite period rate".into(),
        ));
    }

    // Preserve exact `(rate * yf) / yf` floating-point rounding for bit-identical history contracts.
    let (mut constrained, projected) = if segment_yf == 0.0 {
        (0.0, 0.0)
    } else {
        (
            (constrained_rate * segment_yf) / segment_yf,
            (projected_rate * segment_yf) / segment_yf,
        )
    };
    constrained += overnight_period_rate_adjustment(
        constrained_rate,
        constraints.application,
        &schedule.rate_params,
    );
    Ok((reset_date, constrained, projected))
}

/// Inputs for multi-segment overnight projection across intraperiod balance changes.
pub(crate) struct MultiSegmentOvernightInput<'a> {
    pub(crate) schedule: &'a FloatSchedule,
    pub(crate) observations: &'a OvernightObservationSchedule,
    pub(crate) day_count_basis: f64,
    pub(crate) constraints: OvernightRateConstraints,
    pub(crate) parent_fraction: f64,
}

/// Project per-segment raw and constrained overnight index rates using hoisted conventions
/// and a consecutive-day forward curve cache.
pub(crate) fn project_multisegment_overnight(
    input: &MultiSegmentOvernightInput<'_>,
    resolver: &mut OvernightRateResolver<'_>,
    segments: impl ExactSizeIterator<Item = (Date, f64)>,
    projected_fixings: &mut Vec<ProjectedFixing>,
) -> Result<Vec<(f64, f64)>> {
    let mut accumulator = input
        .observations
        .accumulator(input.day_count_basis, input.constraints)?;
    let slices = input.observations.observations();
    let mut raw_fixings = FxHashMap::with_capacity_and_hasher(slices.len(), Default::default());
    projected_fixings.reserve(slices.len());
    let mut last_obs_date: Option<Date> = None;
    let mut full_weight = 0.0_f64;
    for slice in slices {
        full_weight += f64::from(slice.weight_days);
        if last_obs_date == Some(slice.observation_date)
            || raw_fixings.contains_key(&slice.observation_date)
        {
            continue;
        }
        let rate = resolver.resolve_rate(slice.observation_date, slice.observation_end)?;
        raw_fixings.insert(slice.observation_date, rate);
        last_obs_date = Some(slice.observation_date);
        projected_fixings.push(ProjectedFixing {
            series_id: resolver.series_id().to_owned(),
            date: slice.observation_date,
            value: Some(rate),
        });
    }
    if full_weight <= 0.0 {
        return Err(Error::Validation(
            "overnight coupon needs a positive observation window".to_string(),
        ));
    }

    let mut rates = Vec::with_capacity(segments.len());
    let mut previous_constrained = 0.0;
    let mut previous_projected = 0.0;
    for (seg_end, seg_yf) in segments {
        let replay = input
            .observations
            .advance(&mut accumulator, seg_end, |slice| {
                raw_fixings
                    .get(&slice.observation_date)
                    .copied()
                    .ok_or_else(|| {
                        Error::Validation(
                            "compiled overnight observation is missing its raw fixing".into(),
                        )
                    })
            })?;
        let elapsed = input.parent_fraction * (f64::from(replay.weight_days) / full_weight);
        let constrained = replay.constrained_rate * elapsed;
        let projected = replay.projected_rate * elapsed;
        rates.push(if seg_yf == 0.0 {
            (0.0, 0.0)
        } else {
            (
                (constrained - previous_constrained) / seg_yf,
                (projected - previous_projected) / seg_yf,
            )
        });
        previous_constrained = constrained;
        previous_projected = projected;
    }

    let final_index_rate = accumulator.result()?.constrained_rate;
    let adjustment = overnight_period_rate_adjustment(
        final_index_rate,
        input.constraints.application,
        &input.schedule.rate_params,
    );
    for (constrained, _) in &mut rates {
        *constrained += adjustment;
    }
    Ok(rates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{
        AmortizationSpec, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingRateSpec,
        RollRule, ScheduleParams,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::{SeriesExtrapolation, SeriesInterpolation};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use rust_decimal::Decimal;
    use time::Month;

    fn d(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    fn sofr_spec(index_cap_bp: Option<Decimal>) -> FloatingCouponSpec {
        FloatingCouponSpec {
            coupon_type: CouponType::Cash,
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR".into(),
                forward_curve_id: CurveId::new("USD-SOFR"),
                spread_bp: Decimal::ZERO,
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                index_cap_bp,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                reset_frequency: Tenor::quarterly(),
                index_tenor: None,
                reset_lag_days: 0,
                fixing_calendar_id: Some("usny".into()),
                compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
                overnight_basis: None,
                index_day_count: None,
            },
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "usny".into(),
                stub: StubKind::ShortFront,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        }
    }

    fn build_single_and_multi(
        issue: Date,
        maturity: Date,
        mid_amort: Date,
        spec: FloatingCouponSpec,
        market: &MarketContext,
        as_of: Date,
    ) -> (Result<CashFlowSchedule>, Result<CashFlowSchedule>) {
        let single = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .floating_cf(spec.clone())
            .build_as_of(market, as_of);

        let multi = CashFlowSchedule::builder()
            .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(mid_amort, Money::from((100_000_i64, Currency::USD)))],
            })
            .floating_cf(spec)
            .build_as_of(market, as_of);

        (single, multi)
    }

    #[test]
    fn single_segment_overnight_preserves_missing_curve_precedence_over_daily_cap_factor_error() {
        let issue = d(2025, Month::March, 17);
        let maturity = d(2025, Month::March, 20);
        let as_of = d(2025, Month::March, 19);
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(issue, 0.045)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("series");
        let market = MarketContext::new().insert_series(series);

        // Reproducer A: normal 4.5% fixing + negative Daily cap + missing forward curve on slice 1
        let (single, multi) = build_single_and_multi(
            issue,
            maturity,
            d(2025, Month::March, 18),
            sofr_spec(Some(Decimal::from(-4_000_000))),
            &market,
            as_of,
        );
        let single_err = single.expect_err("missing curve must fail");
        let multi_err = multi.expect_err("missing curve must fail");
        assert!(
            matches!(single_err, Error::Input(InputError::NotFound { .. })),
            "expected InputError::NotFound, got {single_err:?}"
        );
        assert_eq!(single_err.to_string(), multi_err.to_string());
    }

    #[test]
    fn single_segment_overnight_preserves_missing_fixing_precedence_over_negative_factor_error() {
        let issue = d(2025, Month::March, 17);
        let maturity = d(2025, Month::March, 24);
        let as_of = d(2025, Month::April, 21);
        let curve = ForwardCurve::flat("USD-SOFR", issue, 0.045, DayCount::Act360).expect("curve");
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(issue, -400.0)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("series");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert curve")
            .insert_series(series);

        // Reproducer C: negative fixing on slice 0 + missing historical fixing on slice 1
        let (single, multi) = build_single_and_multi(
            issue,
            maturity,
            d(2025, Month::March, 19),
            sofr_spec(None),
            &market,
            as_of,
        );
        let single_err = single.expect_err("missing historical fixing must fail");
        let multi_err = multi.expect_err("missing historical fixing must fail");
        assert!(
            single_err.to_string().contains("Missing fixing"),
            "expected Missing fixing error, got {single_err}"
        );
        assert_eq!(single_err.to_string(), multi_err.to_string());
    }

    #[test]
    fn single_segment_overnight_preserves_missing_curve_precedence_over_negative_fixing_and_lockout_factor()
     {
        let issue = d(2025, Month::March, 17);
        let maturity = d(2025, Month::March, 20);
        let as_of = d(2025, Month::March, 19);
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(issue, -400.0)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("series");
        let market = MarketContext::new().insert_series(series);

        // Reproducer B: extreme negative fixing on slice 0 + missing forward curve on slice 1
        let (single, multi) = build_single_and_multi(
            issue,
            maturity,
            d(2025, Month::March, 18),
            sofr_spec(None),
            &market,
            as_of,
        );
        let single_err = single.expect_err("missing curve must fail");
        let multi_err = multi.expect_err("missing curve must fail");
        assert!(
            matches!(single_err, Error::Input(InputError::NotFound { .. })),
            "expected InputError::NotFound, got {single_err:?}"
        );
        assert_eq!(single_err.to_string(), multi_err.to_string());

        // Negative fixing on lockout boundary (valid on 1-day Thursday slice, invalid on 3-day
        // weekend-carrying locked-out Friday slice) must match multi-segment factor error exactly.
        let thu = d(2025, Month::March, 20);
        let fri = d(2025, Month::March, 21);
        let mon = d(2025, Month::March, 24);
        let lockout_series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(thu, -200.0), (fri, 0.045)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("lockout series");
        let curve = ForwardCurve::flat("USD-SOFR", thu, 0.045, DayCount::Act360).expect("curve");
        let lockout_market = MarketContext::new()
            .insert(curve)
            .expect("insert curve")
            .insert_series(lockout_series);
        let mut cutoff_spec = sofr_spec(None);
        cutoff_spec.rate_spec.compounding =
            Some(FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 });
        let (single_lockout, multi_lockout) = build_single_and_multi(
            thu,
            mon,
            fri,
            cutoff_spec,
            &lockout_market,
            d(2025, Month::April, 21),
        );
        let single_lockout_err = single_lockout.expect_err("negative locked-out factor must fail");
        let multi_lockout_err = multi_lockout.expect_err("negative locked-out factor must fail");
        assert!(
            single_lockout_err
                .to_string()
                .contains("overnight compounded observation factor must be positive and finite"),
            "expected factor validation error, got {single_lockout_err}"
        );
        assert_eq!(
            single_lockout_err.to_string(),
            multi_lockout_err.to_string()
        );
    }
}
