//! Multi-scenario management and comparison for statement models.
//!
//! This module provides a lightweight registry for named scenarios built on
//! top of a single [`FinancialModelSpec`].
//!
//! A `ScenarioSet` stores a map of scenario name → [`ScenarioDefinition`],
//! supports simple parent chaining with override merging, and can:
//! - Evaluate all scenarios into a [`ScenarioResults`] envelope.
//! - Compute variance-style diffs between two scenarios using
//!   [`run_variance`].
//! - Export wide comparison tables as serializable table envelopes.
//!
//! The wire format is intentionally simple and mirrors the design docs:
//!
//! ```json
//! {
//!   "scenario_set": {
//!     "base": { "overrides": {} },
//!     "downside": {
//!       "parent": "base",
//!       "overrides": { "revenue_growth": -0.05, "margin": -0.02 }
//!     },
//!     "stress": {
//!       "parent": "downside",
//!       "overrides": { "revenue_growth": -0.15 },
//!       "forecast_overrides": {
//!         "revenue": { "method": "curve_pct", "params": { "curve": [-0.05, 0.0, 0.02] } }
//!       }
//!     }
//!   }
//! }
//! ```
//!
//! `overrides` maps `node_id → value`, broadcast as an explicit value over
//! every forecast period of the node; `period_overrides` sets single forecast
//! periods. Both rely on the precedence rules (`Value > Forecast > Formula`).
//! `forecast_overrides` replaces a node's whole forecast specification, so a
//! scenario can change any forecast method or parameter: growth rates, curves,
//! seeds and volatilities of stochastic methods, external series, bounds.

use super::sensitivity::rate_shock_to_bump;
use super::types::RateShockCurveKind;
use crate::analysis::{
    CorporateDcfRequest, CorporateValuationResult, VarianceConfig, VarianceReport, evaluate_dcf,
    run_variance,
};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::ZERO_TOLERANCE;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialModelSpec, ForecastSpec, NodeType,
};
use finstack_quant_statements::{Error, Result};
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::borrow::Cow;

/// Parallel interest-rate curve shift applied inside a [`ScenarioDefinition`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarketRateShock {
    /// Curve identifier in the supplied [`MarketContext`] (e.g., `"USD-SOFR-3M"`).
    pub curve_id: String,
    /// Whether the curve is a forward or discount curve.
    pub curve_kind: RateShockCurveKind,
    /// Parallel shift in basis points (`100.0` = +100 bp = +1.00%).
    pub shift_bp: f64,
}

/// Definition for a single named scenario.
///
/// Scenarios are attached to a base [`FinancialModelSpec`] and specify an
/// optional parent plus typed scalar or monetary value overrides, forecast
/// specification overrides, and optional parallel interest-rate market shocks.
///
/// The JSON representation mirrors the design docs example:
///
/// ```json
/// "downside": {
///   "parent": "base",
///   "overrides": { "revenue_growth": -0.05, "margin": -0.02 },
///   "market_shocks": [{ "curve_id": "USD-SOFR-3M", "curve_kind": "forward", "shift_bp": 200.0 }]
/// }
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioDefinition {
    /// Optional parent scenario to inherit overrides from.
    ///
    /// Parent chains can be arbitrarily deep but must be acyclic. Later
    /// scenarios in the chain override earlier ones for the same `node_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,

    /// Typed overrides for model nodes.
    ///
    /// Overrides apply to forecast periods only and must match the target
    /// node's scalar or monetary type and currency.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub overrides: IndexMap<String, AmountOrScalar>,

    /// Typed per-period overrides for model nodes, keyed `node_id` then
    /// period id.
    ///
    /// A per-period override applies only to the named forecast period and
    /// takes precedence over a model-wide `overrides` entry for the same node
    /// in that period within the same scenario. A child's model-wide override
    /// replaces all inherited overrides for that node; the child's per-period
    /// entries may then override particular forecast periods.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub period_overrides: IndexMap<String, IndexMap<PeriodId, AmountOrScalar>>,

    /// Forecast overrides for model nodes, keyed by `node_id`.
    ///
    /// Each entry replaces the node's whole [`ForecastSpec`] in this scenario:
    /// the method and every parameter it reads (growth rates, `curve`
    /// paths, `seed`, `std_dev` and other stochastic parameters, external
    /// `series`, `min` / `max` bounds). A node without a forecast gains one.
    /// Across a parent chain the child's spec replaces the parent's for the
    /// same node. Parameters are validated when the scenario is evaluated.
    ///
    /// The forecast fills forecast periods only, and explicit values still
    /// win (`Value > Forecast > Formula`): a value override, a per-period
    /// override or a model value in a forecast period hides the forecast in
    /// that period.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub forecast_overrides: IndexMap<String, ForecastSpec>,

    /// Optional parallel interest-rate curve shocks applied to the supplied
    /// [`MarketContext`] for this scenario. Across a parent chain, a child's
    /// shock replaces its parent's shock for the same `(curve_kind, curve_id)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub market_shocks: Vec<MarketRateShock>,
}

