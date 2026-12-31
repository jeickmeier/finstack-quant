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
//! differ in at least one convention: the IRS path rolls accrual endpoints on
//! the leg's coupon calendar before compounding, while this module keeps the
//! contractual endpoints. Mirror convention changes in both.

use super::coupon_amount::{exact, weight};
use super::coupon_api::reserve;
use finstack_quant_core::dates::{Date, DateExt, DayCount, HolidayCalendar};
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::{
    context::MarketContext, fixings::fixing_series_id, scalars::ScalarTimeSeries,
};
use finstack_quant_core::math::{growth::CompoundedGrowth, summation::NeumaierAccumulator};
use finstack_quant_core::{Error, InputError, Result};
use num_rational::BigRational;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use std::sync::Arc;

use super::index_conventions::RatePublication;
use super::overnight_fixings::OvernightFixing;
use super::rate_helpers::{
    RateControls, calculate_floating_rate, observed_published_fixing, project_overnight_rate,
};
use super::specs::{FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication};
use crate::fixings::ProjectedFixing;

/// One dated observation, the coupon days it covers and the weight it carries.
///
/// `observation_date` identifies the fixing supplied to the replay callback. It
/// covers the coupon days `accrual_start..accrual_end`. Those days are also its
/// weight, except under observation shift: there the weight is the whole
/// business-day block at the fixing, `weight_start..weight_end`. The benchmark
/// value interval ends at the next fixing business day independently of the
/// weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OvernightObservationSlice {
    /// Business date whose overnight fixing or simulated rate is observed.
    pub observation_date: Date,
    /// Exclusive maturity of the benchmark loan, before any coupon clipping.
    pub observation_end: Date,
    /// Inclusive start of the coupon days covered by this observation.
    pub accrual_start: Date,
    /// Exclusive end of the coupon days covered by this observation.
    pub accrual_end: Date,
    /// Inclusive start of the interval that supplies the weight.
    pub weight_start: Date,
    /// Exclusive end of the interval that supplies the weight.
    pub weight_end: Date,
    /// Number of calendar days in `weight_start..weight_end`.
    pub weight_days: u32,
}

impl OvernightObservationSlice {
    fn weight_through(&self, end: Date) -> Result<u32> {
        if end >= self.accrual_end || self.weight_end <= self.accrual_start {
            return Ok(self.weight_days);
        }
        u32::try_from((end - self.accrual_start).whole_days())
            .map_err(|_| Error::Validation("invalid overnight prefix weight".into()))
    }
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OvernightRateConstraints {
    /// Whether index bounds apply to each daily observation or to the final
    /// period index rate.
    pub application: OvernightIndexConstraintApplication,
    /// Optional index floor in basis points. A value of 300 means 3%.
    pub index_floor_bp: Option<Decimal>,
    /// Optional index cap in basis points. A value of 500 means 5%.
    pub index_cap_bp: Option<Decimal>,
}

impl OvernightRateConstraints {
    /// Replay without an index floor or cap.
    ///
    /// # Arguments
    ///
    /// * `application` - Contractual placement of daily or period index bounds.
    pub const fn unbounded(application: OvernightIndexConstraintApplication) -> Self {
        Self {
            application,
            index_floor_bp: None,
            index_cap_bp: None,
        }
    }

    fn bounded(self, rate: Decimal) -> BigRational {
        let mut value = exact(rate);
        if let Some(floor) = self.index_floor_bp {
            value = value.max(exact(floor) / num_bigint::BigInt::from(10000));
        }
        if let Some(cap) = self.index_cap_bp {
            value = value.min(exact(cap) / num_bigint::BigInt::from(10000));
        }
        value
    }
}

/// Native model growth and annualized decimal rates for an overnight prefix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OvernightRateReplay {
    raw_growth: f64,
    base_growth: f64,
    raw_rate: Option<f64>,
    base_rate: Option<f64>,
    bounded_rate: Option<f64>,
    weight_days: u32,
}

impl OvernightRateReplay {
    /// Index return before all contractual controls.
    pub fn get_raw_growth(&self) -> f64 {
        self.raw_growth
    }
    /// Index return after daily controls only.
    pub fn get_base_growth(&self) -> f64 {
        self.base_growth
    }
    /// Native base growth admitted to Decimal for monetary calculations.
    ///
    /// # Errors
    ///
    /// Refuses overflow or a nonzero growth increment rounded to zero.
    pub fn get_monetary_growth(&self) -> Result<Decimal> {
        admit(self.base_growth)
    }
    pub(super) fn contract_rate(
        &self,
        params: &RateControls,
        application: OvernightIndexConstraintApplication,
    ) -> Result<Decimal> {
        let mut controls = *params;
        if application == OvernightIndexConstraintApplication::Daily {
            controls.index_floor_bp = None;
            controls.index_cap_bp = None;
        }
        calculate_floating_rate(self.get_base_rate().ok_or_else(numerical_error)?, &controls)
    }

