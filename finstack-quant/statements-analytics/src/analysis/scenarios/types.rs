//! Sensitivity analysis types.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error as TableError, Result as TableResult};
use finstack_quant_statements::evaluator::StatementResult;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Interest-rate curve family targeted by a parallel rate shock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RateShockCurveKind {
    /// Forward/projection rate curve (e.g., SOFR, EURIBOR).
    Forward,
    /// Discounting curve (e.g., USD-OIS).
    Discount,
}

impl std::fmt::Display for RateShockCurveKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forward => f.write_str("forward"),
            Self::Discount => f.write_str("discount"),
        }
    }
}

/// How a forecast-path shock transforms each forecast period's baseline value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PathShockMode {
    /// Replace every forecast period with the shock value directly.
    Absolute,
    /// Add in node units. On a decimal rate, `0.01` adds one percentage point.
    Additive,
    /// Relative percent per period (`base * (1 + shock / 100)`). A shock of `10` moves `100` to `110`.
    MultiplicativePct,
}

/// Target varied by one [`ParameterSpec`] in sensitivity analysis.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SensitivityTarget {
    /// Point override on a single `(node_id, period_id)` forecast cell.
    Cell {
        /// Exact statement node identifier.
        node_id: String,
        /// Forecast period identifier to override.
        period_id: PeriodId,
    },
    /// Uniform shock applied across every forecast period of `node_id` relative
    /// to its baseline evaluated path (upgrades `Calculated` nodes to `Mixed`
    /// on the trial clone so EBITDA, margin, or revenue paths can all be shocked).
    ForecastPath {
        /// Exact statement node identifier.
        node_id: String,
        /// How each perturbation transforms the baseline forecast path.
        mode: PathShockMode,
    },
    /// Parallel interest-rate curve shift in basis points (`100.0` = +100 bp)
    /// applied to a scenario-local bumped [`MarketContext`](finstack_quant_core::market_data::context::MarketContext).
    CurveParallelBp {
        /// Curve identifier in the supplied market context (e.g., `"USD-SOFR-3M"`).
        curve_id: String,
        /// Whether the curve is a forward or discount curve.
        curve_kind: RateShockCurveKind,
    },
}

impl SensitivityTarget {
    /// Canonical parameter key used in [`SensitivityScenario::parameter_values`]
    /// and [`TornadoEntry::parameter_id`].
    #[must_use]
    pub fn parameter_key(&self) -> String {
        match self {
            Self::Cell { node_id, period_id } => format!("{node_id}@{period_id}"),
            Self::ForecastPath { node_id, .. } => format!("{node_id}@forecast"),
            Self::CurveParallelBp {
                curve_id,
                curve_kind,
            } => format!("curve:{curve_kind}:{curve_id}"),
        }
    }
}

/// Entry in a tornado chart representing one parameter's impact on a metric.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TornadoEntry {
    /// Sensitivity parameter identifier (`node@period`, `node@forecast`, or
    /// `curve:<kind>:<id>`).
    pub parameter_id: String,
    /// Downside impact (metric change when parameter is at its minimum).
    pub downside: f64,
    /// Upside impact (metric change when parameter is at its maximum).
    pub upside: f64,
}

impl TornadoEntry {
    /// Total swing magnitude: `upside - downside`.
    pub fn swing(&self) -> f64 {
        self.upside - self.downside
    }
}

/// Parameter to vary in sensitivity analysis.
///
/// The wire form carries `target` plus exactly one of `perturbations` (direct
/// shock values in the target's units) or `pct_range` (relative percent moves
/// of a single cell's nonzero `base_value`). Serialization preserves the choice
/// so every run can check the base against the evaluated model.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "ParameterSpecWire")]
pub struct ParameterSpec {
    /// Target varied by this parameter (single forecast cell, full forecast
    /// path, or parallel rate-curve bump).
    pub target: SensitivityTarget,

    /// Finite reference value in the target's units (`0.0` for relative path
    /// shifts and curve parallel bumps).
    pub base_value: f64,

