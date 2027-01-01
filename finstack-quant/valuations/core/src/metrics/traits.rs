//! Core traits for the metrics framework.
//!
//! Defines the fundamental interfaces for implementing and using financial
//! metrics. The `MetricCalculator` trait enables custom metric implementations,
//! while `MetricContext` provides the execution environment with caching.

use crate::instruments::Instrument;
use crate::metrics::MetricId;
use crate::metrics::risk::MarketHistory;
use crate::pricer::PricingDispatch;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;

use finstack_quant_core::config::FinstackConfig;
use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::sync::Arc;

/// Core trait for metric calculators.
///
/// Each calculator computes a single metric value based on the provided context.
/// Calculators can declare dependencies on other metrics for efficient computation
/// ordering and caching. Implement this trait to create custom financial metrics.
///
/// See unit tests and `examples/` for usage.
pub trait MetricCalculator: Send + Sync {
    /// Computes the metric value based on the provided context.
    ///
    /// This method should implement the core calculation logic for the metric.
    /// It can access cached results from `context.computed` for dependencies.
    ///
    /// # Arguments
    /// * `context` - Metric context containing instrument, market data, and cached results
    ///
    /// # Returns
    /// The computed metric value as a `Result<f64>`
    ///
    /// # Errors
    /// Returns an error if the metric cannot be computed due to missing data
    /// or invalid instrument configuration.
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64>;

    /// Identify the actual rate experiment when a calculator can replay market quotes.
    ///
    /// # Arguments
    ///
    /// * `_instrument` - Product whose rate curve roles determine the active shock.
    /// * `_market` - Snapshot supplying the curve recipes used for this result.
    fn rate_shock_basis(
        &self,
        _instrument: &dyn Instrument,
        _market: &MarketContext,
    ) -> Option<crate::metrics::ShockBasis> {
        Some(crate::metrics::ShockBasis::DirectRate)
    }

    /// Lists metric IDs this calculator depends on.
    ///
    /// Dependencies will be computed first and made available via
    /// `context.computed`. The registry uses this to determine computation order.
    ///
    /// # Returns
    /// Slice of metric IDs that must be computed before this metric
    fn dependencies(&self) -> &[MetricId] {
        &[]
    }

    /// Lists metric IDs this calculator depends on, given the runtime context.
    ///
    /// Override this when the dependency set is not statically known — for
    /// example when it varies with instrument-level pricing overrides. The
    /// registry calls this (not [`dependencies`](Self::dependencies)) when
    /// building the computation order, so a calculator that reads
    /// `context.computed` for a config-dependent metric **must** declare it
    /// here or it will be missing whenever the caller did not happen to
    /// request it earlier in the list.
    ///
    /// The default implementation defers to
    /// [`dependencies`](Self::dependencies), so calculators with a static
    /// dependency set need not implement this.
    ///
    /// # Arguments
    /// * `context` - Metric context, for inspecting the instrument and overrides
    ///
    /// # Returns
    /// Metric IDs that must be computed before this metric
    fn dynamic_dependencies<'a>(&'a self, _context: &MetricContext) -> Cow<'a, [MetricId]> {
        Cow::Borrowed(self.dependencies())
    }

    /// Lists dependency metric IDs that this calculator explicitly permits to
    /// be absent or inapplicable for the current instrument and basis.
    ///
    /// Dependencies returned by [`dependencies`](Self::dependencies) or
    /// [`dynamic_dependencies`](Self::dynamic_dependencies) are required unless
    /// listed here. Unknown IDs, missing required dependencies, cycles, and
    /// calculation failures propagate loudly.
    ///
    /// # Arguments
    /// * `context` - Metric context, for inspecting the instrument and overrides
    ///
    /// # Returns
    /// Subset of declared dependencies tolerated as absent or inapplicable
    fn optional_dependencies<'a>(&'a self, _context: &MetricContext) -> Cow<'a, [MetricId]> {
        Cow::Borrowed(&[])
    }
}

