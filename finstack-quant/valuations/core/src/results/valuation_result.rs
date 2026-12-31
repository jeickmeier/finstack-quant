//! Valuation result schema, measures, explanations, and serialization.
//!
use super::details::ValuationDetails;
use crate::metrics::MetricId;
use finstack_quant_core::config::{ResultsMeta, results_meta};
use finstack_quant_core::dates::Date;
use finstack_quant_core::explain::ExplanationTrace;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::SchemaVersion;
use finstack_quant_models::capture::PricingCapture;

use indexmap::IndexMap;

/// An isolated risk calculation failed after the canonical model admitted PV.
///
/// The failed batch publishes none of its measures. Values already supplied
/// by the base pricer remain in [`ValuationResult::get_measures`].
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct MetricFailure {
    /// Calculator or dependency that failed, absent for a batch-wide failure.
    pub metric_id: Option<MetricId>,
    /// Other requested keys withheld atomically, in original request order.
    pub withheld_metrics: Vec<MetricId>,
    /// Typed error category, including the cause of a failed dependency.
    pub cause: finstack_quant_core::ErrorKind,
    /// Diagnostic from the selected pricer and the failing calculation.
    pub message: String,
}

finstack_quant_core::wire_fields! {
    /// Complete valuation result envelope with NPV, risk metrics, and metadata.
    ///
    /// This is the primary output structure returned by pricing operations.
    /// It contains the instrument's present value, computed risk metrics,
    /// calculation metadata, and optional explainability traces.
    ///
    /// # Interpretation Contract
    ///
    /// `ValuationResult` intentionally separates:
    ///
    /// - [`Self::value`]: the canonical present value as [`Money`], with currency
    ///   information preserved
    /// - [`Self::get_measures`]: additional scalar measures keyed by [`MetricId`]
    /// - [`Self::meta`]: execution and policy context needed to interpret the result
    ///
    /// Consumers should **not** assume every entry in `measures` is a currency amount.
    /// Measure semantics, units, bump conventions, and sign conventions are defined
    /// by [`MetricId`] and the producing API.
    ///
    /// # Structure
    ///
    /// - **Value**: Present value in the instrument's native currency
    /// - **Measures**: Risk metrics as key-value pairs (e.g., "dv01" → 500.0)
    /// - **Metadata**: Calculation context (rounding, numeric mode, timing)
    /// - **Explanation**: Optional computation trace for debugging
    /// - **Capture**: Optional paths and lattice levels from base pricing
    ///
    /// # See Also
    ///
    /// - [`crate::metrics::MetricId`] for metric meanings, units, and bump/sign conventions
    /// - [`crate::results`] for the public result-module surface
    ///
    /// # Metadata Stamping
    ///
    /// Fresh results identify the non-monetary numeric profile and package version.
    /// Only producers with evidence can record applied IO rounding, FX policy,
    /// execution mode or time.
    ///
    /// # Examples
    ///
    /// ## Basic Usage
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::results::ValuationResult;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::dates::create_date;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let as_of = create_date(2025, Month::January, 15)?;
    /// let pv = Money::from((1_000_000_i64, Currency::USD));
    ///
    /// let result = ValuationResult::stamped("BOND-001", as_of, pv);
    ///
    /// assert_eq!(result.instrument_id, "BOND-001");
    /// assert_eq!(result.value.amount(), 1_000_000.0);
    /// assert_eq!(result.value.currency(), Currency::USD);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// ## With Metrics
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::results::ValuationResult;
    /// use finstack_quant_valuations_core::metrics::MetricId;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::dates::create_date;
    /// use indexmap::IndexMap;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let as_of = create_date(2025, Month::January, 15)?;
    /// let pv = Money::from((1_000_000_i64, Currency::USD));
    ///
    /// let mut measures: IndexMap<MetricId, f64> = IndexMap::new();
    /// measures.insert(MetricId::custom("ytm"), 0.0475);
    /// measures.insert(MetricId::custom("modified_duration"), 4.25);
    /// measures.insert(MetricId::custom("dv01"), 425.0);
    ///
    /// let result = ValuationResult::stamped("BOND-001", as_of, pv)
    ///     .with_measures(measures)?;
    ///
    /// assert_eq!(result.get_metric("ytm"), Some(0.0475));
    /// assert_eq!(result.get_metric("dv01"), Some(425.0));
    /// # Ok(())
    /// # }
    /// ```
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct ValuationResult {
        /// Required wire-format schema version. Only numeric `1` is accepted.
        pub schema_version: SchemaVersion,

        /// Unique identifier for the priced instrument.
        pub instrument_id: String,

        /// Valuation date (T+0) for the calculation.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        pub as_of: Date,

        /// Present value in the instrument's native currency.
        ///
        /// This is the primary pricing output and is **always available** regardless
        /// of which metrics are requested. The PV is **not** included in the `measures`
        /// map - it is provided here as a `Money` type with full currency information.
        ///
        /// For cross-currency instruments, this may be in a different currency than
        /// the base calculation currency.
        ///
        /// # Example
        /// ```rust
        /// # use finstack_quant_valuations_core::results::ValuationResult;
        /// # use finstack_quant_core::currency::Currency;
        /// # use finstack_quant_core::money::Money;
        /// # use finstack_quant_core::dates::create_date;
        /// # use time::Month;
        /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
        /// # let as_of = create_date(2025, Month::January, 15)?;
        /// # let pv = Money::from((1_000_000_i64, Currency::USD));
        /// # let result = ValuationResult::stamped("BOND-001", as_of, pv);
        /// // PV is always in result.value, not in measures
        /// let pv_money = result.value;  // Money type
        /// let pv_amount = result.value.amount();  // f64 value
        /// let currency = result.value.currency();  // Currency type
        /// # Ok(())
        /// # }
        /// ```
        pub value: Money,

        /// Computed risk measures and financial metrics.
        ///
        /// Contains **derived risk metrics** such as DV01, Delta, Vega, etc.
        /// The present value (PV) is **not** included here - it is available
        /// in the `value` field above.
        ///
        /// Keys are strongly-typed metric IDs (serialized as strings such as
        /// "ytm", "dv01", "delta"). Use `MetricId` helpers for consistent lookups.
        ///
        /// # Interpretation
        ///
        /// Entries in this map are heterogeneous by design:
        /// - some are currency amounts (`jump_to_default`)
        /// - some are currency-per-bump sensitivities (`dv01`, `vega`, `rho`)
        /// - some are decimal rates or probabilities (`ytm`, `default_probability`)
        /// - some are ratios or counts (`tvpi_lp`, `constituent_count`)
        ///
        /// Always interpret a measure together with its [`MetricId`] contract.
        #[serde(deserialize_with = "deserialize_unique_indexmap")]
        measures: IndexMap<MetricId, f64>,

        /// Owner-declared normalization and denominator for quotes, amounts and
        /// ratios. Other measures take their unit directly from the metric key.
        #[serde(
            default,
            skip_serializing_if = "IndexMap::is_empty",
            deserialize_with = "deserialize_unique_indexmap"
        )]
        metric_conventions: IndexMap<MetricId, crate::metrics::MetricConvention>,

        /// Failure of a requested risk batch when best effort retained the admitted
        /// base valuation. Absent for successful batches and PV-only requests.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub metric_failure: Option<Box<MetricFailure>>,

        /// Optional rich model-specific pricing detail.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub details: Option<ValuationDetails>,

        /// Paths and lattice levels retained by the base pricing algorithm.
        /// Requested with [`PricingOptions::with_capture`](crate::instruments::PricingOptions::with_capture).
        /// Model values precede any scenario price adjustment recorded in `provenance`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub capture: Option<PricingCapture>,

        /// Calculation metadata and policy stamps.
        ///
        /// Missing execution facts remain unknown on restoration.
        pub meta: ResultsMeta,

        /// Optional computation explanation trace.
        ///
        /// Requested with [`PricingOptions::with_explain`](crate::instruments::PricingOptions::with_explain).
        /// The generic trace reports reconciled cashflow and recovery rows with
        /// their pre-truncation count, or an `unavailable_reason` and no rows
        /// when the optional decomposition failed. The price remains valid.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub explanation: Option<ExplanationTrace>,

        /// How the result was produced: model, requested date, declared market
        /// dependencies, scenario adjustment and sensitivity bump sizes.
        ///
        /// Stamped by the pricer registry. Absent on results constructed directly.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub provenance: Option<super::ValuationProvenance>,

        /// Pricer state handed to metric evaluation of the same request; never
        /// serialized. See [`MetricSeed`](crate::metrics::MetricSeed).
        #[serde(skip)]
        pub(crate) metric_seed: Option<std::sync::Arc<dyn crate::metrics::MetricSeed>>,
    }

    #[serde(remote = "ValuationResult", deny_unknown_fields)]
    struct ValuationResultWire;
}

