//! Settlement-anchored bond clean and dirty price metrics.

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides;
use crate::bond::pricing::settlement::{
    QuoteDateContext, model_dirty_at_quote_date_for_model, settlement_date,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Full settlement dirty value in currency: the configured quote driver
/// normalized at the quote date, otherwise the model NPV forward-valued from
/// `as_of` through the selected model's buyer-claim bridge.
pub(crate) fn settlement_dirty(context: &MetricContext) -> finstack_quant_core::Result<f64> {
    let bond: &Bond = context.instrument_as()?;
    let model = crate::bond::metrics::active_model(context, bond);
    let pricing_dispatch = context.clone_pricer_dispatch();
    if let Some(dirty) = settlement_dirty_from_quote_overrides(
        bond,
        &context.curves,
        context.as_of,
        model,
        Some(&pricing_dispatch),
    )? {
        return Ok(dirty);
    }
    model_dirty_at_quote_date_for_model(
        bond,
        model,
        &context.curves,
        context.as_of,
        settlement_date(bond, context.as_of)?,
        context.base_value.amount(),
    )
}

/// Calculates the full settlement dirty price in currency units.
///
/// A configured quote driver is normalized directly at the quote date. Without
/// one, the model NPV is forward-valued from `as_of` after removing any
/// detached cashflows.
pub(crate) struct DirtyPriceCalculator;

impl MetricCalculator for DirtyPriceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        settlement_dirty(context)
    }
}

/// Calculates the settlement clean price in currency units.
///
/// The result is always `settlement_dirty - accrued(settlement)`, independent
/// of whether the dirty value originated from a market quote or model NPV.
pub(crate) struct CleanPriceCalculator;

impl MetricCalculator for CleanPriceCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::DirtyPrice, MetricId::Accrued]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let dirty = context.computed_metric(&MetricId::DirtyPrice)?;
        Ok(dirty - context.computed_metric(&MetricId::Accrued)?)
    }
}

/// Settlement price per 100 of the principal outstanding at the quote date, the
/// face a quoted clean price applies to.
pub(crate) enum PricePctCalculator {
    /// Clean cash per 100.
    Clean,
    /// Dirty cash per 100.
    Dirty,
}

impl MetricCalculator for PricePctCalculator {
    fn dependencies(&self) -> &[MetricId] {
        match self {
            Self::Clean => &[MetricId::CleanPrice],
            Self::Dirty => &[MetricId::DirtyPrice],
        }
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let amount = context.computed_metric(&self.dependencies()[0])?;
        QuoteDateContext::new(context.instrument_as()?, &context.curves, context.as_of)?
            .price_pct(amount)
    }
}