/// Registry of named scenarios built on top of a base model.
///
/// The `scenarios` map preserves insertion order and is the primary serialized
/// surface. Overrides preserve scalar/monetary units while broadcasting across
/// forecast periods.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioSet {
    /// Map of scenario name → definition.
    pub scenarios: IndexMap<String, ScenarioDefinition>,
}

/// Evaluated results for all scenarios in a [`ScenarioSet`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct ScenarioResults {
    /// Map of scenario name → evaluated [`StatementResult`] for that scenario.
    pub scenarios: IndexMap<String, StatementResult>,
}

/// Variance-style diff between two evaluated scenarios.
///
/// This is a thin wrapper around [`VarianceReport`] that keeps track of the
/// baseline and comparison scenario names.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScenarioDiff {
    /// Baseline scenario name.
    pub baseline: String,
    /// Comparison scenario name.
    pub comparison: String,
    /// Underlying variance report.
    pub variance: VarianceReport,
}

/// Evaluate all scenarios against a base financial model.
///
/// Parent scenarios are resolved first, with child overrides applied
/// last. Each scenario is evaluated independently starting from the
/// provided `base_model`. Omit all three context inputs to read the
/// full snapshot with an empty market and the model's first period start
/// as the pricing date. Supply the three together to price instruments
/// against the authored market and select visible observations.
///
/// # Arguments
///
/// * `base_model` - Baseline model that each scenario overrides.
/// * `scenario_set` - Authored scenarios and their inheritance and overrides, in evaluation order.
/// * `market` - Optional common curves, fixings and FX for pricing
///   capital-structure cashflows. Requires both `as_of` and `observation_cutoff`.
/// * `as_of` - Optional pricing date, shared unchanged by every scenario.
/// * `observation_cutoff` - Read the full snapshot or only observations
///   published on or before the selected date. A dated cutoff requires
///   a source snapshot and publication dates for all actual observations.
///
/// # Returns
///
/// Returns [`ScenarioResults`] keyed by scenario name in insertion order.
///
/// # Errors
///
/// Returns an error if the scenario set is empty, if parent chains are
/// invalid, if overrides reference missing nodes or are incompatible with
/// them, if a forecast override has invalid parameters, or if model
/// evaluation fails for any scenario. Supplying a partial market context,
/// a market missing required data or a dated cutoff without required
/// source and observation metadata also fails.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::PeriodId;
/// use finstack_quant_statements::builder::ModelBuilder;
/// use finstack_quant_statements::types::AmountOrScalar;
/// use finstack_quant_statements_analytics::analysis::{ScenarioDefinition, ScenarioSet, evaluate_scenario_set};
/// use indexmap::IndexMap;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
/// let model = {
///     let mut model_builder = ModelBuilder::new("scenario-model");
///     model_builder.periods("2025Q1..Q1", None)?;
///     model_builder.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
///     model_builder.build()?
/// };
///
/// let mut scenarios = IndexMap::new();
/// scenarios.insert(
///     "base".to_string(),
///     ScenarioDefinition {
///         parent: None,
///         period_overrides: IndexMap::new(),
///         forecast_overrides: IndexMap::new(),
///         overrides: IndexMap::new(),
///         market_shocks: Vec::new(),
///     },
/// );
/// scenarios.insert(
///     "downside".to_string(),
///     ScenarioDefinition {
///         parent: Some("base".to_string()),
///         period_overrides: IndexMap::new(),
///         forecast_overrides: IndexMap::new(),
///         overrides: IndexMap::from([(
///             "revenue".to_string(),
///             AmountOrScalar::scalar(90.0),
///         )]),
///         market_shocks: Vec::new(),
///     },
/// );
///
/// let results = evaluate_scenario_set(&model, &ScenarioSet { scenarios }, None, None, None)?;
/// assert_eq!(results.len(), 2);
/// # Ok(())
/// # }
/// ```
pub fn evaluate_scenario_set(
    base_model: &FinancialModelSpec,
    scenario_set: &ScenarioSet,
    market: Option<&MarketContext>,
    as_of: Option<Date>,
    observation_cutoff: Option<ObservationCutoff>,
) -> Result<ScenarioResults> {
    let context = match (market, as_of, observation_cutoff) {
        (None, None, None) => None,
        (Some(market), Some(as_of), Some(cutoff)) => Some((market, as_of, cutoff)),
        _ => {
            return Err(Error::invalid_input(
                "Scenario market, pricing date and observation cutoff must be supplied together",
            ));
        }
    };
    if scenario_set.scenarios.is_empty() {
        return Err(Error::invalid_input(
            "ScenarioSet.scenarios cannot be empty",
        ));
    }

    if context.is_none()
        && let Some(name) = scenario_set.scenarios.keys().find(|name| {
            scenario_set
                .resolve_overrides(name)
                .is_ok_and(|merged| !merged.market_shocks.is_empty())
        })
    {
        return Err(Error::invalid_input(format!(
            "Scenario '{name}' specifies market_shocks, which requires market, \
             as_of, and observation_cutoff"
        )));
    }
    let scenarios = scenario_set.scenario_inputs(base_model, context.map(|(market, ..)| market))?;

    let mut out = IndexMap::new();
    for (name, model, market) in scenarios {
        let mut evaluator = Evaluator::new();
        let results = match (context, market) {
            (Some((_, as_of, cutoff)), Some(market)) => {
                evaluator.evaluate_with_market(&model, market.as_ref(), as_of, cutoff)?
            }
            _ => evaluator.evaluate(&model)?,
        };
        out.insert(name, results);
    }

    Ok(ScenarioResults { scenarios: out })
}

