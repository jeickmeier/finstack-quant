//! Priceable composite instrument and its [`Instrument`] implementation.

use super::reporting::{
    CompositeRebalanceResult, CompositeTrade, aggregate_primitive_paths, visit_primitives,
};
use super::spec::CompositeSpec;
use super::spec_support::{
    CompositeLegSpec, CompositeMarketObservation, CompositeState, MIN_ABS_INPUT, RebalanceRule,
    WeightingMethod, convert_amount, validate_history,
};
use crate::instruments::MarketDependencies;
use crate::instruments::json_loader::InstrumentJson;
use crate::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MetricPricingOverrides, ScenarioPricingOverrides,
};
use crate::instruments::{FxPair, Instrument, PricingOptions};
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
    failure: Option<Box<MetricFailure>>,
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
    fn admit(&mut self, id: &MetricId, basis: MetricBasis, horizon: Option<f64>) -> Result<()> {
        let mismatched_horizon = if basis.aggregation == MetricAggregation::ThetaPeriodMoney {
            let days = horizon
                .filter(|days| days.is_finite() && *days > 0.0)
                .ok_or_else(|| {
                    Error::Validation(format!("metric '{id}' requires a positive horizon"))
                })?;
            self.theta_days
                .replace(days)
                .is_some_and(|previous| previous.to_bits() != days.to_bits())
        } else {
            false
        };
        if mismatched_horizon
            || self
                .bases
                .insert(id.clone(), basis)
                .is_some_and(|previous| previous != basis)
        {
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
    result
        .measures
        .retain(|id, _| !requested_metric(metrics, id) && *id != MetricId::ThetaPeriodDays);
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
fn metrics_supported_by_leg(
    instrument: &dyn Instrument,
    metrics: &[MetricId],
    options: &PricingOptions,
) -> Vec<MetricId> {
    let registry = match options.metric_registry.as_deref() {
        Some(registry) => registry,
        None => instrument.family().metrics(),
    };
    instrument.applicable_metrics(metrics, registry)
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
    /// Also applied to every leg as defaults: a leg's own setting wins, and
    /// `bump_config.adaptive_bumps` is enabled on a leg when either sets it.
    #[serde(default, skip_serializing_if = "MetricPricingOverrides::is_empty")]
    pub metric_pricing_overrides: MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    ///
    /// Applied to the composite value after leg aggregation.
    #[serde(default, skip_serializing_if = "ScenarioPricingOverrides::is_empty")]
    pub scenario_pricing_overrides: ScenarioPricingOverrides,
}

impl CompositeInstrument {
    /// Return a canonical fixed-quantity long/short equity example.
    ///
    /// Long `COMPOSITE-LONG` at 100 and short `COMPOSITE-SHORT` at 90, each
    /// with quantity `±1`, effective `2025-01-01`, and USD 100 capital.
    ///
    /// # Errors
    ///
    /// Returns an error if the generated example fails validation.
    pub fn example() -> Result<Self> {
        let long =
            crate::instruments::equity::spot::Equity::new("COMPOSITE-LONG", "LONG", Currency::USD)
                .with_quantity(1.0)
                .with_quoted_spot(100.0);
        let short = crate::instruments::equity::spot::Equity::new(
            "COMPOSITE-SHORT",
            "SHORT",
            Currency::USD,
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
            if !state.quantity.is_finite() || state.quantity.abs() <= MIN_ABS_INPUT {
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
            if quantity_delta.abs() > MIN_ABS_INPUT {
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
        let result = self.price_with_metrics(
            market,
            as_of,
            metrics,
            PricingOptions {
                retain_base_on_metric_failure: false,
                ..options
            },
        )?;
        match result.details {
            Some(ValuationDetails::Composite(details)) => Ok(details.exposures),
            _ => Err(Error::Internal(
                "composite valuation lost its exposures".into(),
            )),
        }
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
        let horizon = result.measures.get(&MetricId::ThetaPeriodDays).copied();
        let nested = match &result.details {
            Some(ValuationDetails::Composite(details)) => Some(details),
            _ => None,
        };
        let inherited = std::mem::take(&mut path.measures);
        let measures = if nested.is_some() {
            &inherited
        } else {
            &result.measures
        };
        for (id, value) in measures {
            if !requested_metric(metrics, id) {
                continue;
            }
            let failed = |error| (id.clone(), error);
            let basis = match nested {
                Some(child) => child.metric_bases.get(id).copied(),
                None => registry.metric_basis_in_market(id, instrument, pricing.market()),
            }
            .ok_or_else(|| {
                Error::Validation(format!(
                    "metric '{id}' is non-additive on leg '{}'",
                    instrument.id()
                ))
            })
            .map_err(failed)?;
            if basis.aggregation == MetricAggregation::FactorQuantity && !basis.is_additive(id) {
                continue;
            }
            risk.admit(id, basis, horizon).map_err(failed)?;
            let scaled = match basis.aggregation {
                MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney => {
                    convert_amount(
                        pricing.market(),
                        *value,
                        result.value.currency(),
                        self.spec.reporting_currency,
                        pricing.as_of(),
                    )
                    .map_err(failed)?
                }
                MetricAggregation::FactorQuantity => *value,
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
            path.measures.insert(id.clone(), scaled);
        }
        Ok(())
    }

    fn repeated_leg_ids(&self) -> BTreeSet<String> {
        fn collect<'a>(
            node: &'a CompositeInstrument,
            seen: &mut BTreeSet<&'a str>,
            repeated: &mut BTreeSet<String>,
        ) {
            for leg in &node.spec.legs {
                if !seen.insert(leg.instrument_id.as_str()) {
                    repeated.insert(leg.instrument_id.to_string());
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
            collect(self, &mut BTreeSet::new(), &mut repeated);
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
        let leg_menu: Vec<_> = metrics
            .iter()
            .filter(|id| **id != MetricId::Fx01)
            .cloned()
            .collect();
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
                    Some(Arc::from(
                        defaulted.take().unwrap_or_else(|| definition.clone_box()),
                    ))
                };
            let child = defaulted
                .as_deref()
                .or(owner.as_deref())
                .unwrap_or(definition);
            let mut menu = metrics_supported_by_leg(child, &leg_menu, pricing.options());
            if child.key() != crate::pricer::InstrumentType::Composite
                && menu.contains(&MetricId::Theta)
            {
                menu.push(MetricId::ThetaPeriodDays);
            }
            let valuation = pricing.price_leg(child, owner.as_ref(), &menu)?;
            let child_dependencies = match &valuation.provenance {
                Some(provenance) => provenance.market_dependencies.clone(),
                None => child.market_dependencies()?,
            };
            dependencies.merge(child_dependencies);
            if valuation.value.currency() != reporting {
                dependencies.add_fx_pair(valuation.value.currency(), reporting);
            }
            let quantity = state.quantity;
            let native = valuation.value;
            let amount = convert_amount(
                pricing.market(),
                native.amount(),
                native.currency(),
                reporting,
                pricing.as_of(),
            )? * quantity;
            total.add(amount)?;
            let priced = CompositeLegValuation {
                instrument_id: leg.instrument_id.clone(),
                quantity,
                native_value: Money::from_model_value(
                    native.amount() * quantity,
                    native.currency(),
                )?,
                reporting_value: Money::from_model_value(amount, reporting)?,
                valuation,
            };
            if risk.failure.is_none()
                && let Some(failure) = &priced.valuation.metric_failure
            {
                let mut failure = failure.clone();
                failure.withheld_metrics = metrics
                    .iter()
                    .filter(|id| Some(*id) != failure.metric_id.as_ref())
                    .cloned()
                    .collect();
                risk.failure = Some(failure);
            }
            let first = paths.len();
            if let Some(ValuationDetails::Composite(nested)) = &priced.valuation.details {
                for nested_path in &nested.exposures.paths {
                    let mut path = nested_path.clone();
                    path.path.insert(0, self.id().to_owned());
                    path.quantity *= quantity;
                    path.value = Money::from_model_value(
                        convert_amount(
                            pricing.market(),
                            path.value.amount(),
                            path.value.currency(),
                            reporting,
                            pricing.as_of(),
                        )? * quantity,
                        reporting,
                    )?;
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
            for path in &mut paths[first..] {
                if risk.failure.is_none()
                    && let Err(error) =
                        self.add_path_risk(pricing, &mut risk, path, &priced, child, &leg_menu)
                {
                    risk.record_failure(metrics, error, retain)?;
                }
            }
            legs.push(priced);
        }

        let value = Money::from_model_value(total.get_total()?, reporting)?;
        let mut result = ValuationResult::stamped(self.id(), pricing.as_of(), value);
        if risk.failure.is_none() {
            let batch = (|| -> ContributionResult {
                for id in &leg_menu {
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
                let mut totals = IndexMap::<&MetricId, NeumaierAccumulator>::new();
                for path in &paths {
                    for (id, value) in &path.measures {
                        totals
                            .entry(id)
                            .or_default()
                            .add(*value)
                            .map_err(|error| (id.clone(), error))?;
                    }
                }
                for (id, total) in totals {
                    let total = total.get_total().map_err(|error| (id.clone(), error))?;
                    result.measures.insert(id.clone(), total);
                }
                if metrics.contains(&MetricId::Fx01) {
                    result.measures.insert(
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
                    result.measures.insert(MetricId::ThetaPeriodDays, days);
                }
                Ok(())
            })();
            if let Err(error) = batch {
                risk.record_failure(metrics, error, retain)?;
            }
        }
        if let Some(failure) = risk.failure {
            result.metric_failure = Some(failure);
            result.measures.clear();
            risk.bases.clear();
            for path in &mut paths {
                path.measures.clear();
            }
            for leg in &mut legs {
                withhold_leg_risk(&mut leg.valuation, metrics);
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
        self.value_legs(market, as_of, |instrument| {
            // The outer pricing boundary has validated the entire tree.
            // Preserve each leg's date and scenario without revalidating subtrees.
            let effective = instrument.resolve_pricing_as_of(market, as_of);
            let (raw, currency) = instrument.base_value_raw_with_currency(market, effective)?;
            Ok((
                crate::instruments::lifecycle::apply_scenario_raw_value(instrument, raw),
                currency,
            ))
        })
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
                    oriented.and_then(|move_by| instrument.with_bumped_fx_quote(move_by))
                {
                    return bumped.value_raw_with_currency(market, as_of);
                }
            }
            instrument.value_raw_with_currency(market, as_of)
        })?;
        Ok(
            finstack_quant_valuations_core::instruments::lifecycle::apply_scenario_raw_value(
                self, raw,
            ),
        )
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
        let mut eligible = vec![false; menu.len()];
        let visit = visit_primitives(
            self,
            1.0,
            &MetricPricingOverrides::default(),
            &mut vec![self.id()],
            &mut |primitive, _, defaults, _| {
                let leg = primitive.as_dyn_instrument();
                let defaulted = instrument_with_metric_defaults(leg, defaults);
                let leg = defaulted.as_deref().unwrap_or(leg);
                let applicable = leg.applicable_metrics(menu, registry);
                for (id, admitted) in menu.iter().zip(&mut eligible) {
                    *admitted |= applicable.contains(id)
                        && registry.metric_basis(id, leg).is_some_and(|basis| {
                            basis.aggregation != MetricAggregation::PositionOnly
                        });
                }
                Ok(())
            },
        );
        if visit.is_err() {
            return Vec::new();
        }
        menu.iter()
            .zip(eligible)
            .filter_map(|(metric, admitted)| {
                let supported = if *metric == MetricId::Fx01 {
                    self.spec.fx01_pair.is_some()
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
        if let Some(pair) = self.spec.fx01_pair {
            dependencies.add_fx_pair(pair.base, pair.quote);
        }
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
        Ok(dependencies)
    }

    crate::impl_focused_pricing_overrides!();
}

crate::impl_empty_cashflow_provider!(
    CompositeInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::Placeholder
);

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
            crate::instruments::equity::spot::Equity::new("THIRD", "THIRD", Currency::USD)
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
