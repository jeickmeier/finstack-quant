//! Historical Value at Risk through the standard pricing registry.

use crate::instruments::Instrument;
use crate::metrics::risk::var_calculator::{VarResult, calculate_var_with_dispatch};
use crate::metrics::risk::{MarketHistory, VarConfig};
use crate::pricer::{PricingDispatch, STANDARD};
use crate::recalibration::RecalibrationProvider;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use std::sync::Arc;

/// Calculate historical portfolio VaR and expected shortfall using the standard pricers.
///
/// # Arguments
///
/// * `instruments` - Instruments whose scenario P&Ls are aggregated in portfolio order.
/// * `base_market` - Opening market supplying benchmark prices and scenario inputs.
/// * `history` - Ordered market scenarios to apply to the opening market.
/// * `as_of` - Valuation date for the opening prices and all scenario prices.
/// * `config` - Optional risk method, decimal confidence level and reporting currency.
///   Omit for 95% full revaluation in the portfolio's natural currency.
/// * `model` - Optional canonical pricing model key. Omission and `"default"`
///   use each instrument's own pricing dispatch.
/// * `provider` - Quote recalibration service for historical credit shocks and
///   quote sensitivities. Required when a scenario needs recalibration.
///
/// # Errors
///
/// Returns validation errors for unknown models, invalid configuration, missing
/// scenario history, or mixed currencies without a reporting currency.
/// Propagates market-data and pricing errors from scenario valuation.
pub fn calculate_var(
    instruments: &[&dyn Instrument],
    base_market: &MarketContext,
    history: &MarketHistory,
    as_of: Date,
    config: Option<VarConfig>,
    model: Option<&str>,
    provider: Option<Arc<dyn RecalibrationProvider>>,
) -> Result<VarResult> {
    let dispatch =
        PricingDispatch::from_model(model.unwrap_or("default"), STANDARD.shared_pricers())?;
    calculate_var_with_dispatch(
        instruments,
        base_market,
        history,
        as_of,
        &config.unwrap_or_default(),
        dispatch,
        provider,
    )
}
