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
        quote::model_dirty_with_cut(
            settlement,
            context.require_cashflows()?,
            &curve,
            deal.include_same_day_cashflows,
        )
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

/// Per-100 quote of the matching cash metric on the face the buyer receives
/// at settlement (see `quote::SettlementQuote`): the current balance moved by
/// every principal event dated on or before settlement, so cash the seller
/// keeps is out of both the amount and the face.
pub(crate) enum PricePctCalculator {
    /// Clean cash per 100 of settlement face.
    Clean,
    /// Dirty cash per 100 of settlement face.
    Dirty,
}

impl MetricCalculator for PricePctCalculator {
    fn dependencies(&self) -> &[MetricId] {
        match self {
            Self::Clean => &[MetricId::CleanPrice],
            Self::Dirty => &[MetricId::DirtyPrice],
        }
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let amount = context.computed_metric(&self.dependencies()[0])?;
        let face = quote::SettlementQuote::from_context(context)?.notional;
        finstack_quant_valuations_core::metrics::price_per_100(amount, face)
    }
}
