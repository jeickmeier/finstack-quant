//! Sensitivity analysis engine.

use super::types::{
    ParameterSpec, PathShockMode, RateShockCurveKind, SensitivityConfig, SensitivityMode,
    SensitivityResult, SensitivityScenario, SensitivityTarget, TornadoEntry,
};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialModelSpec, NodeType, NodeValueType,
};
use finstack_quant_statements::{Error, Result};
use indexmap::IndexMap;

/// Run a sensitivity sweep over a statement model, with optional market context
/// for capital-structure pricing and parallel interest-rate curve shocks.
///
/// # Shock semantics
///
/// Each parameter targets one of:
/// - [`SensitivityTarget::Cell`]: point override of a single forecast cell
///   under `Value > Forecast > Formula` precedence (does not re-anchor later
///   periods of the node's own forecast, while downstream formulas move).
///   A `pct_range` requires its finite nonzero base to match the evaluated cell.
/// - [`SensitivityTarget::ForecastPath`]: uniform shock applied across every
///   forecast period (`!period.is_actual`) relative to the baseline evaluation
///   (`Absolute`, `Additive`, or `MultiplicativePct`), upgrading `Calculated`
///   nodes to `Mixed` on the trial clone so EBITDA, margin, or revenue paths
///   can be stressed directly.
/// - [`SensitivityTarget::CurveParallelBp`]: parallel shift in basis points on
///   a forward or discount curve via [`MarketContext::bump`], requiring
///   `market`, `as_of`, and `observation_cutoff`.
///
/// # Parallelism
///
/// On native targets, diagonal and tornado sensitivity run each
/// `(parameter, perturbation)` pair concurrently via Rayon; WebAssembly
/// builds (no Rayon thread pool) run the same pairs serially. Results and
/// first-failing-pair errors match bit-for-bit across native and wasm32.
///
/// Full-grid mode is serial.
///
/// # Errors
///
/// Propagates invalid sensitivity configuration, partial `(market, as_of,
/// observation_cutoff)` inputs, curve shocks without a market context,
/// parameter perturbation errors, model evaluation errors, and resource-limit
/// errors (128 parameters, 10,000 scenarios, 10 million node/period cells).
///
/// # Arguments
///
/// * `model` - Baseline statement model; sweeps vary forecast inputs on owned
///   copies and leave this model unchanged.
/// * `config` - Sensitivity mode, target metrics for tornado ranking, and a
///   non-empty parameter sweep with distinct targets and finite shock values.
/// * `market` - Optional market context (curves, fixings, FX) for pricing
///   capital-structure cashflows and applying `CurveParallelBp` shocks. Must be
///   supplied together with `as_of` and `observation_cutoff`.
/// * `as_of` - Optional pricing date shared across baseline and shocked runs.
/// * `observation_cutoff` - Optional point-in-time publication cutoff shared
///   across baseline and shocked runs.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::PeriodId;
/// use finstack_quant_statements::builder::ModelBuilder;
/// use finstack_quant_statements::types::AmountOrScalar;
/// use finstack_quant_statements::Result;
/// use finstack_quant_statements_analytics::analysis::{run_sensitivity, SensitivityConfig, SensitivityMode, ParameterSpec};
///
/// # fn main() -> Result<()> {
/// let model = {
///     let mut model_builder = ModelBuilder::new("sensitivity_test");
///     model_builder.periods("2025Q1..Q2", None)?;
///     model_builder.value("revenue", &[
///         (PeriodId::quarter(2025, 1).expect("valid period fixture"), AmountOrScalar::scalar(100_000.0)),
///         (PeriodId::quarter(2025, 2).expect("valid period fixture"), AmountOrScalar::scalar(110_000.0)),
///     ]);
///     model_builder.compute("cogs", "revenue * 0.6")?;
///     model_builder.compute("gross_profit", "revenue - cogs")?;
///     model_builder.build()?
/// };
///
/// let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
///
/// config.add_parameter(ParameterSpec::with_percentages(
///     "revenue",
///     PeriodId::quarter(2025, 1).expect("valid period fixture"),
///     100_000.0,
///     vec![-10.0, 0.0, 10.0],
/// )?);
/// config.add_target_metric("gross_profit");
///
/// let result = run_sensitivity(&model, &config, None, None, None)?;
/// assert_eq!(result.scenarios.len(), 3);
/// # Ok(())
/// # }
/// ```
pub fn run_sensitivity(
    model: &FinancialModelSpec,
    config: &SensitivityConfig,
    market: Option<&MarketContext>,
    as_of: Option<Date>,
    observation_cutoff: Option<ObservationCutoff>,
) -> Result<SensitivityResult> {
    let context = match (market, as_of, observation_cutoff) {
        (None, None, None) => None,
        (Some(market), Some(as_of), Some(cutoff)) => Some(MarketEvalContext {
            market,
            as_of,
            cutoff,
        }),
        _ => {
            return Err(Error::invalid_input(
                "Sensitivity market, pricing date and observation cutoff must be supplied together",
            ));
        }
    };
    SensitivityAnalyzer { model, context }.run(config)
}

#[derive(Clone, Copy)]
struct MarketEvalContext<'a> {
    market: &'a MarketContext,
    as_of: Date,
    cutoff: ObservationCutoff,
}

/// Sweep state shared by the sensitivity modes: the baseline model every
/// perturbation clones plus optional shared market evaluation context.
struct SensitivityAnalyzer<'a> {
    model: &'a FinancialModelSpec,
    context: Option<MarketEvalContext<'a>>,
}

const MAX_PARAMETERS: usize = 128;
const MAX_SCENARIOS: usize = 10_000;
const MAX_EVALUATION_CELLS: usize = 10_000_000;

impl<'a> SensitivityAnalyzer<'a> {
    fn run(&self, config: &SensitivityConfig) -> Result<SensitivityResult> {
        let scenario_count = self.validate_config(config)?;
        match config.mode {
            SensitivityMode::Diagonal => self.run_diagonal(config),
            SensitivityMode::FullGrid => self.run_full_grid(config, scenario_count),
            SensitivityMode::Tornado => self.run_tornado(config),
        }
    }