/// Corporate DCF valuations of every scenario in a [`ScenarioSet`], keyed by
/// scenario name in set order.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct DcfScenarioResults {
    /// Map of scenario name to its DCF valuation.
    pub scenarios: IndexMap<String, CorporateValuationResult>,
}

/// Value every scenario of a set with one corporate DCF request.
///
/// Each scenario is the base model with its merged overrides applied (value,
/// per-period and forecast overrides along its parent chain, as in
/// [`evaluate_scenario_set`]), valued by [`evaluate_dcf`] at the request's
/// valuation cut. A scenario with `market_shocks` is valued on the supplied
/// market with its parallel rate shocks applied.
///
/// # Arguments
///
/// * `base_model` - Identified statement model with a source snapshot and
///   observation availability dates, as [`evaluate_dcf`] requires.
/// * `scenario_set` - Named scenarios; must not be empty.
/// * `request` - Valuation cut, WACC, forecast and terminal terms shared by
///   every scenario.
/// * `market` - Market for capital-structure-linked nodes; required when a
///   scenario carries market shocks.
///
/// # Errors
///
/// Returns an error for an empty set, an invalid parent chain or market
/// shock, market shocks without a market, and every error of
/// [`evaluate_dcf`] for any scenario. No partial result is returned.
pub fn evaluate_dcf_scenarios(
    base_model: &FinancialModelSpec,
    scenario_set: &ScenarioSet,
    request: &CorporateDcfRequest,
    market: Option<&MarketContext>,
) -> Result<DcfScenarioResults> {
    if market.is_none()
        && let Some(name) = scenario_set.scenarios.keys().find(|name| {
            scenario_set
                .resolve_overrides(name)
                .is_ok_and(|merged| !merged.market_shocks.is_empty())
        })
    {
        return Err(Error::invalid_input(format!(
            "Scenario '{name}' specifies market_shocks, which requires a market"
        )));
    }
    let mut out = IndexMap::new();
    for (name, model, shocked) in scenario_set.scenario_inputs(base_model, market)? {
        let valuation = evaluate_dcf(&model, request, shocked.as_deref())?;
        out.insert(name, valuation);
    }
    Ok(DcfScenarioResults { scenarios: out })
}

impl DcfScenarioResults {
    /// Scenario names in stored order.
    pub fn names(&self) -> Vec<String> {
        self.scenarios.keys().cloned().collect()
    }

    /// Borrow the valuation of a named scenario.
    ///
    /// # Arguments
    ///
    /// * `name` - Scenario name as written in the set.
    pub fn get(&self, name: &str) -> Option<&CorporateValuationResult> {
        self.scenarios.get(name)
    }