/// Immutable inputs shared by every calculator in one metric request.
///
/// Not re-exported from [`crate::metrics`]; the registry → metric boundary
/// uses [`crate::instruments::PricingOptions`] plus crate-private
/// [`crate::instruments::lifecycle::MetricBuildOptions`].
pub struct MetricPricingInputs {
    /// Instrument being valued.
    pub instrument: Arc<dyn Instrument>,
    /// Immutable market snapshot.
    pub curves: Arc<MarketContext>,
    /// Optional historical scenarios used by historical risk metrics.
    market_history: Option<Arc<MarketHistory>>,
    /// Pricing path reused for every revaluation.
    pricing_dispatch: PricingDispatch,
    /// Valuation date.
    pub as_of: Date,
    /// Base present value.
    pub base_value: Money,
    /// Metric-only risk overrides.
    metric_pricing_overrides: Option<crate::instruments::pricing_overrides::MetricPricingOverrides>,
    /// Shared numerical and reporting configuration.
    finstack_config: Arc<FinstackConfig>,
}

/// State a pricer computed while producing a base value and hands to metric
/// evaluation, so metric calculators reuse it instead of recomputing it.
///
/// A pricer attaches one through
/// [`ValuationResult::with_metric_seed`](crate::results::ValuationResult::with_metric_seed);
/// the registry installs it into the [`MetricContext`] before the instrument's
/// own [`seed_metric_context`](crate::instruments::Instrument::seed_metric_context)
/// runs. The seed belongs to that one valuation request (instrument, market and
/// as-of date) and is never serialized.
pub trait MetricSeed: std::fmt::Debug + Send + Sync {
    /// Write the pricer's state into `context`.
    ///
    /// # Arguments
    ///
    /// * `context` - Metric context of the valuation request that produced
    ///   this seed, before the instrument seeds it.
    fn seed(&self, context: &mut MetricContext);
}

/// Read-only view over previously computed metrics, preventing raw unguarded
/// overwrites (`VALUATIONS-FRAMEWORK-08` Cl. 3 & 6). Writes must go through
/// [`MetricContext::insert_computed`].
#[derive(Debug, Default)]
pub struct ComputedMetrics(finstack_quant_core::FxHashMap<MetricId, f64>);

impl std::ops::Deref for ComputedMetrics {
    type Target = finstack_quant_core::FxHashMap<MetricId, f64>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::Index<&MetricId> for ComputedMetrics {
    type Output = f64;

    #[inline]
    fn index(&self, index: &MetricId) -> &Self::Output {
        &self.0[index]
    }
}

impl<'a> IntoIterator for &'a ComputedMetrics {
    type Item = (&'a MetricId, &'a f64);
    type IntoIter = std::collections::hash_map::Iter<'a, MetricId, f64>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Context containing all data needed for metric calculations.
///
/// Provides access to the instrument, market data, base valuation,
/// and any previously computed metrics. Supports caching of intermediate
/// results like cashflows and discount factors to improve performance.
///
/// # Key Features
///
/// - **Instrument data**: Access to the instrument being valued
/// - **Market curves**: Discount and forward curves for calculations
/// - **Cached results**: Previously computed metrics for dependency resolution
/// - **Cashflow caching**: Optional caching of instrument cashflows
/// - **Metadata**: Discount curve ID and day count convention
pub struct MetricContext {
    /// Immutable pricing inputs. Field access remains available through
    /// [`Deref`](std::ops::Deref), while mutation is restricted to setup methods.
    inputs: MetricPricingInputs,

    /// Reusable mutable market snapshot for finite-difference calculations.
    market_scratch: Option<MarketContext>,

    /// Provider for quote-space curve recalibration.
    recalibration_provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,

    /// Previously computed metrics (by ID). Read access is exposed via `Deref`;
    /// checked writes go through [`MetricContext::insert_computed`].
    pub computed: ComputedMetrics,

    /// Cached cashflows for the instrument.
    pub cashflows: Option<Vec<(Date, Money)>>,

    /// Cached detailed cashflows with CFKind metadata.
    pub tagged_cashflows: Option<Vec<CashFlow>>,

