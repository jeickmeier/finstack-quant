//! Validated pricing lifecycle, scenario application, and metric context dispatch.

use crate::instruments::PricingOptions;
use crate::metrics::{MetricContext, MetricId};
use crate::pricer::PricingDispatch;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use indexmap::IndexMap;
use std::sync::Arc;

/// Validated pricing boundary shared by direct and registry-backed routes.
///
/// Construction performs the only mandatory invariant/override validation
/// step. Callers may then resolve the effective date, run their chosen model
/// kernel, and apply the instrument-owned scenario adjustment exactly once.
pub struct ValidatedPricingLifecycle<I> {
    instrument: I,
}

impl<'a, I> ValidatedPricingLifecycle<&'a I>
where
    I: crate::instruments::Instrument + ?Sized,
{
    /// Validate the complete instrument pricing boundary.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument whose invariants and pricing overrides are validated.
    pub fn new(instrument: &'a I) -> finstack_quant_core::Result<Self> {
        instrument.validate_for_pricing()?;
        Ok(Self { instrument })
    }

    /// The enclosing composite has already validated every child and its overrides.
    pub(crate) fn validated_child(instrument: &'a I) -> Self {
        Self { instrument }
    }

    /// Return the instrument carrying this validation.
    pub fn instrument(&self) -> &'a I {
        self.instrument
    }

    /// Resolve the instrument's effective valuation date after validation.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context used when an instrument anchors valuation to curve state.
    /// * `requested` - Caller-supplied valuation date before instrument-specific overrides.
    ///
    /// # Errors
    ///
    /// Propagates effective-date resolution errors from [`Instrument::resolve_pricing_as_of`].
    pub fn effective_as_of(
        &self,
        market: &MarketContext,
        requested: Date,
    ) -> finstack_quant_core::Result<Date> {
        self.instrument.resolve_pricing_as_of(market, requested)
    }

    /// Apply the instrument scenario to a model `Money` result exactly once.
    ///
    /// # Arguments
    ///
    /// * `base_value` - Unshocked model present value in instrument currency.
    pub fn apply_value(&self, base_value: Money) -> finstack_quant_core::Result<Money> {
        apply_scenario_value(self.instrument, base_value)
    }

    /// Apply the instrument scenario to a raw model result exactly once.
    ///
    /// # Arguments
    ///
    /// * `base_value` - Unshocked raw scalar model present value.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for non-finite inputs, shocks `< -1.0`,
    /// overflow, or nonzero values underflowing to zero.
    pub fn apply_raw_value(&self, base_value: f64) -> finstack_quant_core::Result<f64> {
        apply_scenario_raw_value(self.instrument, base_value)
    }
}

impl<I> ValidatedPricingLifecycle<Box<I>>
where
    I: crate::instruments::Instrument + ?Sized,
{
    /// Validate and retain an owned instrument for multiple pricing requests.
    ///
    /// # Arguments
    /// * `instrument` - Owned instrument whose invariants and overrides must be valid for pricing.
    pub fn from_box(instrument: Box<I>) -> finstack_quant_core::Result<Self> {
        ValidatedPricingLifecycle::new(instrument.as_ref())?;
        Ok(Self { instrument })
    }

    /// Borrow the instrument and its existing validation for one request.
    pub fn borrowed(&self) -> ValidatedPricingLifecycle<&I> {
        ValidatedPricingLifecycle {
            instrument: &self.instrument,
        }
    }

    /// Consume the lifecycle and release its instrument.
    pub fn into_boxed(self) -> Box<I> {
        self.instrument
    }
}

/// Apply an instrument's scenario price adjustment to a base present value.
///
/// Registry, direct-value, and metric assembly paths all route through this
/// helper so the adjustment remains an exactly-once lifecycle step.
///
/// # Arguments
///
/// * `instrument` - Instrument potentially carrying `ScenarioPricingOverrides`.
/// * `base_value` - Unshocked model present value to adjust.
#[inline]
pub fn apply_scenario_value<I>(
    instrument: &I,
    base_value: Money,
) -> finstack_quant_core::Result<Money>
where
    I: crate::instruments::Instrument + ?Sized,
{
    instrument
        .get_scenario_pricing_overrides()
        .map_or(Ok(base_value), |overrides| {
            overrides.apply_to_value(base_value)
        })
}