fn deserialize_unique_indexmap<'de, D, K, V>(
    deserializer: D,
) -> std::result::Result<IndexMap<K, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    K: serde::Deserialize<'de> + Eq + std::hash::Hash + std::fmt::Display,
    V: serde::Deserialize<'de>,
{
    struct UniqueMapVisitor<K, V>(std::marker::PhantomData<(K, V)>);

    impl<'de, K, V> serde::de::Visitor<'de> for UniqueMapVisitor<K, V>
    where
        K: serde::Deserialize<'de> + Eq + std::hash::Hash + std::fmt::Display,
        V: serde::Deserialize<'de>,
    {
        type Value = IndexMap<K, V>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a map with unique keys")
        }

        fn visit_map<A>(self, mut access: A) -> std::result::Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut map = IndexMap::with_capacity(access.size_hint().unwrap_or(0));
            while let Some((key, value)) = access.next_entry::<K, V>()? {
                if map.contains_key(&key) {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate metric key '{key}'"
                    )));
                }
                map.insert(key, value);
            }
            Ok(map)
        }
    }

    deserializer.deserialize_map(UniqueMapVisitor(std::marker::PhantomData))
}

impl serde::Serialize for ValuationResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate_owner().map_err(serde::ser::Error::custom)?;
        ValuationResultWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ValuationResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let result = ValuationResultWire::deserialize(deserializer)?;
        ValuationResult::validate_measures(&result.measures).map_err(serde::de::Error::custom)?;
        if let Some(id) = result
            .metric_conventions
            .keys()
            .find(|id| !result.get_measures().contains_key(*id))
        {
            return Err(serde::de::Error::custom(format!(
                "convention without measure '{id}'"
            )));
        }
        result.validate_owner().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

