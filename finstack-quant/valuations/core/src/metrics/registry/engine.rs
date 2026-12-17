//! Metric registry and dependency-ordered computation engine.

use crate::metrics::MetricConvention;
use crate::metrics::ids::MetricId;
use crate::metrics::traits::{MetricCalculator, MetricContext};

use crate::pricer::InstrumentType;
use finstack_quant_core::FxHashMap;
use std::sync::Arc;

struct Cs01PrefetchGuard<'a> {
    context: &'a mut MetricContext,
    prev_requested: (bool, bool),
}

impl<'a> Cs01PrefetchGuard<'a> {
    fn enter(
        context: &'a mut MetricContext,
        metric_ids: &[MetricId],
        instrument_type: InstrumentType,
    ) -> Self {
        let prev_requested = context.requested_cs01;
        let has_cs01 = metric_ids.contains(&MetricId::Cs01);
        let has_bucketed_cs01 = metric_ids.contains(&MetricId::BucketedCs01);
        context.requested_cs01 = (has_cs01, has_bucketed_cs01);
        #[cfg(not(target_arch = "wasm32"))]
        if instrument_type == InstrumentType::Bond && (has_cs01 || has_bucketed_cs01) {
            crate::metrics::sensitivities::cs01::try_prefetch_bond_cs01(
                context,
                has_cs01,
                has_bucketed_cs01,
            );
        }
        #[cfg(target_arch = "wasm32")]
        let _ = instrument_type;
        Self {
            context,
            prev_requested,
        }
    }
}

impl Drop for Cs01PrefetchGuard<'_> {
    fn drop(&mut self) {
        self.context.requested_cs01 = self.prev_requested;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(batch) = self.context.prefetched_cs01.take() {
            batch.wait_until_finished();
        }
    }
}

/// Error returned when a default or instrument-specific metric calculator already owns a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "Duplicate metric registration for metric={metric}{}",
    instrument.map_or(String::new(), |value| format!(" instrument={value}"))
)]
pub struct DuplicateMetricRegistration {
    /// Metric identifier that already has a calculator.
    pub metric: MetricId,
    /// Instrument-specific collision, or `None` for a default calculator.
    pub instrument: Option<InstrumentType>,
}

/// Registry for metric calculators.
///
/// Manages metric calculators with dependency resolution, caching, and batch
/// computation. Also handles which metrics apply to which instrument types.
///
/// # Key Features
///
/// - **Calculator management**: Register and retrieve metric calculators
/// - **Dependency resolution**: Automatic computation ordering based on dependencies
/// - **Instrument applicability**: Metrics can be restricted to specific instrument types
/// - **Batch computation**: Compute multiple metrics efficiently
///
/// See unit tests and `examples/` for usage.
#[derive(Clone)]
pub struct MetricRegistry {
    entries: FxHashMap<MetricId, MetricEntry>,
    allow_overwrite: bool,
}

pub(crate) fn validate_measure(
    metric_id: &MetricId,
    value: f64,
) -> finstack_quant_core::Result<()> {
    if value.is_finite() {
        return Ok(());
    }
    Err(finstack_quant_core::Error::MetricCalculationFailed {
        metric_id: metric_id.as_str().to_owned(),
        cause: Box::new(finstack_quant_core::Error::Validation(format!(
            "metric output must be finite, got {value}"
        ))),
    })
}

/// Linear measure basis declared by the instrument's metric owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(schemars::JsonSchema)]
pub enum MetricAggregation {
    /// Monetary value or P&L in the producing instrument's value currency.
    NativeMoney,
    /// Monetary period total with the companion realized theta horizon.
    ThetaPeriodMoney,
    /// Quantity of the underlying identified by the qualified metric key.
    FactorQuantity,
    /// Scales with the position, but lacks a common factor or summable unit.
    PositionOnly,
}

/// Financial experiment underlying a sensitivity in its published unit.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ShockBasis {
    /// The metric key and unit already identify the experiment.
    None,
    /// One basis point on all selected curves, with no rate quote replay.
    DirectRate,
    /// One basis point on discount curves with projection rates held fixed.
    DiscountRate,
    /// One basis point on projection curves with discount rates held fixed.
    ForwardRate,
    /// Each selected curve moves by one basis point in a separate reprice.
    PerCurveRate,
    /// One basis point on input rate quotes, with a rebuilt curve.
    RateQuote,
    /// Downward primary quote shift with dependent projection curves refitted.
    /// This has the opposite orientation to upward quote P&L.
    PrimaryQuoteDown,
    /// Downward shift of term cash and basis quotes at fixed overnight rates.
    BasisQuoteDown,
    /// One basis point on the yield to the selected workout.
    WorkoutYield,
    /// One basis point on rates with the bond's option-adjusted spread fixed.
    CallableOas,
    /// One basis point on par CDS quotes with hazard recalibration. The only
    /// market credit spread shock on a hazard curve.
    ParSpread,
    /// One basis point on the bond's discount spread.
    ZSpread,
    /// One basis point on the option-adjusted spread itself.
    OptionAdjustedSpread,
    /// Credit-index spread risk implied by the reference spread duration in years.
    IndexSpreadDuration,
    /// One basis point on the hazard intensity, with no quote replay. A
    /// diagnostic for testing, not a market shock.
    HazardRate,
}

