//! Pricer trait, registry, and dispatch implementation.

use crate::instruments::lifecycle::ValidatedPricingLifecycle;
use crate::instruments::{Instrument, PricingOptions};
use crate::metrics::MetricId;
use crate::pricer::enrichment::{EnrichmentRequest, enrich};
use crate::pricer::{InstrumentType, ModelKey, PricerKey, PricingError, PricingErrorContext};
use crate::results::ValuationResult;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::capture::{with_capture, with_capture_leg, without_capture};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Downcast a boxed instrument to its concrete type, checking the
/// [`InstrumentType`] key first.
///
/// Every non-generic [`Pricer::price_dyn`] implementation should use this
/// instead of hand-rolling `as_any().downcast_ref()`: it checks the enum key
/// before the type-id downcast so a mismatch reports the expected and actual
/// instrument types.
///
/// # Arguments
///
/// * `inst` - The dynamically typed instrument handed to the pricer.
/// * `expected` - The [`InstrumentType`] this pricer handles; must equal
///   `inst.key()` and correspond to the concrete type `T`.
///
/// # Errors
///
/// Returns [`PricingError::TypeMismatch`] when `inst.key() != expected` or
/// when the concrete type is not `T`.
pub fn expect_inst<T: Instrument + 'static>(
    inst: &dyn Instrument,
    expected: InstrumentType,
) -> std::result::Result<&T, PricingError> {
    if inst.key() != expected {
        return Err(PricingError::type_mismatch(expected, inst.key()));
    }

    inst.as_any()
        .downcast_ref::<T>()
        .ok_or_else(|| PricingError::type_mismatch(expected, inst.key()))
}

/// Trait for instrument pricers.
///
/// Each pricer handles a specific (instrument, model) combination and knows
/// how to price that instrument using the specified model.
pub trait Pricer: Send + Sync {
    /// Get the (instrument, model) key this pricer handles
    fn key(&self) -> PricerKey;

    /// Whether this pricer implements the canonical built-in kernel for its key
    /// rather than a caller-supplied custom replacement.
    fn is_canonical_kernel(&self) -> bool {
        false
    }

    /// Whether the canonical leg valuation supplies this pricer's headline.
    /// An explicitly registered replacement owns its own model price.
    fn prices_composite_legs(&self) -> bool {
        false
    }

    /// Resolve model-owned settings and cached analytics before metric evaluation.
    ///
    /// # Arguments
    ///
    /// * `context` - Validated base pricing request; implementations may install a
    ///   request-local repricing dispatch that rebuilds caches for shocked inputs.
    /// * `metrics` - Requested metric identifiers; expensive analytics should only
    ///   be prepared when needed by these calculations.
    fn seed_metric_context(
        &self,
        context: &mut crate::metrics::MetricContext,
        metrics: &[crate::metrics::MetricId],
    ) -> finstack_quant_core::Result<()> {
        let _ = (context, metrics);
        Ok(())
    }

    /// Price an instrument using this pricer's model.
    ///
    /// This is a low-level dispatch hook that assumes the instrument has already
    /// passed [`Instrument::validate_for_pricing`] and `as_of` has already been
    /// resolved through [`Instrument::resolve_pricing_as_of`]. Canonical callers
    /// must enter through [`PricerRegistry::price_with_metrics`] or its internal
    /// raw path.
    /// Implementations must return an unshocked result because the registry owns
    /// exactly-once scenario application.
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError>;

    /// Price the canonical base and retain any reusable model inputs for risk.
    ///
    /// The registry calls this only for a nonempty menu. Implementations may
    /// install a [`crate::metrics::MetricSeed`] from work already done by
    /// pricing. Base valuation and validation must agree with [`Self::price_dyn`].
    /// Defer risk-only work that can fail to the enrichment phase.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Validated instrument matching the registered model.
    /// * `market` - Immutable inputs for both base pricing and subsequent risk.
    /// * `as_of` - Effective date after the instrument's lifecycle adjustment.
    /// * `metrics` - Requested identifiers, used to decide which base inputs to retain.
    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[crate::metrics::MetricId],
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        let _ = metrics;
        self.price_dyn(instrument, market, as_of)
    }

    /// Price an instrument as an unrounded scalar when the pricer provides one.
    ///
    /// Delegates to [`Self::price_raw_with_currency_dyn`] and discards the
    /// currency. Never falls back to a rounded `Money::amount()` from
    /// [`Self::price_dyn`]. This is an unchecked, unshocked model kernel;
    /// canonical callers enter through the registry's raw-pricing path.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Validated instrument matching the registered model.
    /// * `market` - Immutable market snapshot for this valuation.
    /// * `as_of` - Effective valuation date after lifecycle date resolution.
    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<f64, PricingError> {
        self.price_raw_with_currency_dyn(instrument, market, as_of)
            .map(|(value, _)| value)
    }

    /// Price an instrument as an unrounded scalar together with its native currency.
    ///
    /// Returns both values in one pricing call without rounding through `Money`.
    /// Money-only pricers inherit the default error so finalized `Money` values
    /// are never mistaken for raw pre-rounding prices.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Validated instrument matching the registered model.
    /// * `market` - Immutable market snapshot for this valuation.
    /// * `as_of` - Effective valuation date after lifecycle date resolution.
    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        _market: &MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let key = self.key();
        Err(PricingError::model_failure_with_context(
            format!(
                "pricer ({}, {}) does not implement an unrounded raw valuation kernel",
                key.instrument, key.model
            ),
            PricingErrorContext::from_instrument(instrument).model(key.model),
        ))
    }

    /// Price an instrument and return per-group held-out PV observations for
    /// paired finite-difference Student-t confidence intervals, if this pricer
    /// is stochastic and supports group-level observation export.
    ///
    /// Returns `Ok(None)` for deterministic pricers, settled/non-simulated
    /// contracts, or custom pricers that do not publish group observations.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Validated instrument matching the registered model.
    /// * `market` - Immutable market snapshot for this valuation.
    /// * `as_of` - Effective valuation date after lifecycle date resolution.
    fn price_group_observations_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<Option<Vec<f64>>, PricingError> {
        let _ = (instrument, market, as_of);
        Ok(None)
    }
}

/// Registry mapping (instrument type, model) pairs to pricer implementations.
///
/// Provides type-safe pricing dispatch: pricers are registered once at
/// registry construction and looked up via strongly-typed keys.
///
/// The ordered pricer map is shared behind [`Arc`]. Cloning a registry is
/// therefore O(1); registration and replacement use copy-on-write so cloned
/// registries remain independently mutable.
#[derive(Clone, Default)]
pub struct PricerRegistry {
    pricers: Arc<BTreeMap<PricerKey, Arc<dyn Pricer>>>,
    allow_overwrite: bool,
}