impl ValuationResult {
    pub(crate) fn default_meta() -> &'static ResultsMeta {
        static DEFAULT_META: std::sync::OnceLock<ResultsMeta> = std::sync::OnceLock::new();
        DEFAULT_META.get_or_init(results_meta)
    }

    fn validate_owner(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;
        use finstack_quant_models::monte_carlo::results::Sampling;

        if matches!(&self.details, Some(ValuationDetails::StructuredCreditStochastic(deal))
            if deal.capture.is_some())
        {
            return Err(Error::Validation(
                "registered structured credit capture belongs on the valuation result".into(),
            ));
        }
        let Some(capture) = &self.capture else {
            return Ok(());
        };
        // A composite reports in the portfolio currency. Its observed leg is
        // in the instrument's native units, with its own estimator population.
        if capture.source.is_some() && matches!(self.details, Some(ValuationDetails::Composite(_)))
        {
            return Ok(());
        }
        let Some(count) = capture.path_count() else {
            return Ok(());
        };
        let currency = self.value.currency();
        if capture
            .paths
            .as_ref()
            .is_some_and(|data| data.currency != currency)
            || self
                .get_metric("mc_num_simulated_paths")
                .is_some_and(|legs| legs.to_bits() != (count as f64).to_bits())
        {
            return Err(Error::Validation(
                "captured currency or physical path count disagrees with the valuation".into(),
            ));
        }
        let (expected, sampling) = match &self.details {
            Some(ValuationDetails::StructuredCreditStochastic(deal)) => {
                if deal.npv.currency() != currency {
                    return Err(Error::Validation(
                        "structured credit result currency mismatch".into(),
                    ));
                }
                return deal.validate_capture(capture);
            }
            Some(ValuationDetails::RevolvingCredit(facility)) => {
                let pv = &facility.pv;
                let cost = &facility.draw_spread_attribution;
                if pv.mean.currency() != currency
                    || cost.mean.currency() != currency
                    || cost.num_paths != pv.num_paths
                    || cost.num_simulated_paths != pv.num_simulated_paths
                    || cost.sampling != pv.sampling
                {
                    return Err(Error::Validation(
                        "revolving credit estimates must share currency and sampling design".into(),
                    ));
                }
                (pv.num_simulated_paths, &pv.sampling)
            }
            Some(ValuationDetails::MonteCarlo(details)) => {
                (details.simulated_paths, &details.sampling)
            }
            _ => return Ok(()),
        };
        let block = match sampling {
            Sampling::Sobol { profile, .. } => Some(profile.points_per_replicate),
            _ => None,
        };
        if count != expected
            || capture.paths.as_ref().is_some_and(|data| {
                data.points_per_replicate != block
                    || data.paths.iter().any(|path| {
                        path.antithetic.is_some() != matches!(sampling, Sampling::Antithetic)
                    })
            })
        {
            return Err(Error::Validation(
                "captured paths disagree with the valuation sampling design".into(),
            ));
        }
        Ok(())
    }

    /// Create a basic valuation result with NPV and default metadata.
    ///
    /// Constructs a result with just the present value, using default
    /// metadata (compiled non-monetary profile and package version).
    /// For custom metadata, use [`stamped_with_meta()`](Self::stamped_with_meta).
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Unique identifier for the priced instrument
    /// * `as_of` - Valuation date
    /// * `value` - Present value in the instrument's currency
    ///
    /// # Returns
    ///
    /// `ValuationResult` with NPV and default metadata (no metrics)
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::results::ValuationResult;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::dates::create_date;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let as_of = create_date(2025, Month::January, 15)?;
    /// let pv = Money::from((1_000_000_i64, Currency::USD));
    ///
    /// let result = ValuationResult::stamped("BOND-001", as_of, pv);
    ///
    /// assert_eq!(result.instrument_id, "BOND-001");
    /// assert_eq!(result.value.amount(), 1_000_000.0);
    /// assert!(result.get_measures().is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn stamped(instrument_id: &str, as_of: Date, value: Money) -> Self {
        Self::stamped_with_meta(instrument_id, as_of, value, Self::default_meta().clone())
    }

    /// Create a valuation result with caller-provided metadata.
    ///
    /// Use this in hot paths when you already have `ResultsMeta` available
    /// to reuse a producer stamp. This is the
    /// performance-optimized constructor for repeated valuations.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Unique identifier for the priced instrument
    /// * `as_of` - Valuation date stamped onto the result for audit and replay
    /// * `value` - Present value in the instrument's currency
    /// * `meta` - Pre-constructed metadata with policy stamps
    ///
    /// # Returns
    ///
    /// `ValuationResult` with NPV and provided metadata
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::results::ValuationResult;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::dates::create_date;
    /// use finstack_quant_core::config::results_meta;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let as_of = create_date(2025, Month::January, 15)?;
    /// let pv = Money::from((1_000_000_i64, Currency::USD));
    ///
    /// // Pre-construct metadata once for batch pricing
    /// let meta = results_meta();
    ///
    /// let result = ValuationResult::stamped_with_meta("BOND-001", as_of, pv, meta);
    /// assert_eq!(result.instrument_id, "BOND-001");
    /// # Ok(())
    /// # }
    /// ```
    pub fn stamped_with_meta(
        instrument_id: &str,
        as_of: Date,
        value: Money,
        meta: ResultsMeta,
    ) -> Self {
        Self {
            schema_version: SchemaVersion::CURRENT,
            instrument_id: instrument_id.to_string(),
            as_of,
            value,
            measures: IndexMap::new(),
            metric_conventions: IndexMap::new(),
            metric_failure: None,
            details: None,
            capture: None,
            meta,
            explanation: None,
            provenance: None,
            metric_seed: None,
        }
    }

    /// Hand state computed while pricing to the metric evaluation of this
    /// request.
    ///
    /// The registry installs the seed into the metric context before the
    /// instrument seeds it, so metrics reuse the pricer's work. The seed is not
    /// serialized and does not change any reported value.
    ///
    /// # Arguments
    ///
    /// * `seed` - State produced by the pricer for this instrument, market and
    ///   valuation date.
    ///
    /// # Returns
    ///
    /// `Self` for method chaining
    #[must_use]
    pub fn with_metric_seed(
        mut self,
        seed: std::sync::Arc<dyn crate::metrics::MetricSeed>,
    ) -> Self {
        self.metric_seed = Some(seed);
        self
    }

    /// Attach an explanation trace for debugging and auditability.
    ///
    /// Explanation traces provide step-by-step computation logs showing
    /// intermediate calculations and data flow. Enable via `ExplainOpts`
    /// in configuration.
    ///
    /// # Arguments
    ///
    /// * `trace` - Explanation trace from the computation
    ///
    /// # Returns
    ///
    /// `Self` for method chaining
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::results::ValuationResult;
    /// use finstack_quant_core::explain::ExplanationTrace;
    /// # use finstack_quant_core::currency::Currency;
    /// # use finstack_quant_core::money::Money;
    /// # use finstack_quant_core::dates::create_date;
    /// # use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let as_of = create_date(2025, Month::January, 15)?;
    /// # let pv = Money::from((1_000_000_i64, Currency::USD));
    ///
    /// let trace = ExplanationTrace::new("bond_pricing",1000).expect("valid trace");
    /// // Construct diagnostic records only within the trace budget.
    ///
    /// let result = ValuationResult::stamped("BOND-001", as_of, pv)
    ///     .with_explanation(trace);
    ///
    /// assert!(result.explanation.is_some());
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_explanation(mut self, trace: ExplanationTrace) -> Self {
        self.explanation = Some(trace);
        self
    }

    /// Borrow the finite measures in publication order, in each metric's native units.
    pub fn get_measures(&self) -> &IndexMap<MetricId, f64> {
        &self.measures
    }

    /// Borrow producer-declared conventions for the normalized measures.
    pub fn get_metric_conventions(&self) -> &IndexMap<MetricId, crate::metrics::MetricConvention> {
        &self.metric_conventions
    }

    fn validate_measures(measures: &IndexMap<MetricId, f64>) -> finstack_quant_core::Result<()> {
        for (id, &value) in measures {
            crate::metrics::registry::validate_measure(id, value)?;
        }
        Ok(())
    }

    /// Publish a finite measure, dropping any previous producer convention for this key.
    ///
    /// # Arguments
    ///
    /// * `id` - Canonical metric identifier, including any curve and bucket coordinates.
    /// * `value` - Scalar in the metric's declared units. NaN and infinities fail before mutation.
    pub fn set_measure(&mut self, id: MetricId, value: f64) -> finstack_quant_core::Result<()> {
        self.update_measures([(id, Some(value))])
    }

    /// Validate a diagnostic batch before replacing or removing any of its keys.
    pub(crate) fn update_measures<const N: usize>(
        &mut self,
        changes: [(MetricId, Option<f64>); N],
    ) -> finstack_quant_core::Result<()> {
        for (id, value) in &changes {
            if let Some(value) = value {
                crate::metrics::registry::validate_measure(id, *value)?;
            }
        }
        for (id, value) in changes {
            self.metric_conventions.shift_remove(&id);
            if let Some(value) = value {
                self.measures.insert(id, value);
            } else {
                self.measures.shift_remove(&id);
            }
        }
        Ok(())
    }

    /// Remove measures and their associated conventions without reordering the remaining keys.
    ///
    /// # Arguments
    ///
    /// * `keep` - Called once per published key. Return true to retain the measure.
    pub fn retain_measures(&mut self, mut keep: impl FnMut(&MetricId) -> bool) {
        self.measures.retain(|id, _| keep(id));
        self.metric_conventions
            .retain(|id, _| self.measures.contains_key(id));
    }

    pub(crate) fn stamp_conventions(
        &mut self,
        mut convention: impl FnMut(&MetricId) -> Option<crate::metrics::MetricConvention>,
    ) {
        self.metric_conventions.clear();
        for id in self.measures.keys() {
            if let Some(value) = convention(id) {
                self.metric_conventions.insert(id.clone(), value);
            }
        }
    }

    pub(crate) fn take_measures(&mut self) -> IndexMap<MetricId, f64> {
        self.metric_conventions.clear();
        std::mem::take(&mut self.measures)
    }

    /// Validate the entire batch before merging, rejecting conflicting producers.
    ///
    /// A key already present in `self.measures` errors even when the numeric
    /// value happens to agree.
    pub(crate) fn attach_metric_measures(
        &mut self,
        batch: IndexMap<MetricId, f64>,
    ) -> finstack_quant_core::Result<()> {
        Self::validate_measures(&batch)?;
        if let Some(conflict) = batch.keys().find(|id| self.measures.contains_key(*id)) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "conflicting metric producers for '{conflict}'"
            )));
        }
        self.measures.extend(batch);
        Ok(())
    }

    /// Attach computed risk metrics to the result.
    ///
    /// Replaces any existing measures with the provided map. Metrics
    /// are keyed by [`MetricId`] values (for example `MetricId::Ytm`,
    /// `MetricId::Dv01`).
    ///
    /// # Arguments
    ///
    /// * `measures` - Ordered values in each metric's declared units. Replaces all
    ///   previous measures and clears producer conventions.
    ///
    /// # Errors
    ///
    /// Returns a metric calculation error naming the first non-finite value.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_core::results::ValuationResult;
    /// use finstack_quant_valuations_core::metrics::MetricId;
    /// use indexmap::IndexMap;
    /// # use finstack_quant_core::currency::Currency;
    /// # use finstack_quant_core::money::Money;
    /// # use finstack_quant_core::dates::create_date;
    /// # use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let as_of = create_date(2025, Month::January, 15)?;
    /// # let pv = Money::from((1_000_000_i64, Currency::USD));
    /// let mut measures = IndexMap::new();
    /// measures.insert(MetricId::custom("ytm"), 0.0475);
    /// measures.insert(MetricId::custom("modified_duration"), 4.25);
    ///
    /// let result = ValuationResult::stamped("BOND-001", as_of, pv)
    ///     .with_measures(measures)?;
    ///
    /// assert_eq!(result.get_measures().len(), 2);
    /// assert_eq!(
    ///     result.metric(MetricId::custom("ytm")),
    ///     Some(0.0475)
    /// );
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_measures(
        mut self,
        measures: IndexMap<MetricId, f64>,
    ) -> finstack_quant_core::Result<Self> {
        Self::validate_measures(&measures)?;
        self.metric_conventions.clear();
        self.measures = measures;
        Ok(self)
    }

    /// Attach rich model-specific valuation details.
    ///
    /// # Arguments
    ///
    /// * `details` - Model-specific valuation payload such as Monte Carlo
    ///   statistics or a composite leg breakdown.
    pub fn with_details(mut self, details: ValuationDetails) -> Self {
        self.details = Some(details);
        self
    }

    /// Get a metric by `MetricId`.
    ///
    /// # Arguments
    ///
    /// * `id` - Metric identifier to look up in `self.measures`.
    pub fn metric(&self, id: MetricId) -> Option<f64> {
        self.measures.get(&id).copied()
    }

    /// Get a metric by its exact string identifier.
    ///
    /// # Arguments
    /// * `key` - Canonical wire metric key, including all encoded components
    ///   for a bucketed measure. Returns `None` if the key is absent.
    pub fn get_metric(&self, key: &str) -> Option<f64> {
        self.measures.get(key).copied()
    }

    /// Named Monte Carlo estimates the pricer reported beside the value.
    ///
    /// A stochastically drawn revolving facility reports `"pv"` (the facility
    /// value) and `"draw_spread_attribution"` (the value to the lender of draws at the
    /// contractual margin against the path's fair spread), both from the same
    /// paths, each with its standard error, confidence interval and path
    /// counts in the commitment currency. Every other result returns an empty
    /// map; a single-estimate Monte Carlo pricer publishes its estimate as the
    /// `mc_*` measures instead.
    pub fn estimates(
        &self,
    ) -> IndexMap<&'static str, &finstack_quant_models::monte_carlo::results::MoneyEstimate> {
        match &self.details {
            Some(ValuationDetails::RevolvingCredit(details)) => IndexMap::from([
                ("pv", &details.pv),
                ("draw_spread_attribution", &details.draw_spread_attribution),
            ]),
            _ => IndexMap::new(),
        }
    }

    /// Return structured components and values for a composite base metric.
    ///
    /// Scalar entries stored directly under `base` are excluded. Entries are
    /// grouped by their first component (the curve) in the insertion order of
    /// [`Self::get_measures`]; within a curve, entries whose last component is a
    /// tenor label such as `3m` or `10y` run from the shortest tenor to the
    /// longest, and otherwise keep insertion order. Components are decoded
    /// with the canonical [`MetricId`] composite-key codec. Canonical key
    /// ingestion prevents aliases between coordinates.
    ///
    /// # Arguments
    ///
    /// * `base` - The composite base metric whose entries to return, for
    ///   example `bucketed_dv01` or `bucketed_cs01`; each stored key
    ///   `<base>::<components...>` contributes one row of decoded components
    ///   and its value in the metric's own units.
    pub fn metric_series(&self, base: &MetricId) -> Vec<(Vec<String>, f64)> {
        let entries: Vec<(Vec<String>, f64)> = self
            .measures
            .iter()
            .filter_map(|(key, value)| {
                key.decode_components(base)
                    .map(|components| (components, *value))
            })
            .collect();
        let mut curves: Vec<Option<&String>> = Vec::new();
        for (components, _) in &entries {
            if !curves.contains(&components.first()) {
                curves.push(components.first());
            }
        }
        let years = |components: &[String]| {
            (components.len() > 1)
                .then(|| components.last())
                .flatten()?
                .parse::<finstack_quant_core::dates::Tenor>()
                .ok()
                .map(|tenor| tenor.to_years_approx())
        };
        let mut ordered = Vec::with_capacity(entries.len());
        for curve in curves {
            let mut group: Vec<(Vec<String>, f64)> = entries
                .iter()
                .filter(|(components, _)| components.first() == curve)
                .cloned()
                .collect();
            if group
                .iter()
                .all(|(components, _)| years(components).is_some())
            {
                group.sort_by(|a, b| {
                    years(&a.0)
                        .unwrap_or_default()
                        .total_cmp(&years(&b.0).unwrap_or_default())
                });
            }
            ordered.extend(group);
        }
        ordered
    }

    /// Measure keys ranked by case-folded similarity to `id`, best first.
    ///
    /// Used to build actionable "did you mean" diagnostics when a lookup
    /// misses; the ranking is the same one unknown-metric errors use.
    ///
    /// # Arguments
    ///
    /// * `id` - The key the caller asked for (any case, in canonical wire form).
    /// * `limit` - Maximum number of keys returned.
    pub fn closest_metric_keys(&self, id: &str, limit: usize) -> Vec<String> {
        crate::metrics::closest_metric_names(id, self.measures.keys().map(MetricId::as_str), limit)
    }

    /// Unit family of every measure, keyed by wire metric key.
    ///
    /// Producer declarations take precedence for contract quotes. Other
    /// composite keys inherit their base unit. Undeclared custom metrics report
    /// [`MetricUnit::Unknown`](crate::metrics::MetricUnit::Unknown). Order
    /// follows `measures` insertion order.
    pub fn metric_units(&self) -> IndexMap<String, crate::metrics::MetricUnit> {
        self.measures
            .keys()
            .map(|key| {
                let unit = self
                    .metric_conventions
                    .get(key)
                    .map_or_else(|| key.unit(), |c| c.unit);
                (key.to_string(), unit)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::explain::ExplanationTrace;
    use finstack_quant_core::money::Money;
    use indexmap::IndexMap;
    use time::macros::date;

    #[test]
    fn revolver_restoration_compares_streams_with_both_estimates() {
        use crate::results::RevolvingCreditValuationDetails;
        use finstack_quant_models::monte_carlo::{estimate::Estimate, results::MoneyEstimate};
        let paired = |value| {
            MoneyEstimate::from_estimate(
                Estimate::new(value, 0., (value, value), 8).with_num_simulated_paths(16),
                Currency::USD,
            )
            .unwrap()
        };
        let mut result = ValuationResult::stamped(
            "REV",
            date!(2026 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
        )
        .with_details(ValuationDetails::RevolvingCredit(
            RevolvingCreditValuationDetails {
                pv: paired(100.),
                draw_spread_attribution: paired(-1.),
            },
        ));
        result.capture = Some(PricingCapture {
            streamed_paths: 16,
            ..Default::default()
        });
        let valid = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<ValuationResult>(valid.clone()).is_ok());
        for (pointer, replacement) in [
            ("/capture/streamed_paths", serde_json::json!(1)),
            ("/value/currency", serde_json::json!("CAD")),
            (
                "/details/data/draw_spread_attribution",
                serde_json::to_value(MoneyEstimate::deterministic(Money::from((
                    -1_i64,
                    Currency::USD,
                ))))
                .unwrap(),
            ),
        ] {
            let mut bad = valid.clone();
            *bad.pointer_mut(pointer).unwrap() = replacement;
            assert!(
                serde_json::from_value::<ValuationResult>(bad).is_err(),
                "{pointer}"
            );
        }
        result.capture.as_mut().unwrap().streamed_paths = 8;
        assert!(serde_json::to_value(&result).is_err());
        result.capture = Some(PricingCapture::failed("export interrupted"));
        assert!(serde_json::to_value(&result).is_ok());
    }

    #[test]
    fn composite_paths_remain_in_native_leg_currency() {
        use crate::results::composite::{CompositeExposureReport, CompositeValuationDetails};
        use finstack_quant_models::capture::{CapturedPath, PathRecorder, PathRequest};
        let date = date!(2025 - 01 - 15);
        let mut recorder = PathRecorder::new(
            PathRequest::sample(1, 31),
            8,
            Currency::CAD,
            "GBM",
            &["spot"],
        )
        .unwrap();
        for id in 0..8 {
            let mut path = CapturedPath::new(id);
            path.point(0., &[100.], None);
            path.point(1., &[101.], None);
            recorder.push(path);
        }
        let mut capture = recorder.finish();
        assert!(capture.paths.is_some());
        let mut result =
            ValuationResult::stamped("Basket", date, Money::from((100_i64, Currency::USD)));
        result.capture = Some(capture.clone());
        assert!(serde_json::to_value(&result).is_err());
        capture.source = Some("Canadian leg".into());
        result.capture = Some(capture);
        result.details = Some(ValuationDetails::Composite(CompositeValuationDetails {
            state_effective_date: date,
            reporting_currency: Currency::USD,
            resolved_legs: vec![],
            weighting_inputs: IndexMap::new(),
            leg_results: vec![],
            metric_bases: IndexMap::new(),
            exposures: CompositeExposureReport {
                reporting_currency: Currency::USD,
                paths: vec![],
                aggregates: vec![],
            },
        }));
        let wire = serde_json::to_value(result).unwrap();
        assert!(serde_json::from_value::<ValuationResult>(wire).is_ok());
    }

    #[test]
    fn get_metric_matches_only_the_exact_canonical_wire_key() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::Dv01, 1.0);
        measures.insert(MetricId::composite(&MetricId::Pv01, &["USD-OIS"]), 2.0);
        measures.insert(MetricId::custom("pv01::EUR_x2dOIS"), 3.0);
        let result = ValuationResult::stamped(
            "K",
            date!(2025 - 01 - 15),
            Money::from((0_i64, Currency::USD)),
        )
        .with_measures(measures)
        .expect("finite measures");

        assert_eq!(result.get_metric("dv01"), Some(1.0));
        assert_eq!(result.get_metric("pv01::USD-OIS"), Some(2.0));
        assert_eq!(result.get_metric("pv01::USD_x2dOIS"), None);
        assert_eq!(result.get_metric("pv01::EUR_x5fx2dOIS"), Some(3.0));
        assert_eq!(result.get_metric("pv01::GBP-OIS"), None);
        assert_eq!(result.get_metric("dv02"), None);
        assert_eq!(
            result.closest_metric_keys("DV01", 1),
            vec!["dv01".to_string()]
        );

        let units = result.metric_units();
        assert_eq!(units["dv01"], crate::metrics::MetricUnit::Currency);
        assert_eq!(units["pv01::USD-OIS"], crate::metrics::MetricUnit::Currency);
    }

    #[test]
    fn get_metric_is_exact_and_accessors_return_option_or_result() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::Dv01, 12.5);
        measures.insert(MetricId::custom("dv01_extra"), 99.0);

        let result = ValuationResult::stamped(
            "TEST",
            date!(2025 - 01 - 02),
            Money::from((1_i64, Currency::USD)),
        )
        .with_measures(measures)
        .expect("finite measures");

        assert_eq!(result.get_metric("dv01"), Some(12.5));
        assert_eq!(result.get_metric("dv01_extra"), Some(99.0));
        assert_eq!(result.get_metric("dv"), None);
        assert_eq!(result.metric(MetricId::Dv01), Some(12.5));
        assert_eq!(result.metric(MetricId::Cs01), None);
    }

    #[test]
    fn metric_series_decodes_components_in_measure_insertion_order() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::BucketedDv01, -3.0);
        measures.insert(
            MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "10y"]),
            -1.0,
        );
        measures.insert(MetricId::composite(&MetricId::Cs01, &["ACME"]), 8.0);
        measures.insert(
            MetricId::composite(&MetricId::BucketedDv01, &["EUR/USD", ""]),
            -2.0,
        );

        let result = ValuationResult::stamped(
            "SERIES",
            date!(2025 - 01 - 02),
            Money::from((1_i64, Currency::USD)),
        )
        .with_measures(measures)
        .expect("finite measures");

        assert_eq!(
            result.metric_series(&MetricId::BucketedDv01),
            vec![
                (vec!["USD-OIS".to_string(), "10y".to_string()], -1.0),
                (vec!["EUR/USD".to_string(), String::new()], -2.0),
            ]
        );
    }

    #[test]
    fn metric_series_preserves_distinct_literal_escape_labels() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::custom("bucketed_dv01::curve-ray"), -1.0);
        measures.insert(MetricId::custom("bucketed_dv01::curve_x2dray"), -2.0);
        measures.insert(MetricId::custom("bucketed_dv01::curve_xray"), -3.0);

        let result = ValuationResult::stamped(
            "LEGACY-SERIES",
            date!(2025 - 01 - 02),
            Money::from((1_i64, Currency::USD)),
        )
        .with_measures(measures)
        .expect("finite measures");

        assert_eq!(
            result.metric_series(&MetricId::BucketedDv01),
            vec![
                (vec!["curve-ray".to_string()], -1.0),
                (vec!["curve_x2dray".to_string()], -2.0),
                (vec!["curve_xray".to_string()], -3.0),
            ]
        );
    }

    #[test]
    fn metric_series_preserves_nested_literal_escape_labels() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::custom("bucketed_dv01::curve-ray"), -1.0);
        measures.insert(MetricId::custom("bucketed_dv01::curve_x2dray"), -2.0);
        measures.insert(MetricId::custom("bucketed_dv01::curve_x5fx2dray"), -3.0);

        let result = ValuationResult::stamped(
            "TRANSITIVE-LEGACY-SERIES",
            date!(2025 - 01 - 02),
            Money::from((1_i64, Currency::USD)),
        )
        .with_measures(measures)
        .expect("finite measures");

        assert_eq!(
            result.metric_series(&MetricId::BucketedDv01),
            vec![
                (vec!["curve-ray".to_string()], -1.0),
                (vec!["curve_x2dray".to_string()], -2.0),
                (vec!["curve_x5fx2dray".to_string()], -3.0),
            ]
        );
    }

    #[test]
    fn stamped_with_meta_round_trips_config_metadata_fields() {
        let as_of = date!(2025 - 01 - 15);
        let pv = Money::from((1_i64, Currency::USD));
        let stamped = ValuationResult::stamped_with_meta("CFG-1", as_of, pv, results_meta());
        assert_eq!(stamped.instrument_id, "CFG-1");
        assert_eq!(
            stamped.meta.get_numeric_mode(),
            finstack_quant_core::config::NUMERIC_MODE_F64
        );
    }

    #[test]
    fn serde_roundtrip_keeps_explanation() {
        let as_of = date!(2025 - 02 - 01);
        let pv = Money::from((10_i64, Currency::EUR));
        let trace = ExplanationTrace::new("unit", 1000).expect("valid trace");
        let original = ValuationResult::stamped("TR", as_of, pv).with_explanation(trace);
        let json = serde_json::to_string(&original).expect("valuation result should serialize");
        let back = serde_json::from_str::<ValuationResult>(&json)
            .expect("valuation result should deserialize");
        assert!(back.explanation.is_some());
    }

    #[test]
    fn credit_derivative_details_serialize_canonical_model_key() {
        use super::super::details::CreditDerivativeValuationDetails;
        use crate::pricer::ModelKey;
        let details = CreditDerivativeValuationDetails {
            model_key: ModelKey::HazardRate,
            integration_method: Some("isda_standard_model".to_string()),
        };

        let json = serde_json::to_value(details).expect("details should serialize");
        assert_eq!(json["model_key"], "hazard_rate");
    }

    #[test]
    fn attach_metric_measures_rejects_conflicting_producers_even_with_equal_values() {
        let mut result = ValuationResult::stamped(
            "CONFLICT",
            date!(2025 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
        );
        result
            .set_measure(MetricId::ZSpread, 25.0)
            .expect("model measure");

        let mut competing = IndexMap::new();
        competing.insert(MetricId::ZSpread, 25.0);
        let err = result
            .attach_metric_measures(competing)
            .expect_err("conflicting producer must error even when values agree");
        assert!(err.to_string().contains("z_spread"));
    }

    #[test]
    fn deserialize_rejects_duplicate_measure_keys() {
        let result = ValuationResult::stamped(
            "DUP-KEY",
            date!(2025 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
        );
        let raw = serde_json::to_string(&result).expect("serialize");
        let with_dup = raw.replace(
            "\"measures\":{}",
            "\"measures\":{\"dv01\":1.0,\"dv01\":2.0}",
        );
        assert_ne!(raw, with_dup);
        let err = serde_json::from_str::<ValuationResult>(&with_dup)
            .expect_err("duplicate JSON measure keys must be rejected");
        assert!(err.to_string().contains("duplicate"));
    }
}