    /// Export one row per scenario in stored order.
    ///
    /// Columns: `scenario`, `enterprise_value`, `terminal_value_pv`,
    /// `net_debt`, `other_equity_claims`, `valuation_discount`,
    /// `equity_value` (amounts in the model currency, float views),
    /// `equity_value_per_share` (null without a share count), `wacc`
    /// (annually compounded decimal, null when absent) and `currency`.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows: Vec<_> = self.scenarios.iter().collect();
        let money = |name: &str, read: fn(&CorporateValuationResult) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::Float64(rows.iter().map(|(_, row)| read(row)).collect()),
            )
        };
        Ok(TableEnvelope::new(
            vec![
                TableColumn::new(
                    "scenario",
                    TableColumnData::String(rows.iter().map(|(name, _)| (*name).clone()).collect()),
                ),
                money("enterprise_value", |row| row.enterprise_value.amount()),
                money("terminal_value_pv", |row| row.terminal_value_pv.amount()),
                money("net_debt", |row| row.net_debt.amount()),
                money("other_equity_claims", |row| {
                    row.other_equity_claims.amount()
                }),
                money("valuation_discount", |row| row.valuation_discount.amount()),
                money("equity_value", |row| row.equity_value.amount()),
                TableColumn::nullable_finite_f64(
                    "equity_value_per_share",
                    rows.iter().map(|(_, row)| row.equity_value_per_share),
                ),
                TableColumn::nullable_finite_f64("wacc", rows.iter().map(|(_, row)| row.wacc)),
                TableColumn::new(
                    "currency",
                    TableColumnData::String(
                        rows.iter()
                            .map(|(_, row)| row.equity_value.currency().to_string())
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )?)
    }
}

/// Compute a variance-style diff between two evaluated scenarios.
///
/// This delegates to [`run_variance`] under the hood so that
/// scenario diffs share the same semantics as other variance reports.
///
/// # Arguments
///
/// * `results` - Previously evaluated scenario outputs
/// * `baseline` - Scenario name to treat as the base case
/// * `comparison` - Scenario name to treat as the comparison case
/// * `metrics` - Node ids to compare
/// * `periods` - Periods to include in the diff
///
/// # Returns
///
/// Returns a [`ScenarioDiff`] wrapping the underlying [`VarianceReport`].
///
/// # Errors
///
/// Returns an error if either scenario is missing, or if `metrics` or
/// `periods` is empty, or if the variance calculation fails.
///
/// # References
///
/// - One-pass variance decomposition context: `docs/REFERENCES.md#welford-1962`
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::PeriodId;
/// use finstack_quant_statements::builder::ModelBuilder;
/// use finstack_quant_statements::types::AmountOrScalar;
/// use finstack_quant_statements_analytics::analysis::{ScenarioDefinition, ScenarioSet, evaluate_scenario_set, scenario_diff};
/// use indexmap::IndexMap;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
/// let model = {
///     let mut model_builder = ModelBuilder::new("scenario-model");
///     model_builder.periods("2025Q1..Q1", None)?;
///     model_builder.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
///     model_builder.build()?
/// };
///
/// let scenarios = IndexMap::from([
///     ("base".to_string(), ScenarioDefinition {
///         parent: None,
///         period_overrides: IndexMap::new(),
///         forecast_overrides: IndexMap::new(),
///         overrides: IndexMap::new(),
///         market_shocks: Vec::new(),
///     }),
///     ("downside".to_string(), ScenarioDefinition {
///         parent: Some("base".to_string()),
///         period_overrides: IndexMap::new(),
///         forecast_overrides: IndexMap::new(),
///         overrides: IndexMap::from([(
///             "revenue".to_string(),
///             AmountOrScalar::scalar(90.0),
///         )]),
///         market_shocks: Vec::new(),
///     }),
/// ]);
///
/// let set = ScenarioSet { scenarios };
/// let results = evaluate_scenario_set(&model, &set, None, None, None)?;
/// let diff = scenario_diff(&results, "base", "downside", &["revenue".to_string()], &[period])?;
/// assert_eq!(diff.baseline, "base");
/// # Ok(())
/// # }
/// ```
pub fn scenario_diff(
    results: &ScenarioResults,
    baseline: &str,
    comparison: &str,
    metrics: &[String],
    periods: &[PeriodId],
) -> Result<ScenarioDiff> {
    if metrics.is_empty() {
        return Err(Error::invalid_input("metrics cannot be empty"));
    }

    if periods.is_empty() {
        return Err(Error::invalid_input("periods cannot be empty"));
    }

    let baseline_results = results
        .get(baseline)
        .ok_or_else(|| Error::invalid_input(format!("Unknown baseline scenario '{baseline}'")))?;

    let comparison_results = results.get(comparison).ok_or_else(|| {
        Error::invalid_input(format!("Unknown comparison scenario '{comparison}'"))
    })?;

    let config = VarianceConfig::new(
        baseline.to_string(),
        comparison.to_string(),
        metrics.to_vec(),
        periods.to_vec(),
    );

    let variance = run_variance(baseline_results, comparison_results, &config)?;

    Ok(ScenarioDiff {
        baseline: baseline.to_string(),
        comparison: comparison.to_string(),
        variance,
    })
}

impl ScenarioSet {
    /// Return scenario names in stored insertion order.
    pub fn names(&self) -> Vec<String> {
        self.scenarios.keys().cloned().collect()
    }

    /// Return the lineage of a scenario from root ancestor to the given name.
    ///
    /// This is useful for explainability and debugging of nested overrides.
    ///
    /// # Arguments
    ///
    /// * `scenario` - Scenario name to trace
    ///
    /// # Returns
    ///
    /// Returns scenario names ordered from the root ancestor to `scenario`.
    ///
    /// # Errors
    ///
    /// Returns an error if the named scenario does not exist or the parent
    /// chain is cyclic.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_statements_analytics::analysis::{ScenarioDefinition, ScenarioSet};
    /// use indexmap::IndexMap;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let scenarios = IndexMap::from([
    ///     ("base".to_string(), ScenarioDefinition {
    ///         parent: None,
    ///         period_overrides: IndexMap::new(),
    ///         forecast_overrides: IndexMap::new(),
    ///         overrides: IndexMap::new(),
    ///         market_shocks: Vec::new(),
    ///     }),
    ///     ("stress".to_string(), ScenarioDefinition {
    ///         parent: Some("base".to_string()),
    ///         period_overrides: IndexMap::new(),
    ///         forecast_overrides: IndexMap::new(),
    ///         overrides: IndexMap::new(),
    ///         market_shocks: Vec::new(),
    ///     }),
    /// ]);
    ///
    /// let set = ScenarioSet { scenarios };
    /// assert_eq!(set.trace("stress")?, vec!["base".to_string(), "stress".to_string()]);
    /// # Ok(())
    /// # }
    /// ```
    pub fn trace(&self, scenario: &str) -> Result<Vec<String>> {
        let mut lineage = Vec::new();
        let mut seen = IndexSet::new();
        let mut current = Some(scenario);

        // Every step inserts a new name into `seen` and must find it in
        // `scenarios`, so the walk ends within `scenarios.len()` steps.
        while let Some(name) = current {
            if !seen.insert(name.to_string()) {
                return Err(Error::invalid_input(format!(
                    "Cycle detected in scenario parents at '{name}'"
                )));
            }

            let def = self
                .scenarios
                .get(name)
                .ok_or_else(|| Error::invalid_input(format!("Unknown scenario '{name}'")))?;

            lineage.push(name.to_string());
            current = def.parent.as_deref();
        }

        lineage.reverse();
        Ok(lineage)
    }

    /// Each scenario's name, the base model with its merged overrides applied
    /// and, when a market is supplied, that market with the scenario's merged
    /// rate shocks applied, in set order.
    ///
    /// Every scenario is resolved before any model is built, so an invalid
    /// parent chain or market shock fails before any work.
    fn scenario_inputs<'m>(
        &self,
        base_model: &FinancialModelSpec,
        market: Option<&'m MarketContext>,
    ) -> Result<Vec<ScenarioInput<'m>>> {
        if self.scenarios.is_empty() {
            return Err(Error::invalid_input(
                "ScenarioSet.scenarios cannot be empty",
            ));
        }
        let resolved = self
            .scenarios
            .keys()
            .map(|name| Ok((name.clone(), self.resolve_overrides(name)?)))
            .collect::<Result<Vec<_>>>()?;
        resolved
            .into_iter()
            .map(|(name, merged)| {
                let mut model = base_model.clone();
                apply_overrides(&mut model, &merged)?;
                let market = match market {
                    Some(market) if merged.market_shocks.is_empty() => Some(Cow::Borrowed(market)),
                    Some(market) => {
                        let bumps: Vec<_> = merged
                            .market_shocks
                            .iter()
                            .map(|shock| {
                                rate_shock_to_bump(
                                    &shock.curve_id,
                                    shock.curve_kind,
                                    shock.shift_bp,
                                )
                            })
                            .collect();
                        Some(Cow::Owned(market.bump(bumps).map_err(|err| {
                            Error::eval(format!("Scenario '{name}' market shock failed: {err}"))
                        })?))
                    }
                    None => None,
                };
                Ok((name, model, market))
            })
            .collect()
    }

    /// Resolve the full override map for a given scenario by walking the
    /// parent chain from root to leaf.
    ///
    /// Later scenarios in the chain override earlier ones for the same
    /// `node_id`.
    fn resolve_overrides(&self, name: &str) -> Result<ResolvedOverrides> {
        let mut merged = IndexMap::new();
        let mut merged_periods: IndexMap<String, IndexMap<PeriodId, AmountOrScalar>> =
            IndexMap::new();
        let mut merged_forecasts = IndexMap::new();
        let mut merged_shocks: IndexMap<(RateShockCurveKind, String), MarketRateShock> =
            IndexMap::new();

        // Merge from oldest ancestor → target scenario so that later overrides win.
        for scenario_name in self.trace(name)? {
            // `trace` verified every scenario in the lineage exists.
            if let Some(def) = self.scenarios.get(scenario_name.as_str()) {
                for (node_id, value) in &def.overrides {
                    merged.insert(node_id.clone(), *value);
                    merged_periods.shift_remove(node_id);
                }
                for (node_id, by_period) in &def.period_overrides {
                    let entry = merged_periods.entry(node_id.clone()).or_default();
                    for (period, value) in by_period {
                        entry.insert(*period, *value);
                    }
                }
                for (node_id, forecast) in &def.forecast_overrides {
                    merged_forecasts.insert(node_id.clone(), forecast.clone());
                }
                for shock in &def.market_shocks {
                    if shock.curve_id.trim().is_empty() || !shock.shift_bp.is_finite() {
                        return Err(Error::invalid_input(format!(
                            "Scenario '{scenario_name}' market_shock requires a non-empty \
                             curve_id and finite shift_bp"
                        )));
                    }
                    merged_shocks.insert((shock.curve_kind, shock.curve_id.clone()), shock.clone());
                }
            }
        }

        Ok(ResolvedOverrides {
            model_wide: merged,
            per_period: merged_periods,
            forecasts: merged_forecasts,
            market_shocks: merged_shocks.into_values().collect(),
        })
    }
}