impl PricerRegistry {
    /// Return whether the pricer registered for `(instrument, model)` is the
    /// canonical built-in kernel rather than a custom replacement.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Target instrument type key (`InstrumentType`).
    /// * `model` - Selected pricing model key (`ModelKey`).
    pub fn has_canonical_kernel(&self, instrument: InstrumentType, model: ModelKey) -> bool {
        self.pricers
            .get(&PricerKey::new(instrument, model))
            .is_some_and(|p| p.is_canonical_kernel())
    }
}

// Market, registry, configuration and history are immutable for this
// request. Repeated definitions have identical contractual cash and scenario
// controls. Date, selected model, menu and inherited settings are path-specific.
#[derive(serde::Serialize)]
struct LegKey<'a> {
    id: &'a str,
    as_of: finstack_quant_core::dates::Date,
    model: ModelKey,
    metrics: &'a [MetricId],
    overrides: Option<&'a crate::instruments::pricing_overrides::MetricPricingOverrides>,
}

#[derive(Default)]
struct LegPrices {
    repeated: Option<BTreeSet<String>>,
    results: BTreeMap<Vec<u8>, ValuationResult>,
}

struct PricingRequest<'a> {
    options: PricingOptions,
    prices: &'a mut LegPrices,
    shared_market: &'a mut Option<Arc<MarketContext>>,
    registry_arc: Option<Arc<PricerRegistry>>,
}

/// Scoped access to the selected child models of one validated composite.
/// The shared prices cannot escape the originating valuation request.
pub struct CompositePricing<'a> {
    market: &'a MarketContext,
    as_of: finstack_quant_core::dates::Date,
    options: PricingOptions,
    registry: &'a PricerRegistry,
    registry_arc: Arc<PricerRegistry>,
    shared_market: &'a mut Option<Arc<MarketContext>>,
    prices: &'a mut LegPrices,
    last_pricer: Option<(PricerKey, &'a dyn Pricer)>,
    metric_context: Option<(ModelKey, crate::metrics::MetricContext)>,
}

impl<'a> CompositePricing<'a> {
    fn lookup_pricer(
        &mut self,
        key: PricerKey,
    ) -> std::result::Result<&'a dyn Pricer, PricingError> {
        if let Some((cached_key, pricer)) = self.last_pricer
            && cached_key == key
        {
            return Ok(pricer);
        }
        let pricer = self.registry.pricer(key)?;
        self.last_pricer = Some((key, pricer));
        Ok(pricer)
    }
}

