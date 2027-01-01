//! CDS tranche DV01 with par-spread hazard re-bootstrap when possible.
//!
//! Same rate-bump-and-replay step as single-name CDS DV01
//! ([`rate_bumped_market_with_hazard_replay`]), applied to every credit curve
//! the tranche's credit index feeds into pricing (`try_insert_mut` auto-rebinds
//! dependent credit indices).

use super::cs01::active_hazards;
use super::risk::{Estimate, endpoint, publish_buckets};
use crate::cds::metrics::dv01::{
    DiscountShock, HazardReplay, calculate_credit_dv01, rate_bumped_market_with_hazard_replay,
};
use crate::cds_tranche::pricing::BaseProjection;
use crate::cds_tranche::{CdsTranche, CdsTranchePricer};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::sensitivities::{
    bump_config, dv01::rate_quote_bucket_labels,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, format_key_rate_label,
};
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
        let (mut hazards, same_dates) = if super::residual_ended(&tranche, context.as_of)? {
            // A wiped tranche can still owe accrued premium or upfront cash.
            // Its standard projection does not require a live credit index.
            (Vec::new(), true)
        } else {
            let index = pricer.resolve_index(&tranche, &context.curves, context.as_of)?;
            let hazards = active_hazards(&index, &tranche);
            let same_dates = hazards
                .iter()
                .all(|curve| curve.base_date() == context.as_of);
            (hazards, same_dates)
        };
        // A direct bucket conditions the whole market before the discount
        // shock. Conditioning is an identity for same-date hazards and keeps
        // the correlation and copula fit unchanged. Parallel shocks keep the
        // original dates. Any quote replay uses the full selected pricer.
        hazards.retain(|curve| curve.hazard_calibration().is_some());
        if !hazards.is_empty() {
            let provider = context.recalibration_provider("dv01")?;
            let mut affected = Vec::with_capacity(hazards.len());
            for hazard in hazards {
                if provider.get_hazard_discount_curve_id(&hazard)? == tranche.discount_curve_id {
                    affected.push(hazard);
                }
            }
            hazards = affected;
        }
        let discount_only = hazards.is_empty()
            && (!self.0 || same_dates)
            && context
                .curves
                .get_discount(&tranche.discount_curve_id)?
                .rate_calibration()
                .is_none();

        let settings = bump_config::resolve(context)?;
        let bp = settings.rate_bump_bp;
        if !bp.is_finite() || bp <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "tranche DV01 bump must be finite and positive".into(),
            ));
        }
        let mut endpoints = Vec::new();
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
            let seed = context.ext::<BaseProjection>();
            let mark = if discount_only && let Some(base) = seed {
                let (value, error) = base.0.rediscount(&tranche, &bumped_market, context.as_of)?;
                Estimate::scenario(&tranche, value, error)?
            } else {
                endpoint(
                    &tranche,
                    &bumped_market,
                    context.as_of,
                    &context.clone_pricer_dispatch(),
                    seed,
                )?
            };
            endpoints.push(mark);
            Ok(mark.value)
        };

        let id = &tranche.discount_curve_id;
        let value = calculate_credit_dv01(context, id, self.0, reprice)?;
        if !self.0 {
            let [up, down] = endpoints.as_slice() else {
                return Err(finstack_quant_core::Error::Validation(
                    "missing tranche DV01 endpoints".into(),
                ));
            };
            up.difference(*down, 2.0 * bp)?
                .publish(context, &MetricId::Dv01)?;
        } else {
            let curve = context.curves.get_discount(id)?;
            let labels = if let Some(recipe) = curve.rate_calibration() {
                let fit = recipe.execution.fit().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "missing rate calibration bindings".into(),
                    )
                })?;
                rate_quote_bucket_labels(id, &fit.bindings)?
            } else {
                settings
                    .dv01_buckets_years
                    .iter()
                    .map(|&t| format_key_rate_label(t))
                    .collect()
            };
            let key = MetricId::composite(&MetricId::BucketedDv01, &[id.as_str()]);
            publish_buckets(context, &key, &labels, &endpoints, bp)?
                .publish(context, &MetricId::BucketedDv01)?;
        }
        Ok(value)
    }
}
