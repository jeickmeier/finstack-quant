//! Compiled floating-coupon accounting shared by projection and path replay.
//!
//! The compiled coupon separates the date on which a term rate is fixed from
//! the accrual start on which its notional is captured.  This matters for
//! reset-lagged coupons when amortization or PIK changes principal between the
//! two dates.  Overnight coupons reuse the canonical incremental observation
//! accumulator.

use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::{Error, Result};

use super::overnight::{
    OvernightObservationSchedule, OvernightObservationSlice, OvernightRateAccumulator,
    OvernightRateConstraints,
};
use super::rate_helpers::{FloatingRateParams, calculate_floating_rate};

/// Contractual dates and year fraction for one floating coupon.
#[derive(Debug, Clone, Copy)]
pub struct FloatingCouponPeriod {
    /// Date on which the coupon starts accruing and captures principal.
    pub accrual_start: Date,
    /// Contractual end of the coupon accrual period.
    pub accrual_end: Date,
    /// Date on which the cash portion is paid. PIK capitalizes at `accrual_end`.
    ///
    /// Business-day adjustment can place this date before an unadjusted
    /// contractual accrual end, such as a Sunday month-end paid on Friday.
    pub payment_date: Date,
    /// Day-count convention used for partial accrued-interest calculations.
    pub day_count: DayCount,
    /// Contractual calendar, coupon frequency, reference period, and termination
    /// convention retained for full and partial day-count calculations.
    pub day_count_context: DayCountContext<'static>,
    /// Full coupon or balance-segment accrual factor in years.
    ///
    /// For ACT/365L this factor owns the contractual 365/366 denominator,
    /// which can come from a larger original coupon period rather than this
    /// segment's end date. Partial accrued interest prorates the stored factor
    /// by actual days. Other conventions must match `day_count_context`.
    pub accrual_factor: f64,
}

/// Cash/PIK split and all-in rate adjustments for one floating coupon.
#[derive(Debug, Clone)]
pub struct FloatingCouponEconomics {
    /// Fraction of total coupon interest paid in cash, in `[0, 1]`.
    pub cash_fraction: f64,
    /// Fraction of total coupon interest capitalized as PIK, in `[0, 1]`.
    pub pik_fraction: f64,
    /// Spread, gearing, and index/all-in floor and cap rules.
    pub rate_params: FloatingRateParams,
}

/// Keep the rounding order identical for rate projection and settlement.
pub(super) fn floating_interest(notional: f64, accrual_factor: f64, all_in_rate: f64) -> f64 {
    notional * accrual_factor * all_in_rate
}

pub(crate) fn settle_floating_rate_amount(
    economics: &FloatingCouponEconomics,
    notional: f64,
    constrained_index_rate: f64,
    projected_index_rate: f64,
    accrual_factor: f64,
) -> Result<FloatingCouponSettlement> {
    if !accrual_factor.is_finite() || accrual_factor < 0.0 {
        return Err(Error::Validation(
            "floating coupon segment accrual factor must be non-negative and finite".to_string(),
        ));
    }
    if !notional.is_finite() || notional < 0.0 {
        return Err(Error::Validation(format!(
            "floating coupon notional must be non-negative and finite, got {notional}"
        )));
    }
    if !constrained_index_rate.is_finite() || !projected_index_rate.is_finite() {
        return Err(Error::Validation(
            "floating coupon index rates must be finite".to_string(),
        ));
    }
    let all_in_rate = calculate_floating_rate(constrained_index_rate, &economics.rate_params);
    let total_amount = floating_interest(notional, accrual_factor, all_in_rate);
    let cash_amount = total_amount * economics.cash_fraction;
    let pik_amount = total_amount * economics.pik_fraction;
    if !all_in_rate.is_finite()
        || !total_amount.is_finite()
        || !cash_amount.is_finite()
        || !pik_amount.is_finite()
    {
        return Err(Error::Validation(
            "floating coupon settlement produced a non-finite value".to_string(),
        ));
    }
    Ok(FloatingCouponSettlement {
        projected_index_rate,
        all_in_rate,
        total_amount,
        cash_amount,
        pik_amount,
    })
}