    fn validate_config(&self, config: &SensitivityConfig) -> Result<usize> {
        if config.parameters.is_empty() || config.parameters.len() > MAX_PARAMETERS {
            return Err(Error::invalid_input(format!(
                "Sensitivity requires 1..={MAX_PARAMETERS} parameters"
            )));
        }
        let mut count = if config.mode == SensitivityMode::FullGrid {
            1usize
        } else {
            0usize
        };
        let mut seen = std::collections::HashSet::new();
        for parameter in &config.parameters {
            let key = parameter.parameter_key();
            if !seen.insert(key) {
                return Err(Error::invalid_input(
                    "Sensitivity parameters must name distinct targets",
                ));
            }
            if matches!(parameter.target, SensitivityTarget::CurveParallelBp { .. })
                && self.context.is_none()
            {
                return Err(Error::invalid_input(
                    "CurveParallelBp sensitivity requires market, as_of, and observation_cutoff",
                ));
            }
            let size = parameter.perturbations().len();
            if !parameter.base_value.is_finite()
                || size == 0
                || parameter.perturbations().any(|value| !value.is_finite())
            {
                return Err(Error::invalid_input(
                    "Sensitivity base values and perturbations must be finite, with at least one perturbation per parameter",
                ));
            }
            count = if config.mode == SensitivityMode::FullGrid {
                count.checked_mul(size)
            } else {
                count.checked_add(size)
            }
            .ok_or_else(|| Error::invalid_input("Sensitivity scenario count overflow"))?;
            if count > MAX_SCENARIOS {
                return Err(Error::invalid_input(format!(
                    "Sensitivity exceeds {MAX_SCENARIOS} scenarios"
                )));
            }
        }
        let cells = count
            .checked_add(1)
            .and_then(|evaluations| evaluations.checked_mul(self.model.nodes.len()))
            .and_then(|node_evaluations| node_evaluations.checked_mul(self.model.periods.len()))
            .ok_or_else(|| Error::invalid_input("Sensitivity evaluation size overflow"))?;
        if cells > MAX_EVALUATION_CELLS {
            return Err(Error::invalid_input(format!(
                "Sensitivity exceeds {MAX_EVALUATION_CELLS} model node/period evaluation cells"
            )));
        }
        Ok(count)
    }

    fn evaluate_trial(
        &self,
        evaluator: &mut Evaluator,
        model: &FinancialModelSpec,
        prepared: Option<&finstack_quant_statements::evaluator::PreparedEvaluation>,
        bumps: &[MarketBump],
    ) -> Result<StatementResult> {
        match self.context {
            Some(ctx) => {
                if bumps.is_empty() {
                    evaluator.evaluate_with_market(model, ctx.market, ctx.as_of, ctx.cutoff)
                } else {
                    let bumped = ctx
                        .market
                        .bump(bumps.iter().cloned())
                        .map_err(|err| Error::eval(format!("Market bump failed: {err}")))?;
                    evaluator.evaluate_with_market(model, &bumped, ctx.as_of, ctx.cutoff)
                }
            }
            None => match prepared {
                Some(plan) => evaluator.evaluate_prepared(model, plan),
                None => {
                    let local_plan = evaluator.prepare(model)?;
                    evaluator.evaluate_prepared(model, &local_plan)
                }
            },
        }
    }

    fn evaluate_baseline(
        &self,
        config: &SensitivityConfig,
        evaluator: &mut Evaluator,
        prepared: &finstack_quant_statements::evaluator::PreparedEvaluation,
    ) -> Result<StatementResult> {
        let baseline = self.evaluate_trial(evaluator, self.model, Some(prepared), &[])?;
        for parameter in &config.parameters {
            parameter.validate_base(&baseline)?;
        }
        Ok(baseline)
    }

    /// Run diagonal sensitivity (one-at-a-time).
    fn run_diagonal(&self, config: &SensitivityConfig) -> Result<SensitivityResult> {
        let work: Vec<(&ParameterSpec, f64)> = config
            .parameters
            .iter()
            .flat_map(|param| param.perturbations().map(move |shock| (param, shock)))
            .collect();

        let mut base_evaluator = Evaluator::new();
        let prepared = base_evaluator.prepare(self.model)?;
        let baseline = self.evaluate_baseline(config, &mut base_evaluator, &prepared)?;

        let scenarios: Vec<SensitivityScenario> =
            finstack_quant_core::parallel::try_map_ordered(&work, |(param, perturbation)| {
                let mut local_model = self.model.clone();
                let mut local_evaluator = base_evaluator.clone();
                let mut bumps = Vec::new();

                let structural_change = self.apply_shock(
                    &mut local_model,
                    &baseline,
                    &param.target,
                    *perturbation,
                    &mut bumps,
                )?;

                let reusable_plan = (!structural_change).then_some(&prepared);
                let results =
                    self.evaluate_trial(&mut local_evaluator, &local_model, reusable_plan, &bumps)?;

                let mut parameter_values = IndexMap::new();
                parameter_values.insert(param.parameter_key(), *perturbation);

                Ok::<_, Error>(SensitivityScenario {
                    parameter_values,
                    results,
                })
            })?;

        Ok(SensitivityResult {
            config: config.clone(),
            scenarios,
            baseline: Some(baseline),
        })
    }

    /// Run full grid sensitivity (factorial).
    fn run_full_grid(
        &self,
        config: &SensitivityConfig,
        scenario_count: usize,
    ) -> Result<SensitivityResult> {
        let mut evaluator = Evaluator::new();
        let prepared = evaluator.prepare(self.model)?;
        let baseline = self.evaluate_baseline(config, &mut evaluator, &prepared)?;

        let mut grid_plan = None;
        let mut scenarios = Vec::with_capacity(scenario_count);
        let mut indices = vec![0usize; config.parameters.len()];
        for _ in 0..scenario_count {
            let mut local_model = self.model.clone();
            let mut bumps = Vec::new();
            let mut parameter_values = IndexMap::new();

            for (param, &index) in config.parameters.iter().zip(&indices) {
                let perturbation = param.perturbations().nth(index).ok_or_else(|| {
                    Error::eval("Sensitivity grid index exceeds the configured range")
                })?;
                self.apply_shock(
                    &mut local_model,
                    &baseline,
                    &param.target,
                    perturbation,
                    &mut bumps,
                )?;
                parameter_values.insert(param.parameter_key(), perturbation);
            }

            let results = if self.context.is_some() {
                self.evaluate_trial(&mut evaluator, &local_model, None, &bumps)?
            } else {
                let plan = match &grid_plan {
                    Some(plan) => plan,
                    None => grid_plan.insert(evaluator.prepare(&local_model)?),
                };
                evaluator.evaluate_prepared(&local_model, plan)?
            };

            scenarios.push(SensitivityScenario {
                parameter_values,
                results,
            });
            for (index, parameter) in indices.iter_mut().zip(&config.parameters).rev() {
                *index += 1;
                if *index < parameter.perturbations().len() {
                    break;
                }
                *index = 0;
            }
        }

        Ok(SensitivityResult {
            config: config.clone(),
            scenarios,
            baseline: Some(baseline),
        })
    }

