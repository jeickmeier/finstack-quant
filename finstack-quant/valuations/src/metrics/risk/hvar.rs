//! Generic Historical VaR metric calculator.
//!
//! Integrates Historical VaR into the standard metrics framework as a
//! `MetricCalculator` that can be registered and computed alongside other
//! risk metrics like DV01, Theta, etc.

use std::sync::Arc;

use super::var_calculator::{VarResult, calculate_var_with_dispatch};
use crate::metrics::{
    DuplicateMetricRegistration, MetricCalculator, MetricContext, MetricId, MetricRegistry,
};
use finstack_quant_core::Result;

fn calculate_var_result(
    context: &mut MetricContext,
    missing_history_message: &str,
) -> Result<VarResult> {
    let history = context.get_market_history().ok_or_else(|| {
        finstack_quant_core::Error::Validation(missing_history_message.to_string())
    })?;
    let config = context
        .get_metric_pricing_overrides()
        .and_then(|overrides| overrides.var_config.clone())
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Explicit VarConfig (confidence_level and method) is required for historical VaR/ES calculation; provide it via metric_pricing_overrides.var_config".to_string(),
            )
        })?;
    let dispatch = context.clone_pricer_dispatch();
    calculate_var_with_dispatch(
        &[context.instrument.as_ref()],
        &context.curves,
        history,
        context.as_of,
        &config,
        dispatch,
        context.get_recalibration_provider(),
    )
}

#[derive(Debug, Clone, Copy)]
struct CachedHistoricalRisk {
    var: f64,
    es: f64,
}

fn compute_var_and_es(
    context: &mut MetricContext,
    missing_history_message: &str,
) -> Result<CachedHistoricalRisk> {
    if let Some(&cached) = context.ext::<CachedHistoricalRisk>() {
        return Ok(cached);
    }
    let result = calculate_var_result(context, missing_history_message)?;
    let var = result.var.ok_or_else(|| {
        finstack_quant_core::Error::Internal(
            "Historical VaR unavailable for nonempty scenario distribution".to_string(),
        )
    })?;
    let es = result.expected_shortfall.ok_or_else(|| {
        finstack_quant_core::Error::Internal(
            "Expected Shortfall unavailable for nonempty scenario distribution".to_string(),
        )
    })?;
    let cached = CachedHistoricalRisk { var, es };
    context.set_ext(cached);
    Ok(cached)
}

/// Generic Historical VaR calculator that works with any instrument.
///
/// This calculator integrates Historical VaR into the standard metrics
/// framework. It requires a `MarketHistory` to be provided at the pricing
/// boundary (see [`crate::instruments::Instrument::price_with_metrics`]).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GenericHVar;

impl MetricCalculator for GenericHVar {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cached = compute_var_and_es(
            context,
            "Market history required for VaR calculation. Provide it via Instrument::price_with_metrics(...) with PricingOptions::with_market_history(...)",
        )?;
        Ok(cached.var)
    }
}

/// Generic Expected Shortfall (ES / CVaR) calculator that works with any instrument.
///
/// This is the companion to [`GenericHVar`]. It computes the same historical simulation
/// distribution but returns **Expected Shortfall** as the primary metric value.
///
/// Configuration is resolved once from the pricing request; explicit
/// `metric_pricing_overrides.var_config` is required with no silent defaults.
///
/// Notes:
/// - If both `MetricId::HVar` and `MetricId::ExpectedShortfall` are requested, whichever is
///   computed first caches the shared distribution result in `MetricContext` extensions
///   so the second avoids duplicated repricing without publishing unrequested metrics.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GenericExpectedShortfall;

impl MetricCalculator for GenericExpectedShortfall {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cached = compute_var_and_es(
            context,
            "Market history required for VaR/ES calculation. Provide it via Instrument::price_with_metrics(...) with PricingOptions::with_market_history(...)",
        )?;
        Ok(cached.es)
    }
}

/// Register the historical VaR and expected-shortfall calculators into `registry`.
pub(crate) fn register_risk_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), DuplicateMetricRegistration> {
    registry.register_metric(MetricId::HVar, Arc::new(GenericHVar), &[])?;
    registry.register_metric(
        MetricId::ExpectedShortfall,
        Arc::new(GenericExpectedShortfall),
        &[],
    )?;
    Ok(())
}
