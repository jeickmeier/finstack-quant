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

//! # Cash-settled (ParYield) limitation — frozen annuity
//!
//! The annuity is taken from `greek_inputs` as a constant. For physically
//! settled swaptions the annuity is a separate numeraire and this is exact
//! (Black-76 in the annuity measure). For **cash-settled ParYield**
//! settlement, the cash annuity `A(F)` is itself a function of the forward
//! swap rate, so the true delta carries an extra `A'(F)·V/A` term that this
//! analytic calculator drops (the "frozen annuity" approximation, standard
//! but increasingly inaccurate for long tails / high vol). Use
//! bump-and-revalue (e.g. `Dv01`) where the A'(F) contribution matters.

use crate::swaption::Swaption;
use crate::vol_resolution::ResolvedVolatility;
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
        let strike = option.strike_f64()?;

        // Use consolidated helper to get pre-computed inputs
        let Some(inputs) = option.greek_inputs(&context.curves, context.as_of)? else {
            return Ok(0.0); // Option expired
        };

        let delta = ResolvedVolatility {
            sigma: inputs.sigma,
            convention: inputs.convention,
        }
        .greeks(
            inputs.forward,
            strike,
            inputs.time_to_expiry,
            option.option_type,
        )?
        .delta;
        // Scale by notional and annuity for cash delta
        Ok(delta * option.notional.amount() * inputs.annuity)
    }
}
