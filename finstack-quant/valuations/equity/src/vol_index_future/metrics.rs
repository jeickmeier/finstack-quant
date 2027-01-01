//! Volatility index future metrics module.
//!
//! Provides metric calculators specific to `VolatilityIndexFuture`, following
//! the shared metrics framework pattern.
//!
//! Exposed metrics:
//! - `DeltaVol`: exposure to underlying volatility index level
//! - `Dv01`: parallel discount-curve sensitivity when deferred SOQ payment
//!   (`settlement_date <= as_of < payment_date`) is discounted (`0.0` while live
//!   daily-margined or on/after payment)

use crate::vol_index_future::VolatilityIndexFuture;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

/// Register all VolatilityIndexFuture metrics with the registry.
pub(crate) fn register_vol_index_future_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::VolatilityIndexFuture,
        metrics: [
            // Futures-point delta; the contract's only delta key (record 05).
            (DeltaVol, DeltaVolCalculator),
            // Discount-curve sensitivity for discounted deferred SOQ settlement.
            (Dv01, VolIndexFutureDv01Calculator),
        ]
    }
    Ok(())
}

/// Parallel discount-curve DV01 calculator for volatility index futures.
///
/// Daily-margined live futures and paid/same-day-payment contracts carry zero
/// discount-curve sensitivity (`0.0`). When deferred SOQ settlement is unpaid
/// (`settlement_date <= as_of < payment_date`), bumps `discount_curve_id` via
/// central finite difference sized by the resolved `rate_bump_bp`.
pub(crate) struct VolIndexFutureDv01Calculator;

impl MetricCalculator for VolIndexFutureDv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &VolatilityIndexFuture = context.instrument_as()?;
        let pay_date = future.payment_date.unwrap_or(future.terms.settlement_date);
        if context.as_of < future.terms.settlement_date || context.as_of >= pay_date {
            return Ok(0.0);
        }
        let curve_id = future.discount_curve_id.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "VolatilityIndexFuture '{}' requires explicit discount_curve_id for deferred SOQ Dv01",
                future.id
            ))
        })?;
        let bump_bp =
            finstack_quant_valuations_core::metrics::sensitivities::bump_config::resolve(context)?
                .rate_bump_bp;
        let curves_up = context
            .curves
            .bump([MarketDataTarget::DiscountCurve(curve_id.clone())
                .into_bump(BumpSpec::parallel_bp(bump_bp))])?;
        let curves_dn = context
            .curves
            .bump([MarketDataTarget::DiscountCurve(curve_id.clone())
                .into_bump(BumpSpec::parallel_bp(-bump_bp))])?;
        let pv_up = context.reprice_raw(&curves_up, context.as_of)?;
        let pv_dn = context.reprice_raw(&curves_dn, context.as_of)?;
        Ok((pv_up - pv_dn) / (2.0 * bump_bp))
    }
}

/// Delta to volatility index calculator for volatility index futures.
///
/// Computes the exposure to the underlying volatility index level.
///
/// # Market Standard Formula
///
/// **DeltaVol:** Δ_vol = sign × contracts × multiplier
///
/// Where:
/// - contracts and multiplier come from `terms`
/// - sign = +1 for long, -1 for short
///
/// # Note
///
/// This metric represents the dollar exposure to a one-point move in the
/// underlying volatility index. For VIX futures with a $1000 multiplier,
/// a 1-point move in VIX results in a $1000 P&L per contract.
pub(crate) struct DeltaVolCalculator;

impl MetricCalculator for DeltaVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &VolatilityIndexFuture = context.instrument_as()?;
        if context.as_of >= future.terms.settlement_date
            || context.as_of > future.terms.last_trading_date
            || future.terms.quoted_price.is_some()
        {
            return Ok(0.0);
        }
        future.delta_vol()
    }
}
