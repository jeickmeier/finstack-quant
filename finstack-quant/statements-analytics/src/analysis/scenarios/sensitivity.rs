//! Sensitivity analysis engine.

use super::types::{
    ParameterSpec, PathShockMode, RateShockCurveKind, SensitivityConfig, SensitivityMode,
    SensitivityResult, SensitivityScenario, SensitivityTarget, TornadoEntry,
};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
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
        let Some(period) = self.model.periods.iter().find(|p| p.get_id() == period_id) else {
            return Err(Error::invalid_input(format!(
                "Cannot override parameter '{}': period '{}' is not part of the model's \
                 period grid",
                node_id, period_id
            )));
        };
        if period.is_actual() {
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
        RateShockCurveKind::Forward => MarketDataTarget::ForwardCurve(id).into_bump(spec),
        RateShockCurveKind::Discount => MarketDataTarget::DiscountCurve(id).into_bump(spec),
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
        .filter(|p| !p.is_actual())
        .map(|p| p.get_id())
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
#[path = "tests/sensitivity.rs"]
mod tests;
