//! Payment-date life of scheduled bond par.

use crate::bond::Bond;
use finstack_quant_cashflows::aggregation::repayment_life;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// ACT/365F years to eligible scheduled payments, weighted by retired par.
/// This contractual path does not assume voluntary exercise. The bond's
/// valuation-date entitlement determines whether today's payments remain
/// outstanding. Redemption premiums and discounts change cash, not par.
pub(crate) struct BondWalCalculator;

impl MetricCalculator for BondWalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let schedule = bond.full_cashflow_schedule(&context.curves, context.as_of)?;
        let mut repayments = Vec::new();
        for flow in schedule.get_flows() {
            if flow.get_kind().is_repayment_like()
                && Bond::entitled_cashflow(flow, bond.ex_terms(), context.as_of)?
                && let Some(delta) = flow.get_principal_delta()
                && delta.amount_decimal() < rust_decimal::Decimal::ZERO
            {
                repayments.push((flow.get_date(), delta.checked_neg()));
            }
        }
        repayment_life(
            repayments,
            context.as_of,
            bond.notional.currency(),
            bond.includes_cashflows_on(context.as_of)?,
        )?
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "bond WAL is unavailable without eligible scheduled par repayments".into(),
            )
        })
    }
}
