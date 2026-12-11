//! Immutable market and portfolio states owned by one evaluation request.

use super::plan::{MarketStateId, PortfolioStateId};
use crate::Portfolio;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::PricingOptions;
use std::borrow::Cow;

pub(super) struct PreparedMarketState<'a> {
    pub(super) id: MarketStateId,
    pub(super) market: Cow<'a, MarketContext>,
    pub(super) fx_revision: Option<(u64, u64)>,
    pub(super) as_of: Date,
    pub(super) pricing_options: PricingOptions,
}

impl<'a> PreparedMarketState<'a> {
    pub(super) fn new(
        id: MarketStateId,
        market: Cow<'a, MarketContext>,
        as_of: Date,
        config: &FinstackConfig,
    ) -> Self {
        Self {
            id,
            // Capture before pricing so a concurrent provider update cannot
            // certify older observations as current on the next request.
            fx_revision: market.fx().and_then(|fx| fx.get_quote_revision()),
            market,
            as_of,
            pricing_options: state_pricing_options(config),
        }
    }
}

pub(super) struct PreparedPortfolioState<'a> {
    pub(super) id: PortfolioStateId,
    pub(super) portfolio: Cow<'a, Portfolio>,
}

impl<'a> PreparedPortfolioState<'a> {
    pub(super) fn new(id: PortfolioStateId, portfolio: Cow<'a, Portfolio>) -> Self {
        Self { id, portfolio }
    }
}

// All portfolio jobs use this registry and recalibration implementation.
// Per-market provider caches hold no caller-selected pricing parameters.
// Model selection and overrides belong to the immutable instrument state.
// If a caller can select a different registry or provider in the future,
// its identity must enter EvaluationProvenance before allowing selective reuse.
fn state_pricing_options(config: &FinstackConfig) -> PricingOptions {
    finstack_quant_calibration::recalibration::pricing_options()
        .with_config(config)
        .with_metric_registry(finstack_quant_valuations::pricer::STANDARD.shared_metrics())
}