impl CompositePricing<'_> {
    /// Immutable pricing market shared by all children in the tree.
    pub fn market(&self) -> &MarketContext {
        self.market
    }

    /// Effective date used to request child prices and translate currencies.
    pub fn as_of(&self) -> finstack_quant_core::dates::Date {
        self.as_of
    }

    /// Child pricing defaults, including the selected risk registry.
    pub fn options(&self) -> &PricingOptions {
        &self.options
    }

    /// Evaluate whole-position metrics after aggregating the composite's legs.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Resolved composite to reprice with its fixed holdings
    ///   under the same model registry, market history and calibration policy.
    /// * `base` - Composite reporting-currency value and already aggregated
    ///   measures available to the requested calculators as dependencies.
    /// * `metrics` - Non-additive metrics to compute on the whole position.
    ///
    /// # Errors
    ///
    /// Propagates invalid metric requests and failures in scenario repricing.
    pub fn compute_joint_metrics(
        &mut self,
        instrument: &dyn Instrument,
        base: &ValuationResult,
        metrics: &[MetricId],
    ) -> finstack_quant_core::Result<indexmap::IndexMap<MetricId, f64>> {
        use crate::instruments::lifecycle::{MetricBuildOptions, compute_metrics_dyn};

        let market = self
            .shared_market
            .get_or_insert_with(|| Arc::new(self.market.clone()));
        without_capture(|| {
            compute_metrics_dyn(
                Arc::from(instrument.clone_box()),
                Arc::clone(market),
                self.as_of,
                base.value,
                metrics,
                MetricBuildOptions {
                    pricing: self.options.clone(),
                    pricing_dispatch: PricingDispatch::registered(
                        instrument.default_model(),
                        Arc::clone(&self.registry_arc),
                    ),
                    pricer_measures: base.get_measures().clone(),
                    pricer_seed: None,
                },
            )
        })
    }

    /// Retain valuation results only for repeated definitions in the tree.
    ///
    /// # Arguments
    ///
    /// * `collect` - Collect repeated IDs once at the root. Tree validation has
    ///   established that every occurrence has the same contract.
    pub fn cache_repeated_legs(&mut self, collect: impl FnOnce() -> BTreeSet<String>) {
        self.prices.repeated.get_or_insert_with(collect);
    }

    /// Price a child under its own model, retaining its adjusted unit result.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Validated leg with inherited pricing defaults applied.
    /// * `owner` - Existing shared primitive for a live exposure. Borrowed
    ///   nested composites need no additional allocation.
    /// * `metrics` - Applicable subset of the composite's requested batch.
    pub fn price_leg(
        &mut self,
        instrument: &dyn Instrument,
        owner: Option<&Arc<dyn Instrument>>,
        metrics: &[MetricId],
    ) -> finstack_quant_core::Result<ValuationResult> {
        let key = if self
            .prices
            .repeated
            .as_ref()
            .is_some_and(|ids| ids.contains(instrument.id()))
        {
            // Compare complete canonical bytes. This cache lives only for the
            // current request and cannot be restored under another version.
            let key = finstack_quant_core::canonical::to_canonical_bytes(&LegKey {
                id: instrument.id(),
                as_of: self.as_of,
                model: instrument.default_model(),
                metrics,
                overrides: instrument.get_metric_pricing_overrides(),
            })?;
            if let Some(result) = self.prices.results.get(&key) {
                return Ok(result.clone());
            }
            Some(key)
        } else {
            None
        };
        let model = instrument.default_model();
        let lifecycle = ValidatedPricingLifecycle::validated_child(instrument);
        if !self.options.explain.enabled && instrument.key() == InstrumentType::Composite {
            let pricer = self.lookup_pricer(PricerKey::new(instrument.key(), model))?;
            if pricer.prices_composite_legs() {
                let requested_as_of = self.as_of;
                let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
                let effective_as_of = lifecycle
                    .effective_as_of(self.market, requested_as_of)
                    .map_err(|error| PricingError::from_core(error, err_ctx()))?;
                self.as_of = effective_as_of;
                let valuation = with_capture_leg(instrument.id(), || {
                    instrument.composite_valuation(self, metrics)
                });
                self.as_of = requested_as_of;
                if let Some((mut base_result, deps)) =
                    valuation.map_err(|error| PricingError::from_core(error, err_ctx()))?
                {
                    finalize_base_result(
                        &mut base_result,
                        &lifecycle,
                        BaseResultContext {
                            model,
                            market: self.market,
                            requested_as_of,
                            effective_as_of,
                            cfg: self.options.config.as_deref(),
                            with_metrics: !metrics.is_empty(),
                            deps,
                        },
                    )?;
                    crate::pricer::enrichment::stamp_metric_conventions(
                        &mut base_result,
                        instrument,
                        self.options.metric_registry.as_deref(),
                    );
                    if let Some(key) = key {
                        self.prices.results.insert(key, base_result.clone());
                    }
                    return Ok(base_result);
                }
            }
        } else if !self.options.explain.enabled
            && instrument.key() != InstrumentType::Composite
            && (metrics.is_empty() || model == ModelKey::Discounting)
        {
            let pricer = self.lookup_pricer(PricerKey::new(instrument.key(), model))?;
            let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
            let effective_as_of = lifecycle
                .effective_as_of(self.market, self.as_of)
                .map_err(|error| PricingError::from_core(error, err_ctx()))?;
            let mut base_result = with_capture_leg(instrument.id(), || {
                if metrics.is_empty() {
                    pricer.price_dyn(instrument, self.market, effective_as_of)
                } else {
                    pricer.price_for_metrics_dyn(instrument, self.market, effective_as_of, metrics)
                }
                .map_err(|error| error.with_fallback_context(err_ctx()))
            })?;
            let pricer_seed = base_result.metric_seed.take();
            let deps = instrument
                .market_dependencies()
                .map_err(|error| PricingError::from_core(error, err_ctx()))?;
            finalize_base_result(
                &mut base_result,
                &lifecycle,
                BaseResultContext {
                    model,
                    market: self.market,
                    requested_as_of: self.as_of,
                    effective_as_of,
                    cfg: self.options.config.as_deref(),
                    with_metrics: !metrics.is_empty(),
                    deps,
                },
            )?;
            if !metrics.is_empty() {
                let owner_arc = owner
                    .filter(|o| {
                        std::ptr::addr_eq(o.as_ref(), instrument)
                            && o.as_any().type_id() == instrument.as_any().type_id()
                    })
                    .cloned()
                    .unwrap_or_else(|| Arc::from(instrument.clone_box()));
                let pricer_measures = if base_result.get_measures().is_empty() {
                    indexmap::IndexMap::new()
                } else {
                    base_result.get_measures().clone()
                };
                let mut reused = self.metric_context.take();
                let ctx = match reused.as_mut() {
                    Some((cached_model, ctx)) => {
                        let dispatch = if *cached_model != model {
                            *cached_model = model;
                            Some(PricingDispatch::registered(
                                model,
                                Arc::clone(&self.registry_arc),
                            ))
                        } else {
                            None
                        };
                        ctx.reset_for_leg(owner_arc, effective_as_of, base_result.value, dispatch);
                        ctx
                    }
                    None => {
                        let market = Arc::clone(
                            self.shared_market
                                .get_or_insert_with(|| Arc::new(self.market.clone())),
                        );
                        let ctx = crate::instruments::lifecycle::new_metric_context(
                            owner_arc,
                            market,
                            effective_as_of,
                            base_result.value,
                            &self.options,
                            PricingDispatch::registered(model, Arc::clone(&self.registry_arc)),
                        );
                        &mut reused.insert((model, ctx)).1
                    }
                };
                let batch = without_capture(|| {
                    crate::instruments::lifecycle::compute_metrics_in_context(
                        ctx,
                        instrument,
                        self.options.metric_registry.as_deref(),
                        metrics,
                        pricer_measures,
                        pricer_seed,
                        Some(pricer),
                    )
                });
                self.metric_context = reused;
                let batch = batch.and_then(|measures| base_result.attach_metric_measures(measures));
                match batch {
                    Ok(()) => {}
                    Err(error) if self.options.retain_base_on_metric_failure => {
                        base_result = crate::pricer::enrichment::withheld_batch(
                            base_result,
                            metrics,
                            error,
                            err_ctx(),
                        );
                    }
                    Err(error) => return Err(PricingError::from_core(error, err_ctx()).into()),
                }
            }
            crate::pricer::enrichment::stamp_metric_conventions(
                &mut base_result,
                instrument,
                self.options.metric_registry.as_deref(),
            );
            if let Some(key) = key {
                self.prices.results.insert(key, base_result.clone());
            }
            return Ok(base_result);
        }
        let mut options = self.options.clone();
        options.instrument_owner = owner.cloned();
        let result = with_capture_leg(instrument.id(), || {
            let prepared = self.registry.prepare_enrichment(
                &lifecycle,
                model,
                self.market,
                self.as_of,
                metrics,
                PricingRequest {
                    options,
                    prices: self.prices,
                    shared_market: self.shared_market,
                    registry_arc: Some(Arc::clone(&self.registry_arc)),
                },
            )?;
            without_capture(|| enrich(prepared, metrics))
        })?;
        if let Some(key) = key {
            self.prices.results.insert(key, result.clone());
        }
        Ok(result)
    }
}

/// Pricing path used consistently by base, bumped, theta, and scenario valuations.
///
/// Every variant routes through a [`PricerRegistry`] — never bypassing the
/// registry to call [`Instrument::value`] or [`Instrument::value_raw`] directly.
#[derive(Clone, Default)]
pub enum PricingDispatch {
    /// Route each instrument through its own family's shared pricer registry
    /// using [`Instrument::default_model`].
    #[default]
    FamilyDefault,
    /// Route each instrument through one explicit registry using
    /// [`Instrument::default_model`].
    RegistryDefault {
        /// Registry that owns the registered model implementations.
        registry: Arc<PricerRegistry>,
    },
    /// Reprice through one explicit model and registry pair.
    Registered {
        /// Model selected for every valuation through this dispatch.
        model: ModelKey,
        /// Registry that owns the selected model implementation.
        registry: Arc<PricerRegistry>,
    },
}

impl PricingDispatch {
    /// Construct an explicit registered pricing dispatch.
    ///
    /// # Arguments
    ///
    /// * `model` - Registered model used for base and risk repricing.
    /// * `registry` - Shared registry containing the selected model.
    pub fn registered(model: ModelKey, registry: Arc<PricerRegistry>) -> Self {
        Self::Registered { model, registry }
    }

    /// Construct a registry-backed dispatch that uses each instrument's own
    /// [`Instrument::default_model`] inside `registry`.
    ///
    /// # Arguments
    ///
    /// * `registry` - Shared registry resolving `(instrument.key(), instrument.default_model())`.
    pub fn registry_default(registry: Arc<PricerRegistry>) -> Self {
        Self::RegistryDefault { registry }
    }

