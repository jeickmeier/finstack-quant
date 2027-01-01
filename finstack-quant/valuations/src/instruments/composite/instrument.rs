//! Priceable composite instrument and its [`Instrument`] implementation.

use super::reporting::{
    CompositeRebalanceResult, CompositeTrade, aggregate_primitive_paths, visit_primitives,
    visit_primitives_leaves_first_while,
};
use super::spec::CompositeSpec;
use super::spec_support::{
    CompositeLegSpec, CompositeMarketObservation, CompositeState, RebalanceRule, WeightingMethod,
    convert_amount, validate_history,
};
use crate::instruments::MarketDependencies;
use crate::instruments::json_loader::InstrumentJson;
use crate::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MetricPricingOverrides, ScenarioPricingOverrides,
};
use crate::instruments::{BreakevenMode, FxPair, Instrument, PricingOptions};
use crate::metrics::{MetricAggregation, MetricBasis, MetricId, MetricRegistry, ShockBasis};
use crate::pricer::CompositePricing;
use crate::results::composite::{
    CompositeExposureReport, CompositeLegValuation, CompositeValuationDetails, PrimitiveExposure,
};
use crate::results::{MetricFailure, ValuationDetails, ValuationResult};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type ContributionResult = std::result::Result<(), (MetricId, Error)>;

#[derive(Default)]
struct CompositeRisk {
    bases: IndexMap<MetricId, MetricBasis>,
    theta_days: Option<f64>,
    carry_days: Option<f64>,
    degenerate_carry: Option<f64>,
    failure: Option<Box<MetricFailure>>,
}

// These measures depend on the joint distribution or on a ratio of totals.
// Repricing children for their separate tails or ratios would lose the hedge.
fn joint_metric(id: &MetricId) -> bool {
    *id == MetricId::HVar || *id == MetricId::ExpectedShortfall || *id == MetricId::Breakeven
}

fn requested_metric(menu: &[MetricId], id: &MetricId) -> bool {
    menu.iter().any(|requested| {
        requested == id
            || id
                .as_str()
                .strip_prefix(requested.as_str())
                .is_some_and(|suffix| suffix.starts_with("::"))
    })
}

impl CompositeRisk {
    fn admit_horizon(&mut self, id: &MetricId, horizon: Option<f64>, amount: f64) -> Result<()> {
        let is_carry = matches!(
            id.as_str(),
            "carry_total"
                | "coupon_income"
                | "pull_to_par"
                | "roll_down"
                | "funding_cost"
                | "carry_period_days"
        );
        let days = horizon
            .filter(|days| days.is_finite() && (*days > 0.0 || (*days == 0.0 && amount == 0.0)))
            .map(f64::abs)
            .ok_or_else(|| Error::Validation(format!("metric '{id}' requires a valid horizon")))?;
        let slot = if is_carry {
            &mut self.carry_days
        } else {
            &mut self.theta_days
        };
        if slot
            .replace(days)
            .is_some_and(|previous| previous.to_bits() != days.to_bits())
        {
            return Err(Error::Validation(format!(
                "incompatible aggregation bases for '{id}': different realized horizons"
            )));
        }
        Ok(())
    }

    fn admit(
        &mut self,
        id: &MetricId,
        basis: MetricBasis,
        horizon: Option<f64>,
        amount: f64,
    ) -> Result<()> {
        if basis.aggregation == MetricAggregation::ThetaPeriodMoney
            && matches!(
                id.as_str(),
                "theta"
                    | "theta_carry"
                    | "theta_roll_down"
                    | "carry_total"
                    | "coupon_income"
                    | "pull_to_par"
                    | "roll_down"
                    | "funding_cost"
            )
        {
            self.admit_horizon(id, horizon, amount)?;
        }
        let existing_mismatch = match self.bases.get(id) {
            Some(&previous) => previous != basis,
            None => {
                self.bases.insert(id.clone(), basis);
                false
            }
        };
        if existing_mismatch {
            return Err(Error::Validation(format!(
                "incompatible aggregation bases for '{id}'"
            )));
        }
        Ok(())
    }

    fn record_failure(
        &mut self,
        menu: &[MetricId],
        (key, error): (MetricId, Error),
        retain: bool,
    ) -> Result<()> {
        if !retain || menu.is_empty() {
            return Err(error);
        }
        self.failure.get_or_insert_with(|| {
            let id = menu
                .iter()
                .find(|id| requested_metric(std::slice::from_ref(*id), &key))
                .cloned()
                .or_else(|| {
                    menu.contains(&MetricId::Breakeven)
                        .then_some(MetricId::Breakeven)
                })
                .unwrap_or(key);
            Box::new(MetricFailure {
                withheld_metrics: menu
                    .iter()
                    .filter(|sibling| **sibling != id)
                    .cloned()
                    .collect(),
                metric_id: Some(id),
                cause: error.kind(),
                message: error.to_string(),
            })
        });
        Ok(())
    }
}

// A failed parent menu must not leak successful siblings through its report.
fn withhold_leg_risk(result: &mut ValuationResult, metrics: &[MetricId]) {
    result.retain_measures(|id| {
        !requested_metric(metrics, id)
            && *id != MetricId::ThetaPeriodDays
            && *id != MetricId::CarryPeriodDays
            && *id != MetricId::CarryDecompositionDegenerate
    });
    if let Some(ValuationDetails::Composite(details)) = &mut result.details {
        details.metric_bases.clear();
        for path in &mut details.exposures.paths {
            path.measures.clear();
        }
        for aggregate in &mut details.exposures.aggregates {
            aggregate.net_measures.clear();
            aggregate.gross_measures.clear();
        }
        for child in &mut details.leg_results {
            withhold_leg_risk(&mut child.valuation, metrics);
        }
    }
}

/// Narrow a composite's requested metric list to the subset one leg supports.
///
/// Pricing a single instrument rejects any requested metric that has no
/// calculator for that instrument type. A composite aggregates heterogeneous
/// legs and only requires that *some* primitive support each requested metric,
/// so it selects the per-leg subset explicitly here rather than relying on the
/// single-instrument path to drop the rest. Metrics unsupported by every
/// primitive are still rejected, by the caller's own coverage check.
///
/// # Arguments
///
/// * `instrument` - Composite leg whose [`Instrument::applicable_metrics`]
///   decides the subset (a nested composite answers for its own legs).
/// * `metrics` - Metric identifiers requested for the composite as a whole, in
///   caller order; the returned subset preserves that order.
/// * `options` - Pricing options whose `metric_registry`, when present, decides
///   applicability; otherwise the leg's own family registry is used.
fn metrics_supported_by_leg<'a>(
    instrument: &dyn Instrument,
    metrics: &'a [MetricId],
    options: &PricingOptions,
) -> std::borrow::Cow<'a, [MetricId]> {
    let registry = match options.metric_registry.as_deref() {
        Some(registry) => registry,
        None => instrument.family().metrics(),
    };
    if metrics.len() == 1 {
        let key = instrument.key();
        if key == crate::pricer::InstrumentType::Composite
            && let Some(composite) = instrument.as_any().downcast_ref::<CompositeInstrument>()
        {
            return if composite.supports_single_metric(&metrics[0], registry) {
                std::borrow::Cow::Borrowed(metrics)
            } else {
                std::borrow::Cow::Borrowed(&[])
            };
        }
        if !matches!(
            key,
            crate::pricer::InstrumentType::Bond
                | crate::pricer::InstrumentType::BondFuture
                | crate::pricer::InstrumentType::Composite
        ) {
            return if registry.is_applicable(&metrics[0], key) {
                std::borrow::Cow::Borrowed(metrics)
            } else {
                std::borrow::Cow::Borrowed(&[])
            };
        }
    }
    std::borrow::Cow::Owned(instrument.applicable_metrics(metrics, registry))
}