    /// Cached internal cashflow schedule with full structural metadata
    /// (notional path, principal events, funding legs).
    ///
    /// Populated lazily by instrument-specific callers when several metric
    /// calculators need the same expensive schedule build (e.g., term loan
    /// YTM/YTC/YTW/DM/all-in-rate all consume the same `CashFlowSchedule`).
    /// Stored as `Arc` so callers can hand out cheap clones without holding
    /// a long-lived borrow of the context. The cache is keyed implicitly to
    /// a single `(instrument, context.curves, as_of)` evaluation — DO NOT
    /// reuse a `MetricContext` across different markets or as-of dates.
    /// Bump-and-reprice paths (DV01/CS01) sidestep this safely because they
    /// call `reprice_raw(bumped_market, …)` which goes through
    /// `Instrument::value_raw` directly without consulting the cache.
    pub internal_schedule: Option<Arc<CashFlowSchedule>>,

    /// Family-owned caches keyed by type; see [`MetricContext::ext`].
    extensions: finstack_quant_core::FxHashMap<TypeId, Box<dyn Any + Send + Sync>>,

    /// Cached discount curve ID.
    pub discount_curve_id: Option<CurveId>,

    /// Cached day count convention.
    pub day_count: Option<DayCount>,

    /// Instrument-supplied face for settlement quotes. Structured credit uses the
    /// current balance of the note or the sum of the current balances in the
    /// quoted deal.
    pub notional: Option<Money>,

    /// Metric registry hint `(has_cs01, has_bucketed_cs01)` for combining/prefetching hazard batches.
    pub(crate) requested_cs01: (bool, bool),

    /// In-flight background hazard recalibration batch prefetched for CS01 / BucketedCS01.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) prefetched_cs01:
        Option<Arc<crate::metrics::sensitivities::cs01::PrefetchedCs01Batch>>,
}

impl std::ops::Deref for MetricContext {
    type Target = MetricPricingInputs;

    fn deref(&self) -> &Self::Target {
        &self.inputs
    }
}

impl MetricContext {
    /// Returns a shared [`Arc`] containing the default [`FinstackConfig`].
    #[inline]
    pub fn default_config() -> Arc<FinstackConfig> {
        static DEFAULT_CONFIG: std::sync::OnceLock<Arc<FinstackConfig>> =
            std::sync::OnceLock::new();
        Arc::clone(DEFAULT_CONFIG.get_or_init(|| Arc::new(FinstackConfig::default())))
    }

    /// Creates a new metric context.
    ///
    /// # Arguments
    /// * `instrument` - The instrument to value
    /// * `curves` - Market curves for discounting and forwarding
    /// * `as_of` - Valuation date
    /// * `base_value` - Base present value of the instrument
    /// * `finstack_config` - Shared configuration controlling tolerances and feature flags
    ///
    /// See unit tests and `examples/` for usage.
    pub fn new(
        instrument: Arc<dyn Instrument>,
        curves: Arc<MarketContext>,
        as_of: Date,
        base_value: Money,
        finstack_config: Arc<FinstackConfig>,
    ) -> Self {
        Self {
            inputs: MetricPricingInputs {
                instrument,
                curves,
                market_history: None,
                pricing_dispatch: PricingDispatch::FamilyDefault,
                as_of,
                base_value,
                metric_pricing_overrides: None,
                finstack_config,
            },
            market_scratch: None,
            recalibration_provider: None,
            computed: ComputedMetrics::default(),
            cashflows: None,
            tagged_cashflows: None,
            internal_schedule: None,
            extensions: finstack_quant_core::FxHashMap::default(),
            discount_curve_id: None,
            day_count: None,
            notional: None,
            requested_cs01: (false, false),
            #[cfg(not(target_arch = "wasm32"))]
            prefetched_cs01: None,
        }
    }

    /// Reset per-instrument fields and scratch buffers so this context can be
    /// reused across composite legs sharing the same market and config.
    pub(crate) fn reset_for_leg(
        &mut self,
        instrument: Arc<dyn Instrument>,
        as_of: Date,
        base_value: Money,
        pricing_dispatch: Option<PricingDispatch>,
    ) {
        self.inputs.metric_pricing_overrides = instrument.get_metric_pricing_overrides().cloned();
        self.inputs.instrument = instrument;
        self.inputs.as_of = as_of;
        self.inputs.base_value = base_value;
        if let Some(dispatch) = pricing_dispatch {
            self.inputs.pricing_dispatch = dispatch;
        }
        self.market_scratch = None;
        self.clear_computed();
        self.cashflows = None;
        self.tagged_cashflows = None;
        self.internal_schedule = None;
        self.extensions.clear();
        self.discount_curve_id = None;
        self.day_count = None;
        self.notional = None;
        self.requested_cs01 = (false, false);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.prefetched_cs01 = None;
        }
    }