    /// Annualized raw decimal quote, absent at zero weight.
    pub fn get_raw_rate(&self) -> Option<f64> {
        self.raw_rate
    }
    /// Annualized base decimal quote, absent at zero weight.
    pub fn get_base_rate(&self) -> Option<f64> {
        self.base_rate
    }
    /// Final annualized index after index bounds, absent before completion.
    pub fn get_bounded_rate(&self) -> Option<f64> {
        self.bounded_rate
    }
    /// Calendar days of observation weight earned through the checkpoint.
    pub fn get_weight_days(&self) -> u32 {
        self.weight_days
    }
}

fn admit(value: f64) -> Result<Decimal> {
    let d = f64_to_decimal(value).map_err(|_| {
        Error::Validation("overnight input must be finite and representable as Decimal".into())
    })?;
    if value != 0.0 && d.is_zero() {
        return Err(numerical_error());
    }
    Ok(d)
}

fn numerical_error() -> Error {
    Error::Computation("overnight growth or annualization cannot be resolved".into())
}

#[derive(Debug, Clone)]
enum Growth {
    Simple(NeumaierAccumulator),
    Compound(CompoundedGrowth),
}

impl Growth {
    fn value(&self) -> Result<f64> {
        match self {
            Self::Simple(sum) => sum.get_total(),
            Self::Compound(product) => product
                .finish("overnight growth")
                .map_err(|_| numerical_error())
                .map(|v| v.map_or(0.0, |x| x.total_return)),
        }
    }

