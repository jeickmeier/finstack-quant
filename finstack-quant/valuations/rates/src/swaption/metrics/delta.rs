//! Delta calculator for swaptions.
//!
//! Computes cash delta using Black or Normal model greeks with forward swap rate and
//! underlying swap annuity. Uses SABR-implied vol if parameters are set,
//! otherwise uses the volatility surface or an override from `InstrumentPricingOverrides`.
//!
//! # Expiry convention
//!
//! Positive time retains the analytic model Greek, however short the horizon.
//! Expired contracts return zero. Live contracts at zero volatility have unavailable quote Greeks.

//! # Cash-settled (ParYield) annuity derivative
//!
//! For physically settled and collateralized-cash-price swaptions the annuity
//! is independent of the forward swap rate. For **cash-settled ParYield**
//! settlement, `cash_greeks` differentiates `A(F)` and reports
//! `N * (A(F) * U_F + A'(F) * U)`.

use crate::swaption::Swaption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Delta calculator for swaptions
pub(crate) struct DeltaCalculator;

impl MetricCalculator for DeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &Swaption = context.instrument_as()?;
        if let Some(greek) = crate::rate_recalibration::hw1f_rate_greek(
            context,
            option.get_discount_curve_id(),
            false,
        ) {
            return greek;
        }
        Ok(super::cash_greeks(context)?.delta)
    }
}