    /// Run a finite-difference calculation against a reusable scratch market.
    ///
    /// On success, retain the scratch market for the next calculation. On error,
    /// discard it because the calculation may have left a bump unreverted.
    ///
    /// # Arguments
    ///
    /// * `f` - Calculation borrowing this metric context and its mutable market
    ///   scratch copy. Restore every market bump before returning `Ok`; an `Err`
    ///   discards the copy and the next call starts from the original market.
    #[inline]
    pub fn with_market_scratch<T>(
        &mut self,
        f: impl FnOnce(&Self, &mut MarketContext) -> finstack_quant_core::Result<T>,
    ) -> finstack_quant_core::Result<T> {
        let mut scratch = self
            .market_scratch
            .take()
            .unwrap_or_else(|| self.curves.as_ref().clone());
        let result = f(self, &mut scratch);
        if result.is_ok() {
            self.market_scratch = Some(scratch);
        } else {
            // The failing path may have exited before reverting a bump token.
            // Discard the scratch copy instead of caching a contaminated market.
            self.market_scratch = None;
        }
        result
    }

    /// Access the finstack configuration associated with this context.
    #[inline]
    pub fn get_config(&self) -> &FinstackConfig {
        &self.finstack_config
    }

    /// Clone the shared finstack configuration.
    #[inline]
    pub fn config_arc(&self) -> Arc<FinstackConfig> {
        Arc::clone(&self.finstack_config)
    }

    /// Returns the metric-only overrides, if any.
    #[inline]
    pub fn get_metric_pricing_overrides(
        &self,
    ) -> Option<&crate::instruments::pricing_overrides::MetricPricingOverrides> {
        self.metric_pricing_overrides.as_ref()
    }

    /// Read a metric already computed for this request.
    ///
    /// Calculators that declare `id` as a dependency read its value here; the
    /// registry computes dependencies first, so a miss means the dependency was
    /// not requested or failed.
    ///
    /// # Arguments
    ///
    /// * `id` - Metric to look up in [`Self::computed`]; its value is returned
    ///   in the metric's own unit (see [`MetricId::unit`]).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] built by
    /// [`crate::metrics::metric_not_found`] when `id` has no computed value.
    #[inline]
    pub fn computed_metric(&self, id: &MetricId) -> finstack_quant_core::Result<f64> {
        self.computed
            .get(id)
            .copied()
            .ok_or_else(|| crate::metrics::metric_not_found(id.clone()))
    }

    /// Borrow the instrument's cached holder-view cashflows.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] with id
    /// `context.cashflows` when the pricer did not populate
    /// [`Self::cashflows`].
    #[inline]
    pub fn require_cashflows(&self) -> finstack_quant_core::Result<&[(Date, Money)]> {
        self.cashflows.as_deref().ok_or_else(|| {
            finstack_quant_core::InputError::NotFound {
                id: "context.cashflows".into(),
            }
            .into()
        })
    }

    /// Borrow the discount curve identifier the pricer recorded for this request.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] with id
    /// `discount_curve_id` when [`Self::discount_curve_id`] is unset.
    #[inline]
    pub fn require_discount_curve_id(&self) -> finstack_quant_core::Result<&CurveId> {
        self.discount_curve_id.as_ref().ok_or_else(|| {
            finstack_quant_core::InputError::NotFound {
                id: "discount_curve_id".to_string(),
            }
            .into()
        })
    }

    /// Returns a reference to the market history, if set.
    #[inline]
    pub fn get_market_history(&self) -> Option<&MarketHistory> {
        self.market_history.as_deref()
    }

    /// Clone the injected provider for nested historical-risk calculations.
    pub fn get_recalibration_provider(
        &self,
    ) -> Option<Arc<dyn crate::recalibration::RecalibrationProvider>> {
        self.recalibration_provider.clone()
    }

    /// Attach the batch-local quote recalibration provider.
    pub fn set_recalibration_provider(
        &mut self,
        provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
    ) {
        self.recalibration_provider = provider;
    }

