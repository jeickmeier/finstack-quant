//! Problem, decision-space, constraint, and solver types for portfolio optimization.
//!
use super::constraints::{Constraint, Inequality};
use super::decision::{
    DecisionFeatures, DecisionItem, OptimizationDenominators, WEIGHT_BOUNDS_LABEL,
    build_decision_space, weight_bound_slacks,
};
use super::problem::PortfolioOptimizationProblem;
use super::result::{
    OptimizationStatus, PortfolioOptimizationResult, binding_constraint_names, trade_list,
};
use super::types::{
    GROSS_BASE_TOL, MetricExpr, MissingMetricPolicy, PV_PER_UNIT_TOL, PerPositionMetric,
    WeightingScheme,
};
use crate::error::{Error, Result};
use crate::metrics::{MeasureKind, measure_kind};
use crate::types::PositionId;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::wire::SchemaVersion;
use finstack_quant_valuations::metrics::MetricId;
use good_lp::{Expression, Solution, SolverModel, constraint, default_solver, variable};
use indexmap::IndexMap;

/// Filtered weight sums with absolute value at or below this are treated as
/// zero when reporting `ValueWeightedAverage` bound slacks: the achieved
/// average `Σ_F wᵢ·mᵢ / Σ_F wᵢ` is undefined (the bound holds vacuously) and
/// the slack is reported as `NaN`. Matches the MO-18 post-solve tolerance on
/// the filtered weight sum.
const VWA_SLACK_DENOMINATOR_TOL: f64 = 1e-9;

/// Linear constraint: `coefficients · w (<=,>=,=) rhs`.
#[derive(Clone, Debug)]
struct LpConstraint {
    coefficients: Vec<f64>,
    relation: Inequality,
    rhs: f64,
    /// Name the row's slack is reported under: the constraint label, or
    /// `metric_bound[<index>]` for an unlabeled metric bound, or `budget`.
    name: String,
    /// For `ValueWeightedAverage` bounds: which decision items matched the
    /// filter. The `Σ_F wᵢ(mᵢ − rhs) OP 0` linearization is only equivalent
    /// to `average OP rhs` when `Σ_F wᵢ > 0`, so the solution is checked
    /// post-solve against this mask.
    vwa_filter_mask: Option<Vec<bool>>,
    /// For `ValueWeightedAverage` bounds: the caller-facing bound `rhs` in
    /// metric units. The row itself is lowered to `Σ_F wᵢ(mᵢ − rhs) OP 0`
    /// (so `LpConstraint::rhs` is 0), and this value is used post-solve to
    /// report the slack back in metric units.
    vwa_rhs: Option<f64>,
}

fn reconstruction_denominator(
    weighting: WeightingScheme,
    denominators: OptimizationDenominators,
) -> f64 {
    match weighting {
        WeightingScheme::ValueWeight => denominators.gross_pv_base,
        WeightingScheme::NotionalWeight => denominators.gross_notional,
        WeightingScheme::UnitScaling => 1.0,
    }
}

/// Collect all `MetricId`s required by the problem's `PerPositionMetric`s.
fn required_metrics(problem: &PortfolioOptimizationProblem) -> Vec<MetricId> {
    let mut metrics = Vec::new();

    let mut add_metric = |ppm: &PerPositionMetric| {
        let id = match ppm {
            PerPositionMetric::Metric(id) => id.clone(),
            PerPositionMetric::CustomKey(key) => {
                // Qualified measures such as delta::AAPL are emitted by
                // their base calculator. Keep the full key for the lookup.
                // Unregistered keys retain the chosen missing-input policy.
                let base = key.split_once("::").map_or(key.as_str(), |(base, _)| base);
                let Ok(id) = MetricId::parse_strict(base) else {
                    return;
                };
                id
            }
            _ => return,
        };
        if !metrics.contains(&id) {
            metrics.push(id);
        }
    };

    match &problem.objective {
        super::types::Objective::Maximize(expr) | super::types::Objective::Minimize(expr) => {
            match expr {
                MetricExpr::WeightedSum { metric, .. }
                | MetricExpr::ValueWeightedAverage { metric, .. } => {
                    add_metric(metric);
                }
            }
        }
    }

    for constraint in &problem.constraints {
        match constraint {
            Constraint::MetricBound { metric, .. } => match metric {
                MetricExpr::WeightedSum { metric, .. }
                | MetricExpr::ValueWeightedAverage { metric, .. } => {
                    add_metric(metric);
                }
            },
            Constraint::WeightBounds { .. }
            | Constraint::MaxTurnover { .. }
            | Constraint::Budget { .. } => {}
        }
    }

    metrics
}

