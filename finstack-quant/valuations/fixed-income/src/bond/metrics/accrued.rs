//! Bond price, yield, spread, duration, and risk metric calculations.
//!
use crate::bond::Bond;
use crate::bond::pricing::settlement::QuoteDateContext;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Calculates settlement-date accrued interest for bonds.
///
/// Accrued interest is always anchored at the bond's quote/settlement date so
/// `accrued`, `clean_price`, `dirty_price`, YTM, and spread metrics share one
/// market convention regardless of whether the bond carries a quote override.
///
/// The original cash coupon accrues linearly on its contractual day count.
/// Starting at the first ex-dividend settlement, the seller retains the full
/// coupon. A gilt then quotes negative accrued interest equal to the coupon
/// multiplied by the remaining fraction of its accrual period and negated.
///
////// # See Also
///
/// - [`Bond::accrual_config`] for accrual configuration
/// - [`finstack_quant_cashflows::accrual`] for the accrual engine
pub(crate) struct AccruedInterestCalculator;

impl MetricCalculator for AccruedInterestCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        // Borrow bond once to compute accrued and optionally cache flows/hints
        let (accrued_amt, discount_curve_id, day_count, maybe_flows) = {
            let bond: &Bond = context.instrument_as()?;
            let quote_ctx = QuoteDateContext::new(bond, &context.curves, context.as_of)?;

            // Prepare potential flows for caching (build now, assign later).
            // Coupon entitlement is tested at the same date the accrued is
            // anchored to (quote/settlement date for market quotes), so the
            // cached flows and the accrued stay on one convention basis.
            let maybe_flows = if context.cashflows.is_none() {
                Some(quote_ctx.entitled_flows(bond, &context.curves, context.as_of)?)
            } else {
                None
            };

            (
                quote_ctx.accrued_at_quote_date,
                bond.discount_curve_id.to_owned(),
                bond.cashflow_spec.day_count(),
                maybe_flows,
            )
        };

        // Cache basic context hints for downstream metrics
        context.discount_curve_id = Some(discount_curve_id);
        context.day_count = Some(day_count);
        // Also cache full holder cashflows for downstream risk metrics
        if context.cashflows.is_none()
            && let Some(flows) = maybe_flows
        {
            context.cashflows = Some(flows);
        }

        Ok(accrued_amt)
    }
}
