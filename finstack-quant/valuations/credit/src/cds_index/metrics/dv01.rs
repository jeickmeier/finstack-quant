//! CDS index DV01 with par-spread hazard re-bootstrap when possible.
//!
//! Same rate-bump-and-replay step as single-name CDS DV01
//! ([`rate_bumped_market_with_hazard_replay`]), applied to the index curve in
//! single-curve mode or to every live constituent curve in constituents mode.

use crate::cds::metrics::dv01::{
    DiscountShock, HazardReplay, calculate_credit_dv01, rate_bumped_market_with_hazard_replay,
};
use crate::cds::metrics::{deal_quote_override, market_doc_clause};
use crate::cds_index::{CdsIndex, IndexPricing};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use std::sync::Arc;

pub(crate) struct CdsIndexDv01Calculator(pub(crate) bool);

impl MetricCalculator for CdsIndexDv01Calculator {
    fn rate_shock_basis(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> Option<finstack_quant_valuations_core::metrics::ShockBasis> {
        let product = instrument.as_any().downcast_ref::<CdsIndex>()?;
        crate::cds::metrics::dv01::credit_rate_shock_basis(
            &product.premium_leg.discount_curve_id,
            market,
        )
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let idx = context.instrument_as::<CdsIndex>()?.clone();
        if idx.index_factor == 0.0 || context.as_of >= idx.premium_leg.end {
            let id = &idx.premium_leg.discount_curve_id;
            return calculate_credit_dv01(context, id, self.0, |ctx, shock| {
                let market = rate_bumped_market_with_hazard_replay(ctx, id, shock, [])?;
                ctx.reprice_raw(&market, ctx.as_of)
            });
        }
        let synthetic = idx.to_synthetic_cds()?;
        let doc_clause = Some(market_doc_clause(&synthetic));
        let cds_valuation_convention = Some(synthetic.valuation_convention);

        let quote_override = match idx.pricing {
            IndexPricing::SingleCurve => deal_quote_override(&synthetic),
            // The deal quote is an index-level spread; it does not describe
            // any single constituent curve, so constituents replay unchanged.
            IndexPricing::Constituents => None,
        };
        let market = super::replay::spread_risk_market(context, &idx, &synthetic, "dv01")?;
        let hazards = idx
            .credit_curve_ids()
            .iter()
            .map(|curve_id| market.get_hazard(curve_id.as_str()))
            .collect::<Result<Vec<_>>>()?;

        let reprice = |context: &MetricContext, shock: DiscountShock<'_>| -> Result<f64> {
            let replays = hazards.iter().map(|hazard| HazardReplay {
                hazard: Arc::clone(hazard),
                doc_clause,
                cds_valuation_convention,
                deal_quote_override: quote_override,
            });
            let bumped_market = rate_bumped_market_with_hazard_replay(
                context,
                &idx.premium_leg.discount_curve_id,
                shock,
                replays,
            )?;
            context.reprice_raw(&bumped_market, context.as_of)
        };

        calculate_credit_dv01(context, &idx.premium_leg.discount_curve_id, self.0, reprice)
    }
}