/// Priceable composite instrument containing an unresolved policy and resolved state.
///
/// Valuation and risk use the current `spec` and `state` exactly as stored.
/// Call [`Self::rebalance`] to obtain a distinct instrument with newly resolved
/// quantities. Direct field edits must preserve the specification/state invariants.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations::instruments::Instrument;
/// use finstack_quant_valuations::instruments::composite::CompositeInstrument;
///
/// let composite = CompositeInstrument::example()?;
/// assert_eq!(composite.id(), "COMPOSITE-EXAMPLE");
/// assert_eq!(composite.state.resolved_legs.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeInstrument {
    /// Economic definition and future rebalance policy.
    pub spec: CompositeSpec,
    /// Frozen quantities used for every valuation until explicit rebalance.
    pub state: CompositeState,
    /// Instrument-owned pricing inputs.
    ///
    /// A composite has no pricing model of its own, so this must stay empty;
    /// set quotes and model inputs on each leg instead.
    #[serde(default, skip_serializing_if = "InstrumentPricingOverrides::is_empty")]
    pub instrument_pricing_overrides: InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    ///
    /// Also applied to every leg as defaults; a leg's own setting wins.
    #[serde(default, skip_serializing_if = "MetricPricingOverrides::is_empty")]
    pub metric_pricing_overrides: MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    ///
    /// Applied to the composite value after leg aggregation.
    #[serde(default, skip_serializing_if = "ScenarioPricingOverrides::is_empty")]
    pub scenario_pricing_overrides: ScenarioPricingOverrides,
}

fn add_fx01_pair(spec: &CompositeSpec, dependencies: &mut MarketDependencies) {
    if let Some(pair) = spec.fx01_pair {
        dependencies.add_fx_pair(pair.base, pair.quote);
    }
}

fn primitive_admits_metric(
    primitive: &InstrumentJson,
    defaults: &MetricPricingOverrides,
    id: &MetricId,
    registry: &MetricRegistry,
) -> bool {
    let has_additive_basis = |instrument: &dyn Instrument, metric: &MetricId| {
        registry
            .metric_basis(metric, instrument)
            .is_some_and(|basis| basis.aggregation != MetricAggregation::PositionOnly)
    };
    if let InstrumentJson::Equity(eq) = primitive {
        return registry.is_applicable(id, crate::pricer::InstrumentType::Equity)
            && has_additive_basis(eq, id);
    }
    let leg = primitive.as_dyn_instrument();
    let defaulted = instrument_with_metric_defaults(leg, defaults);
    let leg = defaulted.as_deref().unwrap_or(leg);
    let key = leg.key();
    if !matches!(
        key,
        crate::pricer::InstrumentType::Bond
            | crate::pricer::InstrumentType::BondFuture
            | crate::pricer::InstrumentType::Composite
    ) {
        registry.is_applicable(id, key) && has_additive_basis(leg, id)
    } else {
        leg.applicable_metrics(std::slice::from_ref(id), registry)
            .into_iter()
            .any(|candidate| candidate == *id && has_additive_basis(leg, &candidate))
    }
}

impl CompositeInstrument {
    fn supports_single_metric(&self, id: &MetricId, registry: &MetricRegistry) -> bool {
        if *id == MetricId::ThetaPeriodDays || *id == MetricId::CarryPeriodDays || joint_metric(id)
        {
            return registry.is_applicable(id, self.key());
        }
        let mut supported = false;
        let _ = visit_primitives_leaves_first_while(
            self,
            0,
            &MetricPricingOverrides::default(),
            &mut |primitive, defaults| {
                if primitive_admits_metric(primitive, defaults, id, registry) {
                    supported = true;
                    return Ok(false);
                }
                Ok(true)
            },
        );
        supported
    }

    /// Return a canonical fixed-quantity long/short equity example.
    ///
    /// Long `COMPOSITE-LONG` at 100 and short `COMPOSITE-SHORT` at 90, each
    /// with quantity `±1`, effective `2025-01-01`, and USD 100 capital.
    ///
    /// # Errors
    ///
    /// Returns an error if the generated example fails validation.
    pub fn example() -> Result<Self> {
        let long = crate::instruments::equity::spot::Equity::new(
            "COMPOSITE-LONG",
            "LONG",
            Currency::USD,
            "USD",
        )
        .with_quantity(1.0)
        .with_quoted_spot(100.0);
        let short = crate::instruments::equity::spot::Equity::new(
            "COMPOSITE-SHORT",
            "SHORT",
            Currency::USD,
            "USD",
        )
        .with_quantity(1.0)
        .with_quoted_spot(90.0);
        let spec = CompositeSpec::new(
            "COMPOSITE-EXAMPLE",
            Currency::USD,
            Money::from((100_i64, Currency::USD)),
            vec![
                CompositeLegSpec::new("COMPOSITE-LONG", InstrumentJson::Equity(long), 1.0),
                CompositeLegSpec::new("COMPOSITE-SHORT", InstrumentJson::Equity(short), -1.0),
            ],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        );
        Ok(spec
            .initialize_fixed(time::macros::date!(2025 - 01 - 01))?
            .instrument)
    }

    pub(super) fn validate_local(&self) -> Result<()> {
        if !self.instrument_pricing_overrides.is_empty() {
            return Err(Error::Validation(format!(
                "composite '{}' instrument.spec.instrument_pricing_overrides must be empty; \
                 set quotes and model inputs on each leg's instrument_pricing_overrides",
                self.spec.id
            )));
        }
        self.validate_state()
    }

    pub(super) fn validate_state(&self) -> Result<()> {
        if self.state.resolved_legs.len() != self.spec.legs.len() {
            return Err(Error::Validation(format!(
                "composite '{}' state leg count does not match its specification",
                self.spec.id
            )));
        }
        for (spec, state) in self.spec.legs.iter().zip(&self.state.resolved_legs) {
            if spec.instrument_id != state.instrument_id {
                return Err(Error::Validation(format!(
                    "composite '{}' state leg order or identifier mismatch",
                    self.spec.id
                )));
            }
            if !state.quantity.is_finite() || state.quantity == 0.0 {
                return Err(Error::Validation(format!(
                    "composite state quantity for '{}' must be finite and non-zero",
                    state.instrument_id
                )));
            }
        }
        if self
            .state
            .weighting_inputs
            .values()
            .any(|value| !value.is_finite())
        {
            return Err(Error::Validation(
                "composite state weighting inputs must be finite".to_string(),
            ));
        }
        Ok(())
    }

    /// Explicitly resolve a new immutable state and primitive execution deltas.
    ///
    /// The receiver is not mutated. Trades are net primitive quantity deltas
    /// from this state to the newly resolved state.
    ///
    /// # Arguments
    ///
    /// * `market` - Complete current market used to resolve dynamic quantities
    ///   and convert notionals, metrics, and FX into `reporting_currency`.
    /// * `as_of` - Effective date for the distinct returned state; no later
    ///   history observation is permitted.
    /// * `history` - Strictly increasing observations available through
    ///   `as_of`. Required for volatility weighting and must end on `as_of`.
    /// * `options` - Pricing options used when metric-weighted or
    ///   user-defined weighting prices the legs; quote-recalibrated weighting
    ///   metrics such as `cs01` need a recalibration provider.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid market/history inputs or weighting failures.
    pub fn rebalance(
        &self,
        market: &MarketContext,
        as_of: Date,
        history: &[CompositeMarketObservation],
        options: PricingOptions,
    ) -> Result<CompositeRebalanceResult> {
        self.spec.validate()?;
        validate_history(history, Some(as_of))?;
        let (quantities, inputs) = self
            .spec
            .resolve_quantities(market, as_of, history, options)?;
        self.spec
            .build_rebalance_result(as_of, quantities, inputs, Some(self))
    }

