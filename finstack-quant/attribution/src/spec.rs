//! JSON specification and execution framework for attribution.
//!
//! Provides serializable specs for defining complete attribution runs in JSON,
//! with stable schemas and deterministic round-trip serialization.

use crate::model_params::ModelParamsSnapshot;
use crate::{AttributionMethod, CreditFactorDetailOptions, ExecutionPolicy, PnlAttribution};
use finstack_quant_core::{
    Result,
    config::{FinstackConfig, ResultsMeta},
    currency::Currency,
    dates::Date,
    market_data::context::MarketContextState,
};
use finstack_quant_factor::credit::hierarchy::CreditFactorModel;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::metrics::MetricId;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Exact schema marker accepted by attribution envelopes.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum AttributionSchema {
    /// The sole supported attribution contract.
    #[serde(rename = "finstack_quant.attribution/1")]
    Attribution,
}

/// Top-level envelope for attribution specifications.
///
/// Mirrors the calibration and instrument envelope patterns with schema versioning
/// and strict field validation for long-term JSON stability.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AttributionEnvelope {
    /// Schema version identifier (currently "finstack_quant.attribution/1")
    pub schema: AttributionSchema,
    /// The attribution specification
    pub attribution: AttributionSpec,
}

impl AttributionEnvelope {
    /// Create a new attribution envelope with the current schema version.
    ///
    /// # Arguments
    ///
    /// * `attribution` - Complete single-run attribution specification to wrap
    ///   in the current persistence envelope.
    pub fn new(attribution: AttributionSpec) -> Self {
        Self {
            schema: AttributionSchema::Attribution,
            attribution,
        }
    }

    /// Parse a serialized attribution envelope.
    ///
    /// # Arguments
    ///
    /// * `json` - `finstack_quant.attribution/1` envelope JSON; unknown fields
    ///   and unsupported schema markers are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] (message prefixed
    /// `invalid attribution envelope JSON:`) when `json` does not deserialize.
    pub fn from_json(json: &str) -> Result<Self> {
        serde_json::from_str(json).map_err(|e| {
            finstack_quant_core::Error::Validation(format!(
                "invalid attribution envelope JSON: {e}"
            ))
        })
    }

    /// Serialize the attribution request in its canonical wire format.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the envelope cannot be represented as JSON.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "cannot serialize attribution envelope: {error}"
            ))
        })
    }
}

/// Execute a versioned attribution request and return its result envelope.
///
/// # Arguments
///
/// * `envelope` - Complete request containing the instrument, market snapshots,
///   as-of dates and attribution method.
///
/// # Errors
///
/// Propagates the input, market and computation errors documented by
/// [`AttributionSpec::execute`].
pub fn attribute_pnl_envelope(envelope: &AttributionEnvelope) -> Result<AttributionResultEnvelope> {
    let result = envelope.attribution.execute()?;
    Ok(AttributionResultEnvelope::new(result))
}

/// Attribution specification for a single P&L attribution run.
///
/// Contains all data needed to perform attribution: instrument, market snapshots,
/// dates, and methodology.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "json-schema",
    derive(schemars::JsonSchema),
    schemars(deny_unknown_fields)
)]
pub struct AttributionSpec {
    /// Instrument payload to attribute, without its instrument envelope.
    pub instrument: InstrumentJson,
    /// Shared markets, dates, method and execution options. This flattened
    /// input receives every field other than `instrument` and rejects unknown ones.
    #[serde(flatten)]
    pub inputs: AttributionInputs,
}

/// Shared inputs for single-instrument and order-preserving batch attribution.
///
/// Carries the same market, date and method fields as an attribution specification,
/// without requiring a dummy instrument for a batch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AttributionInputs {
    /// Market context at T₀
    pub market_t0: MarketContextState,
    /// Market context at T₁
    pub market_t1: MarketContextState,
    /// Dates, method and execution controls, flattened on the wire.
    #[serde(flatten)]
    pub options: AttributionOptions,
}