    /// Return exact ordered quote bindings for bucketed spread risk.
    pub fn hazard_spread_risk_buckets(
        &self,
        hazard: &finstack_quant_core::market_data::term_structures::HazardCurve,
    ) -> finstack_quant_core::Result<Vec<crate::recalibration::HazardSpreadRiskBucket>> {
        self.recalibration_provider_ref("bucketed_cs01")?
            .hazard_spread_risk_buckets(hazard)
    }

    /// Execute one hazard replay through the injected provider.
    pub fn rebuild_hazard_curve(
        &self,
        request: crate::recalibration::HazardRecalibrationRequest,
        operation: &str,
    ) -> finstack_quant_core::Result<
        Arc<finstack_quant_core::market_data::term_structures::HazardCurve>,
    > {
        self.recalibration_provider_ref(operation)?
            .rebuild_hazard_curve(&request)
    }

    /// Borrow the injected quote-recalibration provider if present.
    #[doc(hidden)]
    pub fn recalibration_provider_ref(
        &self,
        operation: &str,
    ) -> finstack_quant_core::Result<&dyn crate::recalibration::RecalibrationProvider> {
        self.recalibration_provider
            .as_deref()
            .ok_or_else(|| crate::recalibration::provider_missing(operation))
    }

    /// Clone the injected provider for nested pricing operations.
    pub fn recalibration_provider(
        &self,
        operation: &str,
    ) -> finstack_quant_core::Result<Arc<dyn crate::recalibration::RecalibrationProvider>> {
        self.recalibration_provider
            .as_ref()
            .cloned()
            .ok_or_else(|| crate::recalibration::provider_missing(operation))
    }

    /// Clone the pricing dispatch for use in sub-contexts.
    #[inline]
    pub fn clone_pricer_dispatch(&self) -> PricingDispatch {
        self.pricing_dispatch.clone()
    }

    /// Return the explicitly selected pricing model, if this metric request
    /// was entered through the registered-pricer path.
    #[inline]
    pub fn pricing_model(&self) -> Option<crate::pricer::ModelKey> {
        self.pricing_dispatch.model()
    }

    /// Attach market history to this context (used by Historical VaR metrics).
    pub fn with_market_history(mut self, history: Arc<MarketHistory>) -> Self {
        self.inputs.market_history = Some(history);
        self
    }

    /// Set the pricing path and discard extensions cached under the previous pricer.
    ///
    /// # Arguments
    ///
    /// * `dispatch` - Instrument default or registered model and registry used
    ///   for subsequent repricing in this context.
    pub fn set_pricer_dispatch(&mut self, dispatch: PricingDispatch) {
        self.inputs.pricing_dispatch = dispatch;
        self.extensions.clear();
    }

    /// Set metric-only overrides used by downstream calculators.
    pub fn set_metric_pricing_overrides(
        &mut self,
        overrides: Option<crate::instruments::pricing_overrides::MetricPricingOverrides>,
    ) {
        self.inputs.metric_pricing_overrides = overrides;
    }

    /// Replace the instrument view and discard all cached instrument-scoped state.
    ///
    /// Clears `computed`, cashflow and schedule caches, curve/day-count/notional
    /// hints, typed extensions, scratch markets, and prefetched credit batches
    /// so no state from the previous instrument can leak into the new view.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument the context evaluates from now on.
    pub fn set_instrument(&mut self, instrument: Arc<dyn Instrument>) {
        self.inputs.instrument = instrument;
        self.market_scratch = None;
        self.clear_computed();
        self.cashflows = None;
        self.tagged_cashflows = None;
        self.internal_schedule = None;
        self.extensions.clear();
        self.discount_curve_id = None;
        self.day_count = None;
        self.notional = None;
        self.requested_cs01 = (false, false);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.prefetched_cs01 = None;
        }
    }