    /// Return frozen top-level quantities as execution deltas from an optional prior state.
    ///
    /// Nested composites are flattened first. Deltas smaller than `1e-12` in
    /// absolute value are omitted. A reused primitive identifier must carry
    /// the same definition in both states.
    ///
    /// # Arguments
    ///
    /// * `previous` - Prior resolved state used as the trade baseline, or
    ///   `None` to treat every current primitive quantity as an establishment
    ///   trade.
    ///
    /// # Errors
    ///
    /// Returns an error when either state is invalid or primitive definitions conflict.
    pub fn execution_trades(
        &self,
        previous: Option<&CompositeInstrument>,
    ) -> Result<Vec<CompositeTrade>> {
        self.validate_invariants()?;
        self.execution_trades_validated(previous)
    }

    pub(super) fn execution_trades_validated(
        &self,
        previous: Option<&CompositeInstrument>,
    ) -> Result<Vec<CompositeTrade>> {
        let mut deltas = BTreeMap::<&str, (&InstrumentJson, NeumaierAccumulator)>::new();
        for (state, sign) in previous
            .into_iter()
            .map(|state| (state, -1.0))
            .chain(std::iter::once((self, 1.0)))
        {
            if sign < 0.0 {
                state.validate_invariants()?;
            }
            visit_primitives(
                state,
                sign,
                &MetricPricingOverrides::default(),
                &mut vec![state.id()],
                &mut |leg, quantity, _, _| {
                    let id = leg.as_dyn_instrument().id();
                    let (first, delta) = deltas
                        .entry(id)
                        .or_insert_with(|| (leg, NeumaierAccumulator::new()));
                    if !std::ptr::eq(*first, leg) && !first.same_definition(leg)? {
                        return Err(Error::Validation(format!(
                            "primitive instrument id '{id}' has conflicting definitions across composite states"
                        )));
                    }
                    delta.add(quantity)
                },
            )?;
        }
        let mut trades = Vec::with_capacity(deltas.len());
        for (id, (leg, delta)) in deltas {
            let quantity_delta = delta.get_total()?;
            if quantity_delta != 0.0 {
                trades.push(CompositeTrade {
                    instrument_id: InstrumentId::new(id),
                    instrument_type: leg.type_tag().to_string(),
                    quantity_delta,
                });
            }
        }
        Ok(trades)
    }

    /// Recursively flatten the frozen state into path-level primitive quantities.
    ///
    /// # Errors
    ///
    /// Returns an error when the composite tree is invalid or exceeds resource limits.
    pub fn flatten_primitives(&self) -> Result<Vec<PrimitiveExposure>> {
        self.validate_invariants()?;
        let mut out = Vec::new();
        visit_primitives(
            self,
            1.0,
            &MetricPricingOverrides::default(),
            &mut vec![self.id()],
            &mut |primitive, quantity, defaults, path| {
                out.push(PrimitiveExposure {
                    path: path.iter().map(|id| (*id).to_owned()).collect(),
                    instrument_id: InstrumentId::new(primitive.as_dyn_instrument().id()),
                    instrument_type: primitive.type_tag().to_string(),
                    quantity,
                    value: Money::from((0_i64, self.spec.reporting_currency)),
                    measures: IndexMap::new(),
                    instrument: Some(Arc::from(primitive.clone().into_boxed_unchecked())),
                    metric_defaults: defaults.clone(),
                });
                Ok(())
            },
        )?;
        Ok(out)
    }

    // An aggregate can only describe one financial experiment. Execution
    // diagnoses incompatible contributions instead of excluding their menu.
    fn primitive_basis(
        &self,
        registry: &MetricRegistry,
        id: &MetricId,
        market: Option<&MarketContext>,
    ) -> Option<MetricBasis> {
        if *id == MetricId::Fx01 {
            return self
                .spec
                .fx01_pair
                .map(|_| MetricBasis::new(MetricAggregation::NativeMoney, ShockBasis::None));
        }
        let base = id.base();
        let mut common = None;
        visit_primitives(
            self,
            1.0,
            &MetricPricingOverrides::default(),
            &mut vec![self.id()],
            &mut |primitive, _, defaults, _| {
                let leg = primitive.as_dyn_instrument();
                let defaulted = instrument_with_metric_defaults(leg, defaults);
                let leg = defaulted.as_deref().unwrap_or(leg);
                if leg
                    .applicable_metrics(std::slice::from_ref(&base), registry)
                    .is_empty()
                {
                    return Ok(());
                }
                let basis = match market {
                    Some(snapshot) => registry.metric_basis_in_market(id, leg, snapshot),
                    None => registry.metric_basis(id, leg),
                };
                if basis.is_none() || common.is_some() && basis != common {
                    return Err(Error::Validation(format!("no common basis for '{id}'")));
                }
                common = basis;
                Ok(())
            },
        )
        .ok()?;
        common
    }

    fn uses_default_valuation(options: &PricingOptions) -> bool {
        options.registry.is_none()
            && options.config.is_none()
            && options.model.is_none()
            && options.recalibration_provider.is_none()
            && options.market_history.is_none()
            && !options.explain.enabled
            && options.capture.is_none()
    }

    pub(super) fn value_with_options(
        &self,
        market: &MarketContext,
        as_of: Date,
        options: PricingOptions,
    ) -> Result<Money> {
        if Self::uses_default_valuation(&options) {
            return self.value(market, as_of);
        }
        Ok(self
            .price_with_metrics(
                market,
                as_of,
                &[],
                PricingOptions {
                    instrument_owner: None,
                    retain_base_on_metric_failure: false,
                    ..options
                },
            )?
            .value)
    }

    /// Price path-level primitives and return net and gross aggregates.
    ///
    /// Only additive metrics can be requested because a top-level value for
    /// yield, duration, implied volatility, or another non-linear measure would
    /// conceal instrument-specific meaning. Path values and additive measures
    /// are converted to `reporting_currency` on `as_of`.
    ///
    /// # Arguments
    ///
    /// * `market` - Complete market used to price every primitive and convert
    ///   native amounts into `reporting_currency`.
    /// * `as_of` - Valuation date and FX conversion date.
    /// * `metrics` - Additive risk metrics to aggregate; an empty slice
    ///   reports value only. Non-additive identifiers are rejected.
    /// * `options` - Pricing options applied to every primitive, as for
    ///   the host `price_instrument` entry points. Quote-recalibrated metrics
    ///   such as `cs01` need a recalibration provider; hosts pass
    ///   `finstack_quant_calibration::recalibration::pricing_options()`.
    ///
    /// # Errors
    ///
    /// Returns an error for non-additive metrics, invalid embedded instruments,
    /// missing market data, or a metric unsupported by every primitive.
    pub fn primitive_exposures(
        &self,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
        options: PricingOptions,
    ) -> Result<CompositeExposureReport> {
        if metrics.is_empty()
            && Self::uses_default_valuation(&options)
            && self.supports_direct_primitive_exposures(self.spec.reporting_currency)
        {
            return self.primitive_exposures_fast(market, as_of);
        }
        let (_, exposures) = self.value_and_primitive_exposures(market, as_of, metrics, options)?;
        Ok(exposures)
    }