/// Unit and shock declaration for one emitted metric key. The key carries
/// the factor coordinates, and theta's companion supplies its horizon.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct MetricBasis {
    /// How signed holding size and reporting FX apply to this output.
    pub aggregation: MetricAggregation,
    /// Financial experiment that must agree before amounts can be combined.
    pub shock: ShockBasis,
}

impl MetricBasis {
    /// Describe one linear output for position sizing and aggregation.
    ///
    /// # Arguments
    ///
    /// * `aggregation` - Whether the output is money, an underlying quantity or a holding-only value.
    /// * `shock` - Sensitivity convention, or `ShockBasis::None` for an unambiguous key.
    pub const fn new(aggregation: MetricAggregation, shock: ShockBasis) -> Self {
        Self { aggregation, shock }
    }

    /// Whether this emitted key contains enough information to form a total.
    ///
    /// # Arguments
    ///
    /// * `id` - Full output key, including the underlying coordinate for quantities.
    pub fn is_additive(&self, id: &MetricId) -> bool {
        match self.aggregation {
            MetricAggregation::PositionOnly => false,
            MetricAggregation::FactorQuantity => id
                .as_str()
                .split("::")
                .nth(1)
                .is_some_and(|factor| !factor.is_empty() && factor != "_empty"),
            MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney => true,
        }
    }
}

// A calculator and its unit declaration have the same lifetime. Replacing
// an owner cannot leave a stale declaration in a parallel registry.
#[derive(Clone)]
struct MetricOwner {
    calculator: Arc<dyn MetricCalculator>,
    basis: Option<MetricBasis>,
    convention: MetricConvention,
}

#[derive(Clone, Default)]
struct MetricEntry {
    default: Option<MetricOwner>,
    per_instrument: FxHashMap<InstrumentType, MetricOwner>,
}

impl MetricEntry {
    fn get_for(&self, instrument_type: InstrumentType) -> Option<&MetricOwner> {
        self.per_instrument
            .get(&instrument_type)
            .or(self.default.as_ref())
    }

    fn applies_to(&self, instrument_type: InstrumentType) -> bool {
        self.get_for(instrument_type).is_some()
    }

    fn install(&mut self, id: &MetricId, owner: MetricOwner, applicable_to: &[InstrumentType]) {
        if applicable_to.is_empty() {
            self.default = Some(owner);
        } else {
            for instrument_type in applicable_to {
                self.per_instrument.insert(
                    *instrument_type,
                    MetricOwner {
                        convention: id.convention_for(*instrument_type),
                        ..owner.clone()
                    },
                );
            }
        }
    }
}

impl MetricRegistry {
    /// Creates a new empty registry.
    ///
    /// See unit tests and `examples/` for usage.
    pub fn new() -> Self {
        Self {
            entries: FxHashMap::default(),
            allow_overwrite: false,
        }
    }

    pub(crate) fn set_allow_overwrite(&mut self, allow: bool) {
        self.allow_overwrite = allow;
    }
}

impl Default for MetricRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricRegistry {
    /// Register a metric calculator with explicit ID and applicability.
    ///
    /// The owner takes the key's sizing and shock declaration from
    /// [`MetricId::basis`] and resolves the instrument's quote convention.
    ///
    /// Duplicate default or instrument-specific registrations return
    /// [`DuplicateMetricRegistration`] without mutation. Use
    /// [`Self::replace_metric`] for intentional overwrites.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique metric identifier.
    /// * `calculator` - Metric calculation implementation.
    /// * `applicable_to` - Instrument types for this calculator; empty means
    ///   the default calculator for every instrument.
    pub fn register_metric(
        &mut self,
        id: MetricId,
        calculator: Arc<dyn MetricCalculator>,
        applicable_to: &[InstrumentType],
    ) -> std::result::Result<(), DuplicateMetricRegistration> {
        let basis = id.basis();
        let convention = id.convention();
        self.register_owner(
            id,
            MetricOwner {
                calculator,
                basis,
                convention,
            },
            applicable_to,
        )
    }

    fn register_owner(
        &mut self,
        id: MetricId,
        owner: MetricOwner,
        applicable_to: &[InstrumentType],
    ) -> std::result::Result<(), DuplicateMetricRegistration> {
        let duplicate_instrument = self.entries.get(&id).and_then(|entry| {
            if applicable_to.is_empty() {
                entry.default.as_ref().map(|_| None)
            } else {
                applicable_to
                    .iter()
                    .find(|instrument_type| entry.per_instrument.contains_key(instrument_type))
                    .copied()
                    .map(Some)
            }
        });
        if let Some(instrument) = duplicate_instrument {
            if !self.allow_overwrite {
                return Err(DuplicateMetricRegistration {
                    metric: id,
                    instrument,
                });
            }
            tracing::error!(
                metric = %id,
                ?instrument,
                "duplicate built-in metric registration overwritten"
            );
        }
        self.entries
            .entry(id.clone())
            .or_default()
            .install(&id, owner, applicable_to);
        Ok(())
    }

