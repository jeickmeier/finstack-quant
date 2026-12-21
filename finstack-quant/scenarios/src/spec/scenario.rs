//! Top-level [`ScenarioSpec`] definition and builder methods.

use super::operations::OperationSpec;
use finstack_quant_core::market_data::hierarchy::ResolutionMode;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// A complete scenario specification with metadata and ordered operations.
///
/// # Fields
/// - `id`: Stable identifier used for persistence and reporting.
/// - `name`: Optional display name for UI or logs.
/// - `description`: Optional text describing the intent of the scenario.
/// - `operations`: Ordered list of [`OperationSpec`] values to execute.
/// - `priority`: Used by [`compose_scenarios`] to order concatenation
///   (lower numbers run first); it does not override operations.
/// - `resolution_mode`: Controls how hierarchy-targeted shocks at multiple tree
///   levels combine for a single curve. Defaults to [`ResolutionMode::MostSpecificWins`].
///
/// # Examples
///
/// ```rust
/// use finstack_quant_scenarios::{ScenarioSpec, OperationSpec, CurveKind};
/// use finstack_quant_core::market_data::hierarchy::ResolutionMode;
///
/// let scenario = ScenarioSpec {
///     id: "stress_test".into(),
///     name: Some("Q1 Stress".into()),
///     description: Some("Rate shock scenario".into()),
///     operations: vec![
///         OperationSpec::CurveParallelBp {
///             curve_kind: CurveKind::Discount,
///             curve_id: "USD_SOFR".into(),
///             discount_curve_id: None,
///             bp: 50.0,
///         },
///     ],
///     priority: 0,
///     resolution_mode: ResolutionMode::default(),
/// };
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioSpec {
    /// Unique identifier for this scenario.
    pub id: String,

    /// Optional human-readable name.
    #[serde(default)]
    pub name: Option<String>,

    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,

    /// List of operations to apply.
    pub operations: Vec<OperationSpec>,

    /// Composition order for [`compose_scenarios`]: lower values are
    /// concatenated first (ties keep input order). It only orders operations;
    /// it does not let one scenario override another.
    #[serde(default)]
    pub priority: i32,

    /// Resolution mode for hierarchy-targeted operations.
    ///
    /// Only relevant when operations use hierarchy targeting.
    /// Default: [`ResolutionMode::MostSpecificWins`]. Under it, every
    /// expansion at the deepest matched depth of a target survives, so two
    /// operations that reach a curve at the same depth (e.g. two composed
    /// scenarios each shocking `Rates/USD` by +25bp) both apply and stack.
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
}

/// Strict composition: merge scenarios into a single spec, sorted by
/// ascending priority, returning an error at compose time when the
/// concatenated operations would be rejected at apply time.
///
/// Every input is validated first (see [`ScenarioSpec::validate`]), so
/// the composed spec is built only from valid scenarios. Composition then
/// rejects scenarios that together contain more than one
/// [`OperationSpec::TimeRollForward`].
///
/// # Merge rules
///
/// Inputs are stably sorted by ascending `priority` (equal priorities keep
/// input order); every rule below follows that execution order.
///
/// | Field | Composed value |
/// |-------|----------------|
/// | `id` | Input ids joined with `+` (`"composed"` when empty) |
/// | `name` | Input names (the id where a name is absent) joined with `" + "` |
/// | `description` | Present input descriptions joined with `" + "`; `None` when no input has one |
/// | `operations` | Input operations concatenated in execution order |
/// | `priority` | The lowest input priority, so the composed spec sorts where its first-running input did (`0` when empty) |
/// | `resolution_mode` | The shared mode (inputs must agree; [`ResolutionMode::default`] when empty) |
///
/// # Arguments
///
/// * `scenarios` - Scenario specifications to merge in ascending priority
///   order. Every non-empty input must use the same `resolution_mode`;
///   conflicting modes are rejected before composition.
///
/// # Errors
///
/// Returns a validation error, prefixed with the offending scenario id,
/// when any input fails [`ScenarioSpec::validate`] (blank id, invalid or
/// non-finite operation fields, more than one time roll), and a validation
/// error when `scenarios` contain conflicting `resolution_mode` values or
/// together contain more than one time-roll operation.
pub fn compose_scenarios(mut scenarios: Vec<ScenarioSpec>) -> crate::Result<ScenarioSpec> {
    for scenario in &scenarios {
        scenario.validate().map_err(|error| {
            crate::error::Error::validation(format!(
                "Cannot compose scenario '{}': {error}",
                scenario.id
            ))
        })?;
    }
    if let Some(first) = scenarios.first()
        && let Some(conflicting) = scenarios
            .iter()
            .skip(1)
            .find(|scenario| scenario.resolution_mode != first.resolution_mode)
    {
        return Err(crate::error::Error::validation(format!(
            "Cannot compose scenarios '{}' (resolution_mode '{}') and '{}' \
                 (resolution_mode '{}'): all scenarios must use the same resolution_mode.",
            first.id,
            finstack_quant_core::wire::serde_label(&first.resolution_mode)?,
            conflicting.id,
            finstack_quant_core::wire::serde_label(&conflicting.resolution_mode)?,
        )));
    }
    // Stable so equal-priority scenarios keep input order.
    scenarios.sort_by_key(|s| s.priority);

    let composed_id = if scenarios.is_empty() {
        "composed".to_string()
    } else {
        scenarios
            .iter()
            .map(|scenario| scenario.id.as_str())
            .collect::<Vec<_>>()
            .join("+")
    };
    let composed_name = if scenarios.is_empty() {
        Some("Composed Scenario".to_string())
    } else {
        Some(
            scenarios
                .iter()
                .map(|scenario| scenario.name.as_deref().unwrap_or(scenario.id.as_str()))
                .collect::<Vec<_>>()
                .join(" + "),
        )
    };
    let resolution_mode = scenarios
        .first()
        .map_or_else(ResolutionMode::default, |scenario| scenario.resolution_mode);
    let priority = scenarios.first().map_or(0, |scenario| scenario.priority);
    let descriptions: Vec<&str> = scenarios
        .iter()
        .filter_map(|scenario| scenario.description.as_deref())
        .collect();
    let description = (!descriptions.is_empty()).then(|| descriptions.join(" + "));

    let mut all_operations = Vec::new();
    for scenario in scenarios {
        all_operations.extend(scenario.operations);
    }

    let time_roll_count = all_operations
        .iter()
        .filter(|op| matches!(op, OperationSpec::TimeRollForward { .. }))
        .count();
    if time_roll_count > 1 {
        return Err(crate::error::Error::validation(format!(
            "Compose would produce {time_roll_count} TimeRollForward operations; only \
             one is allowed per composed scenario. Merge the roll periods into a single \
             `TimeRollForward` (preferred) or remove the duplicates before calling compose."
        )));
    }

    Ok(ScenarioSpec {
        id: composed_id,
        name: composed_name,
        description,
        operations: all_operations,
        priority,
        resolution_mode,
    })
}