    pub(super) fn value_and_primitive_exposures(
        &self,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
        options: PricingOptions,
    ) -> Result<(Money, CompositeExposureReport)> {
        if metrics.is_empty()
            && Self::uses_default_valuation(&options)
            && self.supports_direct_primitive_exposures(self.spec.reporting_currency)
        {
            let value = self.value(market, as_of)?;
            let exposures = self.primitive_exposures_fast(market, as_of)?;
            return Ok((value, exposures));
        }
        if let Some(id) = metrics.iter().find(|id| {
            joint_metric(id)
                || **id == MetricId::ThetaPeriodDays
                || **id == MetricId::CarryPeriodDays
        }) {
            return Err(Error::Validation(format!(
                "metric '{id}' describes the whole composite and has no additive primitive exposure"
            )));
        }
        let result = self.price_with_metrics(
            market,
            as_of,
            metrics,
            PricingOptions {
                instrument_owner: None,
                retain_base_on_metric_failure: false,
                ..options
            },
        )?;
        match result.details {
            Some(ValuationDetails::Composite(details)) => Ok((result.value, details.exposures)),
            _ => Err(Error::Internal(
                "composite valuation lost its exposures".into(),
            )),
        }
    }

    fn supports_direct_primitive_exposures(&self, reporting: Currency) -> bool {
        self.spec.reporting_currency == reporting
            && self
                .spec
                .legs
                .iter()
                .all(|leg| match leg.instrument.as_ref() {
                    InstrumentJson::Equity(eq) => eq.instrument_pricing_overrides.is_empty(),
                    InstrumentJson::Composite(nested) => {
                        nested.supports_direct_primitive_exposures(reporting)
                    }
                    _ => false,
                })
    }

    fn primitive_exposures_fast(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CompositeExposureReport> {
        #[derive(Clone, Copy)]
        struct ExposureCtx<'a> {
            market: &'a MarketContext,
            as_of: Date,
            reporting: Currency,
        }

        fn collect<'a>(
            node: &'a CompositeInstrument,
            ctx: ExposureCtx<'_>,
            multiplier: f64,
            inherited_defaults: &MetricPricingOverrides,
            path: &mut Vec<&'a str>,
            paths: &mut Vec<PrimitiveExposure>,
        ) -> Result<()> {
            let mut merged_defaults;
            let defaults = if inherited_defaults.is_empty() {
                &node.metric_pricing_overrides
            } else {
                merged_defaults = node.metric_pricing_overrides.clone();
                merged_defaults.apply_defaults(inherited_defaults);
                &merged_defaults
            };
            if !defaults.is_empty() {
                defaults.validate()?;
            }
            for (leg, state) in node.spec.legs.iter().zip(&node.state.resolved_legs) {
                let quantity = multiplier * state.quantity;
                match leg.instrument.as_ref() {
                    InstrumentJson::Composite(nested) => {
                        path.push(nested.id());
                        collect(nested, ctx, quantity, defaults, path, paths)?;
                        let _ = path.pop();
                    }
                    InstrumentJson::Equity(eq) => {
                        let effective = eq.resolve_pricing_as_of(ctx.market, ctx.as_of)?;
                        let (raw, currency) =
                            eq.base_value_raw_with_currency(ctx.market, effective)?;
                        let raw = crate::instruments::lifecycle::apply_scenario_raw_value(eq, raw)?;
                        let amount =
                            convert_amount(ctx.market, raw, currency, ctx.reporting, ctx.as_of)?
                                * quantity;
                        let value = Money::from_model_value(amount, ctx.reporting)?;
                        let owner = if defaults.is_empty() {
                            leg.instrument.clone_arc()
                        } else {
                            let definition = leg.instrument.as_dyn_instrument();
                            match instrument_with_metric_defaults(definition, defaults) {
                                Some(boxed) => Arc::from(boxed),
                                None => leg.instrument.clone_arc(),
                            }
                        };
                        let mut full_path = Vec::with_capacity(path.len() + 1);
                        full_path.extend(path.iter().map(|id| (*id).to_owned()));
                        full_path.push(leg.instrument_id.to_string());
                        paths.push(PrimitiveExposure {
                            path: full_path,
                            instrument_id: leg.instrument_id.clone(),
                            instrument_type: leg.instrument.type_tag().to_owned(),
                            quantity,
                            value,
                            measures: IndexMap::new(),
                            instrument: Some(owner),
                            metric_defaults: defaults.clone(),
                        });
                    }
                    _ => {
                        return Err(Error::Internal(
                            "unsupported leg in direct primitive exposures".into(),
                        ));
                    }
                }
            }
            Ok(())
        }