/// Dates, methodology and execution controls shared by both market representations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AttributionOptions {
    /// Valuation date at T₀
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub as_of_t0: Date,
    /// Valuation date at T₁
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub as_of_t1: Date,
    /// Attribution methodology
    pub method: AttributionMethod,
    /// Optional model parameters at T₀ (for attributing parameter changes)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_params_t0: Option<ModelParamsSnapshot>,
    /// Optional configuration overrides (defaults to FinstackConfig::default())
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<AttributionConfig>,
    /// Optional calibrated credit factor model. When present (and the
    /// instrument has a recognizable issuer + credit-curve exposure), the
    /// returned `PnlAttribution` carries a `credit_factor_detail` field with
    /// generic / per-level / adder P&L additively decomposing
    /// `credit_curves_pnl`. Parallel and waterfall populate the detail via
    /// the reprice cascade; metrics-based and Taylor back-solve it after
    /// the linear decomposition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_factor_model: Option<Box<CreditFactorModel>>,
    /// Detail/payload options for `credit_factor_detail`. Inert when
    /// `credit_factor_model` is `None`.
    #[serde(default)]
    pub credit_factor_detail_options: CreditFactorDetailOptions,
    /// Option to compute all 36 cross-factor pairs when enabled
    #[serde(default)]
    pub full_cross_attribution: bool,
}

/// Default for [`AttributionConfig::strict_validation`] on the spec/execution
/// path used for official reports: factor pricing errors propagate instead of
/// being zeroed into residual.
pub(crate) const DEFAULT_STRICT_VALIDATION: bool = true;

/// Optional configuration for attribution runs.
///
/// Allows overriding default tolerances and metrics for attribution calculations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AttributionConfig {
    /// Absolute tolerance for residual validation (optional)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance_abs: Option<f64>,
    /// Percentage tolerance for residual validation (optional)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance_pct: Option<f64>,
    /// Metrics to compute for metrics-based attribution (optional)
    /// If not provided, a default set will be used
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Vec<String>>,
    /// Strict validation mode. When omitted, official spec/execution reports
    /// default to `true` so factor pricing errors fail closed instead of
    /// being zeroed into residual. Set to `false` only for diagnostic runs
    /// that must complete with a soft-failed factor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict_validation: Option<bool>,
    /// Rounding scale override (number of decimal places)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding_scale: Option<u32>,
    /// Rate bump size in basis points for sensitivities
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_bump_bp: Option<f64>,
    /// Optional reporting currency for the attribution output.
    ///
    /// When supplied and different from the instrument's native pricing
    /// currency, the per-instrument attribution is computed in native
    /// currency and then translated to `target_currency` via
    /// [`crate::translate_to_target_currency`]. The translation:
    ///
    /// - converts every aggregate factor amount at `market_t1`'s FX,
    /// - emits a new `fx_translation_pnl` field that captures the FX move
    ///   applied to the opening position (`val_t0 × ΔFX`),
    /// - stamps `meta.fx_policy.target_currency` so downstream consumers know the
    ///   report is in a non-native currency.
    ///
    /// When `None` (the default), the attribution stays in
    /// `val_t1.currency()`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_currency: Option<Currency>,
    /// Controls whether attribution's per-factor repricings run in parallel.
    ///
    /// Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
    /// [`ExecutionPolicy::Parallel`] only when the caller is not already
    /// parallelizing an outer portfolio or batch loop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_policy: Option<ExecutionPolicy>,
}

impl AttributionOptions {
    /// Create shared attribution options with the default optional controls.
    ///
    /// # Arguments
    ///
    /// * `as_of_t0` - Opening valuation date.
    /// * `as_of_t1` - Closing valuation date, on or after the opening date.
    /// * `method` - Factor decomposition to run for every instrument.
    pub fn new(as_of_t0: Date, as_of_t1: Date, method: AttributionMethod) -> Self {
        Self {
            as_of_t0,
            as_of_t1,
            method,
            model_params_t0: None,
            config: None,
            credit_factor_model: None,
            credit_factor_detail_options: CreditFactorDetailOptions::default(),
            full_cross_attribution: false,
        }
    }

    pub(crate) fn build_finstack_config(
        &self,
        instrument_currency: Option<Currency>,
    ) -> Result<FinstackConfig> {
        let mut config = FinstackConfig::default();

        if let Some(ref cfg) = self.config {
            if let Some(scale) = cfg.rounding_scale
                && let Some(ccy) = instrument_currency
            {
                config.rounding.output_scale.set_scale(ccy, scale)?;
                config.rounding.ingest_scale.set_scale(ccy, scale)?;
            }
            if let Some(rate_bump_bp) = cfg.rate_bump_bp {
                config.extensions.insert(
                    "valuations.sensitivities.v1",
                    json!({ "rate_bump_bp": rate_bump_bp }),
                )?;
            }
        }

        Ok(config)
    }
}