    #[serde(flatten)]
    shocks: ParameterShocks,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
enum ParameterShocks {
    Direct { perturbations: Vec<f64> },
    Percentages { pct_range: Vec<f64> },
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ParameterSpecWire {
    /// Target varied by this parameter.
    target: SensitivityTarget,
    /// Cell level in node units. Required, finite, nonzero and checked against
    /// the evaluated cell for `pct_range`. Defaults to zero for direct shocks.
    #[serde(default)]
    base_value: f64,
    /// Absolute cell levels, forecast shifts in the selected mode's units,
    /// or parallel curve shifts in basis points. Give exactly one of
    /// `perturbations` and `pct_range`.
    #[serde(default)]
    perturbations: Option<Vec<f64>>,
    /// Single-cell relative moves (`10.0` is a 10% increase), each converted
    /// as `base_value * (1 + pct / 100)`. Mutually exclusive with `perturbations`.
    #[serde(default)]
    pct_range: Option<Vec<f64>>,
}

impl TryFrom<ParameterSpecWire> for ParameterSpec {
    type Error = finstack_quant_statements::Error;

    fn try_from(wire: ParameterSpecWire) -> finstack_quant_statements::Result<Self> {
        let key = wire.target.parameter_key();
        match (wire.perturbations, wire.pct_range) {
            (Some(perturbations), None) => Ok(Self {
                target: wire.target,
                base_value: wire.base_value,
                shocks: ParameterShocks::Direct { perturbations },
            }),
            (None, Some(pct_range)) => {
                let SensitivityTarget::Cell { node_id, period_id } = wire.target else {
                    return Err(finstack_quant_statements::Error::invalid_input(format!(
                        "Sensitivity parameter '{key}' requires direct `perturbations`; `pct_range` is only valid for a single cell"
                    )));
                };
                Self::with_percentages(node_id, period_id, wire.base_value, pct_range)
            }
            _ => Err(finstack_quant_statements::Error::invalid_input(format!(
                "Sensitivity parameter '{key}' takes exactly one of `perturbations` or `pct_range`"
            ))),
        }
    }
}

impl ParameterSpec {
    /// Canonical parameter key used in scenario metadata and tornado entries.
    #[must_use]
    pub fn parameter_key(&self) -> String {
        self.target.parameter_key()
    }

    /// Effective shocks in scenario order. Cell ranges yield absolute levels,
    /// forecast paths retain their mode's units and curve shifts retain basis points.
    pub fn perturbations(&self) -> impl ExactSizeIterator<Item = f64> + '_ {
        let (values, base) = match &self.shocks {
            ParameterShocks::Direct { perturbations } => (perturbations, None),
            ParameterShocks::Percentages { pct_range } => (pct_range, Some(self.base_value)),
        };
        values.iter().map(move |&value| match base {
            Some(base) => base * (1.0 + value / 100.0),
            None => value,
        })
    }

    pub(super) fn validate_base(
        &self,
        baseline: &StatementResult,
    ) -> finstack_quant_statements::Result<()> {
        use finstack_quant_statements::Error;

        if matches!(self.shocks, ParameterShocks::Direct { .. }) {
            return Ok(());
        }
        let SensitivityTarget::Cell { node_id, period_id } = &self.target else {
            return Err(Error::invalid_input(
                "`pct_range` requires a single forecast cell",
            ));
        };
        let actual = crate::cell_value(baseline, node_id, period_id)
            .filter(|value| *value != 0.0)
            .ok_or_else(|| Error::invalid_input(format!(
                "Sensitivity `pct_range` for '{node_id}@{period_id}' requires a finite, nonzero evaluated cell"
            )))?;
        // Allow floating-point roundoff in the model, including decimal growth forecasts.
        if self.base_value == 0.0
            || (self.base_value - actual).abs() > 8.0 * f64::EPSILON * actual.abs()
        {
            return Err(Error::invalid_input(format!(
                "Sensitivity base_value {} for '{node_id}@{period_id}' does not match evaluated value {actual}",
                self.base_value
            )));
        }
        Ok(())
    }