    /// Run tornado sensitivity.
    fn run_tornado(&self, config: &SensitivityConfig) -> Result<SensitivityResult> {
        let mut result = self.run_diagonal(config)?;
        if config.target_metrics.is_empty() {
            return Ok(result);
        }

        let baseline = result
            .baseline
            .as_ref()
            .ok_or_else(|| Error::eval("Missing sensitivity baseline"))?;
        let mut ranked: Vec<_> = std::mem::take(&mut result.scenarios)
            .into_iter()
            .map(|scenario| {
                let impact =
                    max_target_impact(baseline, &scenario.results, &config.target_metrics)?;
                Ok((impact, scenario))
            })
            .collect::<Result<_>>()?;
        ranked.sort_by(|(lhs, _), (rhs, _)| descending_f64(*lhs, *rhs));
        result.scenarios = ranked.into_iter().map(|(_, scenario)| scenario).collect();
        Ok(result)
    }

    /// Apply one shock to `model` or `bumps`. Returns `true` if `model` underwent
    /// a structural change requiring a fresh
    /// [`PreparedEvaluation`](finstack_quant_statements::evaluator::PreparedEvaluation).
    fn apply_shock(
        &self,
        model: &mut FinancialModelSpec,
        baseline: &StatementResult,
        target: &SensitivityTarget,
        shock: f64,
        bumps: &mut Vec<MarketBump>,
    ) -> Result<bool> {
        match target {
            SensitivityTarget::Cell { node_id, period_id } => {
                let had_slot = self
                    .model
                    .get_node(node_id)
                    .and_then(|node| node.values.as_ref())
                    .is_some_and(|values| values.contains_key(period_id));
                self.apply_cell_override(model, node_id, *period_id, shock)?;
                Ok(!had_slot)
            }
            SensitivityTarget::ForecastPath { node_id, mode } => {
                apply_forecast_path_shock(model, baseline, node_id, *mode, shock)?;
                Ok(true)
            }
            SensitivityTarget::CurveParallelBp {
                curve_id,
                curve_kind,
            } => {
                bumps.push(rate_shock_to_bump(curve_id, *curve_kind, shock));
                Ok(false)
            }
        }
    }

    fn apply_cell_override(
        &self,
        model: &mut FinancialModelSpec,
        node_id: &str,
        period_id: finstack_quant_core::dates::PeriodId,
        value: f64,
    ) -> Result<()> {
        let Some(period) = self.model.periods.iter().find(|p| p.id == period_id) else {
            return Err(Error::invalid_input(format!(
                "Cannot override parameter '{}': period '{}' is not part of the model's \
                 period grid",
                node_id, period_id
            )));
        };
        if period.is_actual {
            return Err(Error::invalid_input(format!(
                "Cannot override parameter '{}' for actual (historical) period '{}'; \
                 sensitivities may only bump forecast periods",
                node_id, period_id
            )));
        }

        if let Some(node) = model.nodes.get_mut(node_id) {
            let typed_value = match node.value_type {
                Some(NodeValueType::Monetary { currency }) => {
                    AmountOrScalar::amount(value, currency)?
                }
                Some(NodeValueType::Scalar) => AmountOrScalar::scalar(value),
                None => {
                    return Err(Error::invalid_input(format!(
                        "Cannot override parameter '{node_id}' without a declared or inferred \
                         value_type"
                    )));
                }
            };
            let mut values = node.values.clone().unwrap_or_default();
            values.insert(period_id, typed_value);
            node.values = Some(values);
            Ok(())
        } else {
            Err(Error::invalid_input(format!(
                "Node '{}' not found",
                node_id
            )))
        }
    }
}

/// Convert a parallel rate shift in bps into a [`MarketBump`].
pub(crate) fn rate_shock_to_bump(
    curve_id: &str,
    curve_kind: RateShockCurveKind,
    shift_bp: f64,
) -> MarketBump {
    let id = CurveId::new(curve_id);
    let spec = BumpSpec::parallel_bp(shift_bp);
    match curve_kind {
        RateShockCurveKind::Forward => MarketBump::ForwardCurve { id, spec },
        RateShockCurveKind::Discount => MarketBump::DiscountCurve { id, spec },
    }
}

/// Apply a uniform forecast-path shock across all forecast periods of `node_id`
/// relative to `baseline`, upgrading `Calculated` nodes to `Mixed` so formula
/// nodes (such as EBITDA or margin) can be stressed cleanly without mutating
/// actual periods.
pub(crate) fn apply_forecast_path_shock(
    model: &mut FinancialModelSpec,
    baseline: &StatementResult,
    node_id: &str,
    mode: PathShockMode,
    shock: f64,
) -> Result<()> {
    if !shock.is_finite() {
        return Err(Error::invalid_input(format!(
            "Forecast-path shock for '{node_id}' must be finite, got {shock}"
        )));
    }
    let forecast_periods: Vec<PeriodId> = model
        .periods
        .iter()
        .filter(|p| !p.is_actual)
        .map(|p| p.id)
        .collect();
    if forecast_periods.is_empty() {
        return Err(Error::invalid_input(format!(
            "Cannot apply forecast-path shock to '{node_id}': model has no forecast periods"
        )));
    }
    let value_type = model
        .nodes
        .get(node_id)
        .and_then(|n| n.value_type)
        .or_else(|| baseline.node_value_types.get(node_id).copied())
        .ok_or_else(|| {
            if model.nodes.contains_key(node_id) {
                Error::invalid_input(format!(
                    "Cannot shock forecast path of '{node_id}' without a declared or inferred value_type"
                ))
            } else {
                Error::invalid_input(format!("Node '{node_id}' not found"))
            }
        })?;

    let mut shocked_values = Vec::with_capacity(forecast_periods.len());
    for period_id in forecast_periods {
        let level = match mode {
            PathShockMode::Absolute => shock,
            PathShockMode::Additive => {
                let base = crate::cell_float(baseline, node_id, &period_id).ok_or_else(|| {
                    Error::invalid_input(format!(
                        "Forecast-path additive shock on '{node_id}' requires a baseline value \
                         in forecast period {period_id}"
                    ))
                })?;
                base + shock
            }
            PathShockMode::MultiplicativePct => {
                let base = crate::cell_float(baseline, node_id, &period_id).ok_or_else(|| {
                    Error::invalid_input(format!(
                        "Forecast-path percentage shock on '{node_id}' requires a baseline value \
                         in forecast period {period_id}"
                    ))
                })?;
                base * (1.0 + shock / 100.0)
            }
        };
        if !level.is_finite() {
            return Err(Error::invalid_input(format!(
                "Forecast-path shock on '{node_id}' produced non-finite value in period {period_id}"
            )));
        }
        let typed = match value_type {
            NodeValueType::Monetary { currency } => AmountOrScalar::amount(level, currency)?,
            NodeValueType::Scalar => AmountOrScalar::scalar(level),
        };
        shocked_values.push((period_id, typed));
    }

    let node = model
        .nodes
        .get_mut(node_id)
        .ok_or_else(|| Error::invalid_input(format!("Node '{node_id}' not found")))?;
    let mut values = node.values.clone().unwrap_or_default();
    for (period_id, typed) in shocked_values {
        values.insert(period_id, typed);
    }
    node.values = Some(values);
    node.value_type = Some(value_type);
    if node.node_type == NodeType::Calculated {
        node.node_type = NodeType::Mixed;
    }
    Ok(())
}

