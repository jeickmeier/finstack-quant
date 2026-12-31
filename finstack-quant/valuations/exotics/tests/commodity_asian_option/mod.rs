//! Integration tests for commodity Asian options.

use finstack_quant_core::Result;
use finstack_quant_models::closed_form::{AsianPriceParams, AsianProjection, asian_option_price};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;

mod approximation_domain;
mod metrics;
#[path = "../performance/commodity_asian_option.rs"]
mod performance_accuracy;
mod pricing;

/// Prepare the discrete law used by the independent quadrature and moment fixtures.
fn fixture_price(
    averaging: AveragingMethod,
    option_type: OptionType,
    strike: f64,
    volatility: f64,
    payment_df: f64,
    history: &[f64],
    forwards: &[(f64, f64)],
) -> Result<f64> {
    asian_option_price(&AsianPriceParams {
        strike,
        option_type,
        averaging,
        volatility,
        payment_time: forwards.last().map_or(0.0, |row| row.0),
        payment_df,
        observed_fixings: history.to_vec(),
        projected_fixings: forwards
            .iter()
            .map(|&(time, forward)| AsianProjection { time, forward })
            .collect(),
    })
}
