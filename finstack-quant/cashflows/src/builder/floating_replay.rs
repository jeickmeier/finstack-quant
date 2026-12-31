//! Bound, constant-principal replay over one original contractual coupon.
//! The model owner determines when its observations are available and posts
//! the cash and capitalization events independently of this calculation.

use super::coupon_amount::coupon_amount;
use super::{
    CouponType, FloatingRateSpec, OvernightObservationSchedule, OvernightObservationSlice,
    OvernightRateAccumulator, OvernightRateConstraints, OvernightRateReplay, RateControls,
    SchedulePeriod, TermObservation, interval, overnight_index_basis,
};
use finstack_quant_core::{
    Error, Result,
    currency::Currency,
    dates::{BusinessDayConvention, Date, calendar_by_id_strict},
    money::Money,
};
use rust_decimal::Decimal;
use std::sync::Arc;

/// Information used to determine an overnight quote, ordered by the strongest
/// qualification required to describe a combination of quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OvernightRateSource {
    /// An available published observation.
    Observed,
    /// A forward projection, including unpublished past observations.
    Projected,
    /// A value supplied by a simulation owner.
    Scenario,
}

#[derive(Debug)]
struct Contract {
    period: SchedulePeriod,
    rate_spec: FloatingRateSpec,
    coupon_type: CouponType,
    currency: Currency,
    term_interval: Option<(Date, Date, Date, f64)>,
    overnight: Option<(OvernightObservationSchedule, OvernightRateAccumulator)>,
}

/// An immutable parent. Clones share its identity and accept each other's checkpoints.
#[derive(Debug, Clone)]
pub struct CompiledFloatingCoupon(Arc<Contract>);

/// One independently progressing, in-memory checkpoint for its compiled parent.
#[derive(Debug, Clone)]
pub struct FloatingCouponReplayState {
    owner: Arc<Contract>,
    notional: Option<Money>,
    term: Option<TermObservation>,
    overnight: Option<OvernightRateAccumulator>,
    source: Option<OvernightRateSource>,
}

impl FloatingCouponReplayState {
    /// Exact principal asserted constant from accrual start, including a captured zero.
    pub fn get_notional(&self) -> Option<Money> {
        self.notional
    }

    /// Qualified observation locked for a term coupon, if available.
    pub fn get_term_observation(&self) -> Option<&TermObservation> {
        self.term.as_ref()
    }

    /// Exclusive calendar endpoint of accumulated overnight weights, absent for term.
    pub fn get_accrued_through(&self) -> Option<Date> {
        self.overnight
            .as_ref()
            .map(OvernightRateAccumulator::accrued_through)
    }

    /// Qualification of the overnight rates consumed so far, absent before the first quote.
    pub fn get_overnight_source(&self) -> Option<OvernightRateSource> {
        self.source
    }
}

/// Read-only calculation result. The holder posts cash at payment and PIK at accrual end.
#[derive(Debug, Clone)]
pub struct FloatingCouponSettlement {
    /// Original accrual, payment and nominal-reference context.
    pub period: SchedulePeriod,
    /// Term quote and its source. Overnight coupons carry no single reset.
    pub term_observation: Option<TermObservation>,
    /// Qualification of the overnight path, absent for term.
    pub overnight_source: Option<OvernightRateSource>,
    /// Final contractual annual decimal rate after all adjustments.
    pub all_in_rate: Decimal,
    /// Signed full interest before allocation. A PIK-only coupon can have
    /// a 12-place capitalized amount different from this calculated total.
    pub total_amount: Money,
    /// Signed cash share in the principal currency.
    pub cash_amount: Money,
    /// Nonnegative noncash increase to principal at accrual end.
    pub pik_delta: Money,
}

