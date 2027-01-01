//! Japanese simple yield (JSDA) calculator and quote-date dirty target helper.

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::japanese_simple_yield;
use crate::bond::pricing::settlement::QuoteDateContext;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Dirty target value in currency at the quote/settlement date.
///
/// Uses the quoted clean price (percent of the principal outstanding there)
/// plus accrued at the quote date; without a quote, forward-values the model PV
/// at `as_of` to the quote date, because the yield and spread kernels discount
/// from the quote date and an un-carried PV target would bias the solved yield
/// or spread by the settlement-period carry.
///
/// # Arguments
///
/// * `bond` - Bond whose quoted clean price sets the target.
/// * `context` - Metric context supplying curves, `as_of` and the base model PV.
/// * `quote_ctx` - Quote-date context (settlement date, outstanding principal
///   and accrued there).
pub(crate) fn quote_date_dirty_target(
    bond: &Bond,
    context: &MetricContext,
    quote_ctx: &QuoteDateContext,
) -> finstack_quant_core::Result<f64> {
    match bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
    {
        Some(clean_px) => quote_ctx.dirty_from_clean_pct(clean_px),
        None => crate::bond::pricing::settlement::model_dirty_at_quote_date_for_model(
            bond,
            crate::bond::metrics::active_model(context, bond),
            &context.curves,
            context.as_of,
            quote_ctx.quote_date,
            context.base_value.amount(),
        ),
    }
}

/// Calculates the Japanese simple yield (単利), JSDA convention.
///
/// ```text
/// N = Act365F.year_fraction(quote_date, maturity)
/// y = [C + (100 − P) / N] / P
/// ```
///
/// with `C` the annual coupon and `P` the CLEAN price, both in % of par. The
/// clean price is the quoted clean price when set, otherwise the model dirty
/// value at the quote date less accrued. The inverse used by the quote engine
/// is the same closed form, so quotes round-trip at any settlement date.
/// Street `ytm` is unchanged.
///
/// # Dependencies
///
/// None (accrued is computed internally at quote_date).
pub(crate) struct JapaneseSimpleYieldCalculator;

impl MetricCalculator for JapaneseSimpleYieldCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let quote_ctx = QuoteDateContext::new(bond, &context.curves, context.as_of)?;

        let clean_pct = if let Some(clean_px) = bond
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
        {
            clean_px
        } else {
            let dirty_at_quote =
                crate::bond::pricing::settlement::model_dirty_at_quote_date_for_model(
                    bond,
                    crate::bond::metrics::active_model(context, bond),
                    &context.curves,
                    context.as_of,
                    quote_ctx.quote_date,
                    context.base_value.amount(),
                )?;
            quote_ctx.clean_pct_from_dirty(dirty_at_quote)?
        };
        japanese_simple_yield(bond, quote_ctx.quote_date, clean_pct)
    }
}