/// One scenario's name, its model with overrides applied and its (possibly
/// shocked) market.
type ScenarioInput<'m> = (String, FinancialModelSpec, Option<Cow<'m, MarketContext>>);

/// Overrides merged along a scenario's parent chain.
struct ResolvedOverrides {
    model_wide: IndexMap<String, AmountOrScalar>,
    per_period: IndexMap<String, IndexMap<PeriodId, AmountOrScalar>>,
    forecasts: IndexMap<String, ForecastSpec>,
    market_shocks: Vec<MarketRateShock>,
}

impl ScenarioResults {
    /// Return scenario names in stored insertion order.
    pub fn names(&self) -> Vec<String> {
        self.scenarios.keys().cloned().collect()
    }

    /// Borrow the evaluated statements for a named scenario.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact scenario label from the authored set, such as `"base"`.
    ///
    /// # Returns
    ///
    /// The scenario's statement results, or `None` for an unrecognized label.
    pub fn get(&self, name: &str) -> Option<&StatementResult> {
        self.scenarios.get(name)
    }

    /// Return the number of scenarios.
    ///
    /// # Returns
    ///
    /// The number of evaluated scenarios held by this result envelope.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_statements_analytics::analysis::ScenarioResults;
    /// use indexmap::IndexMap;
    ///
    /// let results = ScenarioResults { scenarios: IndexMap::new() };
    /// assert_eq!(results.len(), 0);
    /// ```
    pub fn len(&self) -> usize {
        self.scenarios.len()
    }