    /// Select the dispatch for a host-supplied model key.
    ///
    /// This is the model argument of the host historical-VaR entry points
    /// (Rust `valuations::pricer::calculate_var`): `"default"` prices each
    /// instrument through `registry` using its [`Instrument::default_model`];
    /// any other key reprices every instrument through that explicit model in
    /// `registry`.
    ///
    /// # Arguments
    ///
    /// * `model` - `"default"`, or a canonical model key such as
    ///   `"discounting"` or `"hazard_rate"` (the umbrella crate's `pricer::list_models`
    ///   lists them).
    /// * `registry` - Shared registry in which every valuation is resolved.
    ///   Host entry points pass the standard registry (`STANDARD.shared_pricers()`).
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `model` is not a recognised model key.
    pub fn from_model(
        model: &str,
        registry: Arc<PricerRegistry>,
    ) -> finstack_quant_core::Result<Self> {
        if model == "default" {
            Ok(Self::registry_default(registry))
        } else {
            Ok(Self::registered(
                crate::pricer::parse_model_key(model)?,
                registry,
            ))
        }
    }

    /// Return the explicitly selected model, if any.
    #[must_use]
    pub fn model(&self) -> Option<ModelKey> {
        match self {
            Self::FamilyDefault | Self::RegistryDefault { .. } => None,
            Self::Registered { model, .. } => Some(*model),
        }
    }

    /// Price `instrument` as `Money` through this dispatch path.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to value.
    /// * `market` - Market context supplying curves, surfaces and scalars.
    /// * `as_of` - Valuation date.
    /// * `options` - Pricing options forwarded to the registry path. Capture
    ///   requests are rejected on this scalar method.
    #[doc(hidden)]
    pub fn price_money(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        options: crate::instruments::PricingOptions,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        if options.capture.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "price_money cannot return capture data, use price_with_metrics".into(),
            ));
        }
        without_capture(|| match self {
            Self::Registered { model, registry } => Ok(registry
                .price_with_metrics(instrument, *model, market, as_of, &[], options)?
                .value),
            Self::RegistryDefault { registry } => Ok(registry
                .price_with_metrics(
                    instrument,
                    instrument.default_model(),
                    market,
                    as_of,
                    &[],
                    options,
                )?
                .value),
            Self::FamilyDefault => {
                let registry = instrument.family().shared_pricers();
                Ok(registry
                    .price_with_metrics(
                        instrument,
                        instrument.default_model(),
                        market,
                        as_of,
                        &[],
                        options,
                    )?
                    .value)
            }
        })
    }

    /// Price `instrument` as an unrounded `f64` through this dispatch path.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to value.
    /// * `market` - Market context supplying curves, surfaces and scalars.
    /// * `as_of` - Valuation date.
    #[doc(hidden)]
    pub fn price_raw(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        match self {
            Self::Registered { model, registry } => registry
                .price_raw(instrument, *model, market, as_of)
                .map_err(Into::into),
            Self::RegistryDefault { registry } => registry
                .price_raw(instrument, instrument.default_model(), market, as_of)
                .map_err(Into::into),
            Self::FamilyDefault => {
                let registry = instrument.family().shared_pricers();
                registry
                    .price_raw(instrument, instrument.default_model(), market, as_of)
                    .map_err(Into::into)
            }
        }
    }

    /// Return per-group held-out PV observations through this dispatch path
    /// when the registered pricer supports paired stochastic diagnostics.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to value.
    /// * `market` - Market context supplying curves, surfaces and scalars.
    /// * `as_of` - Valuation date.
    #[doc(hidden)]
    pub fn price_group_observations(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Option<Vec<f64>>> {
        match self {
            Self::Registered { model, registry } => registry
                .price_group_observations(instrument, *model, market, as_of)
                .map_err(Into::into),
            Self::RegistryDefault { registry } => registry
                .price_group_observations(instrument, instrument.default_model(), market, as_of)
                .map_err(Into::into),
            Self::FamilyDefault => {
                let registry = instrument.family().shared_pricers();
                registry
                    .price_group_observations(instrument, instrument.default_model(), market, as_of)
                    .map_err(Into::into)
            }
        }
    }
}