impl CompiledFloatingCoupon {
    /// Bind one complete period to its floating terms and compile observation timing.
    ///
    /// # Arguments
    ///
    /// * `period` - Original guarded schedule parent, with its complete accrual context.
    /// * `rate_spec` - Contractual index, compounding convention and rate controls.
    /// * `coupon_type` - Exact contractual split between cash and capitalization.
    /// * `currency` - Currency of the index and all principal and interest amounts.
    /// * `fixing_convention` - Product adjustment after the term reset lag on the
    ///   joint benchmark calendar. None preserves the unadjusted reset and is
    ///   required for overnight compounding.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent conventions, dates, index identity or rate and split controls.
    pub fn compile(
        period: SchedulePeriod,
        rate_spec: FloatingRateSpec,
        coupon_type: CouponType,
        currency: Currency,
        fixing_convention: Option<BusinessDayConvention>,
    ) -> Result<Self> {
        let rate = &rate_spec;
        rate.validate()?;
        rate.validate_currency(currency)?;
        coupon_type.validate()?;
        let start = period.get_accrual_start();
        let end = period.get_accrual_end();
        let fraction = period.get_accrual_year_fraction();
        if start >= end || !fraction.is_finite() || fraction < 0. || !period.is_full_parent() {
            return Err(Error::Validation(
                "invalid floating coupon parent accrual context".into(),
            ));
        }
        let calendar_id = rate.get_fixing_calendar_id()?;
        let calendar = calendar_by_id_strict(calendar_id)?;
        let index = rate.index_id.as_str();
        let (term_interval, overnight) = if rate.compounding.is_overnight() {
            if period.get_reset_date().is_some() || fixing_convention.is_some() {
                return Err(Error::Validation(
                    "an overnight parent cannot have a term reset".into(),
                ));
            }
            let schedule =
                OvernightObservationSchedule::compile(start, end, rate.compounding, calendar)?;
            let basis = overnight_index_basis(index, rate.overnight_basis)?;
            let constraints = OvernightRateConstraints {
                application: rate.overnight_index_constraints.ok_or_else(|| {
                    Error::Validation("overnight index constraint placement is required".into())
                })?,
                index_floor_bp: rate.index_floor_bp,
                index_cap_bp: rate.index_cap_bp,
            };
            let initial = schedule.accumulator(basis, constraints)?;
            (None, Some((schedule, initial)))
        } else {
            (
                Some(interval(
                    rate,
                    currency,
                    start,
                    end,
                    period.get_reset_date(),
                    fixing_convention,
                )?),
                None,
            )
        };
        Ok(Self(Arc::new(Contract {
            period,
            rate_spec,
            coupon_type,
            currency,
            term_interval,
            overnight,
        })))
    }

    /// Original schedule parent, including its complete day-count context.
    pub fn get_period(&self) -> &SchedulePeriod {
        &self.0.period
    }

    /// Original floating terms used by this parent.
    pub fn get_rate_spec(&self) -> &FloatingRateSpec {
        &self.0.rate_spec
    }

    /// Contractual cash and capitalization split.
    pub fn get_coupon_type(&self) -> CouponType {
        self.0.coupon_type
    }

    /// Contractual denomination for the notional and all monetary components.
    pub fn get_currency(&self) -> Currency {
        self.0.currency
    }

    /// Compiled observation blocks of an overnight parent, absent for term.
    pub fn get_overnight_schedule(&self) -> Option<&OvernightObservationSchedule> {
        self.0.overnight.as_ref().map(|(schedule, _)| schedule)
    }

    /// Create an independent empty state. Overnight weights start at the parent's first date.
    pub fn new_state(&self) -> FloatingCouponReplayState {
        FloatingCouponReplayState {
            owner: Arc::clone(&self.0),
            term: None,
            notional: None,
            overnight: self
                .0
                .overnight
                .as_ref()
                .map(|(_, initial)| initial.clone()),
            source: None,
        }
    }

    /// Validate an in-memory checkpoint before restoring it against this parent.
    ///
    /// # Arguments
    ///
    /// * `state` - Checkpoint created by this compiled coupon or one of its clones.
    pub fn validate_state(&self, state: &FloatingCouponReplayState) -> Result<()> {
        if Arc::ptr_eq(&self.0, &state.owner) {
            Ok(())
        } else {
            Err(Error::Validation(
                "floating replay state belongs to another parent".into(),
            ))
        }
    }

    /// Admit a scenario quote on the term index interval resolved at compilation.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Information date selected by the model owner.
    /// * `raw_rate` - Annual decimal index quote before contractual controls.
    pub fn get_model_observation(&self, as_of: Date, raw_rate: f64) -> Result<TermObservation> {
        let bounds = self
            .0
            .term_interval
            .ok_or_else(|| Error::Validation("a term quote requires a term coupon".into()))?;
        TermObservation::admit(&self.0.rate_spec, self.0.currency, bounds, as_of, raw_rate)
    }

    /// Verify an observation before using its fixing clock or valuation inputs.
    ///
    /// # Arguments
    ///
    /// * `observation` - Qualified quote and provenance to compare with the compiled contract.
    pub fn validate_observation(&self, observation: &TermObservation) -> Result<()> {
        let expected = self.get_model_observation(observation.as_of, observation.raw_rate)?;
        observation.validate_contract(&self.0.rate_spec, expected)
    }