/// Default set of metrics for metrics-based attribution.
///
/// Delegates to [`AttributionMethod::required_metrics`] on the `MetricsBased` variant.
pub fn default_attribution_metrics() -> Vec<MetricId> {
    AttributionMethod::MetricsBased.required_metrics()
}

/// Validate an attribution specification JSON payload and return it canonicalized.
///
/// This is the canonical validation entry point shared by the Python and WASM
/// bindings. It deserializes the input against the strict
/// [`AttributionEnvelope`] schema (unknown fields denied), applies the same
/// schema-version gate that [`attribute_pnl_envelope`] relies on — so a
/// payload that validates here cannot later be rejected at execution for a
/// version mismatch — and re-serializes the envelope to compact canonical JSON.
///
/// # Arguments
///
/// * `json` - JSON-serialized [`AttributionEnvelope`] to validate.
///
/// # Returns
///
/// The canonical compact JSON re-serialization of the validated envelope.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when `json` is malformed,
/// violates the exact envelope schema, or carries an unsupported schema
/// version marker, and [`finstack_quant_core::Error::Internal`] if the
/// validated envelope cannot be re-serialized.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_attribution::validate_attribution_json;
///
/// // An empty object is missing every required envelope field.
/// assert!(validate_attribution_json("{}").is_err());
/// ```
pub fn validate_attribution_json(json: &str) -> Result<String> {
    let envelope = AttributionEnvelope::from_json(json)?;
    serde_json::to_string(&envelope).map_err(|e| {
        finstack_quant_core::Error::Internal(format!(
            "failed to re-serialize validated attribution envelope: {e}"
        ))
    })
}

/// Complete attribution result with P&L attribution and metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AttributionResult {
    /// P&L attribution with factor decomposition
    pub attribution: PnlAttribution,
    /// Results metadata (timestamp, version, rounding context, etc.)
    pub results_meta: ResultsMeta,
}

/// Top-level envelope for attribution results.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AttributionResultEnvelope {
    /// Schema version identifier.
    ///
    /// Deserialization rejects unknown versions instead of silently
    /// re-interpreting them as the current result contract.
    pub schema: AttributionSchema,
    /// The attribution result
    pub result: AttributionResult,
}

