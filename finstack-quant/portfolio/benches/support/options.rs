//! Valuation options of the valuation benches.

use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
use finstack_quant_valuations::metrics::MetricId;

/// Strict valuation with exactly these metrics.
pub fn only(metrics: &[MetricId]) -> PortfolioValuationOptions {
    PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(metrics.to_vec()),
    }
}