        self.validate_invariants()?;
        let reporting = self.spec.reporting_currency;
        let mut path = Vec::with_capacity(super::MAX_COMPOSITE_DEPTH + 1);
        path.push(self.id());
        let mut paths = Vec::with_capacity(self.spec.legs.len());
        let empty_defaults = MetricPricingOverrides::default();
        collect(
            self,
            ExposureCtx {
                market,
                as_of,
                reporting,
            },
            1.0,
            &empty_defaults,
            &mut path,
            &mut paths,
        )?;
        aggregate_primitive_paths(reporting, paths)
    }

    fn add_path_risk(
        &self,
        pricing: &CompositePricing<'_>,
        risk: &mut CompositeRisk,
        path: &mut PrimitiveExposure,
        leg: &CompositeLegValuation,
        instrument: &dyn Instrument,
        metrics: &[MetricId],
    ) -> ContributionResult {
        let result = &leg.valuation;
        let registry = pricing
            .options()
            .metric_registry
            .as_deref()
            .unwrap_or_else(|| instrument.family().metrics());
        let theta_horizon = result
            .get_measures()
            .get(&MetricId::ThetaPeriodDays)
            .copied();
        let carry_horizon = result
            .get_measures()
            .get(&MetricId::CarryPeriodDays)
            .copied();
        let nested = match &result.details {
            Some(ValuationDetails::Composite(details)) => Some(details),
            _ => None,
        };
        let admit_and_scale =
            |risk: &mut CompositeRisk, id: &MetricId, basis: MetricBasis, value: f64| {
                let failed = |error| (id.clone(), error);
                let horizon = if matches!(
                    id.as_str(),
                    "carry_total" | "coupon_income" | "pull_to_par" | "roll_down" | "funding_cost"
                ) {
                    carry_horizon
                } else {
                    theta_horizon
                };
                risk.admit(id, basis, horizon, value).map_err(failed)?;
                let scaled = match basis.aggregation {
                    MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney => {
                        convert_amount(
                            pricing.market(),
                            value,
                            result.value.currency(),
                            self.spec.reporting_currency,
                            pricing.as_of(),
                        )
                        .map_err(failed)?
                    }
                    MetricAggregation::FactorQuantity => value,
                    MetricAggregation::PositionOnly => {
                        return Err(failed(Error::Validation(format!(
                            "metric '{id}' is non-additive on leg '{}'",
                            instrument.id()
                        ))));
                    }
                } * leg.quantity;
                if !scaled.is_finite() {
                    return Err(failed(Error::Validation(format!(
                        "non-finite composite contribution for '{id}'"
                    ))));
                }
                Ok(scaled)
            };
        if let Some(child) = nested {
            let mut idx = 0usize;
            while idx < path.measures.len() {
                let Some((id, value)) = path.measures.get_index_mut(idx) else {
                    break;
                };
                if !requested_metric(metrics, id) {
                    path.measures.shift_remove_index(idx);
                    continue;
                }
                let Some(&basis) = child.metric_bases.get(id) else {
                    return Err((
                        id.clone(),
                        Error::Validation(format!(
                            "metric '{id}' is non-additive on leg '{}'",
                            instrument.id()
                        )),
                    ));
                };
                if basis.aggregation == MetricAggregation::FactorQuantity && !basis.is_additive(id)
                {
                    path.measures.shift_remove_index(idx);
                    continue;
                }
                *value = admit_and_scale(risk, id, basis, *value)?;
                idx += 1;
            }
            return Ok(());
        }
        if !result.get_measures().is_empty() {
            if path.measures.is_empty() {
                path.measures.reserve(result.get_measures().len());
            }
            risk.bases.reserve(result.get_measures().len());
        }
        for (id, value) in result.get_measures() {
            if *id == MetricId::ThetaPeriodDays
                || *id == MetricId::CarryPeriodDays
                || !requested_metric(metrics, id)
            {
                continue;
            }
            let basis = registry
                .metric_basis_in_market(id, instrument, pricing.market())
                .ok_or_else(|| {
                    (
                        id.clone(),
                        Error::Validation(format!(
                            "metric '{id}' is non-additive on leg '{}'",
                            instrument.id()
                        )),
                    )
                })?;
            if basis.aggregation == MetricAggregation::FactorQuantity && !basis.is_additive(id) {
                continue;
            }
            let scaled = admit_and_scale(risk, id, basis, *value)?;
            path.measures.insert(id.clone(), scaled);
        }
        Ok(())
    }

    fn repeated_leg_ids(&self) -> BTreeSet<String> {
        fn collect<'a>(
            node: &'a CompositeInstrument,
            seen: &mut Vec<&'a str>,
            repeated: &mut BTreeSet<String>,
        ) {
            for leg in &node.spec.legs {
                let id = leg.instrument_id.as_str();
                if seen.contains(&id) {
                    repeated.insert(id.to_owned());
                } else {
                    seen.push(id);
                }
                if let InstrumentJson::Composite(inner) = leg.instrument.as_ref() {
                    collect(inner, seen, repeated);
                }
            }
        }
        let mut repeated = BTreeSet::new();
        // Local uniqueness is already checked. Flat books cannot reuse a leg.
        if self
            .spec
            .legs
            .iter()
            .any(|leg| matches!(leg.instrument.as_ref(), InstrumentJson::Composite(_)))
        {
            let mut seen = Vec::with_capacity(self.spec.legs.len() * 2);
            collect(self, &mut seen, &mut repeated);
        }
        repeated
    }

    fn price_legs(
        &self,
        pricing: &mut CompositePricing<'_>,
        metrics: &[MetricId],
    ) -> Result<(ValuationResult, MarketDependencies)> {
        pricing.cache_repeated_legs(|| self.repeated_leg_ids());
        let retain = pricing.options().retain_base_on_metric_failure;
        let reporting = self.spec.reporting_currency;
        let joint: Vec<_> = metrics
            .iter()
            .filter(|id| joint_metric(id))
            .cloned()
            .collect();
        let breakeven = self
            .metric_pricing_overrides
            .breakeven_config
            .filter(|_| joint.contains(&MetricId::Breakeven));
        let sensitivity = breakeven.and_then(|config| config.target.sensitivity_metric());
        let fx01 = metrics.contains(&MetricId::Fx01) || sensitivity == Some(MetricId::Fx01);
        let mut leg_menu: std::borrow::Cow<'_, [MetricId]> = if joint.is_empty() && !fx01 {
            std::borrow::Cow::Borrowed(metrics)
        } else {
            std::borrow::Cow::Owned(
                metrics
                    .iter()
                    .filter(|id| **id != MetricId::Fx01 && !joint_metric(id))
                    .cloned()
                    .collect(),
            )
        };
        if let Some(id) = &sensitivity {
            for dependency in [MetricId::CarryTotal, id.clone()] {
                if dependency != MetricId::Fx01 && !leg_menu.contains(&dependency) {
                    leg_menu.to_mut().push(dependency);
                }
            }
        }
        let mut risk = CompositeRisk::default();
        let mut dependencies = MarketDependencies::new();
        if let Some(pair) = self.spec.fx01_pair {
            dependencies.add_fx_pair(pair.base, pair.quote);
        }
        let mut paths = Vec::with_capacity(self.spec.legs.len());
        let mut legs = Vec::with_capacity(self.spec.legs.len());
        let mut total = NeumaierAccumulator::new();
        for (leg, state) in self.spec.legs.iter().zip(&self.state.resolved_legs) {
            let definition = leg.instrument.as_dyn_instrument();
            let mut defaulted =
                instrument_with_metric_defaults(definition, &self.metric_pricing_overrides);
            // Only live primitive exposure rows require ownership. A nested
            // composite is borrowed unless a parent changes its defaults.
            let owner: Option<Arc<dyn Instrument>> =
                if matches!(leg.instrument.as_ref(), InstrumentJson::Composite(_)) {
                    if let Some(overrides) = defaulted
                        .as_deref()
                        .and_then(Instrument::get_metric_pricing_overrides)
                    {
                        overrides.validate()?;
                    }
                    None
                } else {
                    Some(match defaulted.take() {
                        Some(boxed) => Arc::from(boxed),
                        None => leg.instrument.clone_arc(),
                    })
                };
            let child = defaulted
                .as_deref()
                .or(owner.as_deref())
                .unwrap_or(definition);
            let menu: std::borrow::Cow<'_, [MetricId]> = if leg_menu.is_empty() {
                std::borrow::Cow::Borrowed(&[])
            } else {
                metrics_supported_by_leg(child, &leg_menu, pricing.options())
            };
            let valuation = pricing.price_leg(child, owner.as_ref(), &menu)?;
            match &valuation.provenance {
                Some(provenance) => dependencies.merge_ref(&provenance.market_dependencies),
                None => dependencies.merge(child.market_dependencies()?),
            };
            if valuation.value.currency() != reporting {
                dependencies.add_fx_pair(valuation.value.currency(), reporting);
            }
            let quantity = state.quantity;
            let native = valuation.value;
            let (amount, native_value, reporting_value) = if native.currency() == reporting {
                let native_amt = native.amount();
                let amount = native_amt * quantity;
                let nv = if quantity.to_bits() == 1.0_f64.to_bits() {
                    native
                } else if quantity.to_bits() == (-1.0_f64).to_bits() {
                    native.checked_neg()
                } else {
                    Money::from_model_value(amount, reporting)?
                };
                (amount, nv, nv)
            } else {
                let native_amt = native.amount();
                let amount = convert_amount(
                    pricing.market(),
                    native_amt,
                    native.currency(),
                    reporting,
                    pricing.as_of(),
                )? * quantity;
                (
                    amount,
                    Money::from_model_value(native_amt * quantity, native.currency())?,
                    Money::from_model_value(amount, reporting)?,
                )
            };
            total.add(amount)?;
            let priced = CompositeLegValuation {
                instrument_id: leg.instrument_id.clone(),
                quantity,
                native_value,
                reporting_value,
                valuation,
            };
            if risk.failure.is_none()
                && let Some(failure) = &priced.valuation.metric_failure
            {
                let mut failure = failure.clone();
                if breakeven.is_some()
                    && failure
                        .metric_id
                        .as_ref()
                        .is_some_and(|id| !requested_metric(metrics, id))
                {
                    failure.metric_id = Some(MetricId::Breakeven);
                }
                failure.withheld_metrics = metrics
                    .iter()
                    .filter(|id| Some(*id) != failure.metric_id.as_ref())
                    .cloned()
                    .collect();
                risk.failure = Some(failure);
            }
            if risk.failure.is_none() && menu.contains(&MetricId::ThetaPeriodDays) {
                let days = priced
                    .valuation
                    .get_measures()
                    .get(&MetricId::ThetaPeriodDays)
                    .copied();
                if let Err(error) = risk.admit_horizon(&MetricId::ThetaPeriodDays, days, 0.0) {
                    risk.record_failure(metrics, (MetricId::ThetaPeriodDays, error), retain)?;
                }
            }
            if risk.failure.is_none() && menu.contains(&MetricId::CarryPeriodDays) {
                let days = priced
                    .valuation
                    .get_measures()
                    .get(&MetricId::CarryPeriodDays)
                    .copied();
                if let Err(error) = risk.admit_horizon(&MetricId::CarryPeriodDays, days, 0.0) {
                    risk.record_failure(metrics, (MetricId::CarryPeriodDays, error), retain)?;
                }
            }
            if let Some(&flag) = priced
                .valuation
                .get_measures()
                .get(&MetricId::CarryDecompositionDegenerate)
            {
                risk.degenerate_carry = Some(risk.degenerate_carry.unwrap_or(0.0).max(flag));
            }
            let first = paths.len();
            if let Some(ValuationDetails::Composite(nested)) = &priced.valuation.details {
                for nested_path in &nested.exposures.paths {
                    let mut new_path = Vec::with_capacity(nested_path.path.len() + 1);
                    new_path.push(self.id().to_owned());
                    new_path.extend(nested_path.path.iter().cloned());
                    let (nested_quantity, nested_value) = if nested.reporting_currency == reporting
                        && quantity.to_bits() == 1.0_f64.to_bits()
                    {
                        (nested_path.quantity, nested_path.value)
                    } else {
                        (
                            nested_path.quantity * quantity,
                            Money::from_model_value(
                                convert_amount(
                                    pricing.market(),
                                    nested_path.value.amount(),
                                    nested_path.value.currency(),
                                    reporting,
                                    pricing.as_of(),
                                )? * quantity,
                                reporting,
                            )?,
                        )
                    };
                    let path = PrimitiveExposure {
                        path: new_path,
                        instrument_id: nested_path.instrument_id.clone(),
                        instrument_type: nested_path.instrument_type.clone(),
                        quantity: nested_quantity,
                        value: nested_value,
                        measures: nested_path.measures.clone(),
                        instrument: nested_path.instrument.clone(),
                        metric_defaults: nested_path.metric_defaults.clone(),
                    };
                    paths.push(path);
                }
            } else {
                paths.push(PrimitiveExposure {
                    path: vec![self.id().to_owned(), leg.instrument_id.to_string()],
                    instrument_id: leg.instrument_id.clone(),
                    instrument_type: leg.instrument.type_tag().to_owned(),
                    quantity,
                    value: priced.reporting_value,
                    measures: IndexMap::new(),
                    instrument: owner.clone(),
                    metric_defaults: self.metric_pricing_overrides.clone(),
                });
            }
            if !leg_menu.is_empty() {
                for path in &mut paths[first..] {
                    if risk.failure.is_none()
                        && let Err(error) =
                            self.add_path_risk(pricing, &mut risk, path, &priced, child, &leg_menu)
                    {
                        risk.record_failure(metrics, error, retain)?;
                    }
                }
            } else {
                for path in &mut paths[first..] {
                    path.measures.clear();
                }
            }
            legs.push(priced);
        }

        let value = Money::from_model_value(total.get_total()?, reporting)?;
        let mut result = ValuationResult::stamped(self.id(), pricing.as_of(), value);
        if risk.failure.is_none() && !metrics.is_empty() {
            let batch = (|| -> ContributionResult {
                for id in leg_menu.as_ref() {
                    if (*id == MetricId::ThetaPeriodDays && risk.theta_days.is_some())
                        || (*id == MetricId::CarryPeriodDays && risk.carry_days.is_some())
                    {
                        continue;
                    }
                    if !risk
                        .bases
                        .keys()
                        .any(|key| requested_metric(std::slice::from_ref(id), key))
                    {
                        return Err((
                            id.clone(),
                            Error::Validation(format!(
                                "metric '{id}' is non-additive across the primitives in composite '{}'",
                                self.id()
                            )),
                        ));
                    }
                }
                let mut totals = IndexMap::new();
                if paths.len() == 1 {
                    totals = paths[0].measures.clone();
                } else {
                    let cap = paths.first().map_or(0, |p| p.measures.len()) + paths.len();
                    totals.reserve(cap);
                    let mut accumulators: Vec<NeumaierAccumulator> = Vec::with_capacity(cap);
                    for path in &paths {
                        for (id, &val) in &path.measures {
                            match totals.entry(id.clone()) {
                                indexmap::map::Entry::Occupied(entry) => {
                                    accumulators[entry.index()]
                                        .add(val)
                                        .map_err(|error| (id.clone(), error))?;
                                }
                                indexmap::map::Entry::Vacant(entry) => {
                                    let mut acc = NeumaierAccumulator::new();
                                    acc.add(val).map_err(|error| (id.clone(), error))?;
                                    accumulators.push(acc);
                                    entry.insert(val);
                                }
                            }
                        }
                    }
                    for (idx, acc) in accumulators.into_iter().enumerate() {
                        if let Some((id, value)) = totals.get_index_mut(idx) {
                            *value = acc.get_total().map_err(|error| (id.clone(), error))?;
                        }
                    }
                }
                if fx01 {
                    totals.insert(
                        MetricId::Fx01,
                        finstack_quant_models::capture::without_capture(|| {
                            self.fx01(pricing.market(), pricing.as_of())
                        })
                        .map_err(|error| (MetricId::Fx01, error))?,
                    );
                    risk.bases.insert(
                        MetricId::Fx01,
                        MetricBasis::new(MetricAggregation::NativeMoney, ShockBasis::None),
                    );
                }
                if let Some(days) = risk.theta_days {
                    totals.insert(MetricId::ThetaPeriodDays, days);
                }
                if let Some(days) = risk.carry_days {
                    totals.insert(MetricId::CarryPeriodDays, days);
                }
                if let Some(flag) = risk.degenerate_carry {
                    totals.insert(MetricId::CarryDecompositionDegenerate, flag);
                }
                for (id, value) in totals {
                    result
                        .set_measure(id.clone(), value)
                        .map_err(|error| (id, error))?;
                }
                if !joint.is_empty() {
                    if let Some(config) = breakeven {
                        let Some(factor) = config.target.sensitivity_metric() else {
                            return Err((
                                MetricId::Breakeven,
                                Error::Validation(format!(
                                    "Breakeven target {:?} is unavailable without a dedicated OAS \
                                     sensitivity metric (VALUATIONS-BONDS-16 / VALUATIONS-FRAMEWORK-13); \
                                     CS01 is not substituted",
                                    config.target
                                )),
                            ));
                        };
                        if config.mode != BreakevenMode::Linear
                            || !risk.bases.get(&factor).is_some_and(|basis| {
                                basis.aggregation == MetricAggregation::NativeMoney
                            })
                        {
                            return Err((
                                MetricId::Breakeven,
                                Error::Validation(format!(
                                    "composite breakeven requires linear mode and one compatible monetary sensitivity '{factor}'"
                                )),
                            ));
                        }
                    }
                    let measures = pricing
                        .compute_joint_metrics(self, &result, &joint)
                        .map_err(|error| {
                            let id = match &error {
                                Error::MetricCalculationFailed { metric_id, .. }
                                | Error::MetricNotApplicable { metric_id, .. }
                                | Error::UnknownMetric { metric_id, .. } => {
                                    joint.iter().find(|id| id.as_str() == metric_id)
                                }
                                _ => None,
                            };
                            (id.unwrap_or(&joint[0]).clone(), error)
                        })?;
                    if breakeven.is_some() {
                        result.retain_measures(|id| {
                            requested_metric(metrics, id)
                                || MetricId::SIDE_OUTPUT_METRICS.contains(id)
                        });
                        risk.bases.retain(|id, _| requested_metric(metrics, id));
                        for path in &mut paths {
                            path.measures.retain(|id, _| requested_metric(metrics, id));
                        }
                    }
                    for (id, value) in measures {
                        result
                            .set_measure(id.clone(), value)
                            .map_err(|error| (id, error))?;
                    }
                }
                Ok(())
            })();
            if let Err(error) = batch {
                risk.record_failure(metrics, error, retain)?;
            }
        }
        if let Some(failure) = risk.failure {
            result.metric_failure = Some(failure);
            result.retain_measures(|_| false);
            risk.bases.clear();
            for path in &mut paths {
                path.measures.clear();
            }
            for leg in &mut legs {
                withhold_leg_risk(&mut leg.valuation, &leg_menu);
            }
        }
        Ok((
            result.with_details(ValuationDetails::Composite(CompositeValuationDetails {
                state_effective_date: self.state.effective_date,
                reporting_currency: reporting,
                resolved_legs: self.state.resolved_legs.clone(),
                weighting_inputs: self.state.weighting_inputs.clone(),
                leg_results: legs,
                metric_bases: risk.bases,
                exposures: aggregate_primitive_paths(reporting, paths)?,
            })),
            dependencies,
        ))
    }

    fn base_value_raw_impl(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        let registry = self.family().pricers();
        let mut total = NeumaierAccumulator::new();
        for (leg, resolved) in self.spec.legs.iter().zip(&self.state.resolved_legs) {
            let instrument = leg.instrument.as_dyn_instrument();
            let (amount, currency) = if let Some(nested) =
                instrument.as_any().downcast_ref::<CompositeInstrument>()
                && nested.scenario_pricing_overrides.is_empty()
                && nested.instrument_pricing_overrides.is_empty()
            {
                (
                    nested.base_value_raw_impl(market, as_of)?,
                    nested.spec.reporting_currency,
                )
            } else {
                registry
                    .price_raw_with_currency(instrument, instrument.default_model(), market, as_of)
                    .map_err(Error::from)?
            };
            let converted = convert_amount(
                market,
                amount,
                currency,
                self.spec.reporting_currency,
                as_of,
            )?;
            total.add(converted * resolved.quantity)?;
        }
        total.get_total()
    }

    fn value_legs(
        &self,
        market: &MarketContext,
        as_of: Date,
        mut reprice: impl FnMut(&dyn Instrument) -> Result<(f64, Currency)>,
    ) -> Result<f64> {
        let mut total = NeumaierAccumulator::new();
        for (leg, resolved) in self.spec.legs.iter().zip(&self.state.resolved_legs) {
            let (amount, currency) = reprice(leg.instrument.as_dyn_instrument())?;
            let converted = convert_amount(
                market,
                amount,
                currency,
                self.spec.reporting_currency,
                as_of,
            )?;
            total.add(converted * resolved.quantity)?;
        }
        total.get_total()
    }

    fn value_with_fx_shock(
        &self,
        market: &MarketContext,
        as_of: Date,
        pair: FxPair,
        relative: f64,
    ) -> Result<f64> {
        let raw = self.value_legs(market, as_of, |instrument| {
            if let Some(nested) = instrument.as_any().downcast_ref::<CompositeInstrument>() {
                let value = nested.value_with_fx_shock(market, as_of, pair, relative)?;
                return Ok((value, nested.spec.reporting_currency));
            }
            if let Some((base, quote)) = instrument.fx_exposure() {
                let oriented = if (base, quote) == (pair.base, pair.quote) {
                    Some(relative)
                } else if (quote, base) == (pair.base, pair.quote) {
                    Some(1.0 / (1.0 + relative) - 1.0)
                } else {
                    None
                };
                if let Some(bumped) =
                    oriented.and_then(|move_by| instrument.with_bumped_fx_quote(move_by, as_of))
                {
                    return bumped.value_raw_with_currency(market, as_of);
                }
            }
            instrument.value_raw_with_currency(market, as_of)
        })?;
        finstack_quant_valuations_core::instruments::lifecycle::apply_scenario_raw_value(self, raw)
    }

    fn fx01(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        use finstack_quant_core::market_data::bumps::MarketBump;
        use finstack_quant_core::money::fx::FxConversionPolicy;

        let pair = self.spec.fx01_pair.ok_or_else(|| {
            Error::Validation("composite FX01 requires a declared ordered FX pair".into())
        })?;
        let reprice = |pct| {
            let shocked;
            let market = if market.fx().is_some() {
                shocked = market.bump([MarketBump::FxPct {
                    base: pair.base,
                    quote: pair.quote,
                    pct,
                    as_of,
                    policy: FxConversionPolicy::CashflowDate,
                }])?;
                &shocked
            } else {
                market
            };
            self.value_with_fx_shock(market, as_of, pair, pct / 100.0)
        };
        Ok((reprice(1.0)? - reprice(-1.0)?) / 2.0)
    }
}