    /// Create a single-cell parameter specification.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Exact statement node identifier to vary.
    /// * `period_id` - Forecast period whose node input is replaced. The
    ///   replacement is a point override: it does not re-anchor the node's
    ///   forecast in later periods (see [`crate::analysis::run_sensitivity`]).
    /// * `base_value` - Finite reference in the node's units for reporting.
    ///   The absolute overrides are independent of this value.
    /// * `perturbations` - Non-empty finite absolute input values in the node's
    ///   units (decimal rates for rate nodes, currency amounts for monetary nodes).
    pub fn new(
        node_id: impl Into<String>,
        period_id: PeriodId,
        base_value: f64,
        perturbations: Vec<f64>,
    ) -> Self {
        Self {
            target: SensitivityTarget::Cell {
                node_id: node_id.into(),
                period_id,
            },
            base_value,
            shocks: ParameterShocks::Direct { perturbations },
        }
    }

    /// Create a single-cell parameter spec with percentage perturbations.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Exact statement node identifier whose input is shocked.
    /// * `period_id` - Forecast model period whose selected node input is
    ///   replaced; execution rejects actual periods. The replacement is a
    ///   point override that does not re-anchor the node's forecast in later
    ///   periods (see [`crate::analysis::run_sensitivity`]).
    /// * `base_value` - Finite, nonzero level in the node's units. Each run
    ///   verifies this against the evaluated cell before applying any shocks.
    /// * `pct_range` - Nonempty relative percentage moves. A `10.0` shock scales
    ///   a decimal rate of `0.05` to `0.055` and an amount of `100` to `110`.
    ///
    /// # Errors
    ///
    /// Rejects a zero base, empty range, non-finite input or overflow.
    pub fn with_percentages(
        node_id: impl Into<String>,
        period_id: PeriodId,
        base_value: f64,
        pct_range: Vec<f64>,
    ) -> finstack_quant_statements::Result<Self> {
        let node_id = node_id.into();
        if !base_value.is_finite() || base_value == 0.0 {
            return Err(finstack_quant_statements::Error::invalid_input(format!(
                "Sensitivity base value for '{node_id}@{period_id}' must be finite and nonzero, got {base_value}"
            )));
        }
        let spec = Self {
            target: SensitivityTarget::Cell { node_id, period_id },
            base_value,
            shocks: ParameterShocks::Percentages { pct_range },
        };
        if spec.perturbations().len() == 0 || spec.perturbations().any(|value| !value.is_finite()) {
            return Err(finstack_quant_statements::Error::invalid_input(format!(
                "Sensitivity pct_range for '{}' must contain at least one shock and produce finite values",
                spec.parameter_key()
            )));
        }
        Ok(spec)
    }

    /// Create a forecast-path parameter spec applying uniform shocks across all
    /// forecast periods of `node_id`.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Exact statement node identifier (explicit, forecast, or
    ///   calculated) whose forecast periods are shifted uniformly.
    /// * `mode` - How each shock transforms the baseline forecast path
    ///   (`Absolute`, `Additive`, or `MultiplicativePct` where `-15.0` = -15%).
    /// * `perturbations` - Non-empty finite shock levels in `mode`'s units.
    #[must_use]
    pub fn forecast_path(
        node_id: impl Into<String>,
        mode: PathShockMode,
        perturbations: Vec<f64>,
    ) -> Self {
        Self {
            target: SensitivityTarget::ForecastPath {
                node_id: node_id.into(),
                mode,
            },
            base_value: 0.0,
            shocks: ParameterShocks::Direct { perturbations },
        }
    }

    /// Create a parallel interest-rate curve shock parameter spec in basis points.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Identifier of the curve in the supplied `MarketContext`
    ///   (e.g., `"USD-SOFR-3M"` or `"USD-OIS"`).
    /// * `curve_kind` - Whether `curve_id` is a `Forward` or `Discount` curve.
    /// * `shifts_bp` - Non-empty finite parallel shifts in basis points
    ///   (`100.0` = +100 bp = one percentage point = +0.01 in decimal rates).
    #[must_use]
    pub fn curve_parallel_bp(
        curve_id: impl Into<String>,
        curve_kind: RateShockCurveKind,
        shifts_bp: Vec<f64>,
    ) -> Self {
        Self {
            target: SensitivityTarget::CurveParallelBp {
                curve_id: curve_id.into(),
                curve_kind,
            },
            base_value: 0.0,
            shocks: ParameterShocks::Direct {
                perturbations: shifts_bp,
            },
        }
    }
}

/// Sensitivity analysis mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SensitivityMode {
    /// One-at-a-time parameter variations
    Diagonal,