    /// Run `f` against a substitute instrument view, then restore the original.
    ///
    /// Instrument-view caches (cashflows, schedules, curve/day-count/notional
    /// hints, extensions, scratch market) are cleared on entry and restored on
    /// exit. `computed` is preserved so DAG dependencies resolved for the
    /// enclosing calculator stay readable and side-output series written by `f`
    /// are retained. Use [`MetricContext::set_instrument`] to replace the
    /// instrument permanently and clear `computed` as well.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument the context evaluates while `f` runs.
    /// * `f` - Scoped calculation; its result is returned unchanged.
    ///
    /// # Returns
    ///
    /// The result of `f`.
    ///
    /// # Errors
    ///
    /// Returns any error produced by `f`.
    pub fn with_instrument<R>(
        &mut self,
        instrument: Arc<dyn Instrument>,
        f: impl FnOnce(&mut Self) -> finstack_quant_core::Result<R>,
    ) -> finstack_quant_core::Result<R> {
        let orig_instrument = Arc::clone(&self.inputs.instrument);
        let orig_base_value = self.inputs.base_value;
        let orig_market_scratch = self.market_scratch.take();
        let orig_cashflows = self.cashflows.take();
        let orig_tagged_cashflows = self.tagged_cashflows.take();
        let orig_internal_schedule = self.internal_schedule.take();
        let orig_extensions = std::mem::take(&mut self.extensions);
        let orig_discount_curve_id = self.discount_curve_id.take();
        let orig_day_count = self.day_count.take();
        let orig_notional = self.notional.take();
        let orig_requested_cs01 = self.requested_cs01;
        #[cfg(not(target_arch = "wasm32"))]
        let orig_prefetched_cs01 = self.prefetched_cs01.take();

        self.inputs.instrument = instrument;
        let result = f(self);

        self.inputs.instrument = orig_instrument;
        self.inputs.base_value = orig_base_value;
        self.market_scratch = orig_market_scratch;
        self.cashflows = orig_cashflows;
        self.tagged_cashflows = orig_tagged_cashflows;
        self.internal_schedule = orig_internal_schedule;
        self.extensions = orig_extensions;
        self.discount_curve_id = orig_discount_curve_id;
        self.day_count = orig_day_count;
        self.notional = orig_notional;
        self.requested_cs01 = orig_requested_cs01;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.prefetched_cs01 = orig_prefetched_cs01;
        }
        result
    }

    /// Borrow the family cache of type `T` stored on this context, if any.
    ///
    /// Instrument families keep intermediate results that several of their
    /// calculators share (a bond's quoted workout path, a deal's projected
    /// tranche cashflows) here, keyed by the cache's own type, so the
    /// context itself names no family. Changing the instrument view or pricing
    /// dispatch drops all cached extensions.
    ///
    /// # Returns
    ///
    /// The stored value when a cache of exactly type `T` was set.
    pub fn ext<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.extensions
            .get(&TypeId::of::<T>())
            .and_then(|value| value.downcast_ref::<T>())
    }

    /// Store `value` as the family cache of type `T`, replacing any previous
    /// value of that type.
    ///
    /// # Arguments
    ///
    /// * `value` - Cache contents for the current instrument view; later
    ///   [`MetricContext::ext`] calls with the same type return it.
    pub fn set_ext<T: Any + Send + Sync>(&mut self, value: T) {
        self.extensions.insert(TypeId::of::<T>(), Box::new(value));
    }

    /// Replace the request's base value during test or nested metric setup.
    ///
    /// # Arguments
    ///
    /// * `base_value` - Present value the dependent calculators read as the
    ///   instrument's base value from now on.
    #[doc(hidden)]
    pub fn set_base_value(&mut self, base_value: Money) {
        self.inputs.base_value = base_value;
    }

    /// Reprice the context instrument using the active dispatch path.
    pub fn reprice_money(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.reprice_instrument_money(self.instrument.as_ref(), market, as_of)
    }

    /// Reprice the context instrument as a raw amount using the active dispatch path.
    pub fn reprice_raw(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.reprice_instrument_raw(self.instrument.as_ref(), market, as_of)
    }

    /// Reprice an arbitrary instrument using the active dispatch path.
    pub fn reprice_instrument_money(
        &self,
        instrument: &dyn Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let options = crate::instruments::PricingOptions::default().with_config(self.get_config());
        self.pricing_dispatch
            .price_money(instrument, market, as_of, options)
    }

    /// Reprice an arbitrary instrument as a raw amount using the active dispatch path.
    pub fn reprice_instrument_raw(
        &self,
        instrument: &dyn Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.pricing_dispatch.price_raw(instrument, market, as_of)
    }

    /// Reprice the active instrument through the active pricing dispatch and
    /// return per-group held-out PV observations when supported by the pricer.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context to evaluate (typically a bumped snapshot).
    /// * `as_of` - Valuation date.
    pub fn reprice_group_observations(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Vec<f64>>> {
        self.reprice_instrument_group_observations(self.instrument.as_ref(), market, as_of)
    }

    /// Reprice an arbitrary instrument through the active pricing dispatch and
    /// return per-group held-out PV observations when supported by the pricer.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument (for example, a parameter-bumped clone) to evaluate.
    /// * `market` - Market context to evaluate.
    /// * `as_of` - Valuation date.
    pub fn reprice_instrument_group_observations(
        &self,
        instrument: &dyn Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Vec<f64>>> {
        self.pricing_dispatch
            .price_group_observations(instrument, market, as_of)
    }

    /// Return the instrument's canonical cashflow schedule flows with CFKind metadata.
    pub fn tagged_cashflows_cached(&mut self) -> finstack_quant_core::Result<&Vec<CashFlow>> {
        if self.tagged_cashflows.is_none() {
            let schedule = self
                .instrument
                .cashflow_schedule(&self.curves, self.as_of)?;
            self.tagged_cashflows = Some(schedule.into_flows());
        }
        self.tagged_cashflows.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tagged cashflows were not cached".to_string())
        })
    }

    /// The context market with opening projections realized as hypothetical
    /// exact observations when their publication phases cross by `horizon`.
    ///
    /// Observations already published at the opening retain their recorded values.
    /// Preloaded future releases at those keys are excluded from the opening snapshot.
    /// Theta rolls the returned market's curves. Carry
    /// decomposition and iterative breakeven reprice on its opening curves.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Date the caller reprices at, on or after `as_of`. An
    ///   equal date returns the market unchanged.
    ///
    /// # Errors
    ///
    /// Returns an error when the schedule cannot be built or a crossed
    /// fixing has no finite as-of projection (see
    /// `finstack_quant_cashflows::fixings::roll_valuation_fixings`).
    pub fn fixings_held_market(&self, horizon: Date) -> finstack_quant_core::Result<MarketContext> {
        let observations =
            self.instrument
                .projected_fixing_observations(&self.curves, self.as_of, horizon)?;
        finstack_quant_cashflows::fixings::roll_valuation_fixings(
            &self.curves,
            &observations,
            self.as_of,
            horizon,
        )
    }

    /// Downcast the instrument to a specific concrete type.
    ///
    /// # Returns
    /// Reference to the concrete instrument type if the downcast succeeds
    ///
    /// # Errors
    /// Returns an error if the instrument is not of the expected type
    #[inline(never)] // Prevent inlining to reduce coverage metadata conflicts
    pub fn instrument_as<T: 'static>(&self) -> finstack_quant_core::Result<&T> {
        self.instrument.as_any().downcast_ref::<T>().ok_or_else(|| {
            finstack_quant_core::InputError::NotFound {
                id: format!(
                    "instrument downcast: expected {}, got {} (id={})",
                    std::any::type_name::<T>(),
                    self.instrument.key(),
                    self.instrument.id(),
                ),
            }
            .into()
        })
    }

    /// Insert a finite computed metric, rejecting conflicting duplicate writes
    /// even when the numerical value matches (`VALUATIONS-FRAMEWORK-08` Cl. 6).
    ///
    /// # Arguments
    ///
    /// * `key` - Canonical metric identifier being published.
    /// * `value` - Finite metric value computed for this context.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `value` is non-finite or `key` has already
    /// been written into this context.
    pub fn insert_computed(
        &mut self,
        key: MetricId,
        value: f64,
    ) -> finstack_quant_core::Result<()> {
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "non-finite value ({value}) cannot be stored for metric '{key}'"
            )));
        }
        if self.computed.0.contains_key(&key) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "conflicting duplicate write for metric '{key}' in MetricContext"
            )));
        }
        self.computed.0.insert(key, value);
        Ok(())
    }

    /// Insert a finite computed metric, or add `delta` to an existing value
    /// for multi-leg outcome aggregation (checking finiteness on both input and
    /// result).
    pub fn accumulate_computed(
        &mut self,
        key: MetricId,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        if !delta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "non-finite value ({delta}) cannot be accumulated for metric '{key}'"
            )));
        }
        let next = self.computed.0.get(&key).copied().unwrap_or(0.0) + delta;
        if !next.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accumulated value ({next}) is non-finite for metric '{key}'"
            )));
        }
        self.computed.0.insert(key, next);
        Ok(())
    }

    /// Remove all cached metrics from this context.
    #[inline]
    pub(crate) fn clear_computed(&mut self) {
        self.computed.0.clear();
    }

    /// Drain all computed metrics out of this context when finalizing a result.
    #[inline]
    pub(crate) fn drain_computed(
        &mut self,
    ) -> std::collections::hash_map::Drain<'_, MetricId, f64> {
        self.computed.0.drain()
    }

    /// Store a 1D bucketed series under `base_metric_id` in `computed` using
    /// a stable composite key per bucket (`base::label`), rejecting duplicate
    /// keys and non-finite values.
    pub fn store_bucketed_series<I, K>(
        &mut self,
        base_metric_id: MetricId,
        series: I,
    ) -> finstack_quant_core::Result<()>
    where
        I: IntoIterator<Item = (K, f64)>,
        K: Into<String>,
    {
        for (label, value) in series {
            let label = label.into();
            let key = MetricId::composite(&base_metric_id, &[label.as_str()]);
            self.insert_computed(key, value)?;
        }
        Ok(())
    }
}

