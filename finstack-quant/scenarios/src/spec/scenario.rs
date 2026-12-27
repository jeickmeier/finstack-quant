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
/// together contain more than one time-roll operation or combine a roll-only
/// operation (`apply_shocks = false`) with any other operation.
pub fn compose_scenarios(mut scenarios: Vec<ScenarioSpec>) -> crate::Result<ScenarioSpec> {
    for scenario in &scenarios {
        scenario.validate().map_err(|error| {
            crate::error::Error::Validation(format!(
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
        return Err(crate::error::Error::Validation(format!(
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
        return Err(crate::error::Error::Validation(format!(
            "Compose would produce {time_roll_count} TimeRollForward operations; only \
             one is allowed per composed scenario. Merge the roll periods into a single \
             `TimeRollForward` (preferred) or remove the duplicates before calling compose."
        )));
    }
    if all_operations.len() > 1
        && all_operations.iter().any(|op| {
            matches!(
                op,
                OperationSpec::TimeRollForward {
                    apply_shocks: false,
                    ..
                }
            )
        })
    {
        return Err(crate::error::Error::Validation(format!(
            "Compose would combine a TimeRollForward (apply_shocks = false) with {} total \
             operations; a roll-only scenario must be the sole operation.",
            all_operations.len()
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
    /// Whether applying this scenario needs or can use the portfolio's instruments.
    ///
    /// Instrument-mutating shocks require an inventory (failing without one);
    /// time rolls return `true` because they read instruments for optional
    /// carry when supplied, but still run without an inventory.
    /// Market-only, statement-only, and rate-binding operations return `false`.
    ///
    /// # Returns
    ///
    /// `true` when an operation requires or optionally reads instruments.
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

    /// Project the operations as a table, in application order, read from
    /// each operation's wire form.
    ///
    /// One row per operation, except a node operation (one with `nodes`),
    /// which gives one row per requested node. Columns:
    /// - `step` - one-based position of the operation in [`Self::operations`];
    /// - `kind` - the operation's wire `kind` tag (for example
    ///   `"curve_parallel_bp"`);
    /// - `target` - what it moves: the curve, surface, statement node or
    ///   volatility-index id; the price ids joined by `", "`; the
    ///   `key=value` attribute filters or instrument types; `BASE/QUOTE`
    ///   for an FX move; the hierarchy path joined by `/`; the curve of a rate
    ///   binding; the roll period; null when the operation names no target (a
    ///   structured-credit correlation or assumption change);
    /// - `curve_kind` - the curve family where the operation names one;
    /// - `discount_curve_id` - the discount curve a par-CDS refit solves on;
    /// - `tenor` - the requested node tenor of a node operation;
    /// - `value` - the size in `unit`, null for an operation without one size
    ///   (a rate binding, a time roll, a structured-credit assumption change);
    /// - `unit` - the [`crate::ShockUnit`] label of the applied-shocks table:
    ///   `"bp"`, `"percent"` or `"absolute"` (volatility-index points, decimal
    ///   correlation or a statement value, in the target's own units).
    ///
    /// # Errors
    ///
    /// Returns an error if an operation cannot be serialized or the projected
    /// columns fail table-envelope validation.
    pub fn to_operations_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        use finstack_quant_core::wire::serde_label;

        let mut step = Vec::new();
        let mut kind = Vec::new();
        let mut target = Vec::new();
        let mut curve_kind_col = Vec::new();
        let mut discount_curve_id_col = Vec::new();
        let mut tenor = Vec::new();
        let mut value = Vec::new();
        let mut unit = Vec::new();
        let single = |val: Option<f64>, u: Option<&'static str>| vec![(None, val, u)];
        let node_rows = |nodes: &[(String, f64)], u: &'static str| {
            nodes
                .iter()
                .map(|(t, v)| (Some(t.clone()), Some(*v), Some(u)))
                .collect::<Vec<_>>()
        };

        for (index, operation) in self.operations.iter().enumerate() {
            let (op_target, op_curve_kind, op_discount_curve_id, rows) = match operation {
                OperationSpec::MarketFxPct { base, quote, pct } => (
                    Some(format!("{base}/{quote}")),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::EquityPricePct { ids, pct } => (
                    Some(ids.join(", ")),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::InstrumentPricePctByAttr { attrs, pct } => (
                    Some(
                        attrs
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::CurveParallelBp {
                    curve_kind,
                    curve_id,
                    discount_curve_id,
                    bp,
                } => (
                    Some(curve_id.as_str().to_owned()),
                    Some(serde_label(curve_kind)?),
                    discount_curve_id.as_ref().map(|id| id.as_str().to_owned()),
                    single(Some(*bp), Some("bp")),
                ),
                OperationSpec::CurveNodeBp {
                    curve_kind,
                    curve_id,
                    discount_curve_id,
                    nodes,
                    ..
                } => (
                    Some(curve_id.as_str().to_owned()),
                    Some(serde_label(curve_kind)?),
                    discount_curve_id.as_ref().map(|id| id.as_str().to_owned()),
                    node_rows(nodes, "bp"),
                ),
                OperationSpec::CommodityCurveParallelPct { curve_id, pct } => (
                    Some(curve_id.as_str().to_owned()),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::CommodityCurveNodePct {
                    curve_id, nodes, ..
                } => (
                    Some(curve_id.as_str().to_owned()),
                    None,
                    None,
                    node_rows(nodes, "percent"),
                ),
                OperationSpec::VolIndexParallelPts { curve_id, points } => (
                    Some(curve_id.as_str().to_owned()),
                    None,
                    None,
                    single(Some(*points), Some("absolute")),
                ),
                OperationSpec::VolIndexNodePts {
                    curve_id, nodes, ..
                } => (
                    Some(curve_id.as_str().to_owned()),
                    None,
                    None,
                    node_rows(nodes, "absolute"),
                ),
                OperationSpec::BaseCorrParallelPts { surface_id, points }
                | OperationSpec::BaseCorrBucketPts {
                    surface_id, points, ..
                } => (
                    Some(surface_id.as_str().to_owned()),
                    None,
                    None,
                    single(Some(*points), Some("absolute")),
                ),
                OperationSpec::VolSurfaceParallelPct {
                    vol_surface_id,
                    pct,
                }
                | OperationSpec::VolSurfaceBucketPct {
                    vol_surface_id,
                    pct,
                    ..
                } => (
                    Some(vol_surface_id.as_str().to_owned()),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::StmtForecastPercent { node_id, pct } => (
                    Some(node_id.as_str().to_owned()),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::StmtForecastAssign { node_id, value } => (
                    Some(node_id.as_str().to_owned()),
                    None,
                    None,
                    single(Some(*value), Some("absolute")),
                ),
                OperationSpec::RateBinding { binding } => (
                    Some(binding.curve_id.as_str().to_owned()),
                    None,
                    None,
                    single(None, None),
                ),
                OperationSpec::InstrumentSpreadBpByAttr { attrs, bp } => (
                    Some(
                        attrs
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                    None,
                    None,
                    single(Some(*bp), Some("bp")),
                ),
                OperationSpec::InstrumentPricePctByType {
                    instrument_types,
                    pct,
                } => {
                    let labels = instrument_types
                        .iter()
                        .map(serde_label)
                        .collect::<finstack_quant_core::Result<Vec<_>>>()?
                        .join(", ");
                    (
                        Some(labels),
                        None,
                        None,
                        single(Some(*pct), Some("percent")),
                    )
                }
                OperationSpec::InstrumentSpreadBpByType {
                    instrument_types,
                    bp,
                } => {
                    let labels = instrument_types
                        .iter()
                        .map(serde_label)
                        .collect::<finstack_quant_core::Result<Vec<_>>>()?
                        .join(", ");
                    (Some(labels), None, None, single(Some(*bp), Some("bp")))
                }
                OperationSpec::AssetCorrelationPts { delta_pts } => {
                    (None, None, None, single(Some(*delta_pts), Some("absolute")))
                }
                OperationSpec::StructuredCreditAssumptions { .. } => {
                    (None, None, None, single(None, None))
                }
                OperationSpec::HierarchyCurveParallelBp {
                    curve_kind,
                    target,
                    bp,
                    discount_curve_id,
                } => (
                    Some(target.path.join("/")),
                    Some(serde_label(curve_kind)?),
                    discount_curve_id.as_ref().map(|id| id.as_str().to_owned()),
                    single(Some(*bp), Some("bp")),
                ),
                OperationSpec::HierarchyCommodityCurveParallelPct { target: ht, pct }
                | OperationSpec::HierarchyVolSurfaceParallelPct { target: ht, pct }
                | OperationSpec::HierarchyEquityPricePct { target: ht, pct } => (
                    Some(ht.path.join("/")),
                    None,
                    None,
                    single(Some(*pct), Some("percent")),
                ),
                OperationSpec::HierarchyBaseCorrParallelPts { target: ht, points } => (
                    Some(ht.path.join("/")),
                    None,
                    None,
                    single(Some(*points), Some("absolute")),
                ),
                OperationSpec::TimeRollForward { period, .. } => {
                    (Some(period.clone()), None, None, single(None, None))
                }
            };
            let step_number = u32::try_from(index + 1).map_err(|_| {
                finstack_quant_core::Error::Validation("operation count exceeds u32::MAX".into())
            })?;
            let op_kind = operation.kind();
            for (node_tenor, row_value, row_unit) in rows {
                step.push(step_number);
                kind.push(op_kind.to_owned());
                target.push(op_target.clone());
                curve_kind_col.push(op_curve_kind.clone());
                discount_curve_id_col.push(op_discount_curve_id.clone());
                tenor.push(node_tenor);
                value.push(row_value);
                unit.push(row_unit.map(str::to_owned));
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("step", TableColumnData::UInt32(step)),
                TableColumn::new("kind", TableColumnData::String(kind)),
                TableColumn::new("target", TableColumnData::NullableString(target)),
                TableColumn::new(
                    "curve_kind",
                    TableColumnData::NullableString(curve_kind_col),
                ),
                TableColumn::new(
                    "discount_curve_id",
                    TableColumnData::NullableString(discount_curve_id_col),
                ),
                TableColumn::new("tenor", TableColumnData::NullableString(tenor)),
                TableColumn::new("value", TableColumnData::NullableFloat64(value)),
                TableColumn::new("unit", TableColumnData::NullableString(unit)),
            ],
            Default::default(),
        )
    }
}
