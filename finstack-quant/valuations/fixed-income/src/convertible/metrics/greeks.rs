//! Greeks metrics for `ConvertibleBond`.
//!
//! Delta, Gamma, Vega and Rho share one `calculate_convertible_greeks_with_model`
//! run on the selected lattice with the context's resolved bump sizes.
//! The first requested Greek seeds the others into `context.computed`.

use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

use crate::convertible::pricing::calculate_convertible_greeks_with_model;
use crate::convertible::types::ConvertibleBond;
use finstack_quant_valuations_core::instruments::GreekBumps;

/// Compute every tree Greek once, seed the siblings, and return `requested`.
fn tree_greek(context: &mut MetricContext, requested: MetricId) -> Result<f64> {
    let bumps = GreekBumps::from(
        &finstack_quant_valuations_core::metrics::sensitivities::bump_config::resolve(context)?,
    );
    let bond = context.instrument_as::<ConvertibleBond>()?;
    let greeks = calculate_convertible_greeks_with_model(
        bond,
        &context.curves,
        bumps,
        context.as_of,
        super::model::selected_model(context)?,
        false,
    )?;
    let values = [
        (MetricId::Delta, greeks.delta),
        (MetricId::Gamma, greeks.gamma),
        (MetricId::Vega, greeks.vega),
        (MetricId::Rho, greeks.rho),
    ];
    let mut result = None;
    for (id, value) in values {
        if id == requested {
            result = Some(value);
        } else if !context.computed.contains_key(&id) {
            context.insert_computed(id, value)?;
        }
    }
    result
        .ok_or_else(|| finstack_quant_core::Error::Internal("unsupported convertible Greek".into()))
}

pub(crate) struct DeltaCalculator;
impl MetricCalculator for DeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        tree_greek(context, MetricId::Delta)
    }
}

pub(crate) struct GammaCalculator;
impl MetricCalculator for GammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        tree_greek(context, MetricId::Gamma)
    }
}

pub(crate) struct VegaCalculator;
impl MetricCalculator for VegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        tree_greek(context, MetricId::Vega)
    }
}

pub(crate) struct RhoCalculator;
impl MetricCalculator for RhoCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        tree_greek(context, MetricId::Rho)
    }
}