impl PricerRegistry {
    /// Create a new empty pricer registry.
    ///
    /// For pre-configured registries with all standard pricers, use the
    /// umbrella crate's `finstack_quant_valuations::pricer::STANDARD.pricers()`.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set_allow_overwrite(&mut self, allow: bool) {
        self.allow_overwrite = allow;
    }

    /// Register a pricer under its authoritative key.
    ///
    /// Returns [`PricingError::DuplicateRegistration`] without mutating the
    /// registry when the key already exists. Use [`Self::replace`] for an
    /// intentional overwrite.
    ///
    /// # Arguments
    ///
    /// * `pricer` - Implementation whose [`Pricer::key`] selects the instrument/model pair.
    pub fn register(
        &mut self,
        pricer: impl Pricer + 'static,
    ) -> std::result::Result<(), PricingError> {
        let key = pricer.key();
        if self.pricers.contains_key(&key) {
            if !self.allow_overwrite {
                return Err(PricingError::DuplicateRegistration { key });
            }
            tracing::error!(
                instrument = %key.instrument,
                model = %key.model,
                "duplicate built-in pricer registration overwritten"
            );
        }
        Arc::make_mut(&mut self.pricers).insert(key, Arc::new(pricer));
        Ok(())
    }

    /// Deliberately replace a pricer for test setup or controlled monkey-patching.
    ///
    /// # Arguments
    ///
    /// * `pricer` - Replacement implementation stored under its authoritative key.
    pub fn replace(&mut self, pricer: impl Pricer + 'static) {
        let key = pricer.key();
        Arc::make_mut(&mut self.pricers).insert(key, Arc::new(pricer));
    }

    /// Look up a pricer for a specific (instrument type, model) combination.
    ///
    /// The returned low-level pricer does not validate instruments, resolve the
    /// effective valuation date, or apply scenario overrides itself.
    /// Canonical pricing should use [`Self::price_with_metrics`].
    pub fn get_pricer(&self, key: PricerKey) -> Option<&dyn Pricer> {
        self.pricers.get(&key).map(|p| p.as_ref())
    }

    fn validate_instrument(
        instrument: &dyn Instrument,
        model: ModelKey,
    ) -> std::result::Result<ValidatedPricingLifecycle<&dyn Instrument>, PricingError> {
        ValidatedPricingLifecycle::new(instrument).map_err(|error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(instrument).model(model),
            )
        })
    }

    fn pricer(&self, key: PricerKey) -> std::result::Result<&dyn Pricer, PricingError> {
        self.get_pricer(key)
            .ok_or_else(|| PricingError::UnknownPricer {
                key,
                available_models: self.available_models_for_instrument(key.instrument),
            })
    }

    /// Return every [`ModelKey`] registered for the given instrument type.
    ///
    /// Used by error paths to suggest fallback models when a requested
    /// `(instrument, model)` pair has no pricer. Order is deterministic
    /// because the registry stores pricers in a [`std::collections::BTreeMap`].
    pub fn available_models_for_instrument(&self, instrument: InstrumentType) -> Vec<ModelKey> {
        self.pricers
            .keys()
            .filter(|k| k.instrument == instrument)
            .map(|k| k.model)
            .collect()
    }

    /// Return every distinct [`ModelKey`] that has at least one registered
    /// pricer, in ascending `ModelKey` order.
    ///
    /// This is registry-derived, not enum-derived: a [`ModelKey`] variant with
    /// no registered pricer is deliberately omitted, so the result describes
    /// real dispatch coverage rather than the full model vocabulary that
    /// `ModelKey::iter()` would advertise.
    ///
    /// # Returns
    ///
    /// Deduplicated model keys sorted ascending, which makes the order
    /// deterministic independently of the backing [`BTreeMap`]'s
    /// instrument-major key ordering.
    pub fn all_models(&self) -> Vec<ModelKey> {
        let mut models: Vec<ModelKey> = self.pricers.keys().map(|key| key.model).collect();
        models.sort_unstable();
        models.dedup();
        models
    }

    /// Return every registered [`ModelKey`] grouped by [`InstrumentType`].
    ///
    /// Like [`Self::all_models`] this is registry-derived: only instrument
    /// types that actually have a registered pricer appear as keys, and each
    /// entry lists only the models that can price that instrument. Both the
    /// outer map and each model list are in ascending key order, so the
    /// grouping is deterministic across runs.
    ///
    /// # Returns
    ///
    /// A [`BTreeMap`] from instrument type to its deduplicated, ascending
    /// model keys.
    pub fn all_models_grouped(&self) -> BTreeMap<InstrumentType, Vec<ModelKey>> {
        let mut grouped: BTreeMap<InstrumentType, Vec<ModelKey>> = BTreeMap::new();
        for key in self.pricers.keys() {
            grouped.entry(key.instrument).or_default().push(key.model);
        }
        for models in grouped.values_mut() {
            models.sort_unstable();
            models.dedup();
        }
        grouped
    }

    /// Price an instrument and compute requested metrics through the registered pricer.
    ///
    /// This is the single registry-level pricing entry point. Pass an empty
    /// `metrics` slice to obtain PV only; the model's own measures are always
    /// returned under `ValuationResult::get_measures` either way.
    /// Enrichment is atomic. With [`crate::instruments::PricingOptions::retain_base_on_metric_failure`],
    /// the admitted mark and model measures survive an isolated metric failure,
    /// and [`crate::results::ValuationResult::metric_failure`] identifies the failed batch.
    ///
    /// Scenario price overrides attached to the instrument are always applied
    /// to the returned `value`, matching [`crate::instruments::Instrument::value`].
    ///
    /// For non-discounting models, spread/yield metrics (z-spread, YTM, ASW,
    /// etc.) are computed on the instrument's `metrics_equivalent()` — a version
    /// with normalized cashflows (e.g., PIK coupon type converted to Cash) so
    /// that spreads are on a cash-equivalent basis. Risk metrics (duration,
    /// DV01, convexity, CS01) use the original instrument's actual cashflows.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to price (as trait object)
    /// * `model` - Pricing model to use
    /// * `market` - Market data context with curves and surfaces
    /// * `as_of` - Valuation date that anchors discounting, accruals, and metric bumps
    /// * `metrics` - Standard metrics to compute (e.g., `MetricId::Ytm`,
    ///   `MetricId::ZSpread`). Pass `&[]` for PV only.
    /// * `options` - Configuration, market history and optional diagnostic capture
    ///   for the selected base model. Repricing for metrics is excluded.
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - No pricer is registered for this (instrument, model) combination
    /// - The pricing calculation fails
    /// - Required market data is missing
    /// - Metric computation fails under the default strict policy
    pub fn price_with_metrics(
        &self,
        instrument: &dyn Instrument,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[crate::metrics::MetricId],
        options: crate::instruments::PricingOptions,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        let lifecycle = Self::validate_instrument(instrument, model)?;
        self.price_validated_with_metrics(lifecycle, model, market, as_of, metrics, options)
    }

    pub(crate) fn price_with_metrics_arc(
        self: &Arc<Self>,
        instrument: &dyn Instrument,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[crate::metrics::MetricId],
        options: crate::instruments::PricingOptions,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        let lifecycle = Self::validate_instrument(instrument, model)?;
        self.price_validated_with_request(
            lifecycle,
            model,
            market,
            as_of,
            metrics,
            PricingRequest {
                options,
                prices: &mut LegPrices::default(),
                shared_market: &mut None,
                registry_arc: Some(Arc::clone(self)),
            },
        )
    }

    /// Price a prepared instrument and calculate its requested metrics.
    ///
    /// # Arguments
    /// * `lifecycle` - Instrument validated during preparation, borrowed for this request.
    /// * `model` - Registered model selected for the base valuation and repricing.
    /// * `market` - Market context providing model and metric inputs.
    /// * `as_of` - Requested valuation date before instrument-specific date resolution.
    /// * `metrics` - Standard metric identifiers to calculate. Use an empty slice for model measures only.
    /// * `options` - Optional config, registries, historical market data and
    ///   request-local capture of this model's base valuation.
    ///
    /// # Errors
    /// Errors during base pricing or validation always propagate. Isolated
    /// metric failures follow the same policy as [`Self::price_with_metrics`].
    #[doc(hidden)]
    #[tracing::instrument(
        name = "price_with_metrics",
        skip(self, lifecycle, market, metrics, options),
        fields(instrument_id = %lifecycle.instrument().id(), model = %model, num_metrics = metrics.len())
    )]
    pub fn price_validated_with_metrics(
        &self,
        lifecycle: ValidatedPricingLifecycle<&dyn Instrument>,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[crate::metrics::MetricId],
        options: crate::instruments::PricingOptions,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        self.price_validated_with_request(
            lifecycle,
            model,
            market,
            as_of,
            metrics,
            PricingRequest {
                options,
                prices: &mut LegPrices::default(),
                shared_market: &mut None,
                registry_arc: None,
            },
        )
    }

    fn price_validated_with_request(
        &self,
        lifecycle: ValidatedPricingLifecycle<&dyn Instrument>,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[crate::metrics::MetricId],
        mut request: PricingRequest<'_>,
    ) -> std::result::Result<crate::results::ValuationResult, PricingError> {
        let capture = request.options.capture.take();
        let price_base =
            || self.prepare_enrichment(&lifecycle, model, market, as_of, metrics, request);
        // Only the requesting valuation checks completeness. Composite legs
        // collect independently and publish completed observations to it.
        let prepared = if let Some(request) = capture {
            let (mut base, retained) =
                with_capture(Some(&request), price_base).map_err(|error| {
                    error.with_fallback_context(
                        PricingErrorContext::from_instrument(lifecycle.instrument()).model(model),
                    )
                })?;
            base.base_result.capture = retained;
            base
        } else {
            price_base()?
        };
        // A composite may be collecting its children's base model data.
        // Never include the child metric batch in that capture.
        without_capture(|| enrich(prepared, metrics))
    }

    /// Return individually priced metrics in input order, sharing the base valuation.
    ///
    /// A failed metric does not affect another metric's result. Model-owned
    /// seeds and measures come from the one base valuation, and each metric
    /// gets its own enrichment context for dependency resolution and repricing.
    ///
    /// # Arguments
    ///
    /// * `lifecycle` - Instrument validated during preparation, borrowed for this request.
    /// * `model` - Registered model used to price the instrument and compute metrics.
    /// * `market` - Market context supplying discount curves, quotes and other model inputs.
    /// * `as_of` - Requested valuation date, resolved through the instrument lifecycle.
    /// * `metrics` - Metric identifiers to return in their native units, including duplicate requests.
    /// * `options` - Per-request config, registry overrides, and optional historical market snapshots.
    ///
    /// # Errors
    ///
    /// Returns an error in the affected row for each invalid ID, pricing failure,
    /// or metric failure. A common base pricing failure applies to every valid ID.
    /// A capture request fails every row because this API returns only scalars.
    pub fn price_metric_values(
        &self,
        lifecycle: ValidatedPricingLifecycle<&dyn Instrument>,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[String],
        options: crate::instruments::PricingOptions,
    ) -> Vec<finstack_quant_core::Result<Option<f64>>> {
        if options.capture.is_some() {
            return metrics
                .iter()
                .map(|_| {
                    Err(finstack_quant_core::Error::Validation(
                        "price_metric_values cannot return capture data, use price_with_metrics"
                            .into(),
                    ))
                })
                .collect();
        }
        let resolved: Vec<_> = metrics
            .iter()
            .map(|name| match &options.metric_registry {
                Some(registry) => registry.resolve_metric_id(name),
                None => crate::metrics::MetricId::parse_strict(name),
            })
            .collect();
        let menu: Vec<_> = resolved
            .iter()
            .filter_map(|id| id.as_ref().ok().cloned())
            .collect();
        // This API already returns one error per failed metric. It must never
        // turn a retained base into a successful row with a missing value.
        let mut options = options;
        options.retain_base_on_metric_failure = false;
        let mut prepared = None;
        without_capture(|| {
            resolved
                .into_iter()
                .zip(metrics)
                .map(|(metric, name)| {
                    let metric = metric?;
                    // A composite publishes one complete additive menu. Isolated
                    // queries must never inherit another metric's failed batch.
                    if lifecycle.instrument().key() == InstrumentType::Composite {
                        let menu = std::slice::from_ref(&metric);
                        let request = self.prepare_enrichment(
                            &lifecycle,
                            model,
                            market,
                            as_of,
                            menu,
                            PricingRequest {
                                options: options.clone(),
                                prices: &mut LegPrices::default(),
                                shared_market: &mut None,
                                registry_arc: None,
                            },
                        )?;
                        return enrich(request, menu)
                            .map(|r| r.get_metric(name))
                            .map_err(Into::into);
                    }
                    let request = prepared.get_or_insert_with(|| {
                        self.prepare_enrichment(
                            &lifecycle,
                            model,
                            market,
                            as_of,
                            &menu,
                            PricingRequest {
                                options: options.clone(),
                                prices: &mut LegPrices::default(),
                                shared_market: &mut None,
                                registry_arc: None,
                            },
                        )
                    });
                    enrich(request.clone()?, std::slice::from_ref(&metric))
                        .map(|result| result.get_metric(name))
                        .map_err(Into::into)
                })
                .collect()
        })
    }

    fn prepare_enrichment<'a>(
        &self,
        lifecycle: &ValidatedPricingLifecycle<&'a dyn Instrument>,
        model: ModelKey,
        market: &'a MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metrics: &[crate::metrics::MetricId],
        request: PricingRequest<'_>,
    ) -> std::result::Result<EnrichmentRequest<'a>, PricingError> {
        let instrument = lifecycle.instrument();
        let crate::instruments::PricingOptions {
            instrument_owner,
            config: cfg,
            market_history,
            metric_registry,
            recalibration_provider,
            explain,
            retain_base_on_metric_failure,
            ..
        } = request.options;
        let requested_as_of = as_of;

        // --- Base PV through the registered pricer ---
        tracing::debug!(
            instrument_id = %instrument.id(),
            instrument_type = %instrument.key(),
            model_key = %model,
            %as_of,
            num_metrics = metrics.len(),
            "dispatching registered pricer"
        );
        let pricer = self.pricer(PricerKey::new(instrument.key(), model))?;
        let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
        let effective_as_of = lifecycle
            .effective_as_of(market, as_of)
            .map_err(|error| PricingError::from_core(error, err_ctx()))?;
        let model_price = || {
            if metrics.is_empty() {
                pricer.price_dyn(instrument, market, effective_as_of)
            } else {
                pricer.price_for_metrics_dyn(instrument, market, effective_as_of, metrics)
            }
            .map_err(|error| error.with_fallback_context(err_ctx()))
        };
        let registry_arc = request
            .registry_arc
            .unwrap_or_else(|| Arc::new(self.clone()));
        let mut priced_dependencies = None;
        let mut base_result = if instrument.key() == InstrumentType::Composite {
            let mut pricing = CompositePricing {
                market,
                as_of: effective_as_of,
                options: PricingOptions {
                    config: cfg.clone(),
                    market_history: market_history.clone(),
                    registry: Some(Arc::clone(&registry_arc)),
                    metric_registry: metric_registry.clone(),
                    recalibration_provider: recalibration_provider.clone(),
                    retain_base_on_metric_failure,
                    ..Default::default()
                },
                registry: self,
                registry_arc: Arc::clone(&registry_arc),
                shared_market: request.shared_market,
                prices: request.prices,
                last_pricer: None,
                metric_context: None,
            };
            let custom = if pricer.prices_composite_legs() {
                None
            } else {
                Some(model_price()?)
            };
            match instrument
                .composite_valuation(&mut pricing, metrics)
                .map_err(|error| PricingError::from_core(error, err_ctx()))?
            {
                Some((mut legs, dependencies)) => {
                    priced_dependencies = Some(dependencies);
                    if let Some(mut priced) = custom {
                        priced
                            .attach_metric_measures(legs.take_measures())
                            .map_err(|error| PricingError::from_core(error, err_ctx()))?;
                        priced.details = legs.details;
                        priced.metric_failure = legs.metric_failure;
                        priced
                    } else {
                        legs
                    }
                }
                None => match custom {
                    Some(priced) => priced,
                    None => model_price()?,
                },
            }
        } else {
            model_price()?
        };
        let deps = match priced_dependencies {
            Some(deps) => deps,
            None => instrument
                .market_dependencies()
                .map_err(|error| PricingError::from_core(error, err_ctx()))?,
        };
        finalize_base_result(
            &mut base_result,
            lifecycle,
            BaseResultContext {
                model,
                market,
                requested_as_of,
                effective_as_of,
                cfg: cfg.as_deref(),
                with_metrics: !metrics.is_empty(),
                deps,
            },
        )?;
        if explain.enabled && base_result.explanation.is_none() {
            base_result.explanation = Some(without_capture(|| {
                crate::instruments::cashflow_export::pricing_trace(
                    instrument,
                    market,
                    model,
                    &base_result,
                    explain,
                )
            })?);
        }

        let shared_market = if !metrics.is_empty()
            && !matches!(
                base_result.details,
                Some(crate::results::ValuationDetails::Composite(_))
            ) {
            Some(Arc::clone(
                request
                    .shared_market
                    .get_or_insert_with(|| Arc::new(market.clone())),
            ))
        } else {
            None
        };

        Ok(EnrichmentRequest {
            instrument,
            instrument_owner,
            model,
            market,
            as_of: effective_as_of,
            cfg,
            market_history,
            metric_registry,
            recalibration_provider,
            pricer_registry: registry_arc,
            retain_base_on_metric_failure,
            shared_market,
            base_result,
        })
    }

    /// Price an instrument as an unrounded scalar for internal risk repricing.
    #[doc(hidden)]
    pub fn price_raw(
        &self,
        instrument: &dyn Instrument,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<f64, PricingError> {
        let lifecycle = Self::validate_instrument(instrument, model)?;
        let pricer = self.pricer(PricerKey::new(instrument.key(), model))?;
        let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
        let effective_as_of = lifecycle
            .effective_as_of(market, as_of)
            .map_err(|error| PricingError::from_core(error, err_ctx()))?;
        let base_value =
            without_capture(|| pricer.price_raw_dyn(instrument, market, effective_as_of))
                .map_err(|error| error.with_fallback_context(err_ctx()))?;
        lifecycle
            .apply_raw_value(base_value)
            .map_err(|error| PricingError::from_core(error, err_ctx()))
    }

    /// Price an instrument as an unrounded scalar together with its native currency
    /// in a single registry-dispatched call.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to validate and price.
    /// * `model` - Selected registered model key.
    /// * `market` - Immutable market snapshot.
    /// * `as_of` - Requested valuation date before lifecycle resolution.
    #[doc(hidden)]
    pub fn price_raw_with_currency(
        &self,
        instrument: &dyn Instrument,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let lifecycle = Self::validate_instrument(instrument, model)?;
        let pricer = self.pricer(PricerKey::new(instrument.key(), model))?;
        let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
        let effective_as_of = lifecycle
            .effective_as_of(market, as_of)
            .map_err(|error| PricingError::from_core(error, err_ctx()))?;
        let (base_value, currency) = without_capture(|| {
            pricer.price_raw_with_currency_dyn(instrument, market, effective_as_of)
        })
        .map_err(|error| error.with_fallback_context(err_ctx()))?;
        let adjusted = lifecycle
            .apply_raw_value(base_value)
            .map_err(|error| PricingError::from_core(error, err_ctx()))?;
        Ok((adjusted, currency))
    }

    /// Return per-group held-out PV observations from the registered pricer,
    /// applying lifecycle validation, effective-date resolution, and any
    /// scenario price multiplier to each observation.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to validate and price.
    /// * `model` - Selected registered model key.
    /// * `market` - Immutable market snapshot.
    /// * `as_of` - Requested valuation date before lifecycle resolution.
    #[doc(hidden)]
    pub fn price_group_observations(
        &self,
        instrument: &dyn Instrument,
        model: ModelKey,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<Option<Vec<f64>>, PricingError> {
        let lifecycle = Self::validate_instrument(instrument, model)?;
        let pricer = self.pricer(PricerKey::new(instrument.key(), model))?;
        let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
        let effective_as_of = lifecycle
            .effective_as_of(market, as_of)
            .map_err(|error| PricingError::from_core(error, err_ctx()))?;
        let observations = without_capture(|| {
            pricer.price_group_observations_dyn(instrument, market, effective_as_of)
        })
        .map_err(|error| error.with_fallback_context(err_ctx()))?;
        observations
            .map(|values| {
                values
                    .into_iter()
                    .map(|value| {
                        lifecycle
                            .apply_raw_value(value)
                            .map_err(|error| PricingError::from_core(error, err_ctx()))
                    })
                    .collect()
            })
            .transpose()
    }
}

struct BaseResultContext<'a> {
    model: ModelKey,
    market: &'a MarketContext,
    requested_as_of: finstack_quant_core::dates::Date,
    effective_as_of: finstack_quant_core::dates::Date,
    cfg: Option<&'a FinstackConfig>,
    with_metrics: bool,
    deps: crate::instruments::MarketDependencies,
}

