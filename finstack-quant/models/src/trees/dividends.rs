//! Dated source admission for the flat-carry escrowed stock model.
use super::{BinomialTree, DividendPhase, DividendReserve, LatticeExercise};
use crate::types::OptionMarketParams;
use finstack_quant_core::{
    Error, Result,
    dates::Date,
    market_data::{
        dividends::{DividendEvent, DividendSchedule},
        traits::Discounting,
    },
    math::{scale_mul_exp, summation::NeumaierAccumulator},
};

/// Gross dividend claim per share at the ex-date, in the cash currency.
///
/// # Arguments
///
/// * `event` - Validated distribution in the same currency and share basis as spot.
/// * `funding` - Matching discount curve, queried on the ex and payment dates.
///   Same-day cash and zero amounts need no discount lookup.
///
/// # Errors
///
/// Rejects positive cash paid before ex or an unresolved relative factor or claim.
pub fn ex_claim(event: &DividendEvent, funding: &dyn Discounting) -> Result<f64> {
    let ex = event.get_ex_date();
    let pay = event.get_pay_date();
    let amount = event.get_amount().amount();
    if amount == 0.0 || ex == pay {
        return Ok(amount);
    }
    if pay < ex {
        return Err(Error::Validation(format!(
            "dividend {} paid before ex",
            event.get_event_id()
        )));
    }
    let claim = amount * funding.df_between_dates(ex, pay)?;
    if !claim.is_finite() || claim <= 0.0 {
        return Err(Error::Validation(format!(
            "invalid ex claim for dividend {}",
            event.get_event_id()
        )));
    }
    Ok(claim)
}

/// Deterministic per-share claims on a single ACT/365F stock model.
///
/// The owner supplies the identified schedule after matching underlying,
/// share basis, currency, funding source and information cutoff to the quote.
/// Borrowing the original schedule preserves event IDs, zero rows and pay dates.
pub struct DatedDividends<'a> {
    /// Full source events, including any earlier crossed transfers.
    pub schedule: &'a DividendSchedule,
    /// Funding curve for discounting each payment to its own ex date.
    pub funding: &'a dyn Discounting,
    /// Valuation date, corresponding to model time zero.
    pub as_of: Date,
    /// Option expiry date, matching the market expiry in ACT/365F years.
    pub expiry: Date,
    /// Final included ex date, at or beyond expiry. Payment dates can be later.
    pub horizon: Date,
    /// Phase of the quoted spot at valuation.
    pub origin: DividendPhase,
    /// Phase determining the intrinsic payoff at expiry.
    pub terminal: DividendPhase,
}

impl BinomialTree {
    /// Value escrowed exercise rights using identified dividend events.
    ///
    /// # Arguments
    ///
    /// * `market_params` - Spot and strike per share in the schedule currency,
    ///   ACT/365F expiry, absolute annual lognormal volatility of the risky
    ///   stock component, annual continuous discount rate and residual yield.
    /// * `exercise` - Explicit admitted exercise nodes and phases, or American eligibility.
    /// * `source` - Owner-qualified schedule, dates, phases and funding curve.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent dates, unsupported payment chronology, off-grid
    /// transfers and any failed source or numerical calculation.
    pub fn price_with_schedule(
        &self,
        market_params: &OptionMarketParams,
        exercise: LatticeExercise<'_>,
        source: &DatedDividends<'_>,
    ) -> Result<f64> {
        let days = (source.expiry - source.as_of).whole_days();
        if days < 0
            || source.horizon < source.expiry
            || market_params.time_to_expiry - days as f64 / 365.0 != 0.0
            || source.schedule.get_events().len() > self.budget
        {
            return Err(Error::Validation(
                "inconsistent dividend calendar, ACT/365F expiry or event budget".into(),
            ));
        }
        market_params.validate()?;
        if days == 0 {
            // A qualified terminal-phase quote already contains its reserve.
            // There are no live transfers or funding lookups at expiry.
            return self.price_with_reserve(
                market_params,
                exercise,
                DividendReserve {
                    origin: source.origin,
                    terminal: source.terminal,
                    jumps: &[],
                    after_expiry: 0.0,
                },
            );
        }
        let carry = market_params.rate - market_params.dividend_yield;
        let mut jumps = Vec::new();
        let mut later = NeumaierAccumulator::new();
        for event in source.schedule.get_events() {
            let date = event.get_ex_date();
            if date < source.as_of || (date == source.as_of && source.origin == DividendPhase::Ex) {
                continue;
            }
            if date > source.horizon {
                break;
            }
            let claim = ex_claim(event, source.funding)?;
            if claim == 0.0 {
                continue;
            }
            if date > source.expiry {
                let elapsed = (date - source.expiry).whole_days() as f64 / 365.0;
                later.add(scale_mul_exp(claim, -carry * elapsed)?)?;
                continue;
            }
            let scaled = i128::from((date - source.as_of).whole_days()) * self.steps as i128;
            if scaled % i128::from(days) != 0 {
                return Err(Error::Validation(format!(
                    "dividend {} on {date} is off the {}-step ACT/365F grid",
                    event.get_event_id(),
                    self.steps,
                )));
            }
            jumps.push(((scaled / i128::from(days)) as usize, claim));
        }
        self.price_with_reserve(
            market_params,
            exercise,
            DividendReserve {
                origin: source.origin,
                terminal: source.terminal,
                jumps: &jumps,
                after_expiry: later.get_total()?,
            },
        )
    }
}