/// Clone `instrument` with `defaults` applied to its metric pricing overrides.
///
/// Returns `None` when `defaults` is empty or the instrument has no metric
/// pricing overrides to update, so callers keep using the borrowed instrument.
fn instrument_with_metric_defaults(
    instrument: &dyn Instrument,
    defaults: &MetricPricingOverrides,
) -> Option<Box<dyn Instrument>> {
    if defaults.is_empty() {
        return None;
    }
    let mut cloned = instrument.clone_box();
    cloned
        .get_metric_pricing_overrides_mut()?
        .apply_defaults(defaults);
    Some(cloned)
}

impl Instrument for CompositeInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    fn id(&self) -> &str {
        self.spec.id.as_str()
    }

    fn key(&self) -> crate::pricer::InstrumentType {
        crate::pricer::InstrumentType::Composite
    }

    fn family(&self) -> &'static crate::pricer::Family {
        &crate::pricer::STANDARD
    }

    fn composite_valuation(
        &self,
        pricing: &mut CompositePricing<'_>,
        metrics: &[MetricId],
    ) -> Result<Option<(ValuationResult, MarketDependencies)>> {
        self.price_legs(pricing, metrics).map(Some)
    }

    fn composite_primitives(
        &self,
    ) -> Result<
        Option<(
            Currency,
            Vec<finstack_quant_valuations_core::results::composite::PrimitiveExposure>,
        )>,
    > {
        self.flatten_primitives()
            .map(|paths| Some((self.spec.reporting_currency, paths)))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        &self.spec.attributes
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.spec.attributes
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn metric_basis(&self, registry: &MetricRegistry, id: &MetricId) -> Option<MetricBasis> {
        self.primitive_basis(registry, id, None)
    }

    fn metric_basis_in_market(
        &self,
        registry: &MetricRegistry,
        id: &MetricId,
        market: &MarketContext,
    ) -> Option<MetricBasis> {
        self.primitive_basis(registry, id, Some(market))
    }

    /// Admit a menu when a primitive can contribute. Pricing still rejects
    /// missing declarations or incompatible units on other required children.
    fn applicable_metrics(
        &self,
        menu: &[MetricId],
        registry: &crate::metrics::MetricRegistry,
    ) -> Vec<MetricId> {
        if menu.is_empty() {
            return Vec::new();
        }
        let mut small = [false; 8];
        let mut heap = Vec::new();
        let eligible: &mut [bool] = if menu.len() <= small.len() {
            &mut small[..menu.len()]
        } else {
            heap.resize(menu.len(), false);
            &mut heap
        };
        let visit = visit_primitives_leaves_first_while(
            self,
            0,
            &MetricPricingOverrides::default(),
            &mut |primitive, defaults| {
                if menu.len() == 1 {
                    if !eligible[0] {
                        eligible[0] =
                            primitive_admits_metric(primitive, defaults, &menu[0], registry);
                    }
                    return Ok(!eligible[0]);
                }
                let leg = primitive.as_dyn_instrument();
                let defaulted = instrument_with_metric_defaults(leg, defaults);
                let leg = defaulted.as_deref().unwrap_or(leg);
                let applicable = leg.applicable_metrics(menu, registry);
                for (id, admitted) in menu.iter().zip(eligible.iter_mut()) {
                    *admitted |= applicable.contains(id)
                        && registry.metric_basis(id, leg).is_some_and(|basis| {
                            basis.aggregation != MetricAggregation::PositionOnly
                        });
                }
                Ok(!eligible.iter().all(|&b| b))
            },
        );
        if visit.is_err() {
            return Vec::new();
        }
        menu.iter()
            .zip(eligible.iter().copied())
            .filter_map(|(metric, admitted)| {
                let supported = if *metric == MetricId::Fx01 {
                    self.spec.fx01_pair.is_some()
                } else if *metric == MetricId::ThetaPeriodDays
                    || *metric == MetricId::CarryPeriodDays
                    || joint_metric(metric)
                {
                    registry.is_applicable(metric, self.key())
                } else {
                    admitted
                };
                supported.then(|| metric.clone())
            })
            .collect()
    }

    fn validate_invariants(&self) -> Result<()> {
        self.spec.validate()?;
        self.validate_local()
    }

    fn default_model(&self) -> crate::pricer::ModelKey {
        crate::pricer::ModelKey::Discounting
    }

    fn value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        let registry = self.family().pricers();
        let result = registry
            .price_with_metrics(
                self,
                self.default_model(),
                market,
                as_of,
                &[],
                Default::default(),
            )
            .map_err(finstack_quant_core::Error::from)?;
        Ok(result.value)
    }

    fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        Money::from_model_value(
            self.base_value_raw_impl(market, as_of)?,
            self.spec.reporting_currency,
        )
    }

    fn base_value_raw(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        self.base_value_raw_impl(market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        Ok((
            self.base_value_raw_impl(market, as_of)?,
            self.spec.reporting_currency,
        ))
    }

    fn market_dependencies(&self) -> Result<MarketDependencies> {
        let mut dependencies = MarketDependencies::new();
        for leg in &self.spec.legs {
            leg.instrument.validate_for_pricing()?;
            dependencies.merge(leg.instrument.as_dyn_instrument().market_dependencies()?);
        }
        add_fx01_pair(&self.spec, &mut dependencies);
        Ok(dependencies)
    }

    fn market_dependencies_at(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MarketDependencies> {
        let mut dependencies = MarketDependencies::new();
        for leg in &self.spec.legs {
            leg.instrument.validate_for_pricing()?;
            let instrument = leg.instrument.as_dyn_instrument();
            dependencies.merge(instrument.market_dependencies_at(market, as_of)?);
            let (_, currency) = instrument.value_raw_with_currency(market, as_of)?;
            if currency != self.spec.reporting_currency {
                dependencies.add_fx_pair(currency, self.spec.reporting_currency);
            }
        }
        add_fx01_pair(&self.spec, &mut dependencies);
        Ok(dependencies)
    }

    fn period_cash_components(&self) -> Vec<(&dyn Instrument, f64)> {
        let legs = self.spec.legs.iter().zip(&self.state.resolved_legs);
        legs.map(|(leg, resolved)| (leg.instrument.as_dyn_instrument(), resolved.quantity))
            .collect()
    }

    crate::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CompositeInstrument {}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn assert_current_definition(composite: &CompositeInstrument, expected: f64) {
        let market = MarketContext::new();
        let as_of = date!(2025 - 01 - 01);
        composite.validate_invariants().expect("valid composite");
        for _ in 0..2 {
            assert_eq!(
                composite.value(&market, as_of).expect("value").amount(),
                expected
            );
        }
        let copy = composite.clone();
        let decoded: CompositeInstrument =
            serde_json::from_str(&serde_json::to_string(composite).expect("serialize composite"))
                .expect("deserialize composite");
        for equivalent in [&copy, &decoded] {
            assert_eq!(
                equivalent.value(&market, as_of).expect("value").amount(),
                expected
            );
            assert_eq!(
                equivalent
                    .market_dependencies()
                    .expect("dependencies")
                    .market_scalar_ids,
                composite
                    .market_dependencies()
                    .expect("dependencies")
                    .market_scalar_ids,
            );
        }
    }

    #[test]
    fn composite_values_current_legs_after_nested_edit_reorder_and_resize() {
        let mut composite = CompositeInstrument::example().expect("example");
        assert_current_definition(&composite, 10.0);

        let InstrumentJson::Equity(equity) = composite.spec.legs[0].instrument.as_mut() else {
            panic!("equity example leg")
        };
        equity.quoted_spot = Some(200.0);
        equity.spot_id = Some("CURRENT-LONG-SPOT".into());
        assert_current_definition(&composite, 110.0);
        assert!(
            composite
                .market_dependencies()
                .expect("dependencies")
                .market_scalar_ids
                .contains(&"CURRENT-LONG-SPOT".to_string())
        );

        composite.spec.legs.swap(0, 1);
        composite.state.resolved_legs.swap(0, 1);
        assert_current_definition(&composite, 110.0);

        let added_equity =
            crate::instruments::equity::spot::Equity::new("THIRD", "THIRD", Currency::USD, "USD")
                .with_quantity(1.0)
                .with_quoted_spot(25.0);
        composite.spec.legs.push(CompositeLegSpec::new(
            "THIRD",
            InstrumentJson::Equity(added_equity),
            2.0,
        ));
        composite
            .state
            .resolved_legs
            .push(crate::results::composite::ResolvedCompositeLeg {
                instrument_id: "THIRD".into(),
                quantity: 2.0,
            });
        assert_current_definition(&composite, 160.0);
        let removed_leg = composite.spec.legs.remove(0);
        let removed_state = composite.state.resolved_legs.remove(0);
        assert_current_definition(&composite, 250.0);
        composite.spec.legs.push(removed_leg);
        composite.state.resolved_legs.push(removed_state);
        assert_current_definition(&composite, 160.0);

        composite.spec.legs.pop();
        assert!(
            composite
                .value(&MarketContext::new(), date!(2025 - 01 - 01))
                .is_err()
        );
    }
}
