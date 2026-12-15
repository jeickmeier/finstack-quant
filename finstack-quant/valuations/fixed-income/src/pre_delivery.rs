//! Carry of a bond future or agency TBA before the delivery window.

use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Allocate the pre-delivery mark change to roll-down.
///
/// Each product's theta owns the delivery boundary and held-market repricing.
/// Before delivery neither contract receives the underlying coupons or funds
/// a purchased asset. CTD repo already enters the futures mark. Neither
/// contract has a yield-to-maturity clock for a pull-to-par split.
pub(crate) struct PreDeliveryCarry;

impl MetricCalculator for PreDeliveryCarry {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let roll = context.computed_metric(&MetricId::Theta)?;
        let days = context.computed_metric(&MetricId::ThetaPeriodDays)?;
        context.computed.insert(MetricId::CouponIncome, 0.0);
        context.computed.insert(MetricId::PullToPar, 0.0);
        context.computed.insert(MetricId::RollDown, roll);
        context.computed.insert(MetricId::FundingCost, 0.0);
        context.computed.insert(
            MetricId::CarryDecompositionDegenerate,
            if days > 0.0 { 1.0 } else { 0.0 },
        );
        Ok(roll)
    }

    fn dependencies(&self) -> &[MetricId] {
        static DEPS: &[MetricId] = &[MetricId::Theta];
        DEPS
    }
}