/// Finalize a model-produced base result at the valuation boundary.
///
/// The lifecycle owns date resolution and scenario price adjustments; request choices are stamped once from the effective request config and
/// declared market dependencies.
fn finalize_base_result(
    base_result: &mut ValuationResult,
    lifecycle: &ValidatedPricingLifecycle<&dyn Instrument>,
    ctx: BaseResultContext<'_>,
) -> std::result::Result<(), PricingError> {
    let instrument = lifecycle.instrument();
    let model = ctx.model;
    let err_ctx = || PricingErrorContext::from_instrument(instrument).model(model);
    base_result.as_of = ctx.effective_as_of;
    let default_cfg;
    let effective_cfg = match ctx.cfg {
        Some(c) => c,
        None => {
            default_cfg = crate::metrics::MetricContext::default_config();
            default_cfg.as_ref()
        }
    };
    // Neither request configuration nor dependent curves establish which
    // IO or FX policies the pricer applied. Preserve its own execution facts.
    let unshocked_value = base_result.value;
    base_result.value = lifecycle
        .apply_value(unshocked_value)
        .map_err(|error| PricingError::from_core(error, err_ctx()))?;
    base_result.provenance = Some(
        valuation_provenance(instrument, ctx, effective_cfg, unshocked_value)
            .map_err(|error| PricingError::from_core(error, err_ctx()))?,
    );
    Ok(())
}