/// Resolve a `PerPositionMetric` to its per‑decision coefficient, if present.
///
/// Size-independent measures (`ytm`, `duration_mod`), attributes and
/// constants pass through. A money measure (`dv01`, `cs01`, `theta`, …) is
/// converted to base currency and expressed per unit of the weighting
/// denominator (see [`DecisionFeatures::money_scale`]), so `Σ wᵢ mᵢ` is the
/// book's base-currency amount per unit of gross PV or notional, or the
/// book's amount under `UnitScaling`. A measure that grows with size but is
/// not a currency amount has no such form and is rejected.
///
/// Returns `None` when the metric/attribute is missing for the position;
/// callers apply the [`MissingMetricPolicy`] on top of this.
fn per_position_metric_raw(
    ppm: &PerPositionMetric,
    item: &DecisionItem,
    feat: &DecisionFeatures,
) -> Result<Option<f64>> {
    let key = match ppm {
        PerPositionMetric::Metric(id) => id.as_str(),
        PerPositionMetric::CustomKey(key) => key.as_str(),
        _ => return Ok(ppm.resolve(&feat.measures, &feat.attributes, feat.pv_base)),
    };
    let Some(&value) = feat.measures.get(key) else {
        return Ok(None);
    };
    let metric_id = key.parse::<MetricId>()?;
    match measure_kind(&metric_id, feat.measure_bases.get(key).copied()) {
        MeasureKind::Level => Ok(Some(value)),
        MeasureKind::Money => feat
            .money_scale
            .map(|scale| Some(value * scale))
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "'{key}' on position '{}' is a currency amount, but the position has \
                     zero weight per unit under this weighting scheme (zero PV under \
                     ValueWeight, zero deal notional under NotionalWeight), so its amount \
                     cannot be carried; use UnitScaling or filter the position out",
                    item.position_id
                ))
            }),
        MeasureKind::FactorQuantity | MeasureKind::Unaggregable => {
            Err(Error::invalid_input(format!(
                "'{key}' on position '{}' grows with position size but is not a currency \
                 amount, so it has no portfolio sum; WeightedSum and ValueWeightedAverage \
                 accept size-independent measures and currency amounts only",
                item.position_id
            )))
        }
    }
}

/// Name of the input a `PerPositionMetric` reads, for error messages.
fn metric_label(metric: &PerPositionMetric) -> String {
    match metric {
        PerPositionMetric::Metric(id) => format!("metric '{}'", id.as_str()),
        PerPositionMetric::CustomKey(key) => format!("measure '{key}'"),
        PerPositionMetric::Attribute(key) => format!("attribute '{key}'"),
        PerPositionMetric::PvBase => "pv_base".to_string(),
        PerPositionMetric::AttributeIndicator(_) => "attribute indicator".to_string(),
        PerPositionMetric::Constant(_) => "constant".to_string(),
    }
}

fn expression_value(
    metric: &PerPositionMetric,
    filter: Option<&super::universe::PositionFilter>,
    item: &super::decision::DecisionItem,
    feat: &DecisionFeatures,
    missing_policy: MissingMetricPolicy,
) -> Result<Option<f64>> {
    if filter
        .is_some_and(|filter| !filter.matches(&item.entity_id, &item.position_id, &feat.attributes))
    {
        return Ok(None);
    }
    let raw = per_position_metric_raw(metric, item, feat)?;
    if matches!(missing_policy, MissingMetricPolicy::Exclude) && raw.is_none() {
        return Ok(None);
    }
    if matches!(metric, PerPositionMetric::PvBase) && !item.is_existing {
        return Err(Error::invalid_input(format!(
            "PvBase is not valid in aggregated expressions when candidate positions are in scope: candidate '{}' has no held base value (pv_base = 0). Filter candidates out or use a per-position metric/attribute.",
            item.position_id
        )));
    }
    match (raw, missing_policy) {
        (Some(v), _) => Ok(Some(v)),
        (None, MissingMetricPolicy::Zero | MissingMetricPolicy::Exclude) => Ok(Some(0.0)),
        (None, MissingMetricPolicy::Strict) => Err(Error::invalid_input(format!(
            "required input {} missing for position '{}' (MissingMetricPolicy::Strict)",
            metric_label(metric),
            item.position_id
        ))),
    }
}

/// Build coefficient vector `a` for a `MetricExpr`.
fn build_metric_coefficients(
    expr: &MetricExpr,
    feats: &[DecisionFeatures],
    missing_policy: MissingMetricPolicy,
    items: &[DecisionItem],
) -> Result<Vec<f64>> {
    let mut coeffs = Vec::with_capacity(feats.len());
    match expr {
        MetricExpr::ValueWeightedAverage {
            filter: Some(_), ..
        } => {
            return Err(Error::invalid_input(
                "MO-6: filtered ValueWeightedAverage objectives are unsupported because \
                     the filtered denominator is decision-dependent; use a MetricBound \
                     or an unfiltered average objective",
            ));
        }
        MetricExpr::WeightedSum { metric, filter }
        | MetricExpr::ValueWeightedAverage { metric, filter } => {
            for (item, feat) in items.iter().zip(feats) {
                coeffs.push(
                    expression_value(metric, filter.as_ref(), item, feat, missing_policy)?
                        .unwrap_or(0.0),
                );
            }
        }
    }

    Ok(coeffs)
}

/// Build the linearized row for `ValueWeightedAverage(metric) OP rhs`.
///
/// The bound `average(metric over F) OP rhs` is represented as
/// `Σ_F w_i * (m_i - rhs) OP 0`, avoiding the earlier dimensionally wrong
/// `Σ_F w_i * m_i OP rhs` encoding when the filtered weight share is not 1.
fn build_value_weighted_average_bound_coefficients(
    metric: &PerPositionMetric,
    filter: Option<&super::universe::PositionFilter>,
    rhs: f64,
    feats: &[DecisionFeatures],
    missing_policy: MissingMetricPolicy,
    items: &[DecisionItem],
) -> Result<(Vec<f64>, Vec<bool>)> {
    let mut coeffs = Vec::with_capacity(feats.len());
    let mut mask = Vec::with_capacity(feats.len());
    for (item, feat) in items.iter().zip(feats) {
        let value = expression_value(metric, filter, item, feat, missing_policy)?;
        mask.push(value.is_some());
        coeffs.push(value.map_or(0.0, |value| value - rhs));
    }
    Ok((coeffs, mask))
}

/// Objective coefficients plus the assembled LP constraint rows for a problem.
struct LpRows {
    coeffs_objective: Vec<f64>,
    /// For an unfiltered `ValueWeightedAverage` objective under `Exclude`:
    /// which decision items report the metric; the reported objective is
    /// divided by their solved weight sum.
    objective_average_mask: Option<Vec<bool>>,
    lp_constraints: Vec<LpConstraint>,
}