/// Market-rate observation convention for a compiled floating coupon.
#[derive(Debug, Clone)]
pub enum FloatingRateObservation {
    /// A single term-index fixing whose quoted tenor comes from the resolved
    /// forward curve.
    Term {
        /// Business-day-adjusted fixing date, which can precede accrual start.
        reset_date: Date,
    },
    /// An overnight index aggregated over a compiled observation schedule.
    Overnight {
        /// Calendar-compiled observation dates and weights.
        schedule: OvernightObservationSchedule,
        /// Annual overnight day-count basis, normally 360 or 365.
        day_count_basis: f64,
        /// Daily or period-level index floor and cap rules.
        constraints: OvernightRateConstraints,
    },
}

/// Market-independent floating coupon ready for deterministic or path replay.
#[derive(Debug, Clone)]
pub struct CompiledFloatingCoupon {
    period: FloatingCouponPeriod,
    multi_period_accrual: Option<CashFlowAccrual>,
    economics: FloatingCouponEconomics,
    observation: FloatingRateObservation,
}

/// Cloneable path state for one compiled floating coupon.
///
/// `Default` is the empty state: the term fixing may be locked before the
/// notional is known, and overnight accumulation starts at notional capture.
#[derive(Debug, Clone, Default)]
pub struct FloatingCouponReplayState {
    notional: Option<f64>,
    term_index_rate: Option<f64>,
    overnight: Option<OvernightRateAccumulator>,
}

impl FloatingCouponReplayState {
    /// Whether the state carries a locked fixing, captured notional, or
    /// overnight accumulator.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.notional.is_some() || self.term_index_rate.is_some() || self.overnight.is_some()
    }

    /// Captured accrual-start notional, when available.
    #[must_use]
    pub fn notional(&self) -> Option<f64> {
        self.notional
    }

    /// Locked term-index fixing, when available.
    #[must_use]
    pub fn term_index_rate(&self) -> Option<f64> {
        self.term_index_rate
    }
}

/// Coupon amounts produced when a compiled floating coupon settles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingCouponSettlement {
    /// Index rate before coupon spread, gearing, and all-in bounds.
    pub projected_index_rate: f64,
    /// Coupon rate after all index and all-in adjustments, as a decimal.
    pub all_in_rate: f64,
    /// Total coupon interest before the cash/PIK split.
    pub total_amount: f64,
    /// Cash interest paid to the holder.
    pub cash_amount: f64,
    /// Interest capitalized into outstanding principal.
    pub pik_amount: f64,
}

