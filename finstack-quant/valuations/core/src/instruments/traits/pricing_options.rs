//! [`PricingOptions`]: per-call config, registries and market history passed
//! to `Instrument::price_with_metrics`.
// Pricing Options

use crate::metrics::MetricRegistry;
use crate::metrics::risk::MarketHistory;
use crate::pricer::{ModelKey, PricerRegistry};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::explain::ExplainOpts;
use finstack_quant_models::capture::CaptureRequest;
use std::sync::Arc;

/// Optional overrides for a pricing-and-metrics request.
///
/// This struct consolidates optional parameters for `Instrument::price_with_metrics`,
/// replacing the proliferation of `_with_config`, `_with_market_history` variants.
///
/// Pass [`PricingOptions::default`] when no overrides are needed, or chain
/// [`PricingOptions::with_config`] and [`PricingOptions::with_market_history`]
/// to supply a metric configuration or the history required by historical VaR.
#[derive(Clone, Default)]
pub struct PricingOptions {
    /// Existing owner of the instrument borrowed by this request. Native risk
    /// contexts can retain this Arc instead of copying the concrete instrument.
    /// An owner for a different instrument is ignored, including when an
    /// override delegates pricing to a transformed instrument.
    #[doc(hidden)]
    pub instrument_owner: Option<Arc<dyn crate::instruments::Instrument>>,
    /// Optional configuration for metric computation (bump sizes, tolerances, etc.)
    pub config: Option<Arc<FinstackConfig>>,
    /// Optional market history for Historical VaR / Expected Shortfall metrics
    pub market_history: Option<Arc<MarketHistory>>,
    /// Optional explicit pricing model override.
    ///
    /// When `None`, [`crate::instruments::Instrument::price_with_metrics`] uses
    /// [`crate::instruments::Instrument::default_model`]. Set this to select a different registered
    /// pricing path, such as hazard-rate, rates-only tree, or joint
    /// rates-credit pricing, without dropping down to
    /// [`crate::pricer::PricerRegistry`] directly.
    pub model: Option<ModelKey>,
    /// Optional explicit pricer registry override.
    pub registry: Option<Arc<PricerRegistry>>,
    /// Optional explicit metric registry override.
    pub metric_registry: Option<Arc<MetricRegistry>>,
    /// Quote-recalibration service shared by one immutable pricing batch.
    pub recalibration_provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
    /// Whether to attach a step trace to the result's `explanation` field.
    /// Disabled by default.
    pub explain: ExplainOpts,
    /// Optional path or lattice data to retain from this base valuation only.
    /// Metric repricing and the cashflow explanation are independent of capture.
    pub capture: Option<CaptureRequest>,
    /// Retain the canonical base result when its requested metric batch fails.
    ///
    /// Defaults to strict enrichment. When enabled, inspect
    /// [`crate::results::ValuationResult::metric_failure`] before consuming
    /// risk. Pricing, validation and required detail failures still abort.
    pub retain_base_on_metric_failure: bool,
}

impl PricingOptions {
    /// Set the configuration for metric computation.
    ///
    /// The config controls sensitivity bump sizes and other calculation parameters.
    ///
    /// # Arguments
    ///
    /// * `cfg` - Metric configuration to clone into this request. Supplies the
    ///   finite-difference bump sizes (rate bumps in decimal, credit-spread bumps
    ///   in basis points, relative spot/vol bumps), solver tolerances, and
    ///   iteration caps used by sensitivity calculations. Cloned into an `Arc`, so
    ///   the caller retains ownership.
    pub fn with_config(mut self, cfg: &FinstackConfig) -> Self {
        self.config = Some(Arc::new(cfg.clone()));
        self
    }

    /// Set the market history for Historical VaR / Expected Shortfall.
    ///
    /// Required for computing `MetricId::HVar` and `MetricId::ExpectedShortfall`.
    ///
    /// # Arguments
    ///
    /// * `history` - Shared historical market snapshots used to build the return
    ///   distribution for historical VaR and expected shortfall. The observation
    ///   dates must cover the lookback window requested by the metric
    ///   configuration; when the history is absent or too short, those metrics
    ///   report an error rather than falling back to a parametric estimate.
    pub fn with_market_history(mut self, history: Arc<MarketHistory>) -> Self {
        self.market_history = Some(history);
        self
    }

    /// Set the pricing model for this pricing request.
    ///
    /// Most callers can stay on [`crate::instruments::Instrument::price_with_metrics`] and use this
    /// override only when they need a non-default registered model.
    ///
    /// # Arguments
    ///
    /// * `model` - Validated model whose state and conventions drive the calculation.
    pub fn with_model(mut self, model: ModelKey) -> Self {
        self.model = Some(model);
        self
    }

    /// Set an explicit pricer registry override for this pricing request.
    ///
    /// # Arguments
    ///
    /// * `registry` - Registry whose validated definitions are loaded or queried.
    pub fn with_registry(mut self, registry: Arc<PricerRegistry>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// Attach the quote-recalibration service for this immutable pricing batch.
    ///
    /// # Arguments
    ///
    /// * `provider` - Shared service that owns quote decoding, replay, and
    ///   batch-local rate and credit calibration caches.
    pub fn with_recalibration_provider(
        mut self,
        provider: Arc<dyn crate::recalibration::RecalibrationProvider>,
    ) -> Self {
        self.recalibration_provider = Some(provider);
        self
    }

    /// Set an explicit metric registry for this pricing request.
    ///
    /// # Arguments
    ///
    /// * `metric_registry` - Registry used to resolve and calculate requested
    ///   metrics. This selection is independent of the pricer registry.
    pub fn with_metric_registry(mut self, metric_registry: Arc<MetricRegistry>) -> Self {
        self.metric_registry = Some(metric_registry);
        self
    }

    /// Request a step trace on the result's `explanation` field.
    ///
    /// # Arguments
    ///
    /// * `explain` - Trace options. `ExplainOpts::enabled()` attaches one
    ///   `cashflow_pv` entry per projected cashflow (date, amount, discount
    ///   factor, curve, survival probability, present value) for discounting
    ///   and hazard-rate valuations, capped at `max_entries`. If decomposition
    ///   fails, the price survives with an empty trace and `unavailable_reason`
    ///   even at a zero entry limit. Use `instrument_cashflows` to require export.
    ///   `ExplainOpts::default()` (disabled) attaches nothing.
    pub fn with_explain(mut self, explain: ExplainOpts) -> Self {
        self.explain = explain;
        self
    }

    /// Retain diagnostic data from the selected pricing algorithm.
    ///
    /// # Arguments
    ///
    /// * `capture` - Requested path samples or lattice levels for this valuation.
    ///   The request controls retention only. It does not override model inputs,
    ///   the pricing grid, or the number of simulated paths.
    pub fn with_capture(mut self, capture: CaptureRequest) -> Self {
        self.capture = Some(capture);
        self
    }
}