    /// Register a calculator whose output scales differently from the key's
    /// canonical declaration, or under a custom key, which is declared here.
    ///
    /// # Arguments
    ///
    /// * `id` - Stable metric identifier with its published convention.
    /// * `calculator` - Owner implementation of the declared measure.
    /// * `applicable_to` - Instrument types covered by the declaration. An empty
    ///   slice declares the policy on the universal calculator.
    /// * `aggregation` - How callers may scale and total this owner's values;
    ///   `None` declares a value that does not scale with holding size. The
    ///   shock stays the key's canonical one.
    pub fn register_metric_as(
        &mut self,
        id: MetricId,
        calculator: Arc<dyn MetricCalculator>,
        applicable_to: &[InstrumentType],
        aggregation: Option<MetricAggregation>,
    ) -> std::result::Result<(), DuplicateMetricRegistration> {
        let shock = id.basis().map_or(ShockBasis::None, |basis| basis.shock);
        let basis = aggregation.map(|aggregation| MetricBasis::new(aggregation, shock));
        let convention = id.convention();
        self.register_owner(
            id,
            MetricOwner {
                calculator,
                basis,
                convention,
            },
            applicable_to,
        )
    }

    fn output_owner(&self, id: &MetricId, instrument_type: InstrumentType) -> Option<&MetricOwner> {
        self.entries
            .get(id)
            .and_then(|entry| entry.get_for(instrument_type))
            .or_else(|| {
                let (name, _) = id.as_str().split_once("::")?;
                self.entries.get(name)?.get_for(instrument_type)
            })
    }

    /// Resolve the structural declaration under the product's risk settings.
    ///
    /// # Arguments
    ///
    /// * `id` - Requested or emitted key, with any qualified factor coordinates.
    /// * `instrument` - Product whose holding conventions and registered calculator own this output.
    pub fn metric_basis(
        &self,
        id: &MetricId,
        instrument: &dyn crate::instruments::Instrument,
    ) -> Option<MetricBasis> {
        instrument.metric_basis(self, id)
    }