    /// Check if there are no scenarios.
    ///
    /// # Returns
    ///
    /// `true` when the envelope contains no evaluated scenarios.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_statements_analytics::analysis::ScenarioResults;
    /// use indexmap::IndexMap;
    ///
    /// let results = ScenarioResults { scenarios: IndexMap::new() };
    /// assert!(results.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty()
    }
}

impl ScenarioResults {
    /// Export a wide comparison table to a serializable table envelope.
    ///
    /// Columns:
    /// - `period` (Utf8)
    /// - `metric` (Utf8)
    /// - One Float64 column per scenario (named by scenario).
    /// - For each non-baseline scenario, an additional Float64 column
    ///   `<scenario>_vs_<baseline>_frac` computed as:
    ///   `(scenario - baseline) / baseline`. The change is null when either
    ///   source value is unavailable or the baseline is effectively zero.
    ///
    /// The baseline scenario is chosen as:
    /// - `"base"` if present, otherwise
    /// - the first scenario in insertion order.
    ///
    /// # Arguments
    ///
    /// * `metrics` - Node ids to include in the comparison table.
    ///
    /// # Returns
    ///
    /// A [`TableEnvelope`] with one row per `(period, metric)` pair and one
    /// value column per scenario.
    ///
    /// # Errors
    ///
    /// Returns an error if the result set or metric list is empty, if a metric
    /// is missing from the baseline, or if table construction invariants fail.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::dates::PeriodId;
    /// use finstack_quant_statements::builder::ModelBuilder;
    /// use finstack_quant_statements::types::AmountOrScalar;
    /// use finstack_quant_statements_analytics::analysis::{ScenarioDefinition, ScenarioSet, evaluate_scenario_set};
    /// use indexmap::IndexMap;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    /// let model = {
    ///     let mut model_builder = ModelBuilder::new("scenario-model");
    ///     model_builder.periods("2025Q1..Q1", None)?;
    ///     model_builder.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
    ///     model_builder.build()?
    /// };
    /// let scenarios = IndexMap::from([
    ///     ("base".to_string(), ScenarioDefinition {
    ///         parent: None,
    ///         period_overrides: IndexMap::new(),
    ///         forecast_overrides: IndexMap::new(),
    ///         overrides: IndexMap::new(),
    ///         market_shocks: Vec::new(),
    ///     }),
    ///     ("downside".to_string(), ScenarioDefinition {
    ///         parent: Some("base".to_string()),
    ///         period_overrides: IndexMap::new(),
    ///         forecast_overrides: IndexMap::new(),
    ///         overrides: IndexMap::from([(
    ///             "revenue".to_string(),
    ///             AmountOrScalar::scalar(90.0),
    ///         )]),
    ///         market_shocks: Vec::new(),
    ///     }),
    /// ]);
    /// let results = evaluate_scenario_set(&model, &ScenarioSet { scenarios }, None, None, None)?;
    ///
    /// let table = results.to_comparison_table(&["revenue"])?;
    /// assert!(!table.columns.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn to_comparison_table(&self, metrics: &[&str]) -> Result<TableEnvelope> {
        if self.scenarios.is_empty() {
            return Err(Error::invalid_input(
                "ScenarioResults.scenarios cannot be empty",
            ));
        }

        if metrics.is_empty() {
            return Err(Error::invalid_input("metrics cannot be empty"));
        }

        let mut scenario_iter = self.scenarios.iter();
        let baseline_name = if self.scenarios.contains_key("base") {
            "base"
        } else {
            scenario_iter
                .next()
                .map(|(name, _)| name.as_str())
                .ok_or_else(|| Error::invalid_input("ScenarioResults.scenarios cannot be empty"))?
        };

        let baseline_results = self.scenarios.get(baseline_name).ok_or_else(|| {
            Error::invalid_input(format!(
                "Baseline scenario '{}' not found in ScenarioResults",
                baseline_name
            ))
        })?;

        let scenario_names: Vec<&str> = self.scenarios.keys().map(|k| k.as_str()).collect();
        let non_baseline_names: Vec<&str> = scenario_names
            .iter()
            .copied()
            .filter(|name| *name != baseline_name)
            .collect();