/// A solved LP model together with the bookkeeping needed to reconstruct the
/// portfolio-level result (decision variables and turnover
/// auxiliary variables).
struct AssembledModel {
    solution: Box<dyn Solution>,
    w_vars: Vec<good_lp::Variable>,
}

/// Build objective coefficients and the LP constraint rows for `problem`.
///
/// This covers Steps 4 and 5 of [`optimize`]: lowering the objective
/// expression and each [`Constraint`] into coefficient vectors. When the
/// problem declares no budget, `implicit_budget` carries the starting net
/// share `Σw₀` and a synthetic `Σw = Σw₀` row is appended; it is `None` when
/// an explicit budget is present.
fn build_lp_rows(
    problem: &PortfolioOptimizationProblem,
    decision_features: &[DecisionFeatures],
    decision_items: &[DecisionItem],
    n_vars: usize,
    implicit_budget: Option<f64>,
) -> Result<LpRows> {
    let turnover_constraint_count = problem
        .constraints
        .iter()
        .filter(|c| matches!(c, Constraint::MaxTurnover { .. }))
        .count();
    if turnover_constraint_count > 1 {
        return Err(Error::invalid_input(
            "M-9: duplicate MaxTurnover constraints are ambiguous; combine them into one cap",
        ));
    }

    let budget_constraints: Vec<f64> = problem
        .constraints
        .iter()
        .filter_map(|c| match c {
            Constraint::Budget { rhs } => Some(*rhs),
            _ => None,
        })
        .collect();
    if budget_constraints.len() > 1 {
        return Err(Error::invalid_input(
            "MO-21: duplicate Budget constraints are ambiguous (two Σwᵢ = rhs equalities); \
                 combine them into one",
        ));
    }

    // MO-19: an unfiltered ValueWeightedAverage objective is lowered to
    // the plain linear form Σ wᵢ·mᵢ, which equals the true average
    // Σ wᵢ·mᵢ / Σ wᵢ only when the weights sum to 1. Any other budget
    // scales the reported objective by Σw — and sign-flips the
    // optimization direction when Σw < 0 — so fail closed unless the
    // problem guarantees Σw = 1: an explicit Budget { rhs: 1.0 }, or the
    // implicit budget Σw = Σw₀ of a long-only book (exactly 1).
    let objective_is_unfiltered_vwa = matches!(
        &problem.objective,
        super::types::Objective::Maximize(MetricExpr::ValueWeightedAverage { filter: None, .. })
            | super::types::Objective::Minimize(MetricExpr::ValueWeightedAverage {
                filter: None,
                ..
            })
    );
    if objective_is_unfiltered_vwa
        && let Some(rhs) = budget_constraints.first().copied().or(implicit_budget)
    {
        // Exact comparison is deliberate: the Σw = 1 guarantee holds
        // only for a budget rhs that is exactly 1.0 (a caller-typed
        // literal); any other value — however close — scales the
        // lowered objective.
        #[allow(clippy::float_cmp)]
        if rhs != 1.0 {
            return Err(Error::invalid_input(format!(
                "MO-19: a ValueWeightedAverage objective is lowered to Σ wᵢ·mᵢ, which \
                         equals the true average only when the weights sum to 1; the budget \
                         is Σw = {rhs} (an explicit Budget, or the starting book's net share \
                         net/gross when none is given), so the reported objective would be \
                         scaled by {rhs}. Use Budget {{ rhs: 1.0 }} or a WeightedSum objective."
            )));
        }
    }

    let objective_expr = &problem.objective;
    let coeffs_objective = match objective_expr {
        super::types::Objective::Maximize(expr) | super::types::Objective::Minimize(expr) => {
            build_metric_coefficients(
                expr,
                decision_features,
                problem.missing_metric_policy,
                decision_items,
            )?
        }
    };

    let mut lp_constraints: Vec<LpConstraint> = Vec::new();

    for (index, constraint) in problem.constraints.iter().enumerate() {
        match constraint {
            Constraint::MetricBound {
                label,
                metric,
                op,
                rhs,
            } => {
                let (a, lowered_rhs, vwa_filter_mask, vwa_rhs) = match metric {
                    MetricExpr::ValueWeightedAverage { metric, filter } => {
                        let (coeffs, mask) = build_value_weighted_average_bound_coefficients(
                            metric,
                            filter.as_ref(),
                            *rhs,
                            decision_features,
                            problem.missing_metric_policy,
                            decision_items,
                        )?;
                        (coeffs, 0.0, Some(mask), Some(*rhs))
                    }
                    MetricExpr::WeightedSum { .. } => (
                        build_metric_coefficients(
                            metric,
                            decision_features,
                            problem.missing_metric_policy,
                            decision_items,
                        )?,
                        *rhs,
                        None,
                        None,
                    ),
                };
                lp_constraints.push(LpConstraint {
                    coefficients: a,
                    relation: *op,
                    rhs: lowered_rhs,
                    name: label
                        .clone()
                        .unwrap_or_else(|| format!("metric_bound[{index}]")),
                    vwa_filter_mask,
                    vwa_rhs,
                });
            }
            // Weight bounds are already applied to
            // `DecisionFeatures::min_weight/max_weight`; turnover is lowered
            // with auxiliary variables in `assemble_and_solve`.
            Constraint::WeightBounds { .. } | Constraint::MaxTurnover { .. } => {}
            Constraint::Budget { rhs } => {
                let coefficients = vec![1.0; n_vars];
                lp_constraints.push(LpConstraint {
                    coefficients,
                    relation: Inequality::Eq,
                    rhs: *rhs,
                    name: "budget".to_string(),
                    vwa_filter_mask: None,
                    vwa_rhs: None,
                });
            }
        }
    }

    if let Some(implicit_budget) = implicit_budget {
        lp_constraints.push(LpConstraint {
            coefficients: vec![1.0; n_vars],
            relation: Inequality::Eq,
            rhs: implicit_budget,
            name: "budget".to_string(),
            vwa_filter_mask: None,
            vwa_rhs: None,
        });
    }

    // F4-10: every reported row has a name, and two rows reporting under
    // one name would overwrite each other's slack.
    let turnover_name = problem.constraints.iter().find_map(|c| match c {
        Constraint::MaxTurnover { label, .. } => {
            Some(label.clone().unwrap_or_else(|| "turnover".to_string()))
        }
        _ => None,
    });
    let bound_names: Vec<String> = weight_bound_slacks(decision_items, decision_features)
        .into_iter()
        .map(|bound| bound.name)
        .collect();
    let mut names = std::collections::HashSet::new();
    for name in lp_constraints
        .iter()
        .map(|lc| lc.name.as_str())
        .chain(turnover_name.as_deref())
        .chain(bound_names.iter().map(String::as_str))
    {
        if !names.insert(name) {
            return Err(Error::invalid_input(format!(
                "duplicate constraint name '{name}': each metric bound, the budget, the \
                 turnover cap and each position's weight bound report a slack under their \
                 own name; relabel one of them"
            )));
        }
    }

    // F4-5: under Exclude, an unfiltered average objective averages over the
    // names that report the metric. Excluded names are frozen, so the
    // reporting weight Σ_R w is fixed by the budget and maximizing Σ_R w·m
    // maximizes the average; the reported value divides by Σ_R w*.
    let objective_average_mask = match &problem.objective {
        super::types::Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric,
            filter: None,
        })
        | super::types::Objective::Minimize(MetricExpr::ValueWeightedAverage {
            metric,
            filter: None,
        }) if matches!(problem.missing_metric_policy, MissingMetricPolicy::Exclude) => Some(
            decision_items
                .iter()
                .zip(decision_features)
                .map(|(item, feat)| {
                    Ok(
                        expression_value(metric, None, item, feat, problem.missing_metric_policy)?
                            .is_some(),
                    )
                })
                .collect::<Result<Vec<bool>>>()?,
        ),
        _ => None,
    };

    Ok(LpRows {
        coeffs_objective,
        objective_average_mask,
        lp_constraints,
    })
}