    /// Full factorial grid
    FullGrid,

    /// Ranked by impact magnitude
    Tornado,
}

/// Sensitivity analysis configuration.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SensitivityConfig {
    /// Analysis mode
    pub mode: SensitivityMode,

    /// Parameters to vary
    pub parameters: Vec<ParameterSpec>,

    /// Target metrics to track
    pub target_metrics: Vec<String>,
}

impl SensitivityConfig {
    /// Return the number of authored parameters in the sweep.
    pub fn parameter_count(&self) -> usize {
        self.parameters.len()
    }

    /// Create a new sensitivity configuration.
    ///
    /// # Arguments
    ///
    /// * `mode` - One-at-a-time, Cartesian-grid, or ranked one-at-a-time sweep.
    pub fn new(mode: SensitivityMode) -> Self {
        Self {
            mode,
            parameters: Vec::new(),
            target_metrics: Vec::new(),
        }
    }

    /// Add a parameter to vary.
    ///
    /// # Arguments
    ///
    /// * `param` - Node/forecast-period input specification with finite absolute
    ///   shocks; the pair must be distinct from existing parameters.
    pub fn add_parameter(&mut self, param: ParameterSpec) {
        self.parameters.push(param);
    }

    /// Add a target metric to track.
    ///
    /// # Arguments
    ///
    /// * `metric` - Exact result node identifier used to rank tornado scenarios.
    pub fn add_target_metric(&mut self, metric: impl Into<String>) {
        self.target_metrics.push(metric.into());
    }
}

/// Result of a single sensitivity scenario.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SensitivityScenario {
    /// Parameter values for this scenario keyed as `node_id@period_id`.
    pub parameter_values: IndexMap<String, f64>,

    /// Full evaluation results
    pub results: StatementResult,
}

/// Results of sensitivity analysis.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SensitivityResult {
    /// Configuration used
    pub config: SensitivityConfig,

    /// All scenario results
    pub scenarios: Vec<SensitivityScenario>,

    /// Unperturbed baseline evaluation of the model (populated by every run).
    /// Used by tornado chart generation as the reference metric
    /// when a parameter's base value is not part of the perturbation grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<StatementResult>,
}

impl SensitivityResult {
    /// Export long-form result observations with one column per perturbed parameter.
    ///
    /// Scenarios use their zero-based ordinal. Node values and parameter
    /// levels use their native units. Absent or nonfinite cells remain null.
    ///
    /// # Arguments
    ///
    /// * `metrics` - Exact statement node identifiers in output order.
    ///   None uses the configured sensitivity targets. A scenario without
    ///   any selected observations still contributes one parameter row.
    ///
    /// # Errors
    ///
    /// Returns a validation error if scenario ordinals exceed the signed
    /// 64-bit range or the parameter names conflict with the fixed columns.
    pub fn to_table(&self, metrics: Option<&[String]>) -> TableResult<TableEnvelope> {
        let metrics = metrics.unwrap_or(&self.config.target_metrics);
        let mut parameters: IndexMap<&str, Vec<Option<f64>>> = IndexMap::new();
        for scenario in &self.scenarios {
            for name in scenario.parameter_values.keys() {
                parameters.entry(name.as_str()).or_default();
            }
        }

        let mut scenario_indices = Vec::new();
        let mut node_ids = Vec::new();
        let mut periods = Vec::new();
        let mut values = Vec::new();
        let mut append = |index,
                          scenario: &SensitivityScenario,
                          node: Option<&str>,
                          period: Option<PeriodId>,
                          value: Option<f64>| {
            scenario_indices.push(Some(index));
            node_ids.push(node.map(str::to_owned));
            periods.push(period.map(|period| period.to_string()));
            values.push(value.filter(|value| value.is_finite()));
            for (name, column) in &mut parameters {
                let value = scenario
                    .parameter_values
                    .get(*name)
                    .copied()
                    .filter(|value| value.is_finite());
                column.push(value);
            }
        };
        for (index, scenario) in self.scenarios.iter().enumerate() {
            let index = i64::try_from(index).map_err(|_| {
                TableError::Validation("sensitivity scenario ordinal exceeds int64".into())
            })?;
            let mut emitted = false;
            for metric in metrics {
                if let Some(series) = scenario.results.get_node(metric) {
                    for (period, cell) in series.iter() {
                        append(index, scenario, Some(metric), Some(*period), cell.numeric());
                        emitted = true;
                    }
                }
            }
            if !emitted {
                append(index, scenario, None, None, None);
            }
        }

        let mut columns = vec![TableColumn::new(
            "scenario",
            TableColumnData::NullableInt64(scenario_indices),
        )];
        columns.extend(parameters.into_iter().map(|(name, levels)| {
            TableColumn::new(name, TableColumnData::NullableFloat64(levels))
        }));
        columns.extend([
            TableColumn::new("node_id", TableColumnData::NullableString(node_ids)),
            TableColumn::new("period", TableColumnData::NullableString(periods)),
            TableColumn::new("value", TableColumnData::NullableFloat64(values)),
        ]);
        TableEnvelope::new(columns, Default::default())
    }