    /// Lock one term observation independently of principal capture.
    ///
    /// # Arguments
    ///
    /// * `state` - Bound term state without a previous lock.
    /// * `observation` - Qualified quote, actual index dates and information provenance.
    pub fn observe_term(
        &self,
        state: &mut FloatingCouponReplayState,
        observation: TermObservation,
    ) -> Result<()> {
        self.validate_state(state)?;
        if state.overnight.is_some() || state.term.is_some() {
            return Err(Error::Validation(
                "term observation requires an unlocked term coupon".into(),
            ));
        }
        self.validate_observation(&observation)?;
        state.term = Some(observation);
        Ok(())
    }

    /// Capture principal once, independently of observed rates.
    ///
    /// # Arguments
    ///
    /// * `state` - Bound state without a previous notional capture.
    /// * `notional` - Nonnegative post-event balance at logical accrual start in the
    ///   parent currency. The caller asserts it is constant over the entire parent.
    pub fn capture_notional(
        &self,
        state: &mut FloatingCouponReplayState,
        notional: Money,
    ) -> Result<()> {
        self.validate_state(state)?;
        if state.notional.is_some()
            || notional.currency() != self.0.currency
            || notional.amount_decimal() < Decimal::ZERO
        {
            return Err(Error::Validation(
                "expected one nonnegative notional in the parent currency".into(),
            ));
        }
        state.notional = Some(notional);
        Ok(())
    }

    /// Accumulate a native overnight prefix atomically, with or without captured principal.
    ///
    /// # Arguments
    ///
    /// * `state` - Bound overnight state advanced only upon success.
    /// * `end` - Nondecreasing exclusive calendar endpoint within this parent.
    /// * `rate` - Owner-qualified annual decimal quote and information source for each
    ///   required block. External provider side effects are outside the transaction.
    pub fn advance_overnight<F>(
        &self,
        state: &mut FloatingCouponReplayState,
        end: Date,
        mut rate: F,
    ) -> Result<()>
    where
        F: FnMut(&OvernightObservationSlice) -> Result<(f64, OvernightRateSource)>,
    {
        self.validate_state(state)?;
        let (Some(schedule), Some(accumulator)) =
            (self.get_overnight_schedule(), state.overnight.as_mut())
        else {
            return Err(Error::Validation("expected an overnight coupon".into()));
        };
        let mut source = state.source;
        schedule.advance(accumulator, end, |slice| {
            let (quote, role) = rate(slice)?;
            source = source.max(Some(role));
            Ok(quote)
        })?;
        state.source = source;
        Ok(())
    }

    /// Native overnight growth and weights through the current endpoint.
    ///
    /// # Arguments
    ///
    /// * `state` - Bound overnight checkpoint. A prefix does not determine a final settlement.
    pub fn get_overnight_prefix(
        &self,
        state: &FloatingCouponReplayState,
    ) -> Result<OvernightRateReplay> {
        self.validate_state(state)?;
        state
            .overnight
            .as_ref()
            .ok_or_else(|| Error::Validation("expected an overnight coupon".into()))?
            .result()
    }

    /// Compute the exact full-parent split without advancing, clearing or posting any state.
    ///
    /// # Arguments
    ///
    /// * `state` - Bound checkpoint with captured principal and all required observations.
    pub fn get_settlement(
        &self,
        state: &FloatingCouponReplayState,
    ) -> Result<FloatingCouponSettlement> {
        self.validate_state(state)?;
        let notional = state
            .notional
            .ok_or_else(|| Error::Validation("missing floating coupon notional".into()))?;
        let spec = &self.0;
        let all_in_rate = if let Some(accumulator) = &state.overnight {
            if !accumulator.is_complete() {
                return Err(Error::Validation("overnight replay is incomplete".into()));
            }
            let replay = accumulator.result()?;
            replay.get_monetary_growth()?;
            let placement = spec.rate_spec.overnight_index_constraints.ok_or_else(|| {
                Error::Internal("missing compiled overnight index placement".into())
            })?;
            replay.contract_rate(&RateControls::from_spec(&spec.rate_spec), placement)?
        } else {
            state
                .term
                .as_ref()
                .ok_or_else(|| Error::Validation("missing term observation".into()))?
                .rate
        };
        let period = self.0.period;
        let (total_amount, cash_amount, pik_delta) =
            coupon_amount(notional, all_in_rate, &period, spec.coupon_type)?;
        Ok(FloatingCouponSettlement {
            period,
            term_observation: state.term.clone(),
            overnight_source: state.source,
            all_in_rate,
            total_amount,
            cash_amount,
            pik_delta,
        })
    }
}

#[cfg(test)]
#[path = "tests/floating_replay.rs"]
mod tests;
