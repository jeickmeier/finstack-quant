//! Structured-credit buyer settlement amounts in native currency.

use super::super::{metric_deal, quote};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

pub(crate) struct DirtyPriceCalculator;

impl MetricCalculator for DirtyPriceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        // The buyer can still be owed cash after the quoted face has run off.
        let deal = metric_deal(context)?;
        let settlement = quote::settlement_date(deal, context.as_of)?;
        let curve = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        quote::model_dirty(settlement, context.require_cashflows()?, &curve)
    }
}

pub(crate) struct CleanPriceCalculator;

impl MetricCalculator for CleanPriceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        Ok(context.computed_metric(&MetricId::DirtyPrice)?
            - context.computed_metric(&MetricId::Accrued)?)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::DirtyPrice, MetricId::Accrued]
    }
}