    /// Get scenarios count.
    pub fn len(&self) -> usize {
        self.scenarios.len()
    }

    /// Check if empty.
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty()
    }

    fn scenario(
        &self,
        scenario_index: usize,
    ) -> finstack_quant_statements::Result<&SensitivityScenario> {
        self.scenarios.get(scenario_index).ok_or_else(|| {
            finstack_quant_statements::Error::invalid_input(format!(
                "scenario index {scenario_index} out of range: the result holds {} scenarios",
                self.scenarios.len()
            ))
        })
    }

    /// Value a parameter took in one scenario.
    ///
    /// # Arguments
    ///
    /// * `scenario_index` - Zero-based position of the scenario in
    ///   [`scenarios`](Self::scenarios).
    /// * `parameter` - Parameter key as `node_id@period_id`, e.g.
    ///   `"revenue@2025Q1"`.
    ///
    /// # Returns
    ///
    /// The perturbed parameter value in the node's own units, or `None` when
    /// the scenario did not vary that parameter.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when `scenario_index` is out of range.
    pub fn get_parameter_value(
        &self,
        scenario_index: usize,
        parameter: &str,
    ) -> finstack_quant_statements::Result<Option<f64>> {
        Ok(self
            .scenario(scenario_index)?
            .parameter_values
            .get(parameter)
            .copied())
    }

    /// Evaluated node value in one scenario.
    ///
    /// # Arguments
    ///
    /// * `scenario_index` - Zero-based position of the scenario in
    ///   [`scenarios`](Self::scenarios).
    /// * `node_id` - Node identifier to read from the scenario's results.
    /// * `period` - Period to read.
    ///
    /// # Returns
    ///
    /// The node value in its own units, or `None` when the node or period is
    /// absent from the scenario's results.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when `scenario_index` is out of range,
    /// and a missing-data error naming the cell's status and reason when the
    /// cell is present without a value (missing, masked or unavailable).
    pub fn get_value(
        &self,
        scenario_index: usize,
        node_id: &str,
        period: &PeriodId,
    ) -> finstack_quant_statements::Result<Option<f64>> {
        match crate::cell_amount(&self.scenario(scenario_index)?.results, node_id, period) {
            Ok(value) => Ok(Some(value.value())),
            Err(crate::CellGap::Absent) => Ok(None),
            Err(gap) => Err(finstack_quant_statements::Error::missing_data(format!(
                "Scenario {scenario_index} node '{node_id}' {gap} in period {period}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HandSetResult;

    fn result_with_one_scenario() -> SensitivityResult {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let mut results = StatementResult::default();
        results.set_scalar("profit", period, 42.0).expect("finite");
        SensitivityResult {
            config: SensitivityConfig::new(SensitivityMode::Diagonal),
            scenarios: vec![SensitivityScenario {
                parameter_values: IndexMap::from([("revenue@2025Q1".to_string(), 110.0)]),
                results,
            }],
            baseline: None,
        }
    }

    #[test]
    fn scenario_accessors_read_parameters_and_values() {
        let result = result_with_one_scenario();
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        assert_eq!(
            result
                .get_parameter_value(0, "revenue@2025Q1")
                .expect("in range"),
            Some(110.0)
        );
        assert_eq!(
            result
                .get_parameter_value(0, "cogs@2025Q1")
                .expect("in range"),
            None
        );
        assert_eq!(
            result.get_value(0, "profit", &period).expect("in range"),
            Some(42.0)
        );
        assert_eq!(
            result.get_value(0, "missing", &period).expect("in range"),
            None
        );
    }

    #[test]
    fn scenario_accessors_reject_an_out_of_range_index() {
        let result = result_with_one_scenario();
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        let error = result
            .get_parameter_value(1, "revenue@2025Q1")
            .expect_err("out of range");
        assert!(error.to_string().contains("scenario index 1 out of range"));
        assert!(result.get_value(3, "profit", &period).is_err());
    }

    #[test]
    fn parameter_spec_wire_takes_absolute_or_percentage_perturbations() {
        let absolute: ParameterSpec = serde_json::from_value(serde_json::json!({
            "target": {"kind": "cell", "node_id": "revenue", "period_id": "2025Q2"},
            "base_value": 100.0,
            "perturbations": [90.0, 110.0],
        }))
        .expect("absolute");
        assert!(absolute.perturbations().eq([90.0, 110.0]));
        let percent: ParameterSpec = serde_json::from_value(serde_json::json!({
            "target": {"kind": "cell", "node_id": "revenue", "period_id": "2025Q2"},
            "base_value": 100.0,
            "pct_range": [-10.0, 10.0],
        }))
        .expect("percent");
        let direct = ParameterSpec::with_percentages(
            "revenue",
            PeriodId::quarter(2025, 2).expect("valid period"),
            100.0,
            vec![-10.0, 10.0],
        )
        .expect("direct");
        assert!(percent.perturbations().eq(direct.perturbations()));
        let written = serde_json::to_value(&percent).expect("serialize");
        assert_eq!(written["pct_range"], serde_json::json!([-10.0, 10.0]));
        assert!(written.get("perturbations").is_none());

        // ForecastPath and CurveParallelBp wire round-trips.
        let path: ParameterSpec = serde_json::from_value(serde_json::json!({
            "target": {"kind": "forecast_path", "node_id": "ebitda", "mode": "multiplicative_pct"},
            "perturbations": [-20.0, -10.0, 0.0],
        }))
        .expect("forecast path");
        assert_eq!(path.parameter_key(), "ebitda@forecast");

        let curve: ParameterSpec = serde_json::from_value(serde_json::json!({
            "target": {"kind": "curve_parallel_bp", "curve_id": "USD-SOFR-3M", "curve_kind": "forward"},
            "perturbations": [0.0, 100.0, 200.0],
        }))
        .expect("curve bump");
        assert_eq!(curve.parameter_key(), "curve:forward:USD-SOFR-3M");
    }

    #[test]
    fn parameter_spec_wire_rejects_both_neither_and_unknown_fields() {
        let base = serde_json::json!({
            "target": {"kind": "cell", "node_id": "revenue", "period_id": "2025Q2"},
            "base_value": 100.0,
        });
        let with = |extra: serde_json::Value| {
            let mut value = base.clone();
            value
                .as_object_mut()
                .expect("object")
                .extend(extra.as_object().expect("object").clone());
            serde_json::from_value::<ParameterSpec>(value)
        };
        assert!(with(serde_json::json!({})).is_err());
        assert!(with(serde_json::json!({"perturbations": [1.0], "pct_range": [1.0]})).is_err());
        assert!(with(serde_json::json!({"perturbations": [1.0], "extra": 1})).is_err());
        assert!(with(serde_json::json!({"pct_range": [-10.0]})).is_ok());
        assert!(with(serde_json::json!({"base_value": 0.0, "pct_range": [10.0]})).is_err());
        assert!(with(serde_json::json!({"pct_range": []})).is_err());
        for target in [
            serde_json::json!({"kind": "forecast_path", "node_id": "revenue", "mode": "multiplicative_pct"}),
            serde_json::json!({"kind": "curve_parallel_bp", "curve_id": "USD-OIS", "curve_kind": "discount"}),
        ] {
            assert!(with(serde_json::json!({"target": target, "pct_range": [10.0]})).is_err());
        }
        let mut missing = base;
        missing.as_object_mut().unwrap().remove("base_value");
        missing["pct_range"] = serde_json::json!([10.0]);
        assert!(serde_json::from_value::<ParameterSpec>(missing).is_err());
    }
}