impl CompiledFloatingCoupon {
    /// Validate and compile one floating coupon with the ICMA grid retained by
    /// its source cashflow.
    ///
    /// # Arguments
    ///
    /// * `period` - Accrual dates, payment date, contractual day count and full accrual factor.
    /// * `economics` - Cash and PIK shares and index rate adjustments.
    /// * `observation` - Term fixing or overnight observation rule.
    /// * `nominal_dates` - Consecutive nominal coupon boundaries for a multi-period ICMA
    ///   accrual. An empty list uses the reference in `period.day_count_context`.
    ///
    /// # Returns
    ///
    /// A reusable coupon descriptor with no market or simulated rate values.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for invalid dates, accrual, split, rate
    /// parameters, or overnight accumulator configuration.
    /// Propagates day-count errors when the supplied contractual context is
    /// incomplete; rejects an accrual factor inconsistent with that context.
    /// ACT/365L instead validates the stored factor's implied actual-day
    /// denominator as 365 or 366, preserving a larger coupon's convention
    /// when this descriptor represents only one balance segment.
    /// An ICMA period crossing a nominal boundary requires a non-empty
    /// `nominal_dates`; an explicit grid incompatible with the accrual's dates,
    /// frequency, or convention is rejected.
    pub fn compile_with_nominal_dates(
        period: FloatingCouponPeriod,
        mut economics: FloatingCouponEconomics,
        observation: FloatingRateObservation,
        nominal_dates: Vec<Date>,
    ) -> Result<Self> {
        let multi_period_accrual = if nominal_dates.is_empty() {
            None
        } else {
            Some(CashFlowAccrual::from_nominal_dates(
                period.accrual_start,
                period.accrual_end,
                period.day_count,
                None,
                period.day_count_context.try_into()?,
                nominal_dates,
            )?)
        };
        if period.accrual_end <= period.accrual_start {
            return Err(Error::Validation(format!(
                "floating coupon accrual end {} must follow start {}",
                period.accrual_end, period.accrual_start
            )));
        }
        if !period.accrual_factor.is_finite() || period.accrual_factor <= 0.0 {
            return Err(Error::Validation(format!(
                "floating coupon accrual factor must be positive and finite, got {}",
                period.accrual_factor
            )));
        }
        validate_fraction(economics.cash_fraction, "cash_fraction")?;
        validate_fraction(economics.pik_fraction, "pik_fraction")?;
        let split = economics.cash_fraction + economics.pik_fraction;
        if (split - 1.0).abs() > 1.0e-12 {
            return Err(Error::Validation(format!(
                "floating coupon cash_fraction + pik_fraction must equal 1, got {split}"
            )));
        }
        economics.rate_params.validate()?;
        let contractual_accrual = if let Some(accrual) = &multi_period_accrual {
            accrual.year_fraction()?
        } else if period.day_count == DayCount::Act365L {
            let actual_days = (period.accrual_end - period.accrual_start).whole_days() as f64;
            let denominator = actual_days / period.accrual_factor;
            if (denominator - 365.0).abs() > 1e-9 && (denominator - 366.0).abs() > 1e-9 {
                return Err(Error::Validation(format!(
                    "ACT/365L coupon accrual factor must imply a 365 or 366 day denominator, got {denominator}",
                )));
            }
            period.accrual_factor
        } else {
            period.day_count.year_fraction(
                period.accrual_start,
                period.accrual_end,
                period.day_count_context,
            )?
        };
        if (contractual_accrual - period.accrual_factor).abs()
            > 1e-12 * contractual_accrual.abs().max(1.0)
        {
            return Err(Error::Validation(format!(
                "floating coupon accrual factor {} differs from contractual day count {contractual_accrual}",
                period.accrual_factor,
            )));
        }
        match &observation {
            FloatingRateObservation::Overnight {
                schedule,
                day_count_basis,
                constraints,
            } => {
                if schedule.accrual_period() != (period.accrual_start, period.accrual_end) {
                    return Err(Error::Validation(
                        "overnight observations must match the contractual coupon period".into(),
                    ));
                }
                let _ = schedule.accumulator(*day_count_basis, *constraints)?;
                if constraints.application
                    == super::specs::OvernightIndexConstraintApplication::Daily
                {
                    for (name, economic_bound, observation_bound) in [
                        (
                            "index_floor_bp",
                            economics.rate_params.index_floor_bp,
                            constraints.index_floor_bp,
                        ),
                        (
                            "index_cap_bp",
                            economics.rate_params.index_cap_bp,
                            constraints.index_cap_bp,
                        ),
                    ] {
                        if economic_bound.is_some() && economic_bound != observation_bound {
                            return Err(Error::Validation(format!(
                                "overnight daily {name} must match the observation constraint"
                            )));
                        }
                    }
                    // Daily index bounds belong to observation replay, not the
                    // annualized compound rate produced by that replay.
                    economics.rate_params.index_floor_bp = None;
                    economics.rate_params.index_cap_bp = None;
                }
            }
            FloatingRateObservation::Term { .. } => {}
        }
        Ok(Self {
            period,
            multi_period_accrual,
            economics,
            observation,
        })
    }

    /// Return the contractual period metadata.
    #[must_use]
    pub const fn period(&self) -> FloatingCouponPeriod {
        self.period
    }

    /// Return the market-rate observation rule.
    #[must_use]
    pub fn observation(&self) -> &FloatingRateObservation {
        &self.observation
    }

    /// Return the coupon cash/PIK and all-in rate rules.
    #[must_use]
    pub fn economics(&self) -> &FloatingCouponEconomics {
        &self.economics
    }

    /// Lock the term-index fixing without capturing the accrual notional.
    ///
    /// # Arguments
    ///
    /// * `state` - Mutable replay state for this compiled coupon.
    /// * `index_rate` - Observed term-index fixing as a decimal rate.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for an overnight coupon, a non-finite
    /// rate, or a duplicate fixing.
    pub fn observe_term(
        &self,
        state: &mut FloatingCouponReplayState,
        index_rate: f64,
    ) -> Result<()> {
        if !matches!(self.observation, FloatingRateObservation::Term { .. }) {
            return Err(Error::Validation(
                "cannot apply a term fixing to an overnight coupon".to_string(),
            ));
        }
        if !index_rate.is_finite() {
            return Err(Error::Validation(format!(
                "floating term-index fixing must be finite, got {index_rate}"
            )));
        }
        if state.term_index_rate.is_some() {
            return Err(Error::Validation(
                "floating term-index fixing was supplied more than once".to_string(),
            ));
        }
        state.term_index_rate = Some(index_rate);
        Ok(())
    }

