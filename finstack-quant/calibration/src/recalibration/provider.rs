use super::hazard::{
    HazardRecalibrationCache, deal_spread_center, hazard_spread_risk_buckets,
    recalibrate_hazard_with_recovery, replay_hazard_on_dependency_market,
    replay_spread_on_target_market,
};
use super::rates::{
    RateRecalibrationCache, bump_discount_curve_from_rate_calibration_cached,
    bump_market_via_rate_quote_shock_cached, bump_single_ois_market_via_rate_quote_shock_cached,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::recalibration::{
    DiscountCurveRecalibrationRequest, HazardRecalibrationAction, HazardRecalibrationRequest,
    HazardSpreadRiskBucket, RateMarketRecalibrationRequest, RecalibrationProvider,
};
use std::sync::Arc;

/// Batch-local quote-recalibration provider with concurrent result caches.
///
/// Rate cache keys include source market and recipe content, so opening and
/// closing snapshots in the same pricing batch cannot share stale results.
/// Create a fresh instance with [`Default`] for each immutable pricing batch.
#[derive(Default)]
pub struct CachedRecalibrationProvider {
    rate: RateRecalibrationCache,
    hazard: HazardRecalibrationCache,
}

/// Default pricing options for one pricing batch: [`PricingOptions::default`]
/// with a fresh [`CachedRecalibrationProvider`] attached.
///
/// Quote-recalibrated metrics such as CS01 and bucketed DV01 need a
/// recalibration provider, and `finstack-quant-valuations` cannot construct
/// one because it does not depend on this crate. Every host that prices
/// instruments (the Python and WASM bindings, portfolio evaluation) starts from
/// this function so they share one default. The provider's caches live as long
/// as the returned options, so build new options per independent batch.
///
/// # Examples
///
/// ```
/// let options = finstack_quant_calibration::recalibration::pricing_options();
/// assert!(options.recalibration_provider.is_some());
/// ```
#[must_use]
pub fn pricing_options() -> PricingOptions {
    PricingOptions::default()
        .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()))
}

impl RecalibrationProvider for CachedRecalibrationProvider {
    fn rebuild_rate_market(
        &self,
        request: &RateMarketRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<MarketContext>> {
        match request {
            RateMarketRecalibrationRequest::ShortRate {
                market,
                discount_curve_id,
                forward_curve_id,
                axis,
                bump_bp,
            } => super::rates::bump_short_rate_market(
                &self.rate,
                market,
                discount_curve_id,
                forward_curve_id,
                *axis,
                *bump_bp,
            ),
            RateMarketRecalibrationRequest::LinkedDiscountForward {
                market,
                discount_curve_id,
                forward_curve_id,
                bump,
            } => bump_market_via_rate_quote_shock_cached(
                &self.rate,
                market,
                discount_curve_id,
                forward_curve_id,
                bump,
            ),
            RateMarketRecalibrationRequest::SingleOis {
                market,
                curve_id,
                bump,
            } => bump_single_ois_market_via_rate_quote_shock_cached(
                &self.rate, market, curve_id, bump,
            ),
        }
    }

    fn rebuild_discount_curve(
        &self,
        request: &DiscountCurveRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<DiscountCurve>> {
        request.bump.validate()?;
        bump_discount_curve_from_rate_calibration_cached(
            &self.rate,
            request.curve.as_ref(),
            &request.recipe,
            request.market.as_ref(),
            &request.bump,
        )
    }

    fn rebuild_hazard_curve(
        &self,
        request: &HazardRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<HazardCurve>> {
        let hazard = match request.deal_quote_override {
            Some(deal_override) => deal_spread_center(&self.hazard, request, deal_override)?,
            None => Arc::clone(&request.hazard),
        };
        let discount_id = &request.discount_curve_id;
        let doc_clause = request.doc_clause;
        let convention = request.cds_valuation_convention;
        match &request.action {
            HazardRecalibrationAction::TimeRollReplay => {
                super::hazard::replay_hazard_at_horizon(request).map(Arc::new)
            }
            HazardRecalibrationAction::SpreadBump(bump) => {
                bump.validate()?;
                replay_spread_on_target_market(
                    &self.hazard,
                    request,
                    hazard.as_ref(),
                    Some(bump),
                    None,
                )
            }
            HazardRecalibrationAction::ExactQuoteIndexBump {
                quote_index,
                bump_bp,
            } => {
                if !bump_bp.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "exact quote bump must be finite".to_string(),
                    ));
                }
                replay_spread_on_target_market(
                    &self.hazard,
                    request,
                    hazard.as_ref(),
                    None,
                    Some((*quote_index, *bump_bp)),
                )
            }
            HazardRecalibrationAction::SpreadRiskCenterReplay => {
                replay_spread_on_target_market(&self.hazard, request, hazard.as_ref(), None, None)
            }
            HazardRecalibrationAction::DependencyMarketReplay => {
                replay_hazard_on_dependency_market(&self.hazard, request, &hazard)
            }
            HazardRecalibrationAction::RecoveryRateReplay { recovery_rate } => {
                if !recovery_rate.is_finite() || !(0.0..1.0).contains(recovery_rate) {
                    return Err(finstack_quant_core::Error::Validation(
                        "hazard recovery replay requires a finite recovery rate in [0, 1)"
                            .to_string(),
                    ));
                }
                recalibrate_hazard_with_recovery(
                    hazard.as_ref(),
                    *recovery_rate,
                    request.target_market.as_ref(),
                    discount_id,
                    doc_clause,
                    convention,
                )
                .map(Arc::new)
            }
        }
    }

    fn get_hazard_discount_curve_id(
        &self,
        hazard: &HazardCurve,
    ) -> finstack_quant_core::Result<finstack_quant_core::types::CurveId> {
        super::hazard::get_hazard_discount_curve_id(hazard)
    }

    fn hazard_spread_risk_buckets(
        &self,
        hazard: &HazardCurve,
    ) -> finstack_quant_core::Result<Vec<HazardSpreadRiskBucket>> {
        hazard_spread_risk_buckets(hazard)
    }
}
