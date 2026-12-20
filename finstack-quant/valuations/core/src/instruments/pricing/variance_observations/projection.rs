//! Uncentered second moments on the qualified close-to-close grid.

use super::{MAX_VARIANCE_OBSERVATION_DATES, PreparedVarianceSchedule};
use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_sum};
use finstack_quant_core::math::stats::log_returns;
use finstack_quant_core::{Error, Result};

/// Pending log return with its observed move, dated carry and integrated variation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingVarianceInterval {
    log_forward_ratio: f64,
    variation: ScaledFloat,
}

impl PendingVarianceInterval {
    /// Integrate a flat volatility without first rounding its square to binary64.
    ///
    /// # Arguments
    ///
    /// * `log_forward_ratio` - Observed log move plus remaining dated log carry.
    /// * `volatility` - Nonnegative annual volatility in decimal units.
    /// * `years` - Strictly positive time on the elected volatility clock.
    pub fn flat(log_forward_ratio: f64, volatility: f64, years: f64) -> Result<Self> {
        if !log_forward_ratio.is_finite()
            || !volatility.is_finite()
            || volatility < 0.0
            || !years.is_finite()
            || years <= 0.0
        {
            return Err(Error::Validation(
                "flat variance requires finite carry, nonnegative volatility and positive time"
                    .into(),
            ));
        }
        let sigma = ScaledFloat::new(volatility);
        Ok(Self {
            log_forward_ratio,
            variation: sigma.mul_scaled(sigma).mul_scaled(ScaledFloat::new(years)),
        })
    }

    /// Difference integrated variation obtained from two strip expiries.
    ///
    /// # Arguments
    ///
    /// * `log_forward_ratio` - Observed log move plus remaining dated log carry.
    /// * `start_variation` - Nonnegative cumulative variation at the opening, zero at origin.
    /// * `end_variation` - Nonnegative cumulative variation at the closing expiry.
    pub fn strip(log_forward_ratio: f64, start_variation: f64, end_variation: f64) -> Result<Self> {
        if !log_forward_ratio.is_finite()
            || !start_variation.is_finite()
            || !end_variation.is_finite()
            || start_variation < 0.0
            || end_variation < start_variation
        {
            return Err(Error::Validation(
                "variance strip requires finite carry and nonnegative ordered cumulative variation"
                    .into(),
            ));
        }
        // The origin is exact. For two evaluated positive endpoints require disjoint
        // one-ULP enclosures. A rounded equality cannot establish a flat segment.
        if start_variation > 0.0 && start_variation.next_up() >= end_variation.next_down() {
            return Err(Error::Validation(
                "variance strip increment has unresolved sign".into(),
            ));
        }
        Ok(Self {
            log_forward_ratio,
            variation: ScaledFloat::new(end_variation - start_variation),
        })
    }

    fn second_moment(self) -> ScaledFloat {
        let drift = ScaledFloat::new(self.log_forward_ratio)
            .add_scaled(self.variation.mul_scaled(ScaledFloat::new(-0.5)));
        self.variation.add_scaled(drift.mul_scaled(drift))
    }
}

/// Scaled pending second moments. Materialize each requested statistic independently.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingVarianceSummary {
    moments: Vec<ScaledFloat>,
    annualization: ScaledFloat,
}

impl PendingVarianceSummary {
    /// Expected squared log returns in contractual order, when representable.
    pub fn interval_squared_returns(&self) -> Result<Vec<f64>> {
        self.moments.iter().map(|x| x.checked_value()).collect()
    }

    /// Annualized remaining variance, divided by the pending sample count.
    pub fn annualized_variance(&self) -> Result<f64> {
        self.annualize(&[], self.moments.len())
    }

    fn annualize(&self, completed_returns: &[f64], divisor: usize) -> Result<f64> {
        let realized = completed_returns.iter().map(|&r| {
            let r = ScaledFloat::new(r);
            r.mul_scaled(r)
        });
        let total = scaled_float_sum(realized.chain(self.moments.iter().copied()))?;
        total
            .mul_scaled(self.annualization)
            .div_scaled(ScaledFloat::new(divisor as f64))
            .checked_value()
    }
}

/// Project each return's uncentered second moment as Q + (g + c − Q/2)².
///
/// # Arguments
///
/// * `intervals` - Nonempty remaining close intervals in contractual order.
/// * `annualization_factor` - Positive finite contractual observation count per year.
pub fn project_pending_close_to_close(
    intervals: &[PendingVarianceInterval],
    annualization_factor: f64,
) -> Result<PendingVarianceSummary> {
    if intervals.is_empty()
        || intervals.len() >= MAX_VARIANCE_OBSERVATION_DATES
        || !annualization_factor.is_finite()
        || annualization_factor <= 0.0
    {
        return Err(Error::Validation(
            "pending variance needs a nonempty bounded schedule and positive finite annualization"
                .into(),
        ));
    }
    let moments = intervals
        .iter()
        .map(|interval| interval.second_moment())
        .collect();
    Ok(PendingVarianceSummary {
        moments,
        annualization: ScaledFloat::new(annualization_factor),
    })
}

/// Combine completed and pending squares with a single annualization by contractual count.
///
/// # Arguments
///
/// * `schedule` - Incomplete publication-qualified close-to-close schedule.
/// * `prices` - Exact positive closing levels for all qualified dates, including the opening.
/// * `pending` - Projected moments for the remaining intervals, in contract order.
pub fn blend_realized_and_pending_variance(
    schedule: &PreparedVarianceSchedule,
    prices: &[f64],
    pending: &PendingVarianceSummary,
) -> Result<f64> {
    if prices.len() != schedule.completed_dates().len()
        || pending.moments.len() != schedule.projection_intervals()?.len()
    {
        return Err(Error::Validation(
            "close history and projection must cover the qualified variance schedule exactly"
                .into(),
        ));
    }
    pending.annualize(&log_returns(prices)?, schedule.total_samples())
}