    /// Resolve the basis of a priced output against its original market.
    ///
    /// # Arguments
    ///
    /// * `id` - Emitted metric key, including any factor or bucket coordinates.
    /// * `instrument` - Product that produced the value with this registry.
    /// * `market` - Pricing snapshot used to select direct versus recalibrated shocks.
    pub fn metric_basis_in_market(
        &self,
        id: &MetricId,
        instrument: &dyn crate::instruments::Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> Option<MetricBasis> {
        self.basis_resolver(instrument, market)(id)
    }

    /// Resolve one result's keys in emission order, sharing rate curve discovery
    /// across buckets owned by the same calculator.
    ///
    /// # Arguments
    ///
    /// * `ids` - Emitted keys including qualified series coordinates. Undeclared keys are omitted.
    /// * `instrument` - Original product supplying structural risk conventions for every key.
    /// * `market` - Pricing snapshot whose calibration recipes determine the active shocks.
    pub fn metric_bases_in_market<'a>(
        &self,
        ids: impl Iterator<Item = &'a MetricId>,
        instrument: &dyn crate::instruments::Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> indexmap::IndexMap<MetricId, MetricBasis> {
        let mut resolve = self.basis_resolver(instrument, market);
        let mut bases = indexmap::IndexMap::with_capacity(ids.size_hint().0);
        for id in ids {
            if let Some(basis) = resolve(id) {
                bases.insert(id.clone(), basis);
            }
        }
        bases
    }

    fn basis_resolver<'a>(
        &'a self,
        instrument: &'a dyn crate::instruments::Instrument,
        market: &'a finstack_quant_core::market_data::context::MarketContext,
    ) -> impl FnMut(&MetricId) -> Option<MetricBasis> + 'a {
        // Cache only the market-dependent shock, never the key-specific
        // declaration. An exact override selects a different calculator.
        let mut last_rate = None;
        move |id| {
            let mut basis = instrument.metric_basis_in_market(self, id, market)?;
            if basis.shock == ShockBasis::DirectRate
                && let Some(owner) = self.output_owner(id, instrument.key())
            {
                let calculator = &owner.calculator;
                basis.shock = match last_rate {
                    Some((previous, shock)) if Arc::ptr_eq(previous, calculator) => shock,
                    _ => {
                        let shock = calculator.rate_shock_basis(instrument, market)?;
                        last_rate = Some((calculator, shock));
                        shock
                    }
                };
            }
            Some(basis)
        }
    }

    /// Structural declaration for the default pricing convention of a product type.
    ///
    /// # Arguments
    ///
    /// * `id` - Metric key whose base selects a registered owner.
    /// * `instrument_type` - Product type controlling the calculator declaration.
    pub fn declared_basis(
        &self,
        id: &MetricId,
        instrument_type: InstrumentType,
    ) -> Option<MetricBasis> {
        self.output_owner(id, instrument_type)?.basis
    }

    /// Resolve the unit and quote scale from the calculator that owns the output.
    ///
    /// # Arguments
    ///
    /// * `id` - Canonical measure key, including any factor coordinates.
    /// * `instrument_type` - Producer whose registration defines this output.
    pub fn declared_convention(
        &self,
        id: &MetricId,
        instrument_type: InstrumentType,
    ) -> Option<MetricConvention> {
        Some(self.output_owner(id, instrument_type)?.convention)
    }

    /// Return producer-specific interpretations that differ from the generic key.
    ///
    /// # Arguments
    ///
    /// * `id` - Base or qualified metric whose producer overrides are requested.
    pub fn convention_overrides(
        &self,
        id: &MetricId,
    ) -> std::collections::BTreeMap<String, MetricConvention> {
        let standard = id.convention();
        self.entries
            .get(id.base_str())
            .into_iter()
            .flat_map(|entry| &entry.per_instrument)
            .filter(|(_, owner)| owner.convention != standard)
            .map(|(kind, owner)| (kind.to_string(), owner.convention))
            .collect()
    }

    /// Deliberately replace metric registrations for tests or controlled overrides.
    ///
    /// The replacement declares no sizing: the caller's calculator need not
    /// keep the convention of the owner it replaces.
    ///
    /// # Arguments
    ///
    /// * `id` - Canonical metric identifier whose registration is replaced.
    /// * `calculator` - Calculator installed for the selected metric and instrument scope.
    /// * `applicable_to` - Instrument types receiving the calculator. An empty slice
    ///   replaces the metric's default calculator.
    pub fn replace_metric(
        &mut self,
        id: MetricId,
        calculator: Arc<dyn MetricCalculator>,
        applicable_to: &[InstrumentType],
    ) {
        self.entries.entry(id.clone()).or_default().install(
            &id,
            MetricOwner {
                convention: id.convention(),
                calculator,
                basis: None,
            },
            applicable_to,
        );
    }

    /// Checks if a metric is registered.
    ///
    /// # Arguments
    /// * `id` - Metric ID to check
    ///
    /// # Returns
    /// `true` if the metric is registered, `false` otherwise
    ///
    /// See unit tests and `examples/` for usage.
    pub fn has_metric(&self, id: MetricId) -> bool {
        self.entries.contains_key(&id)
    }

    /// Resolve caller-supplied metric names against this registry.
    ///
    /// Each name resolves to its standard [`MetricId`] when it is one; any
    /// other name resolves only when this registry has a calculator for it
    /// (for example the registry-only ids the standard registry lists, such as
    /// `accrued_interest`). A name that is neither is rejected, so a typo never
    /// degrades silently into an uncomputable custom metric.
    ///
    /// # Arguments
    ///
    /// * `names` - Metric identifier strings in caller order; the result keeps
    ///   that order and any duplicates.
    ///
    /// # Returns
    ///
    /// One resolved [`MetricId`] per name.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::UnknownMetric`] (from
    /// `MetricId::parse_strict`, listing the closest standard ids) for the
    /// first name that is neither a standard id nor registered here, and the
    /// parse error for a name whose composite encoding is malformed.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::metrics::MetricId;
    /// use finstack_quant_valuations_core::pricer::Family;
    ///
    /// // The universal registry resolves the standard ids it registers.
    /// let registry = Family::unregistered().metrics();
    /// let names = ["theta".to_string(), "carry_total".to_string()];
    /// let ids = registry.resolve_metric_ids(&names)?;
    /// assert_eq!(ids[0], MetricId::Theta);
    /// assert!(registry.resolve_metric_ids(&["theta1".to_string()]).is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn resolve_metric_ids(
        &self,
        names: &[String],
    ) -> finstack_quant_core::Result<Vec<MetricId>> {
        names
            .iter()
            .map(|name| self.resolve_metric_id(name))
            .collect()
    }

    pub(crate) fn resolve_metric_id(&self, name: &str) -> finstack_quant_core::Result<MetricId> {
        MetricId::parse_strict(name).or_else(|strict_error| {
            let registered: MetricId = name.parse()?;
            if self.has_metric(registered.clone()) {
                Ok(registered)
            } else {
                Err(strict_error)
            }
        })
    }

    /// Gets a list of all registered metric IDs.
    ///
    /// # Returns
    /// Vector of all registered metric IDs
    ///
    /// See unit tests and `examples/` for usage.
    pub fn available_metrics(&self) -> Vec<MetricId> {
        let mut v: Vec<MetricId> = self.entries.keys().cloned().collect();
        v.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        v
    }

    /// Gets metrics applicable to a specific instrument type.
    ///
    /// Returns all metrics that either apply to all instruments (empty applicability)
    /// or specifically apply to the given instrument type.
    ///
    /// # Arguments
    /// * `instrument_type` - Type of instrument (e.g., "Bond", "IRS")
    ///
    /// # Returns
    /// Vector of metric IDs applicable to the instrument type
    ///
    /// See unit tests and `examples/` for usage.
    pub fn metrics_for_instrument(&self, instrument_type: InstrumentType) -> Vec<MetricId> {
        let mut v: Vec<MetricId> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.applies_to(instrument_type))
            .map(|(id, _)| id.clone())
            .collect();
        v.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        v
    }

    /// Checks if a metric is applicable to a specific instrument type.
    ///
    /// A metric is applicable if it's registered and either applies to all
    /// instruments (empty applicability list) or specifically applies to
    /// the given instrument type.
    ///
    /// # Arguments
    /// * `metric_id` - Metric ID to check
    /// * `instrument_type` - Type of instrument (e.g., "Bond", "IRS")
    ///
    /// # Returns
    /// `true` if the metric is applicable, `false` otherwise
    ///
    /// See unit tests and `examples/` for usage.
    pub fn is_applicable(&self, metric_id: &MetricId, instrument_type: InstrumentType) -> bool {
        self.entries
            .get(metric_id)
            .map(|entry| entry.applies_to(instrument_type))
            .unwrap_or(false)
    }

    /// Narrow a candidate metric list to the entries this registry can produce
    /// for one instrument type.
    ///
    /// [`Self::compute`] is strict: it rejects anything requested that has no
    /// calculator for the instrument. That is the right behavior for a
    /// caller-chosen list, but an engine that evaluates a fixed *superset*
    /// against heterogeneous instruments — a composite's legs, a standard Greek
    /// set, an attribution menu — wants the supported part of that superset
    /// instead. Such callers narrow here, so dropping the rest is a visible
    /// decision at the call site rather than a silent filter inside pricing.
    ///
    /// # Arguments
    ///
    /// * `metric_ids` - Candidate identifiers, in caller order; the returned
    ///   subset preserves that order and keeps duplicates as given.
    /// * `instrument_type` - Instrument type whose registered calculators
    ///   decide which candidates survive.
    ///
    /// # Returns
    ///
    /// The candidates for which [`Self::is_applicable`] holds. An empty result
    /// means this registry can produce none of them for `instrument_type`.
    pub fn applicable_subset(
        &self,
        metric_ids: &[MetricId],
        instrument_type: InstrumentType,
    ) -> Vec<MetricId> {
        metric_ids
            .iter()
            .filter(|metric_id| self.is_applicable(metric_id, instrument_type))
            .cloned()
            .collect()
    }

    /// Gets registered metrics organized by [`crate::metrics::ids::MetricGroup`].
    ///
    /// Returns only groups that have at least one registered metric. Within
    /// each group, metrics are sorted alphabetically. Useful for building
    /// discovery UIs and documentation.
    pub fn available_metrics_grouped(
        &self,
    ) -> Vec<(crate::metrics::ids::MetricGroup, Vec<MetricId>)> {
        crate::metrics::ids::MetricGroup::ALL
            .iter()
            .filter_map(|group| {
                let mut members: Vec<MetricId> = group
                    .metrics()
                    .iter()
                    .filter(|m| self.entries.contains_key(*m))
                    .cloned()
                    .collect();
                if members.is_empty() {
                    None
                } else {
                    members.sort_by(|a, b| a.as_str().cmp(b.as_str()));
                    Some((*group, members))
                }
            })
            .collect()
    }

    /// Computes specific metrics with dependency resolution in strict mode.
    ///
    /// Handles dependency resolution, ordering, caching of intermediate results,
    /// and strict error handling. Metrics are computed in the correct order based
    /// on their dependencies, and results are cached in the context.
    ///
    /// **This method is strict.** Unregistered and non-applicable requests are
    /// rejected up front, before any calculator runs, so the reported failure
    /// does not depend on dependency ordering; a calculator that then fails
    /// aborts the call as well. The returned map therefore holds a value for
    /// every requested identifier or the call returns an error — a requested
    /// metric is never silently omitted. Callers that legitimately tolerate
    /// partial support across heterogeneous instruments must narrow
    /// `metric_ids` themselves, for example with [`Self::is_applicable`].
    ///
    /// # Arguments
    /// * `metric_ids` - Metric identifiers to compute, in caller order. Every
    ///   entry must be registered and have a calculator for the context's
    ///   instrument type, unless the context already carries a value a pricer
    ///   seeded for it. The first entry failing that test decides the error.
    /// * `context` - Metric context containing instrument and market data.
    ///   Its `computed` map both satisfies already-seeded requests and receives
    ///   every value produced here, including intermediate dependencies.
    ///
    /// # Returns
    /// FxHashMap mapping metric IDs to computed values.
    ///
    /// # Errors
    /// Returns an error if:
    /// - Any requested metric is not registered (`Error::UnknownMetric`)
    /// - Any metric is not applicable to the instrument type (`Error::MetricNotApplicable`)
    /// - Any metric calculation fails (`Error::MetricCalculationFailed`)
    /// - Circular dependencies are detected (`Error::CircularDependency`)
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricRegistry};
    /// # fn example(registry: &MetricRegistry, mut context: MetricContext) -> finstack_quant_core::Result<()> {
    /// // Strict mode (default): fails fast on any error
    /// let metrics = vec![MetricId::Dv01, MetricId::Convexity];
    /// let results = registry.compute(&metrics, &mut context)?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// See unit tests and `examples/` for usage.
    pub fn compute(
        &self,
        metric_ids: &[MetricId],
        context: &mut MetricContext,
    ) -> finstack_quant_core::Result<FxHashMap<MetricId, f64>> {
        let _span = tracing::debug_span!(
            "metric_registry.compute",
            metric_count = metric_ids.len(),
            instrument_type = %context.instrument.key(),
        )
        .entered();

        let instrument_type = context.instrument.key();
        self.reject_unsupported(metric_ids, instrument_type, context)?;
        if metric_ids.is_empty() {
            return Ok(FxHashMap::default());
        }
        if metric_ids.len() == 1 {
            let metric_id = &metric_ids[0];
            if let Some(&value) = context.computed.get(metric_id) {
                validate_measure(metric_id, value)?;
                let mut results = FxHashMap::with_capacity_and_hasher(1, Default::default());
                results.insert(metric_id.clone(), value);
                return Ok(results);
            }
            if let Some(owner) = self
                .entries
                .get(metric_id)
                .and_then(|entry| entry.get_for(instrument_type))
                && owner.calculator.dynamic_dependencies(context).is_empty()
            {
                let value = owner.calculator.calculate(context).map_err(|err| {
                    finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: metric_id.as_str().to_string(),
                        cause: Box::new(err),
                    }
                })?;
                validate_measure(metric_id, value)?;
                context.computed.insert(metric_id.clone(), value);
                let mut results = FxHashMap::with_capacity_and_hasher(1, Default::default());
                results.insert(metric_id.clone(), value);
                return Ok(results);
            }
        }
        let prefetch_guard = Cs01PrefetchGuard::enter(context, metric_ids, instrument_type);
        let context = &mut *prefetch_guard.context;
        let all_independent = metric_ids.iter().all(|id| {
            context.computed.contains_key(id)
                || self
                    .entries
                    .get(id)
                    .and_then(|entry| entry.get_for(instrument_type))
                    .is_none_or(|owner| owner.calculator.dynamic_dependencies(context).is_empty())
        });

        if all_independent {
            for metric_id in metric_ids {
                if let Some(&value) = context.computed.get(metric_id) {
                    validate_measure(metric_id, value)?;
                    continue;
                }
                let Some(owner) = self
                    .entries
                    .get(metric_id)
                    .and_then(|entry| entry.get_for(instrument_type))
                else {
                    continue;
                };
                let value = owner.calculator.calculate(context).map_err(|err| {
                    finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: metric_id.as_str().to_string(),
                        cause: Box::new(err),
                    }
                })?;
                validate_measure(metric_id, value)?;
                context.computed.insert(metric_id.clone(), value);
            }
        } else {
            let order = self.resolve_dependencies(metric_ids, instrument_type, context)?;

            // Compute metrics in dependency order (consume order to avoid cloning
            // MetricId). Requested identifiers were already accepted above; entries
            // reached here without a calculator are dependencies pulled in by the
            // topological sort, which are skipped rather than rejected.
            for metric_id in order.into_iter() {
                if let Some(&value) = context.computed.get(&metric_id) {
                    validate_measure(&metric_id, value)?;
                    continue;
                }

                let Some(owner) = self
                    .entries
                    .get(&metric_id)
                    .and_then(|entry| entry.get_for(instrument_type))
                else {
                    continue;
                };

                let value = owner.calculator.calculate(context).map_err(|err| {
                    finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: metric_id.as_str().to_string(),
                        cause: Box::new(err),
                    }
                })?;
                validate_measure(&metric_id, value)?;
                context.computed.insert(metric_id, value);
            }
        }

        // Return only the requested metrics
        let mut results = FxHashMap::with_capacity_and_hasher(metric_ids.len(), Default::default());
        for id in metric_ids {
            if let Some(&value) = context.computed.get(id) {
                validate_measure(id, value)?;
                results.insert(id.clone(), value);
            }
        }

        Ok(results)
    }

    pub(crate) fn compute_into(
        &self,
        metric_ids: &[MetricId],
        context: &mut MetricContext,
        measures: &mut indexmap::IndexMap<MetricId, f64>,
    ) -> finstack_quant_core::Result<()> {
        let _span = tracing::debug_span!(
            "metric_registry.compute_into",
            metric_count = metric_ids.len(),
            instrument_type = %context.instrument.key(),
        )
        .entered();

        if metric_ids.is_empty() {
            return Ok(());
        }
        let instrument_type = context.instrument.key();
        if metric_ids.len() == 1 {
            let metric_id = &metric_ids[0];
            if let Some(&value) = context.computed.get(metric_id) {
                validate_measure(metric_id, value)?;
                measures.reserve(1);
                measures.insert(metric_id.clone(), value);
                return Ok(());
            }
            let Some(entry) = self.entries.get(metric_id) else {
                return Err(finstack_quant_core::Error::UnknownMetric {
                    metric_id: metric_id.as_str().to_string(),
                    available: crate::metrics::ids::closest_metric_names(
                        metric_id.as_str(),
                        self.available_metrics().iter().map(MetricId::as_str),
                        crate::metrics::ids::MAX_METRIC_SUGGESTIONS,
                    ),
                });
            };
            let Some(owner) = entry.get_for(instrument_type) else {
                return Err(finstack_quant_core::Error::MetricNotApplicable {
                    metric_id: metric_id.as_str().to_string(),
                    instrument_type: instrument_type.to_string(),
                });
            };
            if owner.calculator.dynamic_dependencies(context).is_empty() {
                let value = owner.calculator.calculate(context).map_err(|err| {
                    finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: metric_id.as_str().to_string(),
                        cause: Box::new(err),
                    }
                })?;
                validate_measure(metric_id, value)?;
                measures.reserve(1);
                measures.insert(metric_id.clone(), value);
                return Ok(());
            }
        } else {
            self.reject_unsupported(metric_ids, instrument_type, context)?;
        }

        let prefetch_guard = Cs01PrefetchGuard::enter(context, metric_ids, instrument_type);
        let context = &mut *prefetch_guard.context;
        let all_independent = metric_ids.iter().all(|id| {
            context.computed.contains_key(id)
                || self
                    .entries
                    .get(id)
                    .and_then(|entry| entry.get_for(instrument_type))
                    .is_none_or(|owner| owner.calculator.dynamic_dependencies(context).is_empty())
        });

        if all_independent {
            for metric_id in metric_ids {
                if let Some(&value) = context.computed.get(metric_id) {
                    validate_measure(metric_id, value)?;
                    continue;
                }
                let Some(owner) = self
                    .entries
                    .get(metric_id)
                    .and_then(|entry| entry.get_for(instrument_type))
                else {
                    continue;
                };
                let value = owner.calculator.calculate(context).map_err(|err| {
                    finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: metric_id.as_str().to_string(),
                        cause: Box::new(err),
                    }
                })?;
                validate_measure(metric_id, value)?;
                context.computed.insert(metric_id.clone(), value);
            }
        } else {
            let order = self.resolve_dependencies(metric_ids, instrument_type, context)?;
            for metric_id in order.into_iter() {
                if let Some(&value) = context.computed.get(&metric_id) {
                    validate_measure(&metric_id, value)?;
                    continue;
                }
                let Some(owner) = self
                    .entries
                    .get(&metric_id)
                    .and_then(|entry| entry.get_for(instrument_type))
                else {
                    continue;
                };
                let value = owner.calculator.calculate(context).map_err(|err| {
                    finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: metric_id.as_str().to_string(),
                        cause: Box::new(err),
                    }
                })?;
                validate_measure(&metric_id, value)?;
                context.computed.insert(metric_id, value);
            }
        }

        measures.reserve(metric_ids.len());
        for id in metric_ids {
            if let Some(&value) = context.computed.get(id) {
                validate_measure(id, value)?;
                measures.insert(id.clone(), value);
            }
        }
        Ok(())
    }

    /// Reject requested metrics this registry cannot produce for the
    /// instrument, before any calculator runs.
    ///
    /// Running this ahead of computation keeps the reported failure
    /// deterministic: an unsupported request is reported as such rather than
    /// being masked by whichever other requested metric happened to be
    /// evaluated first in dependency order.
    ///
    /// # Arguments
    ///
    /// * `metric_ids` - Metric identifiers the caller explicitly requested, in
    ///   caller order; the first unsupported entry in that order decides the
    ///   error. Dependencies pulled in later are not checked here, because a
    ///   calculator may declare optional dependencies it tolerates missing.
    /// * `instrument_type` - Instrument type whose registered calculators
    ///   decide applicability; it also appears verbatim in the error message.
    /// * `context` - Metric context whose `computed` map is consulted first: a
    ///   value a pricer already seeded satisfies the request on its own and
    ///   needs no registered calculator.
    ///
    /// # Errors
    ///
    /// Returns `Error::UnknownMetric`, carrying the closest registered names,
    /// when an identifier has no entry at all, and
    /// `Error::MetricNotApplicable`, naming both the metric and
    /// `instrument_type`, when an entry exists but exposes no calculator for
    /// this instrument type.
    fn reject_unsupported(
        &self,
        metric_ids: &[MetricId],
        instrument_type: InstrumentType,
        context: &MetricContext,
    ) -> finstack_quant_core::Result<()> {
        for metric_id in metric_ids {
            if context.computed.contains_key(metric_id) {
                continue;
            }
            let Some(entry) = self.entries.get(metric_id) else {
                return Err(finstack_quant_core::Error::UnknownMetric {
                    metric_id: metric_id.as_str().to_string(),
                    available: crate::metrics::ids::closest_metric_names(
                        metric_id.as_str(),
                        self.available_metrics().iter().map(MetricId::as_str),
                        crate::metrics::ids::MAX_METRIC_SUGGESTIONS,
                    ),
                });
            };
            if !entry.applies_to(instrument_type) {
                return Err(finstack_quant_core::Error::MetricNotApplicable {
                    metric_id: metric_id.as_str().to_string(),
                    instrument_type: instrument_type.to_string(),
                });
            }
        }
        Ok(())
    }

    /// Resolves dependencies and returns computation order.
    ///
    /// Uses topological sorting to ensure dependencies are computed first.
    /// This prevents circular dependencies and ensures efficient computation.
    ///
    /// Missing metrics or unavailable calculators are gracefully skipped without
    /// causing the entire resolution to fail. Errors are only raised for
    /// circular dependencies.
    ///
    /// # Arguments
    /// * `metric_ids` - Vector of metric IDs to resolve dependencies for
    /// * `instrument_type` - Type of instrument (for calculator lookup)
    ///
    /// # Returns
    /// Vector of metric IDs in dependency order (dependencies first)
    ///
    /// # Errors
    /// Returns `Error::CircularDependency` if circular dependencies are detected
    fn resolve_dependencies(
        &self,
        metric_ids: &[MetricId],
        instrument_type: InstrumentType,
        context: &MetricContext,
    ) -> finstack_quant_core::Result<Vec<MetricId>> {
        let mut state = TopoSortState {
            visited: finstack_quant_core::FxHashSet::default(),
            temp_mark: finstack_quant_core::FxHashSet::default(),
            order: Vec::new(),
            path: Vec::new(),
        };

        for id in metric_ids {
            // Propagate errors (especially circular dependencies)
            self.visit_metric(id.clone(), instrument_type, context, &mut state)?;
        }

        Ok(state.order)
    }

    /// DFS visit for topological sort with cycle detection.
    ///
    /// Builds the dependency path during recursion to provide detailed
    /// circular dependency diagnostics.
    fn visit_metric(
        &self,
        id: MetricId,
        instrument_type: InstrumentType,
        context: &MetricContext,
        state: &mut TopoSortState,
    ) -> finstack_quant_core::Result<()> {
        if state.visited.contains(&id) {
            return Ok(());
        }

        if state.temp_mark.contains(&id) {
            // Cycle: `id` is already on `path`; push again and slice from its first occurrence.
            state.path.push(id.clone());
            let cycle_start = state
                .path
                .iter()
                .position(|m| m == &id)
                .unwrap_or(state.path.len() - 1);
            let cycle_path: Vec<String> = state.path[cycle_start..]
                .iter()
                .map(|m| m.as_str().to_string())
                .collect();

            return Err(finstack_quant_core::Error::CircularDependency { path: cycle_path });
        }

        state.temp_mark.insert(id.clone());
        state.path.push(id.clone());

        // If metric not found or not applicable, just skip it gracefully
        if let Some(entry) = self.entries.get(&id)
            && let Some(owner) = entry.get_for(instrument_type)
        {
            // Context-aware so calculators whose dependency set varies with
            // instrument overrides (e.g. Breakeven's sensitivity metric)
            // declare what they actually read from `context.computed`.
            let deps = owner.calculator.dynamic_dependencies(context);
            for dep_id in deps.iter() {
                // Propagate errors from dependencies
                self.visit_metric(dep_id.clone(), instrument_type, context, state)?;
            }
        }

        state.temp_mark.remove(&id);
        state.path.pop();
        state.visited.insert(id.clone());
        // Move id into order (last use)
        state.order.push(id);

        Ok(())
    }
}

/// Mutable traversal state for the dependency topological sort.
///
/// Bundled into one struct so [`MetricRegistry::visit_metric`] stays within a
/// sane argument count as it recurses.
struct TopoSortState {
    /// Metrics already emitted to `order`.
    visited: finstack_quant_core::FxHashSet<MetricId>,
    /// Metrics on the current DFS stack, for cycle detection.
    temp_mark: finstack_quant_core::FxHashSet<MetricId>,
    /// Resolved computation order, dependencies first.
    order: Vec<MetricId>,
    /// Current DFS path, for circular-dependency diagnostics.
    path: Vec<MetricId>,
}
