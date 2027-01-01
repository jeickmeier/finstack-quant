//! G-spread: the bond's yield over the sovereign par yield of a named government curve
//! (VALUATIONS-BONDS-12 §5).

use super::i_spread::benchmark_yield_and_horizon;
use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::government_par_rate;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// G-spread: bond yield minus the sovereign par yield of a named government
/// discount curve (VALUATIONS-BONDS-12 §5).
///
/// ```text
/// G-Spread = yield − government_par_rate(government_curve, quote_date → horizon)
/// ```
///
/// Never reads swap calibration quotes or falls back to the bond's discount curve.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when the bond names no
/// government curve, and propagates missing-curve or invalid-horizon errors.
///
/// # Dependencies
///
/// Requires `Ytm` metric to be computed first.
#[derive(Debug, Clone, Default)]
pub(crate) struct GSpreadCalculator;

impl MetricCalculator for GSpreadCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Ytm]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let curve_id = bond
            .instrument_pricing_overrides
            .model_config
            .government_curve_id
            .clone()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "g_spread for bond '{}' requires a government curve: set \
                     instrument_pricing_overrides.model_config.government_curve_id",
                    bond.id.as_str()
                ))
            })?;
        let (yield_rate, quote_date, horizon) = benchmark_yield_and_horizon(context)?;
        let bond: &Bond = context.instrument_as()?;
        let gov_curve = context.curves.get_discount(&curve_id)?;
        let par = government_par_rate(bond, gov_curve.as_ref(), quote_date, horizon)?;
        Ok(yield_rate - par)
    }
}