fn max_target_impact(
    baseline: &finstack_quant_statements::evaluator::StatementResult,
    scenario: &finstack_quant_statements::evaluator::StatementResult,
    target_metrics: &[String],
) -> Result<f64> {
    let mut impact = 0.0_f64;
    for metric in target_metrics {
        let periods = baseline
            .get_node(metric)
            .filter(|periods| !periods.is_empty())
            .ok_or_else(|| Error::invalid_input(format!("Missing tornado metric '{metric}'")))?;
        for period in periods.keys() {
            let baseline_value = extract_metric_value(baseline, metric, *period)?;
            let scenario_value = extract_metric_value(scenario, metric, *period)?;
            let delta = (scenario_value - baseline_value).abs();
            if !delta.is_finite() {
                return Err(Error::invalid_input(
                    "Tornado metric impacts must be finite",
                ));
            }
            impact = impact.max(delta);
        }
    }
    Ok(impact)
}

/// Descending comparator that sorts `NaN` last.
///
/// Shared by every tornado-style ranking in the crate so entry ordering
/// cannot drift between the sensitivity sweep and the DCF sensitivity.
pub(crate) fn descending_f64(lhs: f64, rhs: f64) -> std::cmp::Ordering {
    let lhs = if lhs.is_nan() { f64::NEG_INFINITY } else { lhs };
    let rhs = if rhs.is_nan() { f64::NEG_INFINITY } else { rhs };
    rhs.total_cmp(&lhs)
}

/// Generate tornado chart entries for a specific metric from sensitivity results.
///
/// Each entry represents one parameter's downside and upside impact on the
/// target metric relative to its baseline value. Entries are sorted by
/// descending absolute swing magnitude.
/// Parameter identifiers preserve `node@period` so shocks to different
/// periods of the same node remain distinguishable.
/// Only one-at-a-time diagonal/tornado results can be ranked. Full-grid
/// scenarios combine parameters and cannot identify individual impacts, so a
/// full-grid result has no tornado and returns `None`.
///
/// # Returns
///
/// `Some(entries)` for a diagonal or tornado result; `None` for a full-grid one.
///
/// # Errors
///
/// Returns an invalid-input error for one-at-a-time results whose scenarios do
/// not identify exactly one perturbed parameter, an absent baseline, a missing
/// target metric/period, or non-finite metric values and impacts.
///
/// # Arguments
///
/// * `result`      - Completed sensitivity analysis result.
/// * `metric_node` - Node identifier for the metric to inspect.
/// * `period` - Model period at which the metric is read in the baseline and
///   every scenario. It is required because no default is meaningful: a shock
///   replaces one forecast cell (see [`run_sensitivity`]), so the metric moves
///   only in the shocked period and in later periods whose formulas read it,
///   and stays unchanged everywhere else (for example in actual periods).
pub fn generate_tornado_entries(
    result: &SensitivityResult,
    metric_node: &str,
    period: PeriodId,
) -> Result<Option<Vec<TornadoEntry>>> {
    if result.config.mode == SensitivityMode::FullGrid {
        return Ok(None);
    }
    if result
        .scenarios
        .iter()
        .any(|scenario| scenario.parameter_values.len() != 1)
    {
        return Err(Error::invalid_input(
            "Tornado scenarios must identify exactly one perturbed parameter",
        ));
    }
    let baseline = result.baseline.as_ref().ok_or_else(|| {
        Error::invalid_input("Tornado entries require the unperturbed sensitivity baseline")
    })?;
    let base = extract_metric_value(baseline, metric_node, period)?;
    let mut entries = Vec::new();

    for param in &result.config.parameters {
        if let Some(entry) = build_tornado_entry(result, param, metric_node, period, base)? {
            entries.push(entry);
        }
    }

    entries.sort_by(|a, b| descending_f64(a.swing().abs(), b.swing().abs()));

    Ok(Some(entries))
}

fn build_tornado_entry(
    result: &SensitivityResult,
    param: &ParameterSpec,
    metric_node: &str,
    period: PeriodId,
    base: f64,
) -> Result<Option<TornadoEntry>> {
    let parameter_key = param.parameter_key();
    let mut min_record: Option<(f64, f64)> = None;
    let mut max_record: Option<(f64, f64)> = None;

    for scenario in &result.scenarios {
        let Some(param_value) = scenario.parameter_values.get(&parameter_key) else {
            continue;
        };
        if !param_value.is_finite() {
            return Err(Error::invalid_input(
                "Tornado parameter values must be finite",
            ));
        }
        let metric_value = extract_metric_value(&scenario.results, metric_node, period)?;

        match &mut min_record {
            Some((current_value, current_metric)) => {
                if *param_value < *current_value {
                    *current_value = *param_value;
                    *current_metric = metric_value;
                }
            }
            None => {
                min_record = Some((*param_value, metric_value));
            }
        }

        match &mut max_record {
            Some((current_value, current_metric)) => {
                if *param_value > *current_value {
                    *current_value = *param_value;
                    *current_metric = metric_value;
                }
            }
            None => {
                max_record = Some((*param_value, metric_value));
            }
        }
    }

    let (Some((_, minimum)), Some((_, maximum))) = (min_record, max_record) else {
        return Ok(None);
    };
    let downside = minimum - base;
    let upside = maximum - base;
    if !downside.is_finite() || !upside.is_finite() || !(upside - downside).is_finite() {
        return Err(Error::invalid_input(
            "Tornado metric impacts must be finite",
        ));
    }

    Ok(Some(TornadoEntry {
        parameter_id: parameter_key,
        downside,
        upside,
    }))
}