    /// Capture the principal on which this coupon accrues.
    ///
    /// # Arguments
    ///
    /// * `state` - Mutable replay state for this compiled coupon.
    /// * `notional` - Outstanding principal after all same-day accrual-start
    ///   balance events, in currency units.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a negative/non-finite notional or a
    /// duplicate capture, and propagates overnight accumulator validation.
    pub fn capture_notional(
        &self,
        state: &mut FloatingCouponReplayState,
        notional: f64,
    ) -> Result<()> {
        if !notional.is_finite() || notional < 0.0 {
            return Err(Error::Validation(format!(
                "floating coupon notional must be non-negative and finite, got {notional}"
            )));
        }
        if state.notional.is_some() {
            return Err(Error::Validation(
                "floating coupon notional was captured more than once".to_string(),
            ));
        }
        if let FloatingRateObservation::Overnight {
            schedule,
            day_count_basis,
            constraints,
        } = &self.observation
        {
            state.overnight = Some(schedule.accumulator(*day_count_basis, *constraints)?);
        }
        state.notional = Some(notional);
        Ok(())
    }

    /// Advance an overnight coupon through a contractual accrual date.
    ///
    /// # Arguments
    ///
    /// * `state` - Mutable replay state after notional capture.
    /// * `end` - Contractual accrual cutoff, which may lie inside the period.
    /// * `rate` - Callback returning each historical, projected, or simulated
    ///   overnight fixing as a decimal rate.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a term coupon or an overnight coupon
    /// advanced before notional capture, and propagates observation replay
    /// validation and callback errors.
    pub fn advance_overnight<F>(
        &self,
        state: &mut FloatingCouponReplayState,
        end: Date,
        rate: F,
    ) -> Result<()>
    where
        F: FnMut(&OvernightObservationSlice) -> Result<f64>,
    {
        let FloatingRateObservation::Overnight { schedule, .. } = &self.observation else {
            return Err(Error::Validation(
                "cannot advance overnight observations for a term coupon".to_string(),
            ));
        };
        let accumulator = state.overnight.as_mut().ok_or_else(|| {
            Error::Validation(
                "overnight coupon must capture accrual-start notional before replay".to_string(),
            )
        })?;
        schedule.advance(accumulator, end, rate)?;
        Ok(())
    }

    /// Settle a coupon (or a constant-balance segment of it) from an observed
    /// index rate and notional.
    ///
    /// Schedule emission and replay state both settle through this method, so
    /// gearing, spread, and cash/PIK arithmetic are shared. Bound placement is
    /// not: for overnight coupons, schedule emission pre-composes the period
    /// index and all-in bounds into `constrained_index_rate` and compiles this
    /// coupon with bound-free params, while the bond LSMC replay keeps the
    /// bounds in the params. The results agree because the clamps are
    /// idempotent; a change to how either side applies bounds must be made in
    /// both.
    ///
    /// # Arguments
    ///
    /// * `notional` - Accrual-start outstanding principal in currency units.
    /// * `constrained_index_rate` - Decimal index rate after any overnight
    ///   daily/period index constraints (and, from schedule emission, the
    ///   all-in bound adjustment); for term coupons this is the fixing.
    /// * `projected_index_rate` - Decimal index rate recorded as cashflow
    ///   metadata before overnight period constraints.
    /// * `accrual_factor` - Year fraction accrued on `notional`: the full
    ///   period's for a whole coupon, a segment's for a balance segment.
    ///
    /// # Returns
    ///
    /// All-in coupon rate and total, cash, and PIK amounts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when an input or calculated amount is
    /// non-finite or when `notional` or `accrual_factor` is negative.
    pub(crate) fn settle_index_rate(
        &self,
        notional: f64,
        constrained_index_rate: f64,
        projected_index_rate: f64,
        accrual_factor: f64,
    ) -> Result<FloatingCouponSettlement> {
        settle_floating_rate_amount(
            &self.economics,
            notional,
            constrained_index_rate,
            projected_index_rate,
            accrual_factor,
        )
    }

