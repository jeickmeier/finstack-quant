//! Contractual term-index caplet schedules on the ACT/365F model clock.

use super::super::{CapFloorQuote, SwapFrequency, pricing::cap_floor_periods};
use finstack_quant_core::{Error, Result};

/// One live term-index caplet or floorlet, per unit notional.
///
/// Model times use ACT/365F years from the valuation date. Coupon accrual is
/// independent of that clock and retains the index's contractual day count.
/// Compounded overnight coupons require a different option model and are not
/// represented by this term-index schedule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CapletSchedule {
    /// Positive rate fixing time, at or before the accrual-period start.
    pub(crate) fixing_time: f64,
    /// Accrual-period start time, including contractual spot settlement.
    pub(crate) start_time: f64,
    /// Accrual-period end time, before any payment delay.
    pub(crate) end_time: f64,
    /// Coupon payment time, at or after accrual start. Calendar adjustment may
    /// move payment before the unadjusted accrual end.
    pub(crate) payment_time: f64,
    /// Model-clock value date of the published term fixing.
    pub(crate) index_start_time: f64,
    /// Model-clock maturity of that fixing, including its full quoted tenor on stubs.
    pub(crate) index_end_time: f64,
    /// Published index year fraction used to annualize its forward rate.
    pub(crate) index_accrual: f64,
    /// Contractual coupon year fraction multiplying the option payoff, including stubs.
    pub(crate) accrual: f64,
}

/// Contractual live term-index coupons underlying one flat cap/floor quote.
///
/// Periods are prepared with the quote's explicit first-coupon convention.
/// Periods must be ordered and non-overlapping; the final accrual-period end
/// must equal the associated quote's maturity on the model clock.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CapFloorSchedule {
    /// Live caplet/floorlet periods in increasing fixing-time order.
    pub(crate) periods: Vec<CapletSchedule>,
}

impl CapFloorSchedule {
    pub(crate) fn synthetic(
        maturity: f64,
        frequency: SwapFrequency,
        include_first_coupon: bool,
    ) -> Self {
        let mut schedule = Self {
            periods: cap_floor_periods(maturity, frequency)
                .map(|(start_time, end_time, accrual)| CapletSchedule {
                    fixing_time: start_time,
                    start_time,
                    end_time,
                    payment_time: end_time,
                    index_start_time: start_time,
                    index_end_time: end_time,
                    index_accrual: accrual,
                    accrual,
                })
                .collect(),
        };
        schedule.apply_first_coupon_convention(include_first_coupon);
        schedule
    }

    fn apply_first_coupon_convention(&mut self, include_first_coupon: bool) {
        if !include_first_coupon && !self.periods.is_empty() {
            self.periods.remove(0);
        }
    }

    fn validate(&self, maturity: f64) -> Result<()> {
        if self.periods.is_empty() {
            return Err(Error::Validation(
                "cap/floor schedule has no live caplets after applying the first-coupon convention"
                    .into(),
            ));
        }
        for (index, period) in self.periods.iter().enumerate() {
            if ![
                period.fixing_time,
                period.start_time,
                period.end_time,
                period.payment_time,
                period.index_start_time,
                period.index_end_time,
                period.index_accrual,
                period.accrual,
            ]
            .iter()
            .all(|value| value.is_finite())
                || period.fixing_time <= 0.0
                || period.start_time < period.fixing_time
                || period.index_start_time < period.fixing_time
                || period.index_end_time <= period.index_start_time
                || period.index_accrual <= 0.0
                || period.end_time <= period.start_time
                || period.payment_time < period.start_time
                || period.accrual <= 0.0
            {
                return Err(Error::Validation(format!(
                    "invalid term-index caplet schedule at period {index}: require positive fixing/accrual, fixing <= start < end, and payment >= start"
                )));
            }
            if index > 0 {
                let previous = &self.periods[index - 1];
                if period.fixing_time <= previous.fixing_time
                    || period.start_time < previous.end_time - 1e-10
                {
                    return Err(Error::Validation(format!(
                        "cap/floor schedule periods must be ordered and non-overlapping at period {index}"
                    )));
                }
            }
        }
        if self
            .periods
            .last()
            .is_some_and(|period| (period.end_time - maturity).abs() > 1e-10)
        {
            return Err(Error::Validation(
                "cap/floor schedule final accrual end must match quote maturity".into(),
            ));
        }
        Ok(())
    }
}

pub(crate) fn prepare_cap_floor_schedules(
    quotes: &[CapFloorQuote],
    schedules: Option<&[CapFloorSchedule]>,
    frequency: SwapFrequency,
) -> Result<Vec<CapFloorSchedule>> {
    if let Some(schedules) = schedules
        && schedules.len() != quotes.len()
    {
        return Err(Error::Validation(format!(
            "cap/floor schedules.len() ({}) must match quotes.len() ({})",
            schedules.len(),
            quotes.len()
        )));
    }
    quotes
        .iter()
        .enumerate()
        .map(|(index, quote)| {
            let schedule = schedules.map_or_else(
                || {
                    CapFloorSchedule::synthetic(
                        quote.maturity,
                        frequency,
                        quote.include_first_coupon,
                    )
                },
                |schedules| {
                    let mut schedule = schedules[index].clone();
                    schedule.apply_first_coupon_convention(quote.include_first_coupon);
                    schedule
                },
            );
            schedule.validate(quote.maturity).map_err(|error| {
                Error::Validation(format!(
                    "invalid cap/floor schedule at quote {index}: {error}"
                ))
            })?;
            Ok(schedule)
        })
        .collect()
}
