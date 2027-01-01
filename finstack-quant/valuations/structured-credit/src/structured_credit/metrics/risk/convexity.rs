//! Frozen-strip nominal periodic yield convexity for structured-credit tranches
//! (Record 21 item 1).
//!
//! Computes unscaled yield convexity in years² as the exact second derivative
//! of dirty present value with respect to nominal periodic yield `y` at
//! compounding frequency `m`:
//!
//! ```text
//! Convexity = Σ [((t_i / b)² + t_i / (m · b²)) · PV_i] / P
//! ```
//!
//! where `b = 1 + y / m` and `P = Σ PV_i > 0` includes entitled same-day
//! settlement cash at `t = 0`. Discount-curve bumps are never used.

use super::duration::{calculate_yield_risk, context_yield_risk};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculate unscaled yield convexity in years² for a tranche from its
/// entitled cashflows at an explicit nominal periodic yield `y`, compounding
/// frequency `m`, and day-count convention.
///
/// # Arguments
///
/// * `cashflows` - Entitled dated cashflows in one currency.
/// * `settlement` - Settlement date and origin for elapsed time `t`.
/// * `yield_rate` - Annual decimal nominal periodic yield `y > -frequency`.
/// * `frequency` - Positive integer compounding periods per year (`m`).
/// * `day_count` - Day-count convention for settlement-relative time `t`.
///
/// # Errors
///
/// Returns `Error::Validation` when parameters are invalid or the dirty PV is
/// not positive.
pub fn calculate_tranche_convexity(
    cashflows: &[(Date, Money)],
    settlement: Date,
    yield_rate: f64,
    frequency: u32,
    day_count: DayCount,
) -> Result<f64> {
    Ok(calculate_yield_risk(cashflows, settlement, yield_rate, frequency, day_count)?.convexity)
}

/// Yield convexity calculator for structured credit.
pub(crate) struct ConvexityCalculator;

impl MetricCalculator for ConvexityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        Ok(context_yield_risk(context)?.convexity)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[]
    }
}