/// Apply an instrument's scenario price adjustment without currency rounding.
///
/// This is the raw-f64 counterpart to [`apply_scenario_value`]. Keeping the
/// multiplier outside `Money` preserves the precision expected by finite-
/// difference risk calculations.
///
/// # Arguments
///
/// * `instrument` - Instrument potentially carrying `ScenarioPricingOverrides`.
/// * `base_value` - Unshocked raw scalar present value to scale.
///
/// # Errors
///
/// Returns `Error::Validation` when `base_value` or the shock is non-finite,
/// when the shock is `< -1.0`, when scaling overflows, or when a nonzero
/// value underflows to zero.
#[inline]
pub fn apply_scenario_raw_value<I>(
    instrument: &I,
    base_value: f64,
) -> finstack_quant_core::Result<f64>
where
    I: crate::instruments::Instrument + ?Sized,
{
    if !base_value.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "scenario base value must be finite, got {base_value}"
        )));
    }
    let Some(shock) = instrument
        .get_scenario_pricing_overrides()
        .and_then(|overrides| overrides.scenario_price_shock_decimal)
    else {
        return Ok(base_value);
    };
    if !shock.is_finite() || shock < -1.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "scenario_price_shock_decimal must be finite and >= -1.0, got {shock}"
        )));
    }
    if shock == 0.0 {
        return Ok(base_value);
    }
    if shock.to_bits() == (-1.0_f64).to_bits() {
        return Ok(0.0);
    }
    let factor = 1.0 + shock;
    let scaled = base_value * factor;
    if !factor.is_finite() || !scaled.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "scenario price shock overflowed: base={base_value}, shock={shock}"
        )));
    }
    if base_value != 0.0 && scaled == 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "scenario price shock underflowed nonzero value to zero: base={base_value}, shock={shock}"
        )));
    }
    Ok(scaled)
}

/// Pricing options, dispatch and pricer-published measures handed from the
/// registry to [`compute_metrics_dyn`].
#[derive(Default)]
pub(crate) struct MetricBuildOptions {
    /// Config, market history and recalibration provider for the metric context.
    pub pricing: PricingOptions,
    /// Pricer dispatch metric calculators use when they reprice bumped markets.
    pub pricing_dispatch: PricingDispatch,
    /// Measures the model pricer already published for this valuation, taken
    /// verbatim from its `ValuationResult`. Standard identifiers among them
    /// seed the metric context; see [`compute_metrics_dyn`].
    pub pricer_measures: IndexMap<MetricId, f64>,
    /// State the model pricer attached to its `ValuationResult`; installed into
    /// the metric context before the instrument seeds it.
    pub pricer_seed: Option<Arc<dyn crate::metrics::MetricSeed>>,
}

/// Compute requested metric measures for an already-priced instrument.
///
/// The caller owns the `ValuationResult` envelope and passes the final,
/// scenario-adjusted base value. This helper only builds the metric context and
/// returns deterministic measures, preventing metric attachment from replacing
/// model details or metadata.
///
/// # Arguments
///
/// * `instrument` - The priced instrument, shared with the metric context.
/// * `curves` - Market data context the base value was priced against.
/// * `as_of` - Valuation date.
/// * `base_value` - Final scenario-adjusted base value (NPV).
/// * `metrics` - Metrics to compute. Every entry is forwarded to the metric
///   registry unfiltered, so each one either lands in the returned map or
///   aborts the call with an error; requested metrics are never silently
///   dropped. Callers that tolerate partial support across heterogeneous
///   instruments (composites) must narrow this list themselves.
/// * `options` - Pricing options (config, market history for historical
///   VaR/ES, recalibration provider), the pricer dispatch used for bumped
///   reprices, and the measures the model pricer already published.
///
/// # Errors
///
/// Returns `Error::UnknownMetric` when a requested identifier is not
/// registered, `Error::MetricNotApplicable` when it is registered but has no
/// calculator for this instrument type, and `Error::MetricCalculationFailed`
/// when a calculator runs and fails (for example on a missing market input).
pub(crate) fn compute_metrics_dyn(
    instrument: Arc<dyn crate::instruments::Instrument>,
    curves: Arc<MarketContext>,
    as_of: Date,
    base_value: Money,
    metrics: &[crate::metrics::MetricId],
    options: MetricBuildOptions,
) -> finstack_quant_core::Result<IndexMap<crate::metrics::MetricId, f64>> {
    let MetricBuildOptions {
        pricing,
        pricing_dispatch,
        pricer_measures,
        pricer_seed,
    } = options;
    let mut context = new_metric_context(
        Arc::clone(&instrument),
        curves,
        as_of,
        base_value,
        &pricing,
        pricing_dispatch,
    );

    compute_metrics_in_context(
        &mut context,
        instrument.as_ref(),
        pricing.metric_registry.as_deref(),
        metrics,
        pricer_measures,
        pricer_seed,
        None,
    )
}