/// Record how a result was produced: model, requested date, effective-date rule,
/// declared market dependencies, resolved active bindings, scenario adjustment
/// and (for metric requests) bump sizes.
fn valuation_provenance(
    instrument: &dyn Instrument,
    ctx: BaseResultContext<'_>,
    cfg: &FinstackConfig,
    unshocked_value: finstack_quant_core::money::Money,
) -> finstack_quant_core::Result<crate::results::ValuationProvenance> {
    let sensitivity_bumps = if ctx.with_metrics {
        Some(
            crate::metrics::sensitivities::bump_config::resolve_sensitivity_bumps(
                cfg,
                instrument.get_metric_pricing_overrides(),
            )?,
        )
    } else {
        None
    };
    let active_bindings = resolve_active_bindings(instrument, ctx.market, &ctx.deps);
    Ok(crate::results::ValuationProvenance {
        model: ctx.model,
        requested_as_of: ctx.requested_as_of,
        effective_as_of_rule: Some(instrument.pricing_as_of_rule().to_string()),
        market_dependencies: ctx.deps,
        active_bindings,
        scenario_price_shock_decimal: instrument
            .get_scenario_pricing_overrides()
            .and_then(|overrides| overrides.scenario_price_shock_decimal),
        unshocked_value: Some(unshocked_value),
        sensitivity_bumps,
    })
}