fn extract_metric_value(results: &StatementResult, node_id: &str, period: PeriodId) -> Result<f64> {
    let value = crate::cell_float(results, node_id, &period).ok_or_else(|| {
        Error::invalid_input(format!(
            "Missing tornado metric '{node_id}' in period '{period}'"
        ))
    })?;
    if !value.is_finite() {
        return Err(Error::invalid_input(format!(
            "Tornado metric '{node_id}' in period '{period}' must be finite"
        )));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::scenarios::types::ParameterSpec;
    use crate::test_support::HandSetResult;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_core::money::Money;
    use finstack_quant_statements::builder::ModelBuilder;

    #[test]
    fn test_diagonal_sensitivity() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid period range");
            model_builder_1.value(
                "revenue",
                &[
                    (period, AmountOrScalar::scalar(100_000.0)),
                    (period2, AmountOrScalar::scalar(100_000.0)),
                ],
            );
            model_builder_1
                .compute("cogs", "revenue * 0.4")
                .expect("valid formula");
            model_builder_1
                .compute("gross_profit", "revenue - cogs")
                .expect("valid formula");
            model_builder_1.build().expect("valid model")
        };

        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        config.add_parameter(
            ParameterSpec::with_percentages("revenue", period, 100_000.0, vec![-10.0, 0.0, 10.0])
                .expect("finite shocks"),
        );
        config.add_target_metric("gross_profit");

        let result = run_sensitivity(&model, &config, None, None, None)
            .expect("sensitivity analysis should succeed");
        assert_eq!(result.scenarios.len(), 3); // 3 perturbations
    }

    #[test]
    fn test_full_grid_sensitivity_builds_cartesian_product() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("valid period range");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
            model_builder_1.value("cogs", &[(period, AmountOrScalar::scalar(40_000.0))]);
            model_builder_1
                .compute("gross_profit", "revenue - cogs")
                .expect("valid formula");
            model_builder_1.build().expect("valid model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100_000.0,
            vec![90_000.0, 110_000.0],
        ));
        config.add_parameter(ParameterSpec::new(
            "cogs",
            period,
            40_000.0,
            vec![35_000.0, 45_000.0],
        ));
        config.add_target_metric("gross_profit");

        let result =
            run_sensitivity(&model, &config, None, None, None).expect("full grid should succeed");
        assert_eq!(result.scenarios.len(), 4);
        assert!(
            result
                .scenarios
                .iter()
                .all(|scenario| scenario.parameter_values.len() == 2)
        );
    }

    #[test]
    fn test_tornado_orders_scenarios_by_target_metric_impact() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("valid period range");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
            model_builder_1.value("cogs", &[(period, AmountOrScalar::scalar(40_000.0))]);
            model_builder_1
                .compute("gross_profit", "revenue - cogs")
                .expect("valid formula");
            model_builder_1.build().expect("valid model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100_000.0,
            vec![80_000.0, 120_000.0],
        ));
        config.add_parameter(ParameterSpec::new(
            "cogs",
            period,
            40_000.0,
            vec![30_000.0, 50_000.0],
        ));
        config.add_target_metric("gross_profit");

        let result =
            run_sensitivity(&model, &config, None, None, None).expect("tornado should succeed");
        assert_eq!(result.scenarios.len(), 4);
        assert_eq!(
            result.scenarios[0].parameter_values.keys().next(),
            Some(&"revenue@2025Q1".to_string())
        );
        assert_eq!(
            result.scenarios[1].parameter_values.keys().next(),
            Some(&"revenue@2025Q1".to_string())
        );
    }

    #[test]
    fn tornado_run_rejects_missing_requested_metric() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("missing-target");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
        config.add_parameter(ParameterSpec::new("revenue", period, 100.0, vec![90.0]));
        config.add_target_metric("missing");
        assert!(
            run_sensitivity(&model, &config, None, None, None)
                .expect_err("missing target")
                .to_string()
                .contains("Missing tornado metric")
        );
    }

    #[test]
    fn tornado_run_rejects_overflowing_impact_from_finite_values() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("overflowing-impact");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(-f64::MAX))]);
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            -f64::MAX,
            vec![f64::MAX],
        ));
        config.add_target_metric("revenue");
        assert!(
            run_sensitivity(&model, &config, None, None, None)
                .expect_err("overflowing impact")
                .to_string()
                .contains("impacts must be finite")
        );
    }

    #[test]
    fn test_full_grid_scenario_metadata_distinguishes_period_overrides() {
        let period1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid period range");
            model_builder_1.value(
                "revenue",
                &[
                    (period1, AmountOrScalar::scalar(100_000.0)),
                    (period2, AmountOrScalar::scalar(110_000.0)),
                ],
            );
            model_builder_1.build().expect("valid model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period1,
            100_000.0,
            vec![90_000.0, 110_000.0],
        ));
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period2,
            110_000.0,
            vec![100_000.0, 120_000.0],
        ));

        let result =
            run_sensitivity(&model, &config, None, None, None).expect("full grid should succeed");
        assert_eq!(result.scenarios.len(), 4);
        assert!(result.scenarios.iter().all(|scenario| {
            scenario.parameter_values.contains_key("revenue@2025Q1")
                && scenario.parameter_values.contains_key("revenue@2025Q2")
        }));
    }

    #[test]
    fn test_generate_tornado_entries_rejects_nonfinite_target() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let metric = "gross_profit".to_string();
        let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100.0,
            vec![90.0, 110.0],
        ));
        config.add_parameter(ParameterSpec::new("cogs", period, 40.0, vec![30.0, 50.0]));
        config.add_target_metric(metric.clone());

        let make_results = |value: f64| {
            let mut results = StatementResult::new();
            // A `NaN` fixture value is a cell that is present without a value.
            results.set_cell(
                &metric,
                period,
                finstack_quant_statements::evaluator::ResultCell::scalar(value).unwrap_or_else(
                    |_| {
                        finstack_quant_statements::evaluator::ResultCell::unavailable(
                            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
                        )
                    },
                ),
            );
            results
        };

        let scenarios = vec![
            SensitivityScenario {
                parameter_values: [("revenue@2025Q1".to_string(), 90.0)].into_iter().collect(),
                results: make_results(80.0),
            },
            SensitivityScenario {
                parameter_values: [("revenue@2025Q1".to_string(), 110.0)]
                    .into_iter()
                    .collect(),
                results: make_results(120.0),
            },
            SensitivityScenario {
                parameter_values: [("cogs@2025Q1".to_string(), 30.0)].into_iter().collect(),
                results: make_results(f64::NAN),
            },
            SensitivityScenario {
                parameter_values: [("cogs@2025Q1".to_string(), 50.0)].into_iter().collect(),
                results: make_results(f64::NAN),
            },
        ];

        let result = SensitivityResult {
            config,
            scenarios,
            baseline: Some(make_results(100.0)),
        };
        assert!(generate_tornado_entries(&result, &metric, period).is_err());
    }

    #[test]
    fn override_at_period_outside_model_grid_errors() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("valid period range");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
            model_builder_1.build().expect("valid model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        // 2026Q1 is not in the model grid: previously a silent no-op scenario.
        config.add_parameter(ParameterSpec::new(
            "revenue",
            PeriodId::quarter(2026, 1).expect("valid period fixture"),
            100_000.0,
            vec![90_000.0, 110_000.0],
        ));

        let err = run_sensitivity(&model, &config, None, None, None)
            .expect_err("period outside the grid must error");
        assert!(
            err.to_string().contains("not part of the model"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn tornado_entries_anchor_on_true_baseline_when_base_not_in_grid() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("valid period range");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
            model_builder_1
                .compute("gross_profit", "revenue * 0.6")
                .expect("valid formula");
            model_builder_1.build().expect("valid model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        // The base value (100k) is NOT one of the perturbations.
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100_000.0,
            vec![90_000.0, 110_000.0],
        ));
        config.add_target_metric("gross_profit");

        let result = run_sensitivity(&model, &config, None, None, None).expect("tornado run");
        assert!(
            result.baseline.is_some(),
            "tornado runs must carry the unperturbed baseline"
        );

        let entries = generate_tornado_entries(&result, "gross_profit", period)
            .expect("tornado entries")
            .expect("one-at-a-time result");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].parameter_id, "revenue@2025Q1");
        // Baseline gross profit = 60k; downside 54k, upside 66k.
        assert!(
            (entries[0].downside - (-6_000.0)).abs() < 1e-9,
            "downside must anchor on the true baseline, got {}",
            entries[0].downside
        );
        assert!(
            (entries[0].upside - 6_000.0).abs() < 1e-9,
            "upside must anchor on the true baseline, got {}",
            entries[0].upside
        );
    }

    #[test]
    fn test_max_target_impact_rejects_nonfinite_and_overflowing_deltas() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let metric = "gross_profit".to_string();

        let mut baseline = StatementResult::new();
        baseline.set_scalar(&metric, period, 100.0).expect("finite");

        let mut scenario = StatementResult::new();
        scenario.set_cell(
            &metric,
            period,
            finstack_quant_statements::evaluator::ResultCell::unavailable(
                finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
            ),
        );

        assert!(max_target_impact(&baseline, &scenario, &["gross_profit".to_string()]).is_err());
        baseline
            .cells
            .get_mut("gross_profit")
            .expect("metric")
            .insert(
                period,
                finstack_quant_statements::evaluator::ResultCell::scalar(-f64::MAX)
                    .expect("finite"),
            );
        scenario
            .cells
            .get_mut("gross_profit")
            .expect("metric")
            .insert(
                period,
                finstack_quant_statements::evaluator::ResultCell::scalar(f64::MAX).expect("finite"),
            );
        assert!(max_target_impact(&baseline, &scenario, &["gross_profit".to_string()]).is_err());
        scenario
            .cells
            .get_mut("gross_profit")
            .expect("metric")
            .clear();
        assert!(max_target_impact(&baseline, &scenario, &["gross_profit".to_string()]).is_err());
    }

    #[test]
    fn test_descending_f64_orders_infinite_before_finite_and_nan_last() {
        let mut values = [10.0, f64::INFINITY, f64::NAN];

        values.sort_by(|lhs, rhs| descending_f64(*lhs, *rhs));

        assert!(values[0].is_infinite());
        assert_eq!(values[1], 10.0);
        assert!(values[2].is_nan());
    }

    #[test]
    fn monetary_sensitivity_preserves_node_currency() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("money-sensitivity");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value_money(
                "revenue",
                &[(period, Money::from((100_000_i64, Currency::USD)))],
            );
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100_000.0,
            vec![110_000.0],
        ));
        config.add_target_metric("revenue");

        let result = run_sensitivity(&model, &config, None, None, None).expect("sensitivity");
        let shocked = result.scenarios[0]
            .results
            .get_money("revenue", &period)
            .expect("monetary result");
        assert_eq!(shocked.currency(), Currency::USD);
        assert_eq!(shocked.amount(), 110_000.0);
    }

    #[test]
    fn diagonal_with_several_missing_nodes_reports_the_first_in_order() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("missing_nodes");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("valid period range");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.build().expect("valid model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        config.add_parameter(ParameterSpec::new("revenue", period, 100.0, vec![90.0]));
        for i in 0..8 {
            config.add_parameter(ParameterSpec::new(
                format!("missing_{i}"),
                period,
                1.0,
                vec![1.0, 2.0],
            ));
        }
        for _ in 0..20 {
            let err = run_sensitivity(&model, &config, None, None, None)
                .expect_err("missing nodes must fail");
            assert!(
                err.to_string().contains("'missing_0'"),
                "expected the first missing node, got {err}"
            );
        }
    }

    #[test]
    fn tornado_parameter_identifiers_distinguish_same_node_in_different_periods() {
        let first = PeriodId::quarter(2025, 1).expect("quarter");
        let second = PeriodId::quarter(2025, 2).expect("quarter");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("period-identities");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("periods");
            model_builder_1.value(
                "revenue",
                &[
                    (first, AmountOrScalar::scalar(100.0)),
                    (second, AmountOrScalar::scalar(100.0)),
                ],
            );
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        for period in [first, second] {
            config.add_parameter(ParameterSpec::new(
                "revenue",
                period,
                100.0,
                vec![90.0, 110.0],
            ));
        }
        let result = run_sensitivity(&model, &config, None, None, None).expect("sensitivity");
        let entries = generate_tornado_entries(&result, "revenue", first)
            .expect("entries")
            .expect("one-at-a-time result");
        let ids: Vec<_> = entries
            .iter()
            .map(|entry| entry.parameter_id.as_str())
            .collect();
        assert_eq!(ids, ["revenue@2025Q1", "revenue@2025Q2"]);
    }

    #[test]
    fn rejects_oversized_cartesian_grid_before_preparing_model() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("limits");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
        for index in 0..25 {
            // Missing nodes would fail during evaluation; the grid size must
            // fail first without constructing 2^25 combinations.
            config.add_parameter(ParameterSpec::new(
                format!("missing_{index}"),
                period,
                1.0,
                vec![0.0, 1.0],
            ));
        }
        let error = run_sensitivity(&model, &config, None, None, None).expect_err("oversized grid");
        assert!(error.to_string().contains("10000 scenarios"), "{error}");
    }

    #[test]
    fn rejects_oversized_diagonal_and_tornado_sweeps() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("limits");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.build().expect("model")
        };
        for mode in [SensitivityMode::Diagonal, SensitivityMode::Tornado] {
            let mut config = SensitivityConfig::new(mode);
            config.add_parameter(ParameterSpec::new(
                "revenue",
                period,
                100.0,
                vec![100.0; MAX_SCENARIOS + 1],
            ));
            assert!(
                run_sensitivity(&model, &config, None, None, None)
                    .expect_err("too many scenarios")
                    .to_string()
                    .contains("10000 scenarios")
            );
        }
    }

    #[test]
    fn bounds_work_for_large_models_even_when_scenario_count_is_small() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let mut builder = {
            let mut model_builder_1 = ModelBuilder::new("work-limit");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1
        };
        for index in 0..1001 {
            builder.value(
                format!("node_{index}"),
                &[(period, AmountOrScalar::scalar(1.0))],
            );
        }
        let model = builder.build().expect("model");
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        config.add_parameter(ParameterSpec::new(
            "node_0",
            period,
            1.0,
            vec![1.0; MAX_SCENARIOS],
        ));
        assert!(
            run_sensitivity(&model, &config, None, None, None)
                .expect_err("too many evaluation cells")
                .to_string()
                .contains("evaluation cells")
        );
    }

    #[test]
    fn rejects_non_finite_and_duplicate_parameter_specs() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("parameters");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        config.add_parameter(ParameterSpec::new("revenue", period, 100.0, vec![f64::NAN]));
        assert!(run_sensitivity(&model, &config, None, None, None).is_err());
        config.parameters[0] = ParameterSpec::new("revenue", period, 100.0, vec![90.0]);
        config.add_parameter(config.parameters[0].clone());
        assert!(run_sensitivity(&model, &config, None, None, None).is_err());
    }

    #[test]
    fn full_grid_preserves_order_and_baseline_but_rejects_tornado_generation() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("grid");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("periods");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.value("cost", &[(period, AmountOrScalar::scalar(20.0))]);
            model_builder_1
                .compute("profit", "revenue - cost")
                .expect("formula");
            model_builder_1.build().expect("model")
        };
        let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100.0,
            vec![90.0, 110.0],
        ));
        config.add_parameter(ParameterSpec::new("cost", period, 20.0, vec![10.0, 30.0]));
        let mut result = run_sensitivity(&model, &config, None, None, None).expect("grid");
        assert_eq!(
            result
                .baseline
                .as_ref()
                .expect("baseline")
                .get("profit", &period),
            Some(80.0)
        );
        let profits: Vec<f64> = result
            .scenarios
            .iter()
            .map(|scenario| scenario.results.get("profit", &period).expect("profit"))
            .collect();
        assert_eq!(profits, vec![80.0, 60.0, 100.0, 80.0]);
        // Full-grid scenarios confound parameter impacts: a typed none, not an error.
        assert!(
            generate_tornado_entries(&result, "profit", period)
                .expect("full grid is not an error")
                .is_none()
        );
        // Public JSON results can mislabel joint shocks as one-at-a-time runs.
        result.config.mode = SensitivityMode::Diagonal;
        let error = generate_tornado_entries(&result, "profit", period)
            .expect_err("joint shocks must not masquerade as individual impacts");
        assert!(error.to_string().contains("exactly one"));
    }

    #[test]
    fn missing_baseline_is_rejected_instead_of_using_a_shocked_scenario() {
        let result = SensitivityResult {
            config: SensitivityConfig::new(SensitivityMode::Diagonal),
            scenarios: vec![],
            baseline: None,
        };
        let period = PeriodId::quarter(2025, 1).expect("period");
        assert!(generate_tornado_entries(&result, "profit", period).is_err());
    }

    #[test]
    fn tornado_generation_rejects_missing_targets_and_overflowing_impacts() {
        let period = PeriodId::quarter(2025, 1).expect("period");
        let later_period = PeriodId::quarter(2025, 2).expect("period");
        let make_result = |base: f64, minimum: f64, maximum: f64| {
            let make_statement = |value| {
                let mut statement = StatementResult::new();
                statement.set_cell(
                    "profit",
                    period,
                    finstack_quant_statements::evaluator::ResultCell::scalar(value).unwrap_or_else(
                        |_| {
                            finstack_quant_statements::evaluator::ResultCell::unavailable(
                            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
                        )
                        },
                    ),
                );
                statement
            };
            let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
            config.add_parameter(ParameterSpec::new(
                "revenue",
                period,
                100.0,
                vec![90.0, 110.0],
            ));
            SensitivityResult {
                config,
                scenarios: [90.0, 110.0]
                    .into_iter()
                    .zip([minimum, maximum])
                    .map(|(parameter, metric)| SensitivityScenario {
                        parameter_values: [("revenue@2025Q1".to_string(), parameter)]
                            .into_iter()
                            .collect(),
                        results: make_statement(metric),
                    })
                    .collect(),
                baseline: Some(make_statement(base)),
            }
        };
        let mut result = make_result(100.0, 90.0, 110.0);
        assert!(generate_tornado_entries(&result, "missing", period).is_err());
        assert!(generate_tornado_entries(&result, "profit", later_period).is_err());
        result.scenarios[0]
            .results
            .cells
            .get_mut("profit")
            .expect("metric")
            .clear();
        result.scenarios[0]
            .results
            .cells
            .get_mut("profit")
            .expect("metric")
            .insert(
                later_period,
                finstack_quant_statements::evaluator::ResultCell::scalar(90.0).expect("finite"),
            );
        // A scenario missing the metric at the requested period is rejected;
        // it must not compare different periods across scenarios.
        assert!(generate_tornado_entries(&result, "profit", period).is_err());

        for (base, minimum, maximum) in [
            (f64::NAN, 90.0, 110.0),
            (f64::INFINITY, 90.0, 110.0),
            (100.0, 90.0, f64::INFINITY),
            (-f64::MAX, f64::MAX, f64::MAX),
            (0.0, -f64::MAX, f64::MAX),
        ] {
            assert!(
                generate_tornado_entries(&make_result(base, minimum, maximum), "profit", period)
                    .is_err()
            );
        }
        result.scenarios.clear();
        assert!(
            generate_tornado_entries(&result, "profit", period)
                .expect("no varied parameter")
                .is_some_and(|entries| entries.is_empty())
        );
    }

    #[test]
    fn forecast_path_and_curve_parallel_bp_work_in_diagonal_and_full_grid() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use finstack_quant_core::types::InstrumentId;
        use finstack_quant_statements::types::FinancialStatementInstrument;
        use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
        use time::macros::date;

        let base_date = date!(2024 - 12 - 15);
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let q3 = PeriodId::quarter(2025, 3).unwrap();

        let mut flt_bond = Bond::example().unwrap();
        flt_bond.id = InstrumentId::new("FLT-FRN");
        flt_bond.notional = Money::new(10_000_000.0, Currency::USD).unwrap();
        flt_bond.issue_date = base_date;
        flt_bond.maturity = date!(2027 - 12 - 15);
        flt_bond.discount_curve_id = CurveId::new("USD-OIS");
        flt_bond.cashflow_spec = CashflowSpec::floating(
            "USD-SOFR-3M",
            300.0,
            Tenor::quarterly(),
            DayCount::Act360,
            Some(0),
        )
        .unwrap();

        let ois = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (5.0, (-0.04_f64 * 5.0).exp())])
            .build()
            .unwrap();
        let sofr = ForwardCurve::flat("USD-SOFR-3M", base_date, 0.04, DayCount::Act360).unwrap();
        let market = MarketContext::new()
            .insert(ois)
            .unwrap()
            .insert(sofr)
            .unwrap();

        let mut b = ModelBuilder::new("credit-grid");
        b.periods("2025Q1..Q3", Some("2025Q1")).unwrap();
        b.value_money(
            "revenue",
            &[
                (q1, Money::new(1_000_000.0, Currency::USD).unwrap()),
                (q2, Money::new(1_000_000.0, Currency::USD).unwrap()),
                (q3, Money::new(1_000_000.0, Currency::USD).unwrap()),
            ],
        );
        // Calculated EBITDA node shocked via ForecastPath MultiplicativePct.
        b.compute("ebitda", "revenue * 0.25").unwrap();
        b.add_debt("FLT-FRN", FinancialStatementInstrument::Bond(flt_bond));
        b.compute("interest", "cs.interest_expense_cash.FLT-FRN")
            .unwrap();
        b.compute("coverage", "ratio(ebitda, interest)").unwrap();
        let model = b.build().unwrap();

        // CurveParallelBp without market must fail cleanly.
        let mut no_mkt_cfg = SensitivityConfig::new(SensitivityMode::Diagonal);
        no_mkt_cfg.add_parameter(ParameterSpec::curve_parallel_bp(
            "USD-SOFR-3M",
            RateShockCurveKind::Forward,
            vec![0.0, 200.0],
        ));
        assert!(run_sensitivity(&model, &no_mkt_cfg, None, None, None).is_err());

        // 2D FullGrid: EBITDA forecast path (-20%, 0%) x SOFR (+0bp, +200bp).
        let mut grid_cfg = SensitivityConfig::new(SensitivityMode::FullGrid);
        grid_cfg.add_parameter(ParameterSpec::forecast_path(
            "ebitda",
            PathShockMode::MultiplicativePct,
            vec![-20.0, 0.0],
        ));
        grid_cfg.add_parameter(ParameterSpec::curve_parallel_bp(
            "USD-SOFR-3M",
            RateShockCurveKind::Forward,
            vec![0.0, 200.0],
        ));
        grid_cfg.add_target_metric("coverage");

        let res = run_sensitivity(
            &model,
            &grid_cfg,
            Some(&market),
            Some(base_date),
            Some(ObservationCutoff::FullSnapshot),
        )
        .expect("market-aware full grid");
        assert_eq!(res.scenarios.len(), 4);

        // Q1 is actual -> EBITDA stays 250k even in the -20% haircut scenario;
        // Q2 & Q3 are forecast -> EBITDA drops to 200k.
        let haircut_base_rate = &res.scenarios[0].results;
        let haircut_high_rate = &res.scenarios[1].results;
        let base_ebitda_base_rate = &res.scenarios[2].results;
        let base_ebitda_high_rate = &res.scenarios[3].results;

        assert_eq!(haircut_base_rate.get("ebitda", &q1), Some(250_000.0));
        assert_eq!(haircut_base_rate.get("ebitda", &q2), Some(200_000.0));
        assert_eq!(haircut_base_rate.get("ebitda", &q3), Some(200_000.0));

        // +200bp SOFR shock strictly increases floating interest and reduces coverage.
        let int_low = base_ebitda_base_rate.get("interest", &q2).unwrap();
        let int_high = base_ebitda_high_rate.get("interest", &q2).unwrap();
        assert!(
            int_high > int_low,
            "expected +200bp SOFR to raise floating interest: {int_high} vs {int_low}"
        );
        let cov_best = base_ebitda_base_rate.get("coverage", &q2).unwrap();
        let cov_worst = haircut_high_rate.get("coverage", &q2).unwrap();
        assert!(cov_worst < cov_best);
    }
}