/// Declare `good_lp` variables, assemble the objective and constraint rows
/// into a solver model, and solve it.
///
/// On solver failure the error is mapped to a structured
/// [`OptimizationStatus`] and surfaced as `Ok(Err)` so the caller can
/// build the failure-result envelope.
#[allow(clippy::type_complexity)]
fn assemble_and_solve(
    problem: &PortfolioOptimizationProblem,
    decision_items: &[DecisionItem],
    decision_features: &[DecisionFeatures],
    current_weights: &IndexMap<PositionId, f64>,
    rows: &LpRows,
    n_vars: usize,
) -> Result<std::result::Result<AssembledModel, OptimizationStatus>> {
    let maximise = matches!(problem.objective, super::types::Objective::Maximize(_));
    let mut vars = good_lp::variables!();

    let mut w_vars = Vec::with_capacity(n_vars);
    for (item, feat) in decision_items.iter().zip(decision_features) {
        let current_weight = current_weights
            .get(&item.position_id)
            .copied()
            .unwrap_or(0.0);
        let (min_w, max_w) = if item.is_held {
            (current_weight, current_weight)
        } else {
            (feat.min_weight, feat.max_weight)
        };
        if max_w < min_w {
            return Err(Error::invalid_input(format!(
                "inconsistent weight bounds for '{}': min {} > max {}",
                item.position_id, min_w, max_w
            )));
        }

        w_vars.push(vars.add(variable().min(min_w).max(max_w)));
    }

    let has_turnover_constraint = problem
        .constraints
        .iter()
        .any(|c| matches!(c, Constraint::MaxTurnover { .. }));

    let mut t_vars: Vec<Option<good_lp::Variable>> = vec![None; n_vars];

    if has_turnover_constraint {
        for t_var in t_vars.iter_mut().take(n_vars) {
            *t_var = Some(vars.add(variable().min(0.0)));
        }
    }

    let mut objective_expr: Expression = 0.0.into();
    for (var, coef) in w_vars.iter().zip(&rows.coeffs_objective) {
        objective_expr += (*coef) * *var;
    }

    let mut problem_model = if maximise {
        vars.maximise(objective_expr)
    } else {
        vars.minimise(objective_expr)
    }
    .using(default_solver);

    for lc in &rows.lp_constraints {
        let mut lhs: Expression = 0.0.into();
        for (var, coef) in w_vars.iter().zip(&lc.coefficients) {
            lhs += (*coef) * *var;
        }

        problem_model = match lc.relation {
            Inequality::Le => problem_model.with(constraint!(lhs <= lc.rhs)),
            Inequality::Ge => problem_model.with(constraint!(lhs >= lc.rhs)),
            Inequality::Eq => problem_model.with(constraint!(lhs == lc.rhs)),
        };
    }

    if let Some(Constraint::MaxTurnover { max_turnover, .. }) = problem
        .constraints
        .iter()
        .find(|c| matches!(c, Constraint::MaxTurnover { .. }))
    {
        for (idx, w_var) in w_vars.iter().enumerate() {
            let Some(t_var) = t_vars[idx] else {
                continue;
            };
            let w0 = current_weights
                .get(&decision_items[idx].position_id)
                .copied()
                .unwrap_or(0.0);

            let lhs1: Expression = t_var - *w_var;
            problem_model = problem_model.with(constraint!(lhs1 >= -w0));

            let lhs2: Expression = t_var + *w_var;
            problem_model = problem_model.with(constraint!(lhs2 >= w0));
        }

        let mut lhs_turnover: Expression = 0.0.into();
        for tv in t_vars.iter().flatten() {
            lhs_turnover += *tv;
        }
        problem_model = problem_model.with(constraint!(lhs_turnover <= *max_turnover));
    }

    // Solver failures become structured `OptimizationStatus` (`Ok(Err)`):
    // `objective_value = NaN` and empty weight maps. `Infeasible` names no
    // conflicting constraints because `good_lp` does not expose an IIS.
    match problem_model.solve() {
        Ok(sol) => Ok(Ok(AssembledModel {
            solution: Box::new(sol),
            w_vars,
        })),
        Err(e) => {
            let status = match &e {
                good_lp::ResolutionError::Infeasible => OptimizationStatus::Infeasible,
                good_lp::ResolutionError::Unbounded => OptimizationStatus::Unbounded,
                _ => OptimizationStatus::Error {
                    message: e.to_string(),
                },
            };
            Ok(Err(status))
        }
    }
}

