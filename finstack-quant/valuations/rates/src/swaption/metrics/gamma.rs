//! Gamma calculator for swaptions.
//!
//! Computes cash gamma using Black or Normal model gamma with forward swap rate and
//! underlying swap annuity. Uses SABR-implied vol if parameters are set,
//! otherwise uses the volatility surface or an override from `InstrumentPricingOverrides`.
//!
//! # Expiry convention
//!
//! Positive time retains the analytic model Greek, however short the horizon.
//! Expired contracts return zero. Live contracts at zero volatility have unavailable quote Greeks.

//! # Cash-settled (ParYield) limitation — frozen annuity
//!
//! As with delta, the annuity is treated as a constant. For cash-settled
//! ParYield swaptions the cash annuity `A(F)` depends on the forward swap
//! rate, so the true gamma carries additional `A'(F)` / `A''(F)` terms that
//! this analytic calculator drops (frozen-annuity approximation). Use
//! bump-and-revalue greeks where those terms matter.

use crate::swaption::Swaption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Gamma calculator for swaptions
pub(crate) struct GammaCalculator;

impl MetricCalculator for GammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &Swaption = context.instrument_as()?;
        if let Some(greek) = crate::rate_recalibration::hw1f_rate_greek(
            context,
            option.get_discount_curve_id(),
            true,
        ) {
            return greek;
        }
        Ok(super::cash_greeks(context)?.gamma)
    }
}