impl ScenarioSpec {
    /// Whether applying this scenario needs the portfolio's instruments.
    ///
    /// Instrument-mutating shocks and time rolls need instrument access.
    /// Market-only, statement-only, and rate-binding operations do not.
    ///
    /// # Returns
    ///
    /// `true` when the execution context must include instruments.
    pub fn requires_instruments(&self) -> bool {
        self.operations
            .iter()
            .any(OperationSpec::requires_instruments)
    }

    /// Whether applying this scenario can replace or mutate instruments.
    ///
    /// # Returns
    ///
    /// `true` for instrument price, spread, or correlation shocks. A time roll
    /// reads instruments for carry but does not mutate them and therefore
    /// returns `false`.
    pub fn mutates_instruments(&self) -> bool {
        self.operations
            .iter()
            .any(OperationSpec::mutates_instruments)
    }

    /// Bind this scenario's market-data identifiers to another market's identifiers.
    ///
    /// Built-in stress templates name placeholder targets (`USD-SOFR`,
    /// `USD-HY`, `SPX`, `SPX_VOL`, ...). This returns a copy of the scenario
    /// with every market-data identifier found in `bindings` replaced by its
    /// mapped value: curve IDs, the `discount_curve_id` of rate and credit
    /// shocks, commodity curve, volatility index, base-correlation and
    /// volatility-surface IDs, equity IDs and the curve of a rate binding.
    /// Identifiers absent from `bindings` are kept: an unbound curve, hazard
    /// curve or FX pair fails with a missing-market-data error when the
    /// scenario is applied, while an unbound equity or attribute target only
    /// records an `unresolved_target` warning. Several placeholders may map to one market identifier; each
    /// operation then shocks that target in turn. FX currency pairs,
    /// statement node IDs, instrument attributes and types, and hierarchy
    /// targets are not identifiers of market data objects and are unchanged.
    /// Scenario ID, name, description, priority and resolution mode are kept.
    ///
    /// # Arguments
    ///
    /// * `bindings` - Map from an identifier used in this scenario (for
    ///   example a template placeholder) to the identifier of the object in the
    ///   caller's market. A key that names no identifier of this scenario is
    ///   ignored, so one map can bind every component of a template.
    ///
    /// # Returns
    ///
    /// The retargeted scenario, validated.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] when the retargeted scenario fails
    /// [`ScenarioSpec::validate`], for example on a blank mapped identifier.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_scenarios::{OperationSpec, build_template_component};
    /// use indexmap::IndexMap;
    ///
    /// let rates = build_template_component("rate_shock_2022", "rate_shock_2022_rates")?;
    /// let bindings = IndexMap::from([("USD-SOFR".to_string(), "USD-OIS".to_string())]);
    /// let scenario = rates.retarget(&bindings)?;
    /// assert!(scenario.operations.iter().all(|op| matches!(
    ///     op,
    ///     OperationSpec::CurveParallelBp { curve_id, .. } if curve_id.as_str() == "USD-OIS"
    /// )));
    /// # Ok::<(), finstack_quant_scenarios::Error>(())
    /// ```
    pub fn retarget(&self, bindings: &IndexMap<String, String>) -> crate::Result<Self> {
        let mut spec = self.clone();
        for operation in &mut spec.operations {
            operation.retarget(bindings);
        }
        spec.validate()?;
        Ok(spec)
    }
}