/// Ids of the decision items satisfying `predicate`, in decision order.
fn positions_where(
    items: &[DecisionItem],
    predicate: impl Fn(&DecisionItem) -> bool,
) -> Vec<PositionId> {
    items
        .iter()
        .filter(|item| predicate(item))
        .map(|item| item.position_id.clone())
        .collect()
}

/// Reconstruct the portfolio-level result from a solved LP model.
///
/// This covers the post-solve steps of [`optimize`]: optimal weights,
/// weight deltas, implied quantities, the objective value, constraint
/// slacks, and the derived turnover, trade list and binding constraints.
/// `decisions` pairs each decision item with its features, index for index.
fn reconstruct_result(
    problem: &PortfolioOptimizationProblem,
    (decision_items, decision_features): (&[DecisionItem], &[DecisionFeatures]),
    current_weights: IndexMap<PositionId, f64>,
    denominators: OptimizationDenominators,
    rows: &LpRows,
    model: &AssembledModel,
    config: &FinstackConfig,
) -> Result<PortfolioOptimizationResult> {
    let AssembledModel { solution, w_vars } = model;
    let solution = solution.as_ref();

    let mut optimal_weights: IndexMap<PositionId, f64> = IndexMap::new();
    let mut weight_deltas: IndexMap<PositionId, f64> = IndexMap::new();

    for (item, w_var) in decision_items.iter().zip(w_vars) {
        let w_star = solution.value(*w_var);
        let w0 = current_weights
            .get(&item.position_id)
            .copied()
            .unwrap_or(0.0);
        optimal_weights.insert(item.position_id.clone(), w_star);
        weight_deltas.insert(item.position_id.clone(), w_star - w0);
    }

    let mut implied_quantities: IndexMap<PositionId, f64> = IndexMap::new();
    let reconstruction_denominator = reconstruction_denominator(problem.weighting, denominators);
    for (item, feat) in decision_items.iter().zip(decision_features) {
        let w_star = optimal_weights
            .get(&item.position_id)
            .copied()
            .unwrap_or(0.0);
        let qty = if item.is_existing && item.is_held {
            item.current_quantity
        } else {
            match problem.weighting {
                WeightingScheme::NotionalWeight => {
                    if feat.deal_notional_abs > PV_PER_UNIT_TOL {
                        item.unit.quantity_of(
                            (w_star * reconstruction_denominator) / feat.deal_notional_abs,
                        )
                    } else {
                        0.0
                    }
                }
                WeightingScheme::ValueWeight => {
                    if feat.pv_per_unit.abs() > PV_PER_UNIT_TOL {
                        item.unit
                            .quantity_of((w_star * reconstruction_denominator) / feat.pv_per_unit)
                    } else {
                        0.0
                    }
                }
                // UnitScaling admits no candidates, so every item is an
                // existing position and `w*` multiplies its quantity.
                WeightingScheme::UnitScaling => item.current_quantity * w_star,
            }
        };

        implied_quantities.insert(item.position_id.clone(), qty);
    }

    let mut objective_acc = NeumaierAccumulator::new();
    for (coef, w_var) in rows.coeffs_objective.iter().zip(w_vars) {
        let w_star = solution.value(*w_var);
        objective_acc.add(*coef * w_star)?;
    }
    let objective_value = match &rows.objective_average_mask {
        Some(mask) => {
            let reporting_weight: f64 = w_vars
                .iter()
                .zip(mask)
                .filter(|(_, reports)| **reports)
                .map(|(var, _)| solution.value(*var))
                .sum();
            if reporting_weight.abs() <= VWA_SLACK_DENOMINATOR_TOL {
                f64::NAN
            } else {
                objective_acc.get_total()? / reporting_weight
            }
        }
        None => objective_acc.get_total()?,
    };

    let mut constraint_slacks: IndexMap<String, f64> = IndexMap::new();
    for lc in &rows.lp_constraints {
        let slack = if let (Some(mask), Some(bound_rhs)) = (&lc.vwa_filter_mask, lc.vwa_rhs) {
            // ValueWeightedAverage bounds are lowered to
            // `Σ_F wᵢ(mᵢ − rhs) OP 0`, whose raw row slack is in
            // weight×metric units. Report the slack in metric units
            // instead: recompute the achieved filtered average
            // (`coef + rhs` recovers `mᵢ`) and compare against the
            // caller-facing rhs. When the filtered weight sum is ~0
            // the average is undefined (the bound holds vacuously),
            // so the slack is reported as NaN.
            let mut numerator = 0.0;
            let mut filtered_weight_sum = 0.0;
            for ((var, coef), matched) in w_vars.iter().zip(&lc.coefficients).zip(mask) {
                if !matched {
                    continue;
                }
                let w = solution.value(*var);
                numerator += w * (*coef + bound_rhs);
                filtered_weight_sum += w;
            }
            if filtered_weight_sum.abs() <= VWA_SLACK_DENOMINATOR_TOL {
                f64::NAN
            } else {
                let achieved_average = numerator / filtered_weight_sum;
                match lc.relation {
                    Inequality::Le => bound_rhs - achieved_average,
                    Inequality::Ge => achieved_average - bound_rhs,
                    Inequality::Eq => (achieved_average - bound_rhs).abs(),
                }
            }
        } else {
            let mut lhs_val = 0.0;
            for (var, coef) in w_vars.iter().zip(&lc.coefficients) {
                lhs_val += *coef * solution.value(*var);
            }

            match lc.relation {
                Inequality::Le => lc.rhs - lhs_val,
                Inequality::Ge => lhs_val - lc.rhs,
                Inequality::Eq => (lhs_val - lc.rhs).abs(),
            }
        };
        constraint_slacks.insert(lc.name.clone(), slack);
    }
    if let Some(Constraint::MaxTurnover {
        label,
        max_turnover,
    }) = problem
        .constraints
        .iter()
        .find(|c| matches!(c, Constraint::MaxTurnover { .. }))
    {
        let actual_turnover: f64 = decision_items
            .iter()
            .map(|item| {
                let w0 = current_weights
                    .get(&item.position_id)
                    .copied()
                    .unwrap_or(0.0);
                let w_star = optimal_weights
                    .get(&item.position_id)
                    .copied()
                    .unwrap_or(0.0);
                (w_star - w0).abs()
            })
            .sum();
        constraint_slacks.insert(
            label.clone().unwrap_or_else(|| "turnover".to_string()),
            *max_turnover - actual_turnover,
        );
    }

    for bound in weight_bound_slacks(decision_items, decision_features) {
        let w_star = solution.value(w_vars[bound.index]);
        let slack = if bound.is_max {
            bound.bound - w_star
        } else {
            w_star - bound.bound
        };
        constraint_slacks.insert(bound.name, slack);
    }

    let turnover = weight_deltas.values().map(|d| d.abs()).sum();
    let trades = trade_list(
        &problem.portfolio,
        &problem.trade_universe.candidates,
        &current_weights,
        &optimal_weights,
        &implied_quantities,
    );
    let binding_constraints = binding_constraint_names(&mut constraint_slacks);

    Ok(PortfolioOptimizationResult {
        meta: finstack_quant_core::config::results_meta(config),
        schema_version: SchemaVersion::CURRENT,
        status: OptimizationStatus::Optimal,
        objective_value,
        turnover,
        optimal_weights,
        current_weights,
        weight_deltas,
        implied_quantities,
        trades,
        constraint_slacks,
        binding_constraints,
        degraded_positions: positions_where(decision_items, |item| item.metrics_failed),
        missing_metric_positions: positions_where(decision_items, |item| item.missing_inputs),
        label: problem.label.clone(),
    })
}