// Error helper functions

/// Create a typed NotFound error for a missing metric.
///
/// Use this when a metric dependency or required metric is not available.
///
/// # Arguments
///
/// * `metric` - Required metric identifier that was absent from a valuation
///   result or dependency set; it is embedded in the returned `metric:` ID.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations_core::metrics::{metric_not_found, MetricId};
/// use finstack_quant_core::Result;
/// use finstack_quant_core::FxHashMap;
///
/// fn get_metric(id: MetricId, results: &FxHashMap<MetricId, f64>) -> Result<f64> {
///     results.get(&id).copied().ok_or_else(|| metric_not_found(id))
/// }
/// ```
#[inline]
pub fn metric_not_found(metric: MetricId) -> finstack_quant_core::Error {
    finstack_quant_core::InputError::NotFound {
        id: format!("metric:{metric}"),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_composite_key_preserves_distinct_non_alphanumeric_labels() {
        let hyphen = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS"]);
        let underscore = MetricId::composite(&MetricId::BucketedDv01, &["USD_OIS"]);

        assert_ne!(hyphen, underscore);
        assert_eq!(hyphen.as_str(), "bucketed_dv01::USD-OIS");
        assert_eq!(underscore.as_str(), "bucketed_dv01::USD_OIS");
    }

    #[test]
    fn insert_computed_rejects_duplicate_and_non_finite_writes() {
        #[derive(Clone)]
        struct Stub(finstack_quant_core::types::Attributes);
        crate::impl_empty_cashflow_provider!(
            Stub,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for Stub {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn id(&self) -> &str {
                "stub"
            }
            fn key(&self) -> crate::pricer::InstrumentType {
                crate::pricer::InstrumentType::Bond
            }
            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn Any {
                self
            }
            fn attributes(&self) -> &finstack_quant_core::types::Attributes {
                &self.0
            }
            fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
                &mut self.0
            }
            fn market_dependencies(
                &self,
            ) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
                Ok(crate::instruments::MarketDependencies::new())
            }
            fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
                Ok(Money::zero(finstack_quant_core::currency::Currency::USD))
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }
        let mut ctx = MetricContext::new(
            Arc::new(Stub(finstack_quant_core::types::Attributes::default())),
            Arc::new(MarketContext::new()),
            time::macros::date!(2025 - 01 - 01),
            Money::zero(finstack_quant_core::currency::Currency::USD),
            MetricContext::default_config(),
        );
        ctx.insert_computed(MetricId::Dv01, 12.5)
            .expect("first write succeeds");
        let dup = ctx
            .insert_computed(MetricId::Dv01, 12.5)
            .expect_err("duplicate write must fail even when value matches");
        assert!(dup.to_string().contains("duplicate"));
        let nan = ctx
            .insert_computed(MetricId::Cs01, f64::NAN)
            .expect_err("non-finite write must fail");
        assert!(nan.to_string().contains("non-finite"));
    }
}