impl AttributionResultEnvelope {
    /// Create a new result envelope with the current schema version.
    ///
    /// # Arguments
    ///
    /// * `result` - Completed attribution result and execution metadata to
    ///   wrap in the current persistence envelope.
    pub fn new(result: AttributionResult) -> Self {
        Self {
            schema: AttributionSchema::Attribution,
            result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::create_date;
    use finstack_quant_core::money::Money;
    use time::Month;

    #[test]
    fn test_attribution_envelope_roundtrip() {
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

        let bond = Bond::fixed(
            "TEST-BOND",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            create_date(2024, Month::January, 1).expect("Valid test date"),
            create_date(2034, Month::January, 1).expect("Valid test date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .unwrap();

        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(bond),
            inputs: crate::AttributionInputs {
                market_t0: MarketContextState {
                    schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                    curves: vec![],
                    fx: None,
                    surfaces: vec![],
                    prices: std::collections::BTreeMap::new(),
                    series: vec![],
                    inflation_indices: vec![],
                    dividends: vec![],
                    credit_indices: vec![],
                    fx_delta_vol_surfaces: vec![],
                    vol_cubes: vec![],
                    hierarchy: None,
                },
                market_t1: MarketContextState {
                    schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                    curves: vec![],
                    fx: None,
                    surfaces: vec![],
                    prices: std::collections::BTreeMap::new(),
                    series: vec![],
                    inflation_indices: vec![],
                    dividends: vec![],
                    credit_indices: vec![],
                    fx_delta_vol_surfaces: vec![],
                    vol_cubes: vec![],
                    hierarchy: None,
                },
                options: crate::AttributionOptions {
                    as_of_t0: create_date(2025, Month::January, 1).expect("Valid test date"),
                    as_of_t1: create_date(2025, Month::January, 2).expect("Valid test date"),
                    method: AttributionMethod::Parallel,
                    model_params_t0: None,
                    config: None,
                    credit_factor_model: None,
                    credit_factor_detail_options: CreditFactorDetailOptions::default(),
                    full_cross_attribution: false,
                },
            },
        };

        let envelope = AttributionEnvelope::new(spec);
        let json = serde_json::to_string_pretty(&envelope)
            .expect("JSON serialization should succeed in test");
        let parsed: AttributionEnvelope =
            serde_json::from_str(&json).expect("JSON deserialization should succeed in test");

        let mut value = serde_json::to_value(&envelope).unwrap();
        assert!(value["attribution"].get("inputs").is_none());
        value["attribution"]["unknown_option"] = true.into();
        assert!(serde_json::from_value::<AttributionEnvelope>(value).is_err());
        let mut shared = serde_json::to_value(&envelope.attribution.inputs).unwrap();
        shared["unknown_option"] = true.into();
        assert!(serde_json::from_value::<AttributionInputs>(shared).is_err());
        assert_eq!(parsed.schema, AttributionSchema::Attribution);
        assert_eq!(
            parsed.attribution.inputs.options.as_of_t0,
            envelope.attribution.inputs.options.as_of_t0
        );
        assert_eq!(
            parsed.attribution.inputs.options.as_of_t1,
            envelope.attribution.inputs.options.as_of_t1
        );
    }

    #[test]
    fn test_attribution_config_optional_fields() {
        let config = AttributionConfig {
            tolerance_abs: Some(0.01),
            tolerance_pct: Some(0.001),
            metrics: None,
            strict_validation: Some(true),
            rounding_scale: None,
            rate_bump_bp: None,
            target_currency: None,
            execution_policy: None,
        };

        let json =
            serde_json::to_value(&config).expect("JSON value conversion should succeed in test");
        assert!(json.get("tolerance_abs").is_some());
        assert!(json.get("tolerance_pct").is_some());
        assert!(json.get("strict_validation").is_some());
        // metrics should not be present when None
        assert!(json.get("metrics").is_none());
    }

    #[test]
    fn test_attribution_envelope_json_envelope_trait() {
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

        let bond = Bond::fixed(
            "TEST-BOND",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            create_date(2024, Month::January, 1).expect("Valid test date"),
            create_date(2034, Month::January, 1).expect("Valid test date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("Bond::fixed should succeed with valid parameters");

        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(bond),
            inputs: crate::AttributionInputs {
                market_t0: MarketContextState {
                    schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                    curves: vec![],
                    fx: None,
                    surfaces: vec![],
                    prices: std::collections::BTreeMap::new(),
                    series: vec![],
                    inflation_indices: vec![],
                    dividends: vec![],
                    credit_indices: vec![],
                    fx_delta_vol_surfaces: vec![],
                    vol_cubes: vec![],
                    hierarchy: None,
                },
                market_t1: MarketContextState {
                    schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                    curves: vec![],
                    fx: None,
                    surfaces: vec![],
                    prices: std::collections::BTreeMap::new(),
                    series: vec![],
                    inflation_indices: vec![],
                    dividends: vec![],
                    credit_indices: vec![],
                    fx_delta_vol_surfaces: vec![],
                    vol_cubes: vec![],
                    hierarchy: None,
                },
                options: crate::AttributionOptions {
                    as_of_t0: create_date(2025, Month::January, 1).expect("Valid test date"),
                    as_of_t1: create_date(2025, Month::January, 2).expect("Valid test date"),
                    method: AttributionMethod::Parallel,
                    model_params_t0: None,
                    config: None,
                    credit_factor_model: None,
                    credit_factor_detail_options: CreditFactorDetailOptions::default(),
                    full_cross_attribution: false,
                },
            },
        };

        let envelope = AttributionEnvelope::new(spec);

        // Test serde round-trip
        let json = serde_json::to_string_pretty(&envelope).expect("to_json should succeed");
        assert!(json.contains("finstack_quant.attribution/1"));

        let parsed =
            serde_json::from_str::<AttributionEnvelope>(&json).expect("from_json should succeed");
        assert_eq!(parsed.schema, AttributionSchema::Attribution);
        assert_eq!(
            parsed.attribution.inputs.options.as_of_t0,
            envelope.attribution.inputs.options.as_of_t0
        );

        let reader = std::io::Cursor::new(json.as_bytes());
        let parsed_from_reader = serde_json::from_reader::<_, AttributionEnvelope>(reader)
            .expect("from_reader should succeed");
        assert_eq!(parsed_from_reader.schema, AttributionSchema::Attribution);
    }

    #[test]
    fn validate_attribution_json_roundtrips_and_gates_schema() {
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

        let bond = Bond::fixed(
            "TEST-BOND",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            create_date(2024, Month::January, 1).expect("Valid test date"),
            create_date(2034, Month::January, 1).expect("Valid test date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("Bond::fixed should succeed with valid parameters");

        let market = MarketContextState::try_from(
            &finstack_quant_core::market_data::context::MarketContext::new(),
        )
        .expect("coherent market snapshot");
        let spec = AttributionSpec {
            instrument: InstrumentJson::Bond(bond),
            inputs: crate::AttributionInputs {
                market_t0: market.clone(),
                market_t1: market,
                options: crate::AttributionOptions {
                    as_of_t0: create_date(2025, Month::January, 1).expect("Valid test date"),
                    as_of_t1: create_date(2025, Month::January, 2).expect("Valid test date"),
                    method: AttributionMethod::Parallel,
                    model_params_t0: None,
                    config: None,
                    credit_factor_model: None,
                    credit_factor_detail_options: CreditFactorDetailOptions::default(),
                    full_cross_attribution: false,
                },
            },
        };
        let envelope = AttributionEnvelope::new(spec);
        let pretty =
            serde_json::to_string_pretty(&envelope).expect("envelope should serialize in test");

        // Valid envelope: canonical compact JSON comes back and re-parses.
        let canonical = validate_attribution_json(&pretty).expect("valid envelope must validate");
        assert!(canonical.contains("finstack_quant.attribution/1"));
        assert!(!canonical.contains('\n'), "canonical form is compact");
        let reparsed: AttributionEnvelope =
            serde_json::from_str(&canonical).expect("canonical output must re-parse");
        assert_eq!(reparsed.schema, AttributionSchema::Attribution);

        // Malformed and empty payloads are rejected as validation errors.
        for bad in ["not json", "{}"] {
            let err = validate_attribution_json(bad).expect_err("must reject invalid JSON");
            assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
        }

        // Wrong schema version marker is rejected (gate is applied on ingest).
        let wrong_version = pretty.replace(
            "finstack_quant.attribution/1",
            "finstack_quant.attribution/999",
        );
        let err = validate_attribution_json(&wrong_version)
            .expect_err("unsupported schema versions must be rejected");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
    }

    #[test]
    fn test_attribution_result_envelope_json_envelope_trait() {
        use finstack_quant_core::config::ResultsMeta;

        let total = Money::from((1000_i64, Currency::USD));
        let attribution = PnlAttribution::new(
            total,
            "TEST-BOND",
            create_date(2025, Month::January, 1).expect("Valid test date"),
            create_date(2025, Month::January, 2).expect("Valid test date"),
            AttributionMethod::Parallel,
        );

        let result = AttributionResult {
            attribution,
            results_meta: ResultsMeta::default(),
        };

        let envelope = AttributionResultEnvelope::new(result);

        // Test serde round-trip
        let json = serde_json::to_string_pretty(&envelope).expect("to_json should succeed");
        assert!(json.contains("finstack_quant.attribution/1"));

        let parsed = serde_json::from_str::<AttributionResultEnvelope>(&json)
            .expect("from_json should succeed");
        assert_eq!(parsed.schema, AttributionSchema::Attribution);
        assert_eq!(
            parsed.result.attribution.total_pnl,
            envelope.result.attribution.total_pnl
        );

        let reader = std::io::Cursor::new(json.as_bytes());
        let parsed_from_reader = serde_json::from_reader::<_, AttributionResultEnvelope>(reader)
            .expect("from_reader should succeed");
        assert_eq!(parsed_from_reader.schema, AttributionSchema::Attribution);
    }
}