        let mut periods_col: Vec<String> = Vec::new();
        let mut metrics_col: Vec<String> = Vec::new();

        let mut scenario_values: Vec<Vec<Option<f64>>> = vec![Vec::new(); scenario_names.len()];
        let mut pct_values: Vec<Vec<Option<f64>>> = vec![Vec::new(); non_baseline_names.len()];

        for metric in metrics {
            let metric_nodes = baseline_results.get_node(metric).ok_or_else(|| {
                Error::missing_data(format!(
                    "Metric '{}' not found in baseline scenario '{}'",
                    metric, baseline_name
                ))
            })?;

            for (&period, _) in metric_nodes {
                periods_col.push(period.to_string());
                metrics_col.push((*metric).to_string());

                let baseline_value = crate::cell_value(baseline_results, metric, &period);

                for (idx, scenario_name) in scenario_names.iter().enumerate() {
                    if let Some(results) = self.scenarios.get(*scenario_name) {
                        let value = crate::cell_value(results, metric, &period);
                        scenario_values[idx].push(value);
                    } else {
                        scenario_values[idx].push(None);
                    }
                }

                for (pct_idx, scenario_name) in non_baseline_names.iter().enumerate() {
                    if let Some(results) = self.scenarios.get(*scenario_name) {
                        let value = crate::cell_value(results, metric, &period);

                        // Percent change is undefined on a (near-)zero
                        // baseline; emit a null instead of a misleading 0%
                        // (consistent with `VarianceRow::variance_fraction` semantics).
                        let pct = match (baseline_value, value) {
                            (Some(base), Some(v)) => {
                                if base.abs() < ZERO_TOLERANCE {
                                    None
                                } else {
                                    Some((v - base) / base)
                                }
                            }
                            _ => None,
                        };

                        pct_values[pct_idx].push(pct);
                    } else {
                        pct_values[pct_idx].push(None);
                    }
                }
            }
        }

        let mut columns = vec![
            TableColumn::new("period", TableColumnData::String(periods_col))
                .with_role(TableColumnRole::Index),
            TableColumn::new("metric", TableColumnData::String(metrics_col))
                .with_role(TableColumnRole::Dimension),
        ];

        for (idx, scenario_name) in scenario_names.iter().enumerate() {
            columns.push(
                TableColumn::new(
                    (*scenario_name).to_string(),
                    TableColumnData::NullableFloat64(scenario_values[idx].clone()),
                )
                .with_role(TableColumnRole::Measure),
            );

            if *scenario_name != baseline_name
                && let Some(pct_idx) = non_baseline_names
                    .iter()
                    .position(|name| *name == *scenario_name)
            {
                let frac_col_name = format!("{}_vs_{}_frac", scenario_name, baseline_name);
                columns.push(
                    TableColumn::new(
                        frac_col_name,
                        TableColumnData::NullableFloat64(pct_values[pct_idx].clone()),
                    )
                    .with_role(TableColumnRole::Measure),
                );
            }
        }

        let mut metadata = IndexMap::new();
        metadata.insert("layout".to_string(), json!("long"));
        metadata.insert("source".to_string(), json!("scenario_results"));
        metadata.insert("baseline".to_string(), json!(baseline_name));

        TableEnvelope::new(columns, metadata).map_err(Into::into)
    }
}

/// Apply typed scenario overrides to forecast periods.
///
/// Forecast overrides replace the node's forecast specification (making the
/// node `Mixed`, as [`ModelBuilder::forecast`] does). Model-wide value
/// overrides are written to every forecast period next; per-period overrides
/// are then written on top, so they win for their own period. A per-period
/// override naming a period that is not a forecast period of the model is
/// rejected.
///
/// [`ModelBuilder::forecast`]: finstack_quant_statements::builder::ModelBuilder::forecast
fn apply_overrides(model: &mut FinancialModelSpec, overrides: &ResolvedOverrides) -> Result<()> {
    for (node_id, forecast) in &overrides.forecasts {
        forecast.validate().map_err(|err| {
            Error::forecast(format!(
                "Scenario forecast override for node '{node_id}' is invalid: {err}"
            ))
        })?;
        let node = model
            .get_node_mut(node_id)
            .ok_or_else(|| Error::invalid_input(format!("Node '{node_id}' not found in model")))?;
        node.forecast = Some(forecast.clone());
        node.node_type = NodeType::Mixed;
    }

    if overrides.model_wide.is_empty() && overrides.per_period.is_empty() {
        return Ok(());
    }

    let forecast_period_ids: Vec<PeriodId> = model
        .periods
        .iter()
        .filter(|p| !p.is_actual())
        .map(|p| p.get_id())
        .collect();

    for (node_id, value) in &overrides.model_wide {
        let node = override_target(model, node_id, value)?;
        let mut values = node.values.clone().unwrap_or_default();
        for period_id in &forecast_period_ids {
            values.insert(*period_id, *value);
        }
        node.values = Some(values);
    }

    for (node_id, by_period) in &overrides.per_period {
        for (period_id, value) in by_period {
            if !forecast_period_ids.contains(period_id) {
                return Err(Error::invalid_input(format!(
                    "Scenario override for node '{node_id}' names period '{period_id}', which is \
                     not a forecast period of the model"
                )));
            }
            let node = override_target(model, node_id, value)?;
            let mut values = node.values.clone().unwrap_or_default();
            values.insert(*period_id, *value);
            node.values = Some(values);
        }
    }

    Ok(())
}