    /// Settle this coupon from its locked replay state.
    ///
    /// # Arguments
    ///
    /// * `state` - Replay state containing the term fixing or completed
    ///   overnight accumulator and the accrual-start notional.
    ///
    /// # Returns
    ///
    /// All-in coupon rate and total, cash, and PIK amounts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when required state is missing or overnight
    /// replay has not reached the full contractual accrual end, and
    /// propagates settlement validation.
    pub fn settle(&self, state: &FloatingCouponReplayState) -> Result<FloatingCouponSettlement> {
        let notional = state.notional.ok_or_else(|| {
            Error::Validation("floating coupon settled before notional capture".to_string())
        })?;
        match &self.observation {
            FloatingRateObservation::Term { .. } => {
                let index_rate = state.term_index_rate.ok_or_else(|| {
                    Error::Validation("floating term coupon settled before fixing".to_string())
                })?;
                self.settle_index_rate(notional, index_rate, index_rate, self.period.accrual_factor)
            }
            FloatingRateObservation::Overnight { .. } => {
                let accumulator = state.overnight.as_ref().ok_or_else(|| {
                    Error::Validation("floating overnight coupon settled before replay".to_string())
                })?;
                if !accumulator.is_complete() {
                    return Err(Error::Validation(
                        "floating overnight coupon settled before full contractual replay".into(),
                    ));
                }
                let replay = accumulator.result()?;
                self.settle_index_rate(
                    notional,
                    replay.constrained_rate,
                    replay.projected_rate,
                    self.period.accrual_factor,
                )
            }
        }
    }

    /// Compute total accrued interest through an interior date.
    ///
    /// # Arguments
    ///
    /// * `state` - Replay state containing accrual-start notional and the rate
    ///   observed through the requested date.
    /// * `date` - Exercise or reporting date; dates before accrual start or on
    ///   or after both cash payment and accrual end return zero. The caller
    ///   separates cash entitlement at payment from PIK entitlement at accrual end.
    ///
    /// # Returns
    ///
    /// Total accrued coupon amount before the cash/PIK split.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for missing active state or overnight
    /// replay through a different date, and propagates
    /// day-count and overnight replay errors.
    pub fn accrued_amount(&self, state: &FloatingCouponReplayState, date: Date) -> Result<f64> {
        if date <= self.period.accrual_start
            || date >= self.period.payment_date.max(self.period.accrual_end)
        {
            return Ok(0.0);
        }
        let notional = state.notional.ok_or_else(|| {
            Error::Validation("active floating coupon has no captured notional".to_string())
        })?;
        let elapsed_end = date.min(self.period.accrual_end);
        let mut context = self.period.day_count_context;
        context.end_is_termination_date = context
            .end_is_termination_date
            .map(|terminal| terminal && elapsed_end == self.period.accrual_end);
        let elapsed = if let Some(accrual) = &self.multi_period_accrual {
            accrual
                .subperiod(self.period.accrual_start, elapsed_end)?
                .year_fraction()?
        } else if self.period.day_count == DayCount::Act365L {
            // ACT/365L chooses its 365/366 denominator from the full coupon
            // period, including a future leap day or the contractual end year.
            // Truncating the period at a reporting date must not change it.
            super::periods::prorated_actual_accrual(
                (self.period.accrual_start, self.period.accrual_end),
                self.period.accrual_start,
                elapsed_end,
                self.period.accrual_factor,
            )?
        } else {
            self.period
                .day_count
                .year_fraction(self.period.accrual_start, elapsed_end, context)?
        };
        let index_rate = match &self.observation {
            FloatingRateObservation::Term { .. } => state.term_index_rate.ok_or_else(|| {
                Error::Validation("active floating term coupon has no fixing".to_string())
            })?,
            FloatingRateObservation::Overnight { .. } => {
                let accumulator = state.overnight.as_ref().ok_or_else(|| {
                    Error::Validation("active overnight coupon has no replay state".to_string())
                })?;
                if accumulator.accrued_through() != elapsed_end {
                    return Err(Error::Validation(
                        "overnight accrued interest requires replay through the requested accrual date".into(),
                    ));
                }
                accumulator.result()?.constrained_rate
            }
        };
        let amount =
            notional * elapsed * calculate_floating_rate(index_rate, &self.economics.rate_params);
        if amount.is_finite() {
            Ok(amount)
        } else {
            Err(Error::Validation(
                "floating coupon accrued amount is non-finite".to_string(),
            ))
        }
    }
}

fn validate_fraction(value: f64, label: &str) -> Result<()> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "floating coupon {label} must be finite and in [0, 1], got {value}"
        )))
    }
}

#[cfg(test)]
#[path = "tests/floating_replay.rs"]
mod tests;