/// Solve a portfolio optimization problem as a linear program (`good_lp`
/// backend) for the given market/config context.
///
/// # Arguments
///
/// * `problem` - Portfolio, objective, constraints and trade universe to
///   optimize.
/// * `market` - Market snapshot used to price the per-position metrics the
///   objective and constraints reference.
/// * `config` - Library configuration forwarded to pricing and stamped on
///   the result metadata.
///
/// # Errors
///
/// Returns [`Error`] when:
/// - Portfolio validation fails
/// - A constraint fails [`Constraint::validate`]
/// - `WeightingScheme::UnitScaling` is used without an explicit budget (MO-9)
/// - Required metrics cannot be priced
/// - An expression sums a measure that grows with position size but is not a
///   currency amount (an unqualified Greek, a factor quantity), or a
///   currency measure sits on a position whose weight cannot carry it (zero
///   PV under `ValueWeight`, zero deal notional under `NotionalWeight`)
/// - `ValueWeight` or `NotionalWeight` has positions to trade but the starting
///   book's gross PV or notional is zero (an empty book of candidates), so no
///   target weight could be sized into a quantity
/// - `MissingMetricPolicy::Strict` and an input the problem reads is missing;
///   the error names the position and the input
/// - `UnitScaling` meets a candidate, a candidate's weight bounds are not
///   finite with `min <= max`, or two constraints report under one name
/// - The LP backend fails or returns an invalid solution
pub fn optimize(
    problem: &PortfolioOptimizationProblem,
    market: &MarketContext,
    config: &FinstackConfig,
) -> Result<PortfolioOptimizationResult> {
    problem.portfolio.validate()?;
    for constraint in &problem.constraints {
        constraint.validate()?;
    }
    // F4-7: under UnitScaling an existing weight is a multiplier of the held
    // quantity while a candidate has no held quantity, so one budget or
    // turnover row would add multipliers to raw quantities.
    if matches!(problem.weighting, WeightingScheme::UnitScaling)
        && let Some(candidate) = problem.trade_universe.candidates.first()
    {
        return Err(Error::invalid_input(format!(
            "UnitScaling weights are multipliers of held quantities; candidate '{}' has \
             none, so its weight would be a raw quantity summed with multipliers in the \
             budget and turnover rows. Use ValueWeight or NotionalWeight to add candidates",
            candidate.id
        )));
    }

    let has_budget = problem
        .constraints
        .iter()
        .any(|c| matches!(c, Constraint::Budget { .. }));

    let required_metrics = required_metrics(problem);
    let options = crate::valuation::PortfolioValuationOptions {
        strict_risk: matches!(problem.missing_metric_policy, MissingMetricPolicy::Strict),
        metrics: if required_metrics.is_empty() {
            crate::valuation::RequestedMetrics::Standard
        } else {
            crate::valuation::RequestedMetrics::StandardPlus(required_metrics.clone())
        },
    };

    let valuation =
        crate::valuation::value_portfolio(&problem.portfolio, market, config, &options)?;

    let (decision_items, mut decision_features, current_weights, denominators) =
        build_decision_space(problem, &valuation, &required_metrics, market, config)?;

    if decision_items.is_empty() {
        return Err(Error::invalid_input(
            "no decision variables in optimization problem",
        ));
    }

    let n_vars = decision_items.len();

    // F4-13: ValueWeight and NotionalWeight turn a target weight into a
    // quantity through the starting book's gross PV or notional. With none
    // (an empty or all-zero book) every traded quantity would be 0 while the
    // weights look optimal, so ask for a capital base instead.
    if reconstruction_denominator(problem.weighting, denominators) <= GROSS_BASE_TOL
        && let Some(item) = decision_items.iter().find(|item| !item.is_held)
    {
        return Err(Error::invalid_input(format!(
            "{:?} sizes trades against the starting book's gross {}, which is zero \
             (an empty or all-zero book), so '{}' and every other traded position \
             would get quantity 0; seed the book with a position carrying the capital \
             base",
            problem.weighting,
            if matches!(problem.weighting, WeightingScheme::NotionalWeight) {
                "notional"
            } else {
                "PV"
            },
            item.position_id
        )));
    }

    // D3: with no explicit Budget, Σw = Σw₀ (the starting net share). Under
    // UnitScaling a sum of multipliers is not a budget, so one must be given
    // (MO-9).
    let implicit_budget = if has_budget {
        None
    } else if matches!(problem.weighting, WeightingScheme::UnitScaling) {
        return Err(Error::invalid_input(
            "MO-9: UnitScaling requires an explicit budget or other bounding constraints; \
                 the optimizer will not synthesize sum(multipliers) = 1",
        ));
    } else {
        Some(denominators.implicit_budget(problem.weighting))
    };

    // D4: a user WeightBounds replaces an existing position's default box
    // (long [0, 1], short or negative-PV [-1, 0], UnitScaling [0, ∞)), so a
    // 130/30 bound or a cap on a negative-PV holding means what it says.
    // Further matching user bounds, and a candidate's own declared bounds,
    // intersect; an empty intersection is rejected when the LP is assembled.
    // Each side remembers the bound that set it (the tighter one; the
    // earlier on a tie), so a binding bound reports under its own label.
    for constraint in &problem.constraints {
        if let Constraint::WeightBounds {
            label,
            filter,
            min,
            max,
        } = constraint
        {
            let name = label.as_deref().unwrap_or(WEIGHT_BOUNDS_LABEL);
            for (item, feat) in decision_items.iter().zip(decision_features.iter_mut()) {
                if !filter.matches(&item.entity_id, &item.position_id, &feat.attributes) {
                    continue;
                }
                let replace = feat.has_default_bounds();
                if replace || *min > feat.min_weight {
                    feat.min_weight = *min;
                    feat.min_weight_label = Some(name.to_string());
                }
                if replace || *max < feat.max_weight {
                    feat.max_weight = *max;
                    feat.max_weight_label = Some(name.to_string());
                }
            }
        }
    }

    let rows = build_lp_rows(
        problem,
        &decision_features,
        &decision_items,
        n_vars,
        implicit_budget,
    )?;

    let model = match assemble_and_solve(
        problem,
        &decision_items,
        &decision_features,
        &current_weights,
        &rows,
        n_vars,
    )? {
        Ok(model) => model,
        Err(status) => {
            return Ok(PortfolioOptimizationResult {
                meta: finstack_quant_core::config::results_meta(config),
                schema_version: SchemaVersion::CURRENT,
                status,
                objective_value: f64::NAN,
                turnover: f64::NAN,
                optimal_weights: IndexMap::new(),
                current_weights,
                weight_deltas: IndexMap::new(),
                implied_quantities: IndexMap::new(),
                trades: Vec::new(),
                constraint_slacks: IndexMap::new(),
                binding_constraints: Vec::new(),
                degraded_positions: positions_where(&decision_items, |item| item.metrics_failed),
                missing_metric_positions: positions_where(&decision_items, |item| {
                    item.missing_inputs
                }),
                label: problem.label.clone(),
            });
        }
    };

    // Post-solve validation: the `Σ_F wᵢ(mᵢ − rhs) OP 0` linearization of a
    // ValueWeightedAverage bound is the multiply-through form of
    // `average OP rhs` and preserves the inequality sense only when the
    // filtered weight sum is non-negative. A zero sum is fine — holding
    // none of the filtered basket satisfies an average bound vacuously —
    // but a *negative* sum enforces the opposite of what the caller asked
    // (dividing by a negative quantity flips the inequality), so fail
    // loudly instead of reporting Optimal.
    for lc in &rows.lp_constraints {
        let Some(mask) = &lc.vwa_filter_mask else {
            continue;
        };
        let filtered_weight_sum: f64 = model
            .w_vars
            .iter()
            .zip(mask)
            .filter(|(_, matched)| **matched)
            .map(|(w, _)| model.solution.value(*w))
            .sum();
        if filtered_weight_sum < -1e-9 {
            return Err(Error::invalid_input(format!(
                "MO-18: ValueWeightedAverage bound '{}' has a negative filtered weight \
                     sum ({filtered_weight_sum:.3e}) at the solution, which flips the \
                     inequality sense of the average linearization — the reported optimum \
                     enforces the opposite of the requested bound. Keep the filtered \
                     positions' net weight non-negative (e.g. WeightBounds) or express \
                     the bound as a WeightedSum.",
                lc.name
            )));
        }
    }

    reconstruct_result(
        problem,
        (&decision_items, &decision_features),
        current_weights,
        denominators,
        &rows,
        &model,
        config,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AttributeValue;

    fn per_position_metric_value(
        metric: &PerPositionMetric,
        feat: &DecisionFeatures,
        missing_policy: MissingMetricPolicy,
    ) -> Result<Option<f64>> {
        let item = DecisionItem {
            position_id: PositionId::from("P"),
            entity_id: crate::types::EntityId::from("ENT"),
            is_existing: true,
            is_held: false,
            current_quantity: 1.0,
            unit: crate::position::PositionUnit::Units,
            metrics_failed: false,
            missing_inputs: false,
        };
        expression_value(metric, None, &item, feat, missing_policy)
    }
    #[test]
    fn attribute_indicator_metric_evaluates_correctly() {
        let mut attributes = IndexMap::new();
        attributes.insert(
            "rating".to_string(),
            AttributeValue::Text("CCC".to_string()),
        );
        let feat = DecisionFeatures {
            pv_base: 100.0,
            pv_per_unit: 100.0,
            deal_notional_abs: 0.0,
            measures: IndexMap::new(),
            measure_bases: IndexMap::new(),
            money_scale: Some(0.01),
            attributes,
            min_weight: 0.0,
            max_weight: 1.0,
            min_weight_label: None,
            max_weight_label: None,
        };

        let matching = per_position_metric_value(
            &PerPositionMetric::AttributeIndicator(crate::types::AttributeTest::new(
                "rating",
                crate::types::ComparisonOp::Eq,
                "CCC",
            )),
            &feat,
            MissingMetricPolicy::Zero,
        )
        .expect("should resolve");
        assert_eq!(matching, Some(1.0));

        let non_matching = per_position_metric_value(
            &PerPositionMetric::AttributeIndicator(crate::types::AttributeTest::new(
                "rating",
                crate::types::ComparisonOp::Eq,
                "BBB",
            )),
            &feat,
            MissingMetricPolicy::Zero,
        )
        .expect("should resolve");
        assert_eq!(non_matching, Some(0.0));
    }

    #[test]
    fn numeric_attribute_metric_resolves() {
        let mut attributes = IndexMap::new();
        attributes.insert("score".to_string(), AttributeValue::Number(650.0));
        let feat = DecisionFeatures {
            pv_base: 100.0,
            pv_per_unit: 100.0,
            deal_notional_abs: 0.0,
            measures: IndexMap::new(),
            measure_bases: IndexMap::new(),
            money_scale: Some(0.01),
            attributes,
            min_weight: 0.0,
            max_weight: 1.0,
            min_weight_label: None,
            max_weight_label: None,
        };

        let value = per_position_metric_value(
            &PerPositionMetric::Attribute("score".to_string()),
            &feat,
            MissingMetricPolicy::Zero,
        )
        .expect("should resolve");
        assert_eq!(value, Some(650.0));
        assert_eq!(
            per_position_metric_value(
                &PerPositionMetric::Attribute("other".to_string()),
                &feat,
                MissingMetricPolicy::Exclude
            )
            .expect("optional metric"),
            None
        );
    }

    #[test]
    fn weighted_sum_exclude_skips_missing_metric_like_vwa() {
        use crate::position::PositionUnit;
        use crate::types::{EntityId, PositionId};

        let scored = DecisionFeatures {
            pv_base: 50.0,
            pv_per_unit: 50.0,
            deal_notional_abs: 0.0,
            measures: IndexMap::from([("ytm".to_string(), 10.0)]),
            measure_bases: IndexMap::new(),
            money_scale: Some(0.02),
            attributes: IndexMap::new(),
            min_weight: 0.0,
            max_weight: 1.0,
            min_weight_label: None,
            max_weight_label: None,
        };
        let missing = DecisionFeatures {
            pv_base: 50.0,
            pv_per_unit: 50.0,
            deal_notional_abs: 0.0,
            measures: IndexMap::new(),
            measure_bases: IndexMap::new(),
            money_scale: Some(0.02),
            attributes: IndexMap::new(),
            min_weight: 0.0,
            max_weight: 1.0,
            min_weight_label: None,
            max_weight_label: None,
        };
        let items = vec![
            DecisionItem {
                position_id: PositionId::from("SCORED"),
                entity_id: EntityId::from("ENT"),
                is_existing: true,
                is_held: false,
                current_quantity: 1.0,
                unit: PositionUnit::Units,
                metrics_failed: false,
                missing_inputs: false,
            },
            DecisionItem {
                position_id: PositionId::from("MISSING"),
                entity_id: EntityId::from("ENT"),
                is_existing: true,
                is_held: true,
                current_quantity: 1.0,
                unit: PositionUnit::Units,
                metrics_failed: false,
                missing_inputs: false,
            },
        ];
        let expr = MetricExpr::WeightedSum {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        };

        let zero_coeffs = build_metric_coefficients(
            &expr,
            &[scored.clone(), missing.clone()],
            MissingMetricPolicy::Zero,
            &items,
        )
        .expect("Zero policy should resolve missing as 0");
        assert_eq!(zero_coeffs, vec![10.0, 0.0]);

        let exclude_coeffs = build_metric_coefficients(
            &expr,
            &[scored, missing],
            MissingMetricPolicy::Exclude,
            &items,
        )
        .expect("Exclude policy should skip missing names");
        assert_eq!(exclude_coeffs, vec![10.0, 0.0]);
    }
}