/// Capture active market bindings present in `market` (and any instrument-level
/// overrides that bypass market sources), distinct from static
/// [`MarketDependencies`] declarations.
fn resolve_active_bindings(
    instrument: &dyn Instrument,
    market: &MarketContext,
    deps: &crate::instruments::MarketDependencies,
) -> Vec<crate::results::ActiveMarketBinding> {
    use crate::results::{ActiveBindingNamespace, ActiveMarketBinding};
    use finstack_quant_core::market_data::scalars::MarketScalarKind;

    let mut bindings = Vec::new();
    let mut push = |namespace: ActiveBindingNamespace,
                    id: String,
                    role: &'static str,
                    basis: Option<String>| {
        let binding = ActiveMarketBinding {
            namespace,
            id,
            role: role.to_string(),
            basis,
        };
        if !bindings.contains(&binding) {
            bindings.push(binding);
        }
    };

    for id in &deps.curves.discount_curves {
        if let Ok(curve) = market.get_discount(id.as_str()) {
            push(
                ActiveBindingNamespace::DiscountCurve,
                id.to_string(),
                "discount",
                Some(curve.day_count().to_string()),
            );
        }
    }
    for id in &deps.curves.forward_curves {
        if let Ok(curve) = market.get_forward(id.as_str()) {
            push(
                ActiveBindingNamespace::ForwardCurve,
                id.to_string(),
                "forward",
                Some(curve.day_count().to_string()),
            );
        } else if let Ok(curve) = market.get_price_curve(id.as_str()) {
            push(
                ActiveBindingNamespace::PriceCurve,
                id.to_string(),
                "forward",
                Some(curve.day_count().to_string()),
            );
        } else if let Ok(curve) = market.get_discount(id.as_str()) {
            push(
                ActiveBindingNamespace::DiscountCurve,
                id.to_string(),
                "forward",
                Some(curve.day_count().to_string()),
            );
        }
    }
    for id in &deps.curves.credit_curves {
        if let Ok(curve) = market.get_hazard(id.as_str()) {
            push(
                ActiveBindingNamespace::HazardCurve,
                id.to_string(),
                "credit",
                Some(curve.day_count().to_string()),
            );
        }
    }
    for id in &deps.curves.inflation_curves {
        if let Ok(curve) = market.get_inflation_curve(id.as_str()) {
            push(
                ActiveBindingNamespace::InflationCurve,
                id.to_string(),
                "inflation",
                Some(curve.day_count().to_string()),
            );
        }
        if market.get_inflation_index(id.as_str()).is_ok() {
            push(
                ActiveBindingNamespace::InflationIndex,
                id.to_string(),
                "inflation",
                None,
            );
        }
    }
    for id in &deps.credit_index_ids {
        if market.get_credit_index(id.as_str()).is_ok() {
            push(
                ActiveBindingNamespace::CreditIndex,
                id.to_string(),
                "credit_index",
                None,
            );
        }
    }
    let has_scalar_vol_override = instrument
        .get_instrument_pricing_overrides()
        .and_then(|o| o.market_quotes.implied_volatility)
        .is_some();
    if has_scalar_vol_override {
        push(
            ActiveBindingNamespace::InstrumentOverride,
            "implied_volatility".to_string(),
            "volatility",
            Some("scalar_override".to_string()),
        );
    } else {
        for dep in &deps.volatility_dependencies {
            let id = dep.vol_surface_id.as_str();
            let basis = match (&dep.spot_id, dep.reference_strike) {
                (Some(spot), Some(k)) => Some(format!("spot={spot},strike={k}")),
                (Some(spot), None) => Some(format!("spot={spot}")),
                (None, Some(k)) => Some(format!("strike={k}")),
                (None, None) => None,
            };
            if market.get_surface(id).is_ok() {
                push(
                    ActiveBindingNamespace::VolSurface,
                    id.to_string(),
                    "volatility",
                    basis.clone(),
                );
            }
            if market.get_vol_cube(id).is_ok() {
                push(
                    ActiveBindingNamespace::VolCube,
                    id.to_string(),
                    "volatility",
                    basis.clone(),
                );
            }
            if market.get_fx_delta_vol_surface(id).is_ok() {
                push(
                    ActiveBindingNamespace::FxDeltaVolSurface,
                    id.to_string(),
                    "volatility",
                    basis,
                );
            }
        }
    }
    for id in &deps.market_scalar_ids {
        if let Ok(scalar) = market.get_price(id.as_str()) {
            let kind = match scalar.get_kind() {
                MarketScalarKind::Price(_) => "price",
                MarketScalarKind::EquityQuote { .. } => "equity_quote",
                MarketScalarKind::Unitless(_) => "unitless",
            };
            push(
                ActiveBindingNamespace::MarketScalar,
                id.clone(),
                "scalar",
                Some(kind.to_string()),
            );
        }
    }
    if market.fx().is_some() {
        for pair in &deps.fx_pairs {
            push(
                ActiveBindingNamespace::FxPair,
                format!("{}/{}", pair.base, pair.quote),
                "fx",
                None,
            );
        }
    }
    for id in &deps.series_ids {
        if market.get_series(id.as_str()).is_ok() {
            push(
                ActiveBindingNamespace::TimeSeries,
                id.clone(),
                "series",
                None,
            );
        }
    }
    bindings
}
