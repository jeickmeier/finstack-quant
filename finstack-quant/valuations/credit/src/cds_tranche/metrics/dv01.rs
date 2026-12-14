//! CDS tranche DV01 with par-spread hazard re-bootstrap when possible.
//!
//! Same rate-bump-and-replay step as single-name CDS DV01
//! ([`rate_bumped_market_with_hazard_replay`]), applied to every credit curve
//! the tranche's credit index feeds into pricing (`try_insert_mut` auto-rebinds
//! dependent credit indices).

use super::cs01::active_hazards;
use crate::cds::metrics::dv01::{
    DiscountShock, HazardReplay, calculate_credit_dv01, rate_bumped_market_with_hazard_replay,
};
use crate::cds_tranche::pricing::BaseProjection;
use crate::cds_tranche::{CdsTranche, CdsTranchePricer};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use std::sync::Arc;

pub(crate) struct CdsTrancheDv01Calculator(pub(crate) bool);

impl MetricCalculator for CdsTrancheDv01Calculator {
    fn rate_shock_basis(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> Option<finstack_quant_valuations_core::metrics::ShockBasis> {
        let product = instrument.as_any().downcast_ref::<CdsTranche>()?;
        crate::cds::metrics::dv01::credit_rate_shock_basis(&product.discount_curve_id, market)
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche = context.instrument_as::<CdsTranche>()?.clone();
        let pricer = CdsTranchePricer::for_tranche(&tranche, &context.curves)?;
        let (mut hazards, same_dates) =
            if tranche.erosion()?.exhausted() && context.ext::<BaseProjection>().is_some() {
                // A wiped tranche can still owe accrued premium or upfront cash.
                // Its standard projection does not require a live credit index.
                (Vec::new(), true)
            } else {
                let index = pricer.resolve_index(&tranche, &context.curves)?;
                let hazards = active_hazards(&index, &tranche);
                let same_dates = index.index_credit_curve().base_date() == context.as_of
                    && hazards
                        .iter()
                        .all(|curve| curve.base_date() == context.as_of);
                (hazards, same_dates)
            };
        // A direct bucket conditions the whole market before the discount
        // shock. Conditioning is an identity for same-date hazards and keeps
        // the correlation and copula fit unchanged. Parallel shocks keep the
        // original dates. Any quote replay uses the full selected pricer.
        hazards.retain(|curve| curve.hazard_calibration().is_some());
        let discount_only = hazards.is_empty()
            && (!self.0 || same_dates)
            && context
                .curves
                .get_discount(&tranche.discount_curve_id)?
                .rate_calibration()
                .is_none();

        let reprice = |context: &MetricContext, shock: DiscountShock<'_>| -> Result<f64> {
            // Tranche hazards come from the credit index, not from a CDS
            // contract, so there is no doc clause, valuation convention or
            // deal quote to assert against their recipes.
            let replays = hazards.iter().map(|hazard| HazardReplay {
                hazard: Arc::clone(hazard),
                doc_clause: None,
                cds_valuation_convention: None,
                deal_quote_override: None,
            });
            let bumped_market = rate_bumped_market_with_hazard_replay(
                context,
                &tranche.discount_curve_id,
                shock,
                replays,
            )?;
            if discount_only && let Some(rows) = context.ext::<BaseProjection>() {
                return rows.reprice(&pricer, &tranche, &bumped_market, context.as_of);
            }
            context.reprice_raw(&bumped_market, context.as_of)
        };

        calculate_credit_dv01(context, &tranche.discount_curve_id, self.0, reprice)
    }
}