    fn add(&mut self, rate: f64, days: u32, basis: f64) -> Result<()> {
        let before = self.value()?;
        // Admitted Decimal rates times u32 weights cannot overflow binary64.
        let increment = rate * f64::from(days) / basis;
        match self {
            Self::Simple(sum) => sum.add(increment)?,
            Self::Compound(product) => {
                if !increment.is_finite() || increment <= -1.0 {
                    return Err(Error::Validation(
                        "overnight compounded observation factor must be positive and finite"
                            .into(),
                    ));
                }
                product.step(increment);
            }
        }
        let after = self.value()?;
        // A tiny residual following near cancellation can have the wrong sign
        // after weight conversion. Refuse an unresolved model result.
        let ambiguous = before.is_sign_negative() != increment.is_sign_negative()
            && after.abs() <= f64::EPSILON * before.abs().max(increment.abs());
        if !after.is_finite()
            || ambiguous
            || (rate != 0.0 && (before.to_bits() == after.to_bits() || after == 0.0))
            || (matches!(self, Self::Compound(_)) && after <= -1.0)
        {
            return Err(numerical_error());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
struct Quote {
    date: Date,
    raw: f64,
    admitted: Decimal,
    base: f64,
}

#[derive(Clone, Debug)]
struct AccumulatorCore {
    accrued_through: Date,
    contractual_end: Date,
    completed_weight: u32,
    day_count_basis: f64,
    constraints: OvernightRateConstraints,
    raw: Growth,
    base: Option<Growth>,
    last_quote: Option<Quote>,
    active_weight: u32,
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
    core: AccumulatorCore,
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
    observations: Arc<[OvernightObservationSlice]>,
}

impl OvernightObservationSchedule {
    /// Compile one accrual period into dated, weighted overnight observations.
    ///
    /// Lookback moves each fixing date while retaining accrual-date weights.
    /// Observation shift moves the window and its weights, as ISDA defines it:
    /// each accrual endpoint moves back the same number of business days, and
    /// every business day in that window weighs the days to the next one. A zero
    /// shift is in-arrears compounding.
    /// Lockout freezes the final observations at the preceding fixing. Its
    /// boundary belongs to the full contractual period, so partial replay
    /// does not introduce an earlier cut-off.
    ///
    /// # Arguments
    ///
    /// * `accrual_start` - Inclusive contractual accrual start date.
    /// * `accrual_end` - Exclusive contractual accrual end date; it must be strictly
    ///   after `accrual_start`.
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
    /// Returns [`Error::Validation`] for nonpositive periods, a term `method`,
    /// convention day counts larger than `i32::MAX`, a lockout that leaves no
    /// preceding fixing, or a positive accrual period whose shifted observation
    /// window is empty because both endpoints fall in the same weekend or holiday
    /// closure. Calendar date errors propagate unchanged.
    pub fn compile(
        accrual_start: Date,
        accrual_end: Date,
        method: FloatingLegCompounding,
        calendar: &dyn HolidayCalendar,
    ) -> Result<Self> {
        let mut observations = compile_blocks(accrual_start, accrual_end, method, calendar)?;
        let lockout_start = lockout_start(observations.len(), method)?;
        if lockout_start < observations.len() {
            let source = observations[lockout_start - 1];
            for observation in &mut observations[lockout_start..] {
                observation.observation_date = source.observation_date;
                observation.observation_end = source.observation_end;
            }
        }

        Ok(Self {
            method,
            accrual_start,
            accrual_end,
            observations: observations.into(),
        })
    }

    /// Return the full-period dated observation slices in ascending weight order.
    ///
    /// # Returns
    ///
    /// The compiled observations. A period that starts between business days
    /// carries the preceding business-day fixing, except under observation shift,
    /// whose first covered day is the next business day.
    pub fn get_observations(&self) -> &[OvernightObservationSlice] {
        &self.observations
    }

    /// Accrue the full period one observation at a time, keeping each step.
    ///
    /// Shares the arithmetic of [`Self::advance`]. The callback returns the raw
    /// annual rate and whether it is a published fixing.
    pub(crate) fn accrue_each<F>(
        &self,
        day_count_basis: f64,
        constraints: OvernightRateConstraints,
        mut observation_rate: F,
    ) -> Result<(Vec<OvernightFixing>, OvernightRateReplay)>
    where
        F: FnMut(&OvernightObservationSlice) -> Result<(f64, bool, Option<ProjectedFixing>)>,
    {
        let mut core = self.accumulator(day_count_basis, constraints)?.core;
        let mut published = false;
        let mut model = None;
        let rows = self
            .observations
            .iter()
            .map(|slice| {
                let quote = core.quote(slice, &mut |block| {
                    let (rate, observed, source) = observation_rate(block)?;
                    model = source;
                    published = observed;
                    Ok(rate)
                })?;
                core.commit(quote, slice.weight_days)?;
                Ok(OvernightFixing {
                    observation_date: slice.observation_date,
                    observation_end: slice.observation_end,
                    weight_start: slice.weight_start,
                    weight_end: slice.weight_end,
                    weight_days: slice.weight_days,
                    raw_rate: quote.raw,
                    rate: quote.base,
                    published,
                    model: model.clone(),
                    growth_factor: 1.0
                        + quote.base * f64::from(slice.weight_days) / day_count_basis,
                    accrued_return: core.base.as_ref().unwrap_or(&core.raw).value()?,
                    raw_growth: core.raw.value()?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        core.accrued_through = self.accrual_end;
        Ok((rows, core.result()?))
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
    /// Returns [`Error::Validation`] unless the basis is 360 or 365 days and any bounds are ordered.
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
            core: AccumulatorCore::new(
                self.accrual_start,
                self.accrual_end,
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
    /// frozen fixing as its calendar weight grows. The callback is
    /// not invoked again for that slice.
    ///
    /// # Arguments
    ///
    /// * `accumulator` - State returned by [`Self::accumulator`] for this same
    ///   compiled schedule.
    /// * `accrual_end` - New inclusive replay endpoint. It must not precede the
    ///   endpoint already stored in `accumulator` or exceed the contractual end.
    /// * `observation_rate` - Callback returning the decimal annual rate for a
    ///   full immutable observation block, called once per distinct fixing date.
    ///
    /// # Returns
    ///
    /// The projected and constrained annualized rates through `accrual_end`,
    /// plus the accumulated observation-weight days.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a mismatched accumulator or a reversed
    /// or out-of-period endpoint. Callback errors propagate unchanged.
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
        let mut next_core = accumulator.core.clone();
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
            return core.result();
        }
        let first = core.next_slice_idx;
        for (index, full_slice) in self.observations.iter().enumerate().skip(first) {
            if full_slice.accrual_start >= accrual_end {
                break;
            }
            let quote = core.quote(full_slice, observation_rate)?;
            let days = full_slice.weight_through(accrual_end)?;
            if days == full_slice.weight_days {
                core.commit(quote, days)?;
                core.active_weight = 0;
                core.next_slice_idx = index + 1;
            } else {
                core.active_weight = days;
                break;
            }
        }
        core.accrued_through = accrual_end;
        core.result()
    }
}

impl AccumulatorCore {
    fn new(
        accrued_through: Date,
        contractual_end: Date,
        day_count_basis: f64,
        constraints: OvernightRateConstraints,
        is_simple: bool,
    ) -> Self {
        let raw = if is_simple {
            Growth::Simple(NeumaierAccumulator::new())
        } else {
            Growth::Compound(CompoundedGrowth::new())
        };
        let daily = constraints.application == OvernightIndexConstraintApplication::Daily
            && (constraints.index_floor_bp.is_some() || constraints.index_cap_bp.is_some());
        Self {
            accrued_through,
            contractual_end,
            completed_weight: 0,
            day_count_basis,
            constraints,
            base: daily.then(|| raw.clone()),
            raw,
            last_quote: None,
            active_weight: 0,
            next_slice_idx: 0,
        }
    }

    fn quote<F>(&mut self, block: &OvernightObservationSlice, read: &mut F) -> Result<Quote>
    where
        F: FnMut(&OvernightObservationSlice) -> Result<f64>,
    {
        let date = block.observation_date;
        if let Some(q) = self.last_quote
            && q.date == date
        {
            return Ok(q);
        }
        let raw = read(block)?;
        if !raw.is_finite() {
            return Err(Error::Validation(format!(
                "overnight observation {date} returned a non-finite rate"
            )));
        }
        let admitted = admit(raw)?;
        let value_days = (block.observation_end - date).whole_days();
        if raw < 0.0 {
            let days = num_bigint::BigInt::from(value_days);
            let lower =
                BigRational::from_float(-self.day_count_basis).ok_or_else(numerical_error)?;
            if BigRational::from_float(raw).ok_or_else(numerical_error)? * &days <= lower
                || exact(admitted) * days <= lower
            {
                return Err(Error::Validation(
                    "overnight compounded observation factor must be positive and finite \
                     over its benchmark value interval"
                        .into(),
                ));
            }
        }
        let base = if self.base.is_some() {
            self.constraints
                .bounded(admitted)
                .to_f64()
                .ok_or_else(numerical_error)?
        } else {
            raw
        };
        let quote = Quote {
            date,
            raw,
            admitted,
            base,
        };
        self.last_quote = Some(quote);
        Ok(quote)
    }

    fn commit(&mut self, q: Quote, days: u32) -> Result<()> {
        // A cutoff, lookback or daily bound can move a factor to the gross
        // boundary even when the actual loan quote was valid. Near that
        // boundary check both authorities before rounding the increment.
        if matches!(self.raw, Growth::Compound(_))
            && q.raw.min(q.base) * f64::from(days) <= -0.5 * self.day_count_basis
        {
            let lower = BigRational::from_float(-self.day_count_basis)
                .ok_or_else(numerical_error)?
                / num_bigint::BigInt::from(days);
            let invalid =
                |value: f64| BigRational::from_float(value).is_none_or(|rate| rate <= lower);
            if invalid(q.raw)
                || exact(q.admitted) <= lower
                || (self.base.is_some()
                    && (invalid(q.base) || self.constraints.bounded(q.admitted) <= lower))
            {
                return Err(Error::Validation(
                    "overnight compounded observation factor must be positive and finite".into(),
                ));
            }
        }
        self.raw.add(q.raw, days, self.day_count_basis)?;
        if let Some(base) = &mut self.base {
            base.add(q.base, days, self.day_count_basis)?;
        }
        self.completed_weight = self
            .completed_weight
            .checked_add(days)
            .ok_or_else(numerical_error)?;
        Ok(())
    }

    fn result(&self) -> Result<OvernightRateReplay> {
        let mut prefix = self.clone();
        if self.active_weight != 0 {
            prefix.commit(
                self.last_quote.ok_or_else(numerical_error)?,
                self.active_weight,
            )?;
        }
        let weight_days = prefix.completed_weight;
        let raw_growth = prefix.raw.value()?;
        let base_growth = prefix.base.as_ref().unwrap_or(&prefix.raw).value()?;
        let annualize = |growth: f64| -> Result<Option<f64>> {
            if weight_days == 0 {
                return Ok(None);
            }
            let r = growth * (self.day_count_basis / f64::from(weight_days));
            if !r.is_finite() || (r == 0.0 && growth != 0.0) {
                return Err(numerical_error());
            }
            Ok(Some(r))
        };
        let raw_rate = annualize(raw_growth)?;
        let base_rate = annualize(base_growth)?;
        let bounded_rate = if self.accrued_through != self.contractual_end {
            None
        } else if self.constraints.application == OvernightIndexConstraintApplication::Period
            && (self.constraints.index_floor_bp.is_some()
                || self.constraints.index_cap_bp.is_some())
        {
            Some(
                self.constraints
                    .bounded(admit(base_rate.ok_or_else(numerical_error)?)?)
                    .to_f64()
                    .ok_or_else(numerical_error)?,
            )
        } else {
            base_rate
        };
        Ok(OvernightRateReplay {
            raw_growth,
            base_growth,
            raw_rate,
            base_rate,
            bounded_rate,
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
    /// observation-weight days. A newly created accumulator returns zero growth
    /// and weight, with unavailable annual rates.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if a period rate is not finite.
    pub(crate) fn result(&self) -> Result<OvernightRateReplay> {
        self.core.result()
    }
}

// Walk fixing and accrual calendars in parallel. The shifted window counts
// whole blocks, including the full block for a clipped last accrual day.
fn compile_blocks(
    start: Date,
    end: Date,
    method: FloatingLegCompounding,
    calendar: &dyn HolidayCalendar,
) -> Result<Vec<OvernightObservationSlice>> {
    if start >= end {
        return Err(Error::Validation(
            "overnight accrual end precedes or equals start".into(),
        ));
    }
    let (offset, shifted) = match method {
        FloatingLegCompounding::Simple => return Err(Error::Validation(
            "overnight observation schedule requires an overnight compounding method, got simple"
                .into(),
        )),
        FloatingLegCompounding::CompoundedInArrears { lookback_days } => (lookback_days, false),
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => {
            (shift_days, shift_days > 0)
        }
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } => {
            i32::try_from(cutoff_days)
                .map_err(|_| Error::Validation("cutoff exceeds i32::MAX".into()))?;
            (0, false)
        }
        FloatingLegCompounding::SimpleAverage => (0, false),
    };
    let offset = i32::try_from(offset)
        .map_err(|_| Error::Validation("overnight observation offset exceeds i32::MAX".into()))?;
    let mut current = if calendar.is_business_day(start)? {
        start
    } else {
        start.add_business_days(if shifted { 1 } else { -1 }, calendar)?
    };
    if current >= end {
        return Err(empty_observation_window(start, end));
    }
    if i64::from(offset) > (current - Date::MIN).whole_days() {
        return Err(Error::Validation(
            "overnight observation offset outside date range".into(),
        ));
    }
    let mut observation_date = if offset == 0 {
        current
    } else {
        current.add_business_days(-offset, calendar)?
    };
    let mut observations = Vec::new();
    while current < end {
        if observations.len() == 100_000 {
            return Err(Error::Validation(
                "overnight coupon exceeds 100000 observations".into(),
            ));
        }
        let observation_end = observation_date.add_business_days(1, calendar)?;
        let next = if offset == 0 {
            observation_end
        } else {
            current.add_business_days(1, calendar)?
        };
        let accrual_start = current.max(start);
        let accrual_end = next.min(end);
        let (weight_start, weight_end) = if shifted {
            (observation_date, observation_end)
        } else {
            (accrual_start, accrual_end)
        };
        let weight_days = u32::try_from((weight_end - weight_start).whole_days())
            .map_err(|_| numerical_error())?;
        reserve(&mut observations, 1)?;
        observations.push(OvernightObservationSlice {
            observation_date,
            observation_end,
            accrual_start,
            accrual_end,
            weight_start,
            weight_end,
            weight_days,
        });
        current = next;
        observation_date = observation_end;
    }
    Ok(observations)
}

fn empty_observation_window(accrual_start: Date, accrual_end: Date) -> Error {
    Error::Validation(format!(
        "overnight coupon {accrual_start} to {accrual_end} has an empty observation window; \
         no annualized rate is defined"
    ))
}

fn lockout_start(total_slices: usize, method: FloatingLegCompounding) -> Result<usize> {
    let FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } = method else {
        return Ok(total_slices);
    };
    let lockout = usize::try_from(cutoff_days).map_err(|_| numerical_error())?;
    if lockout > 0 && lockout >= total_slices {
        return Err(Error::Validation(
            "lockout must leave at least one preceding fixing".into(),
        ));
    }
    Ok(total_slices - lockout)
}

fn validate_replay_config(
    day_count_basis: f64,
    constraints: OvernightRateConstraints,
) -> Result<()> {
    if !matches!(day_count_basis, 360.0 | 365.0) {
        return Err(Error::Validation(format!(
            "overnight replay day_count_basis must be 360 or 365, got {day_count_basis}"
        )));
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

/// One information cut for builder emission and the exported fixing table.
pub(super) struct OvernightIndexRates<'a> {
    spec: &'a FloatingRateSpec,
    market: &'a MarketContext,
    publication: RatePublication,
    history: Option<&'a ScalarTimeSeries>,
    curve: Option<Arc<ForwardCurve>>,
    as_of: Date,
    published_today: bool,
}

impl<'a> OvernightIndexRates<'a> {
    pub(super) fn new(
        spec: &'a FloatingRateSpec,
        market: &'a MarketContext,
        cutoff: Date,
    ) -> Result<Self> {
        let as_of = market.get_information_date(cutoff);
        let index = spec.index_id.as_str();
        let history = match market.get_series(fixing_series_id(index)) {
            Ok(series) => Some(series),
            Err(Error::Input(InputError::NotFound { .. })) => None,
            Err(err) => return Err(err),
        };
        Ok(Self {
            spec,
            market,
            publication: RatePublication::resolve(index)?,
            history,
            curve: None,
            as_of,
            published_today: market.get_fixing_published(index, as_of),
        })
    }

    pub(super) fn resolve(
        &mut self,
        slice: &OvernightObservationSlice,
        basis: f64,
        projections: Option<&mut Vec<ProjectedFixing>>,
    ) -> Result<(f64, bool, Option<ProjectedFixing>)> {
        let index = self.spec.index_id.as_str();
        let date = slice.observation_date;
        if let Some(rate) = observed_published_fixing(
            date,
            self.publication.date(date)?,
            self.history,
            index,
            self.as_of,
            self.published_today,
        )? {
            let model = self
                .history
                .and_then(|series| series.model_fixing(date))
                .cloned();
            return Ok((rate, model.is_none(), model));
        }
        let curve = match &self.curve {
            Some(curve) => curve,
            None => {
                let id = self.spec.get_forward_curve_id()?;
                let curve = self.market.get_forward(id).map_err(|err| match err {
                    Error::Input(InputError::MissingCurve { .. }) => {
                        Error::Input(InputError::NotFound {
                            id: format!(
                                "forward curve for unpublished {index} observation on {date} \
                                 (valuation date: {}): {err}",
                                self.as_of
                            ),
                        })
                    }
                    other => other,
                })?;
                self.curve.insert(curve)
            }
        };
        let rate = project_overnight_rate(curve, date, slice.observation_end, basis)?;
        if let Some(rows) = projections {
            reserve(rows, 1)?;
            rows.push(ProjectedFixing::new(
                index,
                date,
                rate,
                self.as_of,
                curve.id().as_str(),
            )?);
        }
        Ok((rate, false, None))
    }
}

/// Frozen observations and settlement authorities for one original coupon.
#[derive(Debug, Clone)]
pub(crate) struct OvernightProjection {
    schedule: OvernightObservationSchedule,
    basis: f64,
    constraints: OvernightRateConstraints,
    full_growth: Decimal,
    observation_years: BigRational,
    pub(crate) rate: Decimal,
    pub(crate) rows: Vec<OvernightFixing>,
}

impl OvernightProjection {
    pub(crate) fn resolve(
        schedule: OvernightObservationSchedule,
        basis: f64,
        constraints: OvernightRateConstraints,
        params: &RateControls,
        mut index_rates: OvernightIndexRates<'_>,
        projected_fixings: &mut Vec<ProjectedFixing>,
    ) -> Result<Self> {
        let mut staged = Vec::new();
        // Resolve missing observations before any compounded-factor errors.
        let mut quotes = Vec::new();
        reserve(&mut quotes, schedule.get_observations().len())?;
        for chunk in schedule
            .get_observations()
            .chunk_by(|a, b| a.observation_date == b.observation_date)
        {
            quotes.push(index_rates.resolve(&chunk[0], basis, Some(&mut staged))?);
        }
        let mut quotes = quotes.into_iter();
        let (rows, full) = schedule.accrue_each(basis, constraints, |_| {
            quotes.next().ok_or_else(numerical_error)
        })?;
        let full_growth = full.get_monetary_growth()?;
        let observation_years = BigRational::new(
            full.weight_days.into(),
            if basis.to_bits() == 360.0_f64.to_bits() {
                360.into()
            } else {
                365.into()
            },
        );
        let rate = full.contract_rate(params, constraints.application)?;
        reserve(projected_fixings, staged.len())?;
        projected_fixings.extend(staged);
        Ok(Self {
            schedule,
            basis,
            constraints,
            full_growth,
            observation_years,
            rate,
            rows,
        })
    }

    /// Apply the full-parent clock bridge and residual to exact prefix differences.
    pub(crate) fn allocate(
        &self,
        gearing: Decimal,
        parent_fraction: f64,
        segments: impl ExactSizeIterator<Item = (Date, Decimal)>,
    ) -> Result<Vec<BigRational>> {
        let mut accumulator = self.schedule.accumulator(self.basis, self.constraints)?;
        let mut unique = self
            .rows
            .chunk_by(|a, b| a.observation_date == b.observation_date);
        let gearing_per_year = exact(gearing) / &self.observation_years;
        let scale = &gearing_per_year * exact(weight(parent_fraction)?);
        let residual = exact(self.rate) - gearing_per_year * exact(self.full_growth);
        let mut previous = exact(Decimal::ZERO);
        let mut contributions = Vec::new();
        reserve(&mut contributions, segments.len())?;
        for (end, alpha) in segments {
            let growth = if end == self.schedule.accrual_end {
                exact(self.full_growth)
            } else {
                let prefix = self.schedule.advance(&mut accumulator, end, |_| {
                    unique
                        .next()
                        .map(|chunk| chunk[0].raw_rate)
                        .ok_or_else(numerical_error)
                })?;
                exact(prefix.get_monetary_growth()?)
            };
            contributions.push(&scale * (&growth - previous) + &residual * exact(alpha));
            previous = growth;
        }
        Ok(contributions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{
        AmortizationSpec, CashFlowSchedule, CouponType, FloatingCouponSpec, ScheduleParams,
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
                forward_curve_id: Some(CurveId::new("USD-SOFR")),
                spread_bp: Decimal::ZERO,
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                index_cap_bp,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
                reset_lag_days: 0,
                fixing_calendar_id: Some("sofr".into()),
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                overnight_basis: Some(DayCount::Act360),
                index_day_count: None,
            },
            schedule: ScheduleParams::new(crate::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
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
            .principal(
                Money::from((1_000_000_i64, Currency::USD)),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(crate::builder::PrincipalExchange::InitialAndFinal)
            .expect("valid principal exchange")
            .amortization(crate::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(spec.clone())
            .expect("valid floating cf")
            .build(Some(market), Some(as_of));

        let multi = CashFlowSchedule::builder()
            .principal(
                Money::from((1_000_000_i64, Currency::USD)),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(crate::builder::PrincipalExchange::InitialAndFinal)
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(mid_amort, Money::from((100_000_i64, Currency::USD)))],
            })
            .expect("valid amortization")
            .floating_cf(spec)
            .expect("valid floating cf")
            .build(Some(market), Some(as_of));

        (single, multi)
    }

    #[test]
    fn growing_principal_uses_compound_rate_and_caps_only_the_reference() {
        use crate::builder::{PrincipalEventSpec, PrincipalExchange};
        use finstack_quant_core::cashflow::CFKind;
        let start = d(2025, Month::January, 6);
        let draw = d(2025, Month::January, 7);
        let end = d(2025, Month::January, 8);
        // Clause 12–13. These annual ACT/360 quotes give two single-day
        // increments of 0.1 and 0.2. Compound-rate allocation gives 54,
        // whereas compounding unpaid interest with principal would give 52.
        let market = MarketContext::new().insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![(start, 36.0), (draw, 72.0)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("two observations"),
        );
        for (cap, units, cash) in [
            (None, [0.1, 0.22], 54.0),
            (Some(Decimal::ZERO), [-0.06, 0.06], 6.0),
        ] {
            let mut spec = sofr_spec(None);
            spec.rate_spec.all_in_cap_bp = cap;
            let schedule = CashFlowSchedule::builder()
                .principal(Money::from((100_i64, Currency::USD)), start, start, end)
                .expect("opening balance")
                .principal_exchange(PrincipalExchange::InitialAndFinal)
                .expect("principal exchanges")
                .amortization(AmortizationSpec::None)
                .expect("bullet")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        draw,
                        draw,
                        Money::from((100_i64, Currency::USD)),
                        Money::from((-100_i64, Currency::USD)),
                        CFKind::Notional,
                    )
                    .expect("draw"),
                )
                .expect("draw event")
                .floating_cf(spec)
                .expect("coupon")
                .build(Some(&market), Some(d(2025, Month::January, 9)))
                .expect("two-day coupon");
            let calc = &schedule.get_meta().coupon_calculations[0];
            assert_eq!(calc.contributions.len(), 2);
            for (part, expected) in calc.contributions.iter().zip(units) {
                assert!((part.unit_growth.to_f64().expect("growth") - expected).abs() < 1e-15);
            }
            if cap.is_some() {
                assert_eq!(calc.rate, Decimal::ZERO);
            }
            let row = schedule.coupons().next().expect("cash row");
            assert!((row.get_amount().amount() - cash).abs() < 1e-12);
        }
    }

    // Independent 60-digit Decimal reference, flat SOFR 4.30% on ACT/360.
    // Both parents and shifted windows span 91 days. Block counts by weight
    // (1, 2, 3, 4 days) are (47, 2, 12, 1) and (50, 0, 11, 2).
    // USD 1m pays down by 100k. The first segment earns the three shifted
    // blocks (1,1,1) over five days or (1,4,1) over three days, respectively
    // 2.5803081789% and 8.6015409151% annualized. No segment clock rebasing.
    #[test]
    fn shifted_sofr_paydowns_keep_the_full_parent_clock() {
        let spring: &[(Month, &[u8])] = &[
            (Month::April, &[30]),
            (
                Month::May,
                &[
                    1, 2, 3, 6, 7, 8, 9, 10, 13, 14, 15, 16, 17, 20, 21, 22, 23, 24, 28, 29, 30, 31,
                ],
            ),
            (
                Month::June,
                &[
                    3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 17, 18, 20, 21, 24, 25, 26, 27, 28,
                ],
            ),
            (
                Month::July,
                &[
                    1, 2, 3, 5, 8, 9, 10, 11, 12, 15, 16, 17, 18, 19, 22, 23, 24, 25, 26, 29,
                ],
            ),
        ];
        let winter: &[(Month, &[u8])] = &[
            (
                Month::January,
                &[16, 17, 21, 22, 23, 24, 27, 28, 29, 30, 31],
            ),
            (
                Month::February,
                &[
                    3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 18, 19, 20, 21, 24, 25, 26, 27, 28,
                ],
            ),
            (
                Month::March,
                &[
                    3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 31,
                ],
            ),
            (Month::April, &[1, 2, 3, 4, 7, 8, 9, 10, 11, 14, 15, 16]),
        ];
        for (issue, paydown, end, fixing_days, first_growth, cash) in [
            (
                d(2024, Month::May, 2),
                d(2024, Month::May, 7),
                d(2024, Month::August, 1),
                spring,
                0.0003583761359633702,
                9870.534403149876,
            ),
            (
                d(2025, Month::January, 21),
                d(2025, Month::January, 24),
                d(2025, Month::April, 22),
                winter,
                0.0007167950762608882,
                9906.363328987484,
            ),
        ] {
            let mut spec = sofr_spec(None);
            let mut conventions = spec.schedule.get_input();
            conventions.frequency = Tenor::semi_annual();
            spec.schedule = ScheduleParams::new(conventions).expect("single parent");
            spec.rate_spec.compounding =
                FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
            let fixings = fixing_days
                .iter()
                .flat_map(|&(month, days)| {
                    days.iter()
                        .map(move |&day| (d(issue.year(), month, day), 0.043))
                })
                .collect();
            let market = MarketContext::new().insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR",
                    fixings,
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("historical observations"),
            );
            let (_, schedule) = build_single_and_multi(issue, end, paydown, spec, &market, end);
            let schedule = schedule.expect("shifted coupon with paydown");
            let [parent] = schedule.get_meta().coupon_calculations.as_slice() else {
                panic!("expected one parent")
            };
            assert_eq!(parent.contributions.len(), 2);
            let first = &parent.contributions[0];
            assert_eq!(first.end, paydown);
            assert!(
                (first.unit_growth.to_f64().expect("finite contribution") - first_growth).abs()
                    < 1e-16
            );
            let coupon = schedule
                .get_flows()
                .iter()
                .find(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
                .expect("cash coupon");
            assert!((coupon.get_amount().amount() - cash).abs() < 1e-9);
            assert!(schedule.get_meta().projected_fixings.is_empty());
        }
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
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 };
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