/// Resolve the node an override targets, checking its declared value type
/// against the supplied amount or scalar.
fn override_target<'m>(
    model: &'m mut FinancialModelSpec,
    node_id: &str,
    value: &AmountOrScalar,
) -> Result<&'m mut finstack_quant_statements::types::NodeSpec> {
    let node = model
        .get_node_mut(node_id)
        .ok_or_else(|| Error::invalid_input(format!("Node '{node_id}' not found in model")))?;
    match (node.value_type, value) {
        (
            Some(finstack_quant_statements::types::NodeValueType::Monetary { currency }),
            AmountOrScalar::Amount(money),
        ) if currency == money.currency() => {}
        (
            Some(finstack_quant_statements::types::NodeValueType::Scalar),
            AmountOrScalar::Scalar(_),
        ) => {}
        (Some(expected), supplied) => {
            return Err(Error::invalid_input(format!(
                "Scenario override for node '{node_id}' is incompatible with {expected:?}: \
                 got {supplied:?}"
            )));
        }
        (None, _) => {
            return Err(Error::invalid_input(format!(
                "Scenario override for node '{node_id}' requires a declared or inferred \
                 value_type"
            )));
        }
    }
    Ok(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_overrides_respects_parent_chain() {
        let mut scenarios = IndexMap::new();

        scenarios.insert(
            "base".to_string(),
            ScenarioDefinition {
                parent: None,
                period_overrides: IndexMap::new(),
                forecast_overrides: IndexMap::new(),
                overrides: IndexMap::new(),
                market_shocks: vec![MarketRateShock {
                    curve_id: "USD-SOFR-3M".into(),
                    curve_kind: RateShockCurveKind::Forward,
                    shift_bp: 50.0,
                }],
            },
        );

        let mut downside_overrides = IndexMap::new();
        downside_overrides.insert("revenue".to_string(), AmountOrScalar::scalar(90_000.0));
        scenarios.insert(
            "downside".to_string(),
            ScenarioDefinition {
                parent: Some("base".to_string()),
                period_overrides: IndexMap::new(),
                forecast_overrides: IndexMap::new(),
                overrides: downside_overrides,
                market_shocks: vec![MarketRateShock {
                    curve_id: "USD-OIS".into(),
                    curve_kind: RateShockCurveKind::Discount,
                    shift_bp: 100.0,
                }],
            },
        );

        let mut stress_overrides = IndexMap::new();
        stress_overrides.insert("revenue".to_string(), AmountOrScalar::scalar(80_000.0));
        scenarios.insert(
            "stress".to_string(),
            ScenarioDefinition {
                parent: Some("downside".to_string()),
                period_overrides: IndexMap::new(),
                forecast_overrides: IndexMap::new(),
                overrides: stress_overrides,
                market_shocks: vec![MarketRateShock {
                    curve_id: "USD-SOFR-3M".into(),
                    curve_kind: RateShockCurveKind::Forward,
                    shift_bp: 250.0,
                }],
            },
        );

        let set = ScenarioSet { scenarios };

        let base = set
            .resolve_overrides("base")
            .expect("base overrides should resolve");
        assert!(base.model_wide.is_empty());
        assert_eq!(base.market_shocks.len(), 1);
        assert_eq!(base.market_shocks[0].shift_bp, 50.0);

        let downside = set
            .resolve_overrides("downside")
            .expect("downside overrides should resolve");
        assert_eq!(
            downside.model_wide.get("revenue"),
            Some(&AmountOrScalar::scalar(90_000.0))
        );
        assert_eq!(downside.market_shocks.len(), 2);

        let stress = set
            .resolve_overrides("stress")
            .expect("stress overrides should resolve");
        assert_eq!(
            stress.model_wide.get("revenue"),
            Some(&AmountOrScalar::scalar(80_000.0))
        );
        // Stress inherits USD-OIS (+100bp) and overrides USD-SOFR-3M to +250bp.
        assert_eq!(stress.market_shocks.len(), 2);
        let sofr = stress
            .market_shocks
            .iter()
            .find(|s| s.curve_id == "USD-SOFR-3M")
            .expect("sofr shock");
        assert_eq!(sofr.shift_bp, 250.0);
    }

    #[test]
    fn removed_model_id_is_rejected_as_an_unknown_field() {
        let json = r#"{"model_id":"legacy","overrides":{}}"#;
        let error = serde_json::from_str::<ScenarioDefinition>(json)
            .expect_err("removed model_id must not be accepted");

        assert!(error.to_string().contains("unknown field `model_id`"));
    }
}