pub(crate) fn new_metric_context(
    instrument: Arc<dyn crate::instruments::Instrument>,
    curves: Arc<MarketContext>,
    as_of: Date,
    base_value: Money,
    pricing: &PricingOptions,
    pricing_dispatch: PricingDispatch,
) -> MetricContext {
    let finstack_config = pricing
        .config
        .clone()
        .unwrap_or_else(MetricContext::default_config);
    let overrides = instrument.get_metric_pricing_overrides().cloned();
    let mut context = MetricContext::new(instrument, curves, as_of, base_value, finstack_config);
    if let Some(history) = pricing.market_history.clone() {
        context = context.with_market_history(history);
    }
    context.set_recalibration_provider(pricing.recalibration_provider.clone());
    context.set_pricer_dispatch(pricing_dispatch);
    context.set_metric_pricing_overrides(overrides);
    context
}

pub(crate) fn compute_metrics_in_context(
    context: &mut MetricContext,
    instrument: &dyn crate::instruments::Instrument,
    pricing_metric_registry: Option<&crate::metrics::MetricRegistry>,
    metrics: &[crate::metrics::MetricId],
    pricer_measures: IndexMap<crate::metrics::MetricId, f64>,
    pricer_seed: Option<Arc<dyn crate::metrics::MetricSeed>>,
    pre_resolved_pricer: Option<&dyn crate::pricer::Pricer>,
) -> finstack_quant_core::Result<IndexMap<crate::metrics::MetricId, f64>> {
    if let Some(seed) = pricer_seed {
        seed.seed(context);
    }
    let market_ref: Arc<MarketContext> = Arc::clone(&context.curves);
    instrument.seed_metric_context(context, market_ref.as_ref(), context.as_of);

    if !metrics.is_empty() {
        if let Some(pricer) = pre_resolved_pricer {
            pricer.seed_metric_context(context, metrics)?;
        } else {
            match context.clone_pricer_dispatch() {
                PricingDispatch::Registered { model, registry } => {
                    let key = crate::pricer::PricerKey::new(instrument.key(), model);
                    if let Some(pricer) = registry.get_pricer(key) {
                        pricer.seed_metric_context(context, metrics)?;
                    }
                }
                PricingDispatch::RegistryDefault { registry } => {
                    let key =
                        crate::pricer::PricerKey::new(instrument.key(), instrument.default_model());
                    if let Some(pricer) = registry.get_pricer(key) {
                        pricer.seed_metric_context(context, metrics)?;
                    }
                }
                PricingDispatch::FamilyDefault => {
                    let registry = instrument.family().shared_pricers();
                    let key =
                        crate::pricer::PricerKey::new(instrument.key(), instrument.default_model());
                    if let Some(pricer) = registry.get_pricer(key) {
                        pricer.seed_metric_context(context, metrics)?;
                    }
                }
            }
        }
    }

    let mut seeded_pricer_keys = finstack_quant_core::FxHashSet::default();
    for (metric_id, value) in pricer_measures {
        if !metric_id.is_custom() {
            seeded_pricer_keys.insert(metric_id.clone());
            context.insert_computed(metric_id, value)?;
        }
    }

    let registry = match pricing_metric_registry {
        Some(registry) => registry,
        None => instrument.family().metrics(),
    };
    let mut measures: IndexMap<MetricId, f64> = IndexMap::new();
    registry.compute_into(metrics, context, &mut measures)?;
    // Values already published by the base pricer remain on the result and are
    // reused directly rather than re-attached as a competing producer write.
    if !seeded_pricer_keys.is_empty() {
        measures.retain(|id, _| !seeded_pricer_keys.contains(id));
    }

    if !context.computed.is_empty() {
        let mut single_extra: Option<(crate::metrics::MetricId, f64)> = None;
        let mut extras: Vec<(crate::metrics::MetricId, f64)> = Vec::new();
        for (metric_id, value) in context.drain_computed() {
            if (metric_id.is_custom() || MetricId::SIDE_OUTPUT_METRICS.contains(&metric_id))
                && !measures.contains_key(&metric_id)
            {
                if let Some(first) = single_extra.take() {
                    extras.push(first);
                    extras.push((metric_id, value));
                } else if extras.is_empty() {
                    single_extra = Some((metric_id, value));
                } else {
                    extras.push((metric_id, value));
                }
            }
        }
        if let Some((metric_id, value)) = single_extra {
            crate::metrics::registry::validate_measure(&metric_id, value)?;
            measures.reserve(1);
            measures.insert(metric_id, value);
        } else if !extras.is_empty() {
            extras.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
            measures.reserve(extras.len());
            for (metric_id, value) in extras {
                crate::metrics::registry::validate_measure(&metric_id, value)?;
                measures.insert(metric_id, value);
            }
        }
    }

    Ok(measures)
}
