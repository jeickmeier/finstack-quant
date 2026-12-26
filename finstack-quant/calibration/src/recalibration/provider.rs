use super::hazard::{HazardRecalibrationCache, hazard_spread_risk_buckets};
use super::rates::{
    RateRecalibrationCache, bump_discount_curve, bump_market_via_rate_quote_shock_cached,
    bump_single_ois_market_via_rate_quote_shock_cached,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::recalibration::{
    DiscountCurveRecalibrationRequest, HazardRecalibrationRequest, HazardSpreadRiskBucket,
    RateMarketRecalibrationRequest, RecalibrationProvider,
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
        bump_discount_curve(&self.rate, &request.curve, &request.market, &request.bump)
    }

    fn rebuild_hazard_curve(
        &self,
        request: &HazardRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<HazardCurve>> {
        super::hazard::rebuild_hazard_curve(&self.hazard, request)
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
