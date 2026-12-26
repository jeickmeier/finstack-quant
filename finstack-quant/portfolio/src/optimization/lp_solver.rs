//! Linear-program lowering, solve execution, feasibility verification, and result reconstruction.

use super::constraints::{Constraint, Inequality};
use super::decision::{
    DecisionFeatures, DecisionItem, OptimizationDenominators, WEIGHT_BOUNDS_LABEL,
    build_candidate_portfolio, build_decision_space, weight_bound_slacks,
};
use super::problem::PortfolioOptimizationProblem;
use super::result::{
    OptimizationStatus, PortfolioOptimizationResult, binding_constraint_names, trade_list,
};
use super::types::{
    GROSS_BASE_TOL, MetricExpr, MissingMetricPolicy, PV_PER_UNIT_TOL, PerPositionMetric,
    REL_FEASIBILITY_TOL, SLACK_TOL, WeightingScheme,
};
use crate::error::{Error, Result};
use crate::metrics::{MeasureKind, measure_kind};
use crate::types::PositionId;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::wire::SchemaVersion;
use finstack_quant_valuations::metrics::MetricId;
use good_lp::{Expression, Solution, SolverModel, constraint, default_solver, variable};
use indexmap::IndexMap;

/// Filtered weight sums with absolute value at or below this are treated as
/// zero when reporting `ValueWeightedAverage` bound slacks: the achieved
/// average `Σ_F wᵢ·mᵢ / Σ_F wᵢ` is undefined (the bound holds vacuously) and
/// the slack is reported as `NaN`.
const VWA_SLACK_DENOMINATOR_TOL: f64 = 1e-9;

/// Metadata for a linearized `ValueWeightedAverage` bound row.
#[derive(Clone, Debug)]
struct VwaBoundInfo {
    /// Decision items matching the bound's filter (and reporting the metric
    /// under `MissingMetricPolicy::Exclude`).
    filter_mask: Vec<bool>,
    /// User-supplied bound right-hand side in metric units (before lowering
    /// `Σ_F wᵢ(mᵢ − rhs) OP 0`).
    bound_rhs: f64,
}

/// Linear constraint: `coefficients · w (<=,>=,=) rhs`.
#[derive(Clone, Debug)]
struct LpConstraint {
    coefficients: Vec<f64>,
    relation: Inequality,
    rhs: f64,
    /// Name the row's slack is reported under: the constraint label, or
    /// `metric_bound[<index>]` for an unlabeled metric bound, or `budget`.
    name: String,
    /// For `ValueWeightedAverage` bounds: filter mask and original bound RHS.
    /// The `Σ_F wᵢ(mᵢ − rhs) OP 0` linearization is paired with an explicit
    /// `Σ_F wᵢ >= 0` LP row and verified post-solve against this metadata.
    vwa: Option<VwaBoundInfo>,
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
    let resolved = match ppm {
        PerPositionMetric::Metric(id) => feat.measures.get_key_value(id),
        PerPositionMetric::CustomKey(key) => feat.measures.get_key_value(key.as_str()),
        _ => {
            let value = ppm.resolve(&feat.measures, &feat.attributes, feat.pv_base);
            if let Some(v) = value
                && !v.is_finite()
            {
                return Err(Error::invalid_input(format!(
                    "non-finite value ({v}) for {} on position '{}'",
                    metric_label(ppm),
                    item.position_id
                )));
            }
            return Ok(value);
        }
    };
    let Some((metric_id, &value)) = resolved else {
        return Ok(None);
    };
    if !value.is_finite() {
        return Err(Error::invalid_input(format!(
            "non-finite value ({value}) for {} on position '{}'",
            metric_label(ppm),
            item.position_id
        )));
    }
    let key = metric_id.as_str();
    match measure_kind(metric_id, feat.measure_bases.get(metric_id).copied()) {
        MeasureKind::Level => Ok(Some(value)),
        MeasureKind::Money => {
            let scale = feat.money_scale.ok_or_else(|| {
                Error::invalid_input(format!(
                    "'{key}' on position '{}' is a currency amount, but the position has \
                     zero weight per unit under this weighting scheme (zero PV under \
                     ValueWeight, zero deal notional under NotionalWeight), so its amount \
                     cannot be carried; use UnitScaling or filter the position out",
                    item.position_id
                ))
            })?;
            let scaled = value * scale;
            if !scaled.is_finite() {
                return Err(Error::invalid_input(format!(
                    "non-finite scaled value ({scaled}) for '{key}' on position '{}'",
                    item.position_id
                )));
            }
            Ok(Some(scaled))
        }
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
                "filtered ValueWeightedAverage objectives are unsupported because \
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
/// `Σ_F w_i * (m_i - rhs) OP 0`, paired with an explicit `Σ_F w_i >= 0` row
/// in the LP so long-short books cannot flip the inequality sense.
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
        let coef = match value {
            Some(v) => {
                let diff = v - rhs;
                if !diff.is_finite() {
                    return Err(Error::invalid_input(format!(
                        "non-finite ValueWeightedAverage coefficient ({v} - {rhs}) for {} on position '{}'",
                        metric_label(metric),
                        item.position_id
                    )));
                }
                diff
            }
            None => 0.0,
        };
        coeffs.push(coef);
    }
    Ok((coeffs, mask))
}

/// Metadata for an unfiltered `ValueWeightedAverage` objective under
/// `MissingMetricPolicy::Exclude`.
struct ObjectiveVwaInfo {
    /// Which decision items report the objective metric.
    reporting_mask: Vec<bool>,
    /// Budget-fixed weight sum of reporting items (`budget_rhs - Σ_{excluded} w_0`).
    /// Guaranteed non-negative (and strictly positive whenever any reporting
    /// position is tradeable).
    reporting_budget: f64,
}

/// Objective coefficients plus the assembled LP constraint rows for a problem.
struct LpRows {
    coeffs_objective: Vec<f64>,
    /// For an unfiltered `ValueWeightedAverage` objective under `Exclude`:
    /// which decision items report the metric and their budget-fixed weight
    /// sum.
    objective_vwa: Option<ObjectiveVwaInfo>,
    lp_constraints: Vec<LpConstraint>,
}

/// A solved LP model together with the bookkeeping needed to reconstruct the
/// portfolio-level result (decision variables and turnover
/// auxiliary variables).
struct AssembledModel {
    solution: Box<dyn Solution>,
    w_vars: Vec<good_lp::Variable>,
}

/// Outcome of assembling and invoking the LP solver.
enum SolveOutcome {
    Solved(AssembledModel),
    Status(OptimizationStatus),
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
    current_weights: &IndexMap<PositionId, f64>,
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
            "duplicate MaxTurnover constraints are ambiguous; combine them into one cap",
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
            "duplicate Budget constraints are ambiguous (two Σwᵢ = rhs equalities); \
             combine them into one",
        ));
    }

    // An unfiltered ValueWeightedAverage objective is lowered to the plain
    // linear form Σ wᵢ·mᵢ, which equals the true average Σ wᵢ·mᵢ / Σ wᵢ only
    // when the weights sum to 1. Any other budget scales the reported
    // objective by Σw — and sign-flips the optimization direction when Σw < 0 —
    // so fail closed unless the problem guarantees Σw = 1: an explicit
    // Budget { rhs: 1.0 }, or the implicit budget Σw = Σw₀ of a long-only book
    // (exactly 1).
    let objective_is_unfiltered_vwa = matches!(
        &problem.objective,
        super::types::Objective::Maximize(MetricExpr::ValueWeightedAverage { filter: None, .. })
            | super::types::Objective::Minimize(MetricExpr::ValueWeightedAverage {
                filter: None,
                ..
            })
    );
    let budget_rhs = budget_constraints.first().copied().or(implicit_budget);
    if objective_is_unfiltered_vwa && let Some(rhs) = budget_rhs {
        // Exact comparison is deliberate: the Σw = 1 guarantee holds
        // only for a budget rhs that is exactly 1.0 (a caller-typed
        // literal); any other value — however close — scales the
        // lowered objective.
        #[allow(clippy::float_cmp)]
        if rhs != 1.0 {
            return Err(Error::invalid_input(format!(
                "a ValueWeightedAverage objective is lowered to Σ wᵢ·mᵢ, which \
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
                let (a, lowered_rhs, vwa) = match metric {
                    MetricExpr::ValueWeightedAverage { metric, filter } => {
                        let (coeffs, filter_mask) =
                            build_value_weighted_average_bound_coefficients(
                                metric,
                                filter.as_ref(),
                                *rhs,
                                decision_features,
                                problem.missing_metric_policy,
                                decision_items,
                            )?;
                        (
                            coeffs,
                            0.0,
                            Some(VwaBoundInfo {
                                filter_mask,
                                bound_rhs: *rhs,
                            }),
                        )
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
                    ),
                };
                lp_constraints.push(LpConstraint {
                    coefficients: a,
                    relation: *op,
                    rhs: lowered_rhs,
                    name: label
                        .clone()
                        .unwrap_or_else(|| format!("metric_bound[{index}]")),
                    vwa,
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
                    vwa: None,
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
            vwa: None,
        });
    }

    // Every reported row has a name, and two rows reporting under one name
    // would overwrite each other's slack.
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

    // Under Exclude, an unfiltered average objective averages over the names
    // that report the metric. Excluded names are frozen at `current_weights`,
    // so the reporting weight sum is fixed at `budget_rhs - Σ_{excluded} w_0`:
    // - negative sum inverts Maximize/Minimize -> fail closed;
    // - zero sum with any tradeable reporting position leaves `Σ_R w·m / 0`
    //   undefined over free variables -> fail closed;
    // - zero sum with no tradeable reporting positions (all missing or all
    //   reporting held) is allowed to solve and reports `NaN` objective;
    // - positive sum maximizes/minimizes the average via Σ_R w·m and divides
    //   by the solved reporting weight sum in `reconstruct_result`.
    let objective_vwa = match &problem.objective {
        super::types::Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric,
            filter: None,
        })
        | super::types::Objective::Minimize(MetricExpr::ValueWeightedAverage {
            metric,
            filter: None,
        }) if matches!(problem.missing_metric_policy, MissingMetricPolicy::Exclude) => {
            let reporting_mask = decision_items
                .iter()
                .zip(decision_features)
                .map(|(item, feat)| {
                    Ok(
                        expression_value(metric, None, item, feat, problem.missing_metric_policy)?
                            .is_some(),
                    )
                })
                .collect::<Result<Vec<bool>>>()?;
            let Some(budget_rhs) = budget_rhs else {
                return Err(Error::invalid_input(
                    "ValueWeightedAverage objective under MissingMetricPolicy::Exclude \
                     requires a fixed budget so the reporting weight sum is constant",
                ));
            };
            let excluded_weight = neumaier_sum(
                decision_items
                    .iter()
                    .zip(&reporting_mask)
                    .filter(|&(_, &reports)| !reports)
                    .map(|(item, _)| {
                        current_weights
                            .get(&item.position_id)
                            .copied()
                            .unwrap_or(0.0)
                    }),
            )?;
            let reporting_budget = budget_rhs - excluded_weight;
            if !reporting_budget.is_finite() || reporting_budget < -VWA_SLACK_DENOMINATOR_TOL {
                return Err(Error::invalid_input(format!(
                    "ValueWeightedAverage objective under MissingMetricPolicy::Exclude has a \
                     negative reporting weight sum ({reporting_budget:.6e} = budget {budget_rhs} \
                     - excluded weight {excluded_weight:.6e}), which would invert the \
                     optimization direction. Adjust the budget, weighting scheme, or use a \
                     WeightedSum objective."
                )));
            }
            let has_tradeable_reporting = decision_items
                .iter()
                .zip(&reporting_mask)
                .any(|(item, &reports)| reports && !item.is_held);
            if reporting_budget.abs() <= VWA_SLACK_DENOMINATOR_TOL && has_tradeable_reporting {
                return Err(Error::invalid_input(format!(
                    "ValueWeightedAverage objective under MissingMetricPolicy::Exclude has a \
                     zero reporting weight sum ({reporting_budget:.6e} = budget {budget_rhs} \
                     - excluded weight {excluded_weight:.6e}) over tradeable reporting \
                     positions, so the weighted average (Σ_R w_i·m_i / Σ_R w_i) is undefined. \
                     Adjust the budget, weighting scheme, or use a WeightedSum objective."
                )));
            }
            Some(ObjectiveVwaInfo {
                reporting_mask,
                reporting_budget,
            })
        }
        _ => None,
    };

    Ok(LpRows {
        coeffs_objective,
        objective_vwa,
        lp_constraints,
    })
}

/// Declare `good_lp` variables, assemble the objective and constraint rows
/// into a solver model, and solve it.
///
/// On solver failure the error is mapped to a structured
/// [`OptimizationStatus`] and surfaced as [`SolveOutcome::Status`] so the
/// caller can build the failure-result envelope.
fn assemble_and_solve(
    problem: &PortfolioOptimizationProblem,
    decision_items: &[DecisionItem],
    decision_features: &[DecisionFeatures],
    current_weights: &IndexMap<PositionId, f64>,
    rows: &LpRows,
    n_vars: usize,
) -> Result<SolveOutcome> {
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

        // Enforce `Σ_F w_i >= 0` directly in the LP so long-short books cannot
        // flip the inequality sense of the `ValueWeightedAverage` linearization.
        if let Some(vwa) = &lc.vwa
            && vwa.filter_mask.iter().any(|&matched| matched)
        {
            let mut denom: Expression = 0.0.into();
            for (var, &matched) in w_vars.iter().zip(&vwa.filter_mask) {
                if matched {
                    denom += *var;
                }
            }
            problem_model = problem_model.with(constraint!(denom >= 0.0));
        }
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

    // Solver failures become structured `OptimizationStatus`: `objective_value = NaN`
    // and empty weight maps. `Infeasible` names no conflicting constraints because
    // `good_lp` does not expose an IIS.
    match problem_model.solve() {
        Ok(sol) => Ok(SolveOutcome::Solved(AssembledModel {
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
            Ok(SolveOutcome::Status(status))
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

/// Build the structured non-optimal result envelope (`Infeasible`, `Unbounded`,
/// or `Error`).
fn failed_result(
    problem: &PortfolioOptimizationProblem,
    decision_items: &[DecisionItem],
    current_weights: IndexMap<PositionId, f64>,
    status: OptimizationStatus,
    config: &FinstackConfig,
) -> PortfolioOptimizationResult {
    PortfolioOptimizationResult {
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
        degraded_positions: positions_where(decision_items, |item| item.metrics_failed),
        missing_metric_positions: positions_where(decision_items, |item| item.missing_inputs),
        label: problem.label.clone(),
    }
}

/// Inputs to post-solve primal feasibility verification and slack computation.
struct PostSolveInputs<'a> {
    decision_items: &'a [DecisionItem],
    decision_features: &'a [DecisionFeatures],
    current_weights: &'a IndexMap<PositionId, f64>,
    lp_constraints: &'a [LpConstraint],
    max_turnover_constraint: Option<(Option<&'a str>, f64)>,
    weights: &'a [f64],
    implied_quantities: &'a [f64],
}

/// Scale-aware primal feasibility tolerance: `SLACK_TOL + REL_FEASIBILITY_TOL * scale`.
///
/// At unit scale this stays near [`SLACK_TOL`] (`1e-6`), while scaling with
/// large constraint magnitudes (`>= 1e10`) where a single IEEE-754 ULP exceeds
/// `1e-6`. Always returns a finite non-negative tolerance.
fn feasibility_tol(scale: f64) -> f64 {
    let scale = if scale.is_finite() { scale.abs() } else { 0.0 };
    SLACK_TOL + REL_FEASIBILITY_TOL * scale
}

/// Verified post-solve constraint slacks, per-constraint tolerances, and gross turnover.
#[derive(Debug)]
struct VerifiedSolution {
    constraint_slacks: IndexMap<String, f64>,
    constraint_tolerances: IndexMap<String, f64>,
    turnover: f64,
}

/// Verify that the solver's primal solution satisfies all box bounds, held
/// locks, linear/VWA constraints, and turnover limits within a scale-aware
/// feasibility tolerance (`SLACK_TOL + REL_FEASIBILITY_TOL * scale`) before
/// slacks are clamped, returning the verified slacks, per-row tolerances, and
/// gross turnover.
fn verify_solution_and_slacks(
    inputs: &PostSolveInputs<'_>,
) -> std::result::Result<VerifiedSolution, String> {
    let mut turnover_acc = NeumaierAccumulator::new();
    for (idx, (item, feat)) in inputs
        .decision_items
        .iter()
        .zip(inputs.decision_features)
        .enumerate()
    {
        let w_star = inputs.weights[idx];
        let qty = inputs.implied_quantities[idx];
        if !w_star.is_finite() {
            return Err(format!(
                "solver returned non-finite optimal weight ({w_star}) for position '{}'",
                item.position_id
            ));
        }
        if !qty.is_finite() {
            return Err(format!(
                "reconstructed non-finite implied quantity ({qty}) for position '{}'",
                item.position_id
            ));
        }
        if !(qty - item.current_quantity).is_finite() {
            return Err(format!(
                "reconstructed non-finite quantity change ({qty} - {}) for position '{}'",
                item.current_quantity, item.position_id
            ));
        }
        let w0 = inputs
            .current_weights
            .get(&item.position_id)
            .copied()
            .unwrap_or(0.0);
        if item.is_held {
            if (w_star - w0).abs() > feasibility_tol(w0.abs()) {
                return Err(format!(
                    "solver violated held weight lock for position '{}' (expected {w0}, got {w_star})",
                    item.position_id
                ));
            }
        } else {
            if feat.min_weight.is_finite()
                && w_star - feat.min_weight < -feasibility_tol(feat.min_weight.abs())
            {
                return Err(format!(
                    "solver violated lower weight bound for position '{}' (min {}, got {w_star})",
                    item.position_id, feat.min_weight
                ));
            }
            if feat.max_weight.is_finite()
                && feat.max_weight - w_star < -feasibility_tol(feat.max_weight.abs())
            {
                return Err(format!(
                    "solver violated upper weight bound for position '{}' (max {}, got {w_star})",
                    item.position_id, feat.max_weight
                ));
            }
        }
        turnover_acc
            .add((w_star - w0).abs())
            .map_err(|e| format!("non-finite turnover accumulation: {e}"))?;
    }
    let turnover = turnover_acc
        .get_total()
        .map_err(|e| format!("non-finite turnover: {e}"))?;

    let mut constraint_slacks: IndexMap<String, f64> = IndexMap::new();
    let mut constraint_tolerances: IndexMap<String, f64> = IndexMap::new();
    for lc in inputs.lp_constraints {
        let (slack, tol) = if let Some(vwa) = &lc.vwa {
            // `lc.coefficients` already holds `m_i - rhs`, so
            // `Σ_F w_i * coef_i / Σ_F w_i == achieved_average - rhs` directly
            // in metric units without adding/subtracting `rhs`.
            let mut diff_acc = NeumaierAccumulator::new();
            let mut denom_acc = NeumaierAccumulator::new();
            let mut diff_abs_sum = 0.0_f64;
            let mut diff_max_term = 0.0_f64;
            for ((&w, &coef), &matched) in inputs
                .weights
                .iter()
                .zip(&lc.coefficients)
                .zip(&vwa.filter_mask)
            {
                if !matched {
                    continue;
                }
                let term = w * coef;
                diff_acc
                    .add(term)
                    .map_err(|e| format!("non-finite VWA residual for '{}': {e}", lc.name))?;
                denom_acc
                    .add(w)
                    .map_err(|e| format!("non-finite VWA denominator for '{}': {e}", lc.name))?;
                let term_abs = term.abs();
                diff_abs_sum += term_abs;
                diff_max_term = diff_max_term.max(term_abs);
            }
            let diff = diff_acc
                .get_total()
                .map_err(|e| format!("non-finite VWA residual for '{}': {e}", lc.name))?;
            let denom = denom_acc
                .get_total()
                .map_err(|e| format!("non-finite VWA denominator for '{}': {e}", lc.name))?;
            let diff_abs_scale = if diff_abs_sum.is_finite() {
                diff_abs_sum
            } else {
                diff_max_term
            };

            if denom < -VWA_SLACK_DENOMINATOR_TOL {
                return Err(format!(
                    "ValueWeightedAverage bound '{}' has a negative filtered weight sum \
                     ({denom:.3e}) at the solution",
                    lc.name
                ));
            }
            if denom.abs() <= VWA_SLACK_DENOMINATOR_TOL {
                let tol = feasibility_tol(diff_abs_scale);
                let raw_violated = match lc.relation {
                    Inequality::Le => diff > tol,
                    Inequality::Ge => diff < -tol,
                    Inequality::Eq => diff.abs() > tol,
                };
                if raw_violated {
                    return Err(format!(
                        "solver violated vacuous ValueWeightedAverage constraint '{}' (residual {diff:.3e})",
                        lc.name
                    ));
                }
                (f64::NAN, tol)
            } else {
                let delta_avg = diff / denom;
                let slack = match lc.relation {
                    Inequality::Le => -delta_avg,
                    Inequality::Ge => delta_avg,
                    Inequality::Eq => delta_avg.abs(),
                };
                // Measure the VWA tolerance scale in metric units using
                // capped per-term shares `min(|w_i| / denom, 1.0) * |coef_i|`:
                // immune to long-short `1 / denom` leverage blowup and to
                // negligible-weight giant-metric outliers.
                let mut capped_scale_sum = 0.0_f64;
                let mut capped_scale_max = 0.0_f64;
                for ((&w, &coef), &matched) in inputs
                    .weights
                    .iter()
                    .zip(&lc.coefficients)
                    .zip(&vwa.filter_mask)
                {
                    if !matched || w == 0.0 {
                        continue;
                    }
                    let w_abs = w.abs();
                    let coef_abs = coef.abs();
                    let term_scale = if w_abs >= denom {
                        coef_abs
                    } else {
                        (w_abs / denom) * coef_abs
                    };
                    capped_scale_sum += term_scale;
                    capped_scale_max = capped_scale_max.max(term_scale);
                }
                let vwa_term_scale = if capped_scale_sum.is_finite() {
                    capped_scale_sum
                } else {
                    capped_scale_max
                };
                let scale = vwa.bound_rhs.abs().max(vwa_term_scale);
                let tol = feasibility_tol(scale);
                let feasible = slack.is_finite()
                    && match lc.relation {
                        Inequality::Le | Inequality::Ge => slack >= -tol,
                        Inequality::Eq => slack <= tol,
                    };
                if !feasible {
                    return Err(format!(
                        "solver violated ValueWeightedAverage constraint '{}' (slack {slack:.3e})",
                        lc.name
                    ));
                }
                (slack, tol)
            }
        } else {
            let mut lhs_acc = NeumaierAccumulator::new();
            let mut lhs_abs_sum = 0.0_f64;
            let mut lhs_max_term = 0.0_f64;
            for (&w, &coef) in inputs.weights.iter().zip(&lc.coefficients) {
                let term = coef * w;
                lhs_acc
                    .add(term)
                    .map_err(|e| format!("non-finite constraint sum for '{}': {e}", lc.name))?;
                let term_abs = term.abs();
                lhs_abs_sum += term_abs;
                lhs_max_term = lhs_max_term.max(term_abs);
            }
            let lhs_val = lhs_acc
                .get_total()
                .map_err(|e| format!("non-finite constraint sum for '{}': {e}", lc.name))?;
            let lhs_abs_scale = if lhs_abs_sum.is_finite() {
                lhs_abs_sum
            } else {
                lhs_max_term
            };
            let slack = match lc.relation {
                Inequality::Le => lc.rhs - lhs_val,
                Inequality::Ge => lhs_val - lc.rhs,
                Inequality::Eq => (lhs_val - lc.rhs).abs(),
            };
            let tol = feasibility_tol(lc.rhs.abs().max(lhs_abs_scale));
            let feasible = slack.is_finite()
                && match lc.relation {
                    Inequality::Le | Inequality::Ge => slack >= -tol,
                    Inequality::Eq => slack <= tol,
                };
            if !feasible {
                return Err(format!(
                    "solver violated constraint '{}' (slack {slack:.3e})",
                    lc.name
                ));
            }
            (slack, tol)
        };
        constraint_tolerances.insert(lc.name.clone(), tol);
        constraint_slacks.insert(lc.name.clone(), slack);
    }

    if let Some((label, max_turnover)) = inputs.max_turnover_constraint {
        let name = label.unwrap_or("turnover").to_string();
        let slack = max_turnover - turnover;
        let tol = feasibility_tol(max_turnover.abs().max(turnover.abs()));
        if !slack.is_finite() || slack < -tol {
            return Err(format!(
                "solver violated MaxTurnover constraint '{name}' (slack {slack:.3e})"
            ));
        }
        constraint_tolerances.insert(name.clone(), tol);
        constraint_slacks.insert(name, slack);
    }

    for bound in weight_bound_slacks(inputs.decision_items, inputs.decision_features) {
        let w_star = inputs.weights[bound.index];
        let slack = if bound.is_max {
            bound.bound - w_star
        } else {
            w_star - bound.bound
        };
        let tol = feasibility_tol(bound.bound.abs());
        constraint_tolerances.insert(bound.name.clone(), tol);
        constraint_slacks.insert(bound.name, slack);
    }

    Ok(VerifiedSolution {
        constraint_slacks,
        constraint_tolerances,
        turnover,
    })
}

/// Compute the reported objective value from the solved weights, returning a
/// diagnostic message on non-finite accumulation, negative/non-finite VWA
/// reporting denominator, or quotient overflow.
fn compute_objective_value(
    coeffs_objective: &[f64],
    solved_weights: &[f64],
    objective_vwa: Option<&ObjectiveVwaInfo>,
) -> std::result::Result<f64, String> {
    if let Some(vwa) = objective_vwa
        && vwa.reporting_budget.abs() <= VWA_SLACK_DENOMINATOR_TOL
    {
        // Degenerate zero-budget reporting set (no tradeable reporting
        // positions): return NaN directly without dividing by solved
        // 1-ULP rounding noise in `neumaier_sum(w_R)`.
        return Ok(f64::NAN);
    }

    let mut objective_acc = NeumaierAccumulator::new();
    for (&coef, &w_star) in coeffs_objective.iter().zip(solved_weights) {
        objective_acc
            .add(coef * w_star)
            .map_err(|err| format!("non-finite objective accumulation: {err}"))?;
    }
    let objective_total = objective_acc
        .get_total()
        .map_err(|err| format!("non-finite objective value: {err}"))?;
    if !objective_total.is_finite() {
        return Err(format!("non-finite objective value ({objective_total})"));
    }

    match objective_vwa {
        Some(vwa) => {
            let reporting_weight = neumaier_sum(
                solved_weights
                    .iter()
                    .zip(&vwa.reporting_mask)
                    .filter(|&(_, &reports)| reports)
                    .map(|(&w, _)| w),
            )
            .map_err(|err| {
                format!(
                    "ValueWeightedAverage objective under MissingMetricPolicy::Exclude \
                     has a non-finite reporting weight sum: {err}"
                )
            })?;
            if !reporting_weight.is_finite() || reporting_weight < -VWA_SLACK_DENOMINATOR_TOL {
                return Err(format!(
                    "ValueWeightedAverage objective under MissingMetricPolicy::Exclude \
                     has a negative or non-finite reporting weight sum ({reporting_weight:.3e})"
                ));
            }
            if reporting_weight.abs() <= VWA_SLACK_DENOMINATOR_TOL {
                Ok(f64::NAN)
            } else {
                let avg = objective_total / reporting_weight;
                if !avg.is_finite() {
                    return Err(format!(
                        "ValueWeightedAverage objective under MissingMetricPolicy::Exclude \
                         overflowed to non-finite value ({avg}) \
                         (numerator {objective_total:.3e}, reporting weight {reporting_weight:.3e})"
                    ));
                }
                Ok(avg)
            }
        }
        None => Ok(objective_total),
    }
}

/// Reconstruct the portfolio-level result from a solved LP model.
///
/// This covers the post-solve steps of [`optimize`]: optimal weights,
/// weight deltas, implied quantities, feasibility verification, the objective
/// value, constraint slacks, and the derived turnover, trade list and binding
/// constraints. `decisions` pairs each decision item with its features, index
/// for index.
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

    let solved_weights: Vec<f64> = w_vars.iter().map(|var| solution.value(*var)).collect();
    let reconstruction_denominator = reconstruction_denominator(problem.weighting, denominators);
    let solved_quantities: Vec<f64> = decision_items
        .iter()
        .zip(decision_features)
        .zip(&solved_weights)
        .map(|((item, feat), &w_star)| {
            if item.is_existing && item.is_held {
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
                            item.unit.quantity_of(
                                (w_star * reconstruction_denominator) / feat.pv_per_unit,
                            )
                        } else {
                            0.0
                        }
                    }
                    // UnitScaling admits no candidates, so every item is an
                    // existing position and `w*` multiplies its quantity.
                    WeightingScheme::UnitScaling => item.current_quantity * w_star,
                }
            }
        })
        .collect();

    let max_turnover_constraint = problem.constraints.iter().find_map(|c| match c {
        Constraint::MaxTurnover {
            label,
            max_turnover,
        } => Some((label.as_deref(), *max_turnover)),
        _ => None,
    });

    let VerifiedSolution {
        mut constraint_slacks,
        constraint_tolerances,
        turnover,
    } = match verify_solution_and_slacks(&PostSolveInputs {
        decision_items,
        decision_features,
        current_weights: &current_weights,
        lp_constraints: &rows.lp_constraints,
        max_turnover_constraint,
        weights: &solved_weights,
        implied_quantities: &solved_quantities,
    }) {
        Ok(verified) => verified,
        Err(message) => {
            return Ok(failed_result(
                problem,
                decision_items,
                current_weights,
                OptimizationStatus::Error { message },
                config,
            ));
        }
    };

    let mut optimal_weights: IndexMap<PositionId, f64> = IndexMap::new();
    let mut weight_deltas: IndexMap<PositionId, f64> = IndexMap::new();
    let mut implied_quantities: IndexMap<PositionId, f64> = IndexMap::new();
    for ((item, &w_star), &qty) in decision_items
        .iter()
        .zip(&solved_weights)
        .zip(&solved_quantities)
    {
        let w0 = current_weights
            .get(&item.position_id)
            .copied()
            .unwrap_or(0.0);
        optimal_weights.insert(item.position_id.clone(), w_star);
        weight_deltas.insert(item.position_id.clone(), w_star - w0);
        implied_quantities.insert(item.position_id.clone(), qty);
    }

    let objective_value = match compute_objective_value(
        &rows.coeffs_objective,
        &solved_weights,
        rows.objective_vwa.as_ref(),
    ) {
        Ok(val) => val,
        Err(message) => {
            return Ok(failed_result(
                problem,
                decision_items,
                current_weights,
                OptimizationStatus::Error { message },
                config,
            ));
        }
    };

    let trades = trade_list(
        &problem.portfolio,
        &problem.trade_universe.candidates,
        &current_weights,
        &optimal_weights,
        &implied_quantities,
    );
    let binding_constraints =
        binding_constraint_names(&mut constraint_slacks, &constraint_tolerances);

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
/// - The objective, trade-universe filters, numeric attributes, or any
///   constraint fail validation (including non-finite constants, attribute
///   thresholds, or resolved metrics)
/// - `WeightingScheme::UnitScaling` is used without an explicit budget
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
/// - A `ValueWeightedAverage` objective under `MissingMetricPolicy::Exclude`
///   has a negative reporting weight sum, or a zero reporting weight sum over
///   tradeable reporting positions
/// - The LP backend fails or returns an invalid solution
pub fn optimize(
    problem: &PortfolioOptimizationProblem,
    market: &MarketContext,
    config: &FinstackConfig,
) -> Result<PortfolioOptimizationResult> {
    problem.portfolio.validate()?;
    problem.objective.validate()?;
    problem.trade_universe.tradeable_filter.validate()?;
    if let Some(ref held) = problem.trade_universe.held_filter {
        held.validate()?;
    }
    for constraint in &problem.constraints {
        constraint.validate()?;
    }
    // Under UnitScaling an existing weight is a multiplier of the held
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

    let candidate_portfolio = build_candidate_portfolio(problem)?;
    let mut plan = crate::evaluation::PortfolioEvaluationPlan::new(config);
    let market_state =
        plan.register_market(std::borrow::Cow::Borrowed(market), problem.portfolio.as_of);
    let portfolio_state = plan.register_portfolio(std::borrow::Cow::Borrowed(&problem.portfolio));
    let portfolio_eval = plan.register_evaluation(
        market_state,
        portfolio_state,
        crate::evaluation::EvaluationProfile::from_options(&options),
        crate::evaluation::PositionExecution::Auto,
    )?;
    let candidate_eval = if let Some(ref candidate_pf) = candidate_portfolio {
        let candidate_state = plan.register_portfolio(std::borrow::Cow::Borrowed(candidate_pf));
        Some(plan.register_evaluation(
            market_state,
            candidate_state,
            crate::evaluation::EvaluationProfile::from_options(&options),
            crate::evaluation::PositionExecution::Auto,
        )?)
    } else {
        None
    };
    let mut outputs = plan.execute();
    let valuation = outputs.take_valuation(portfolio_eval)?;
    let candidate_valuation = match candidate_eval {
        Some(handle) => Some(outputs.take_valuation(handle)?),
        None => None,
    };

    let (decision_items, mut decision_features, current_weights, denominators) =
        build_decision_space(
            problem,
            &valuation,
            candidate_valuation.as_ref(),
            &required_metrics,
            market,
        )?;

    if decision_items.is_empty() {
        return Err(Error::invalid_input(
            "no decision variables in optimization problem",
        ));
    }

    let n_vars = decision_items.len();

    // ValueWeight and NotionalWeight turn a target weight into a quantity
    // through the starting book's gross PV or notional. With none (an empty or
    // all-zero book) every traded quantity would be 0 while the weights look
    // optimal, so ask for a capital base instead.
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

    // With no explicit Budget, Σw = Σw₀ (the starting net share). Under
    // UnitScaling a sum of multipliers is not a budget, so one must be given.
    let implicit_budget = if has_budget {
        None
    } else if matches!(problem.weighting, WeightingScheme::UnitScaling) {
        return Err(Error::invalid_input(
            "UnitScaling requires an explicit budget or other bounding constraints; \
             the optimizer will not synthesize sum(multipliers) = 1",
        ));
    } else {
        Some(denominators.implicit_budget(problem.weighting))
    };

    // A user WeightBounds replaces an existing position's default box (long
    // [0, 1], short or negative-PV [-1, 0], UnitScaling [0, ∞)), so a 130/30
    // bound or a cap on a negative-PV holding means what it says. Further
    // matching user bounds, and a candidate's own declared bounds, intersect;
    // an empty intersection is rejected when the LP is assembled. Each side
    // remembers the bound that set it (the tighter one; the earlier on a tie),
    // so a binding bound reports under its own label.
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
        &current_weights,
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
        SolveOutcome::Solved(model) => model,
        SolveOutcome::Status(status) => {
            return Ok(failed_result(
                problem,
                &decision_items,
                current_weights,
                status,
                config,
            ));
        }
    };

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
            measure_bases: std::sync::Arc::default(),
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
            measure_bases: std::sync::Arc::default(),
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
            measures: IndexMap::from([(MetricId::Ytm, 10.0)]),
            measure_bases: std::sync::Arc::default(),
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
            measure_bases: std::sync::Arc::default(),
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

    #[test]
    fn post_solve_feasibility_verifier_checks_all_constraints_including_equality_abs_trap() {
        use crate::position::PositionUnit;
        use crate::types::{EntityId, PositionId};

        let items = vec![
            DecisionItem {
                position_id: PositionId::from("A"),
                entity_id: EntityId::from("ENT"),
                is_existing: true,
                is_held: false,
                current_quantity: 1.0,
                unit: PositionUnit::Units,
                metrics_failed: false,
                missing_inputs: false,
            },
            DecisionItem {
                position_id: PositionId::from("B"),
                entity_id: EntityId::from("ENT"),
                is_existing: true,
                is_held: true,
                current_quantity: 1.0,
                unit: PositionUnit::Units,
                metrics_failed: false,
                missing_inputs: false,
            },
        ];
        let feats = vec![
            DecisionFeatures {
                pv_base: 50.0,
                pv_per_unit: 50.0,
                deal_notional_abs: 0.0,
                measures: IndexMap::new(),
                measure_bases: std::sync::Arc::default(),
                money_scale: Some(0.02),
                attributes: IndexMap::new(),
                min_weight: 0.0,
                max_weight: 0.8,
                min_weight_label: None,
                max_weight_label: None,
            },
            DecisionFeatures {
                pv_base: 50.0,
                pv_per_unit: 50.0,
                deal_notional_abs: 0.0,
                measures: IndexMap::new(),
                measure_bases: std::sync::Arc::default(),
                money_scale: Some(0.02),
                attributes: IndexMap::new(),
                min_weight: 0.0,
                max_weight: 1.0,
                min_weight_label: None,
                max_weight_label: None,
            },
        ];
        let current = IndexMap::from([(PositionId::from("A"), 0.5), (PositionId::from("B"), 0.5)]);

        let eq_budget = LpConstraint {
            coefficients: vec![1.0, 1.0],
            relation: Inequality::Eq,
            rhs: 1.0,
            name: "budget".to_string(),
            vwa: None,
        };
        let le_row = LpConstraint {
            coefficients: vec![2.0, 0.0],
            relation: Inequality::Le,
            rhs: 1.2,
            name: "cap".to_string(),
            vwa: None,
        };
        let ge_row = LpConstraint {
            coefficients: vec![1.0, 0.0],
            relation: Inequality::Ge,
            rhs: 0.2,
            name: "floor".to_string(),
            vwa: None,
        };
        let vwa_row = LpConstraint {
            coefficients: vec![1.0, 0.0],
            relation: Inequality::Ge,
            rhs: 0.0,
            name: "vwa_floor".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, false],
                bound_rhs: 1.0,
            }),
        };

        // 1. Feasible within SLACK_TOL (1e-6): budget error 5e-7 accepted.
        let VerifiedSolution {
            constraint_slacks: slacks,
            turnover,
            ..
        } = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[eq_budget.clone(), le_row.clone(), ge_row.clone()],
            max_turnover_constraint: Some((Some("turn"), 0.2)),
            weights: &[0.5 + 5e-7, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect("solution within SLACK_TOL must pass");
        assert!((slacks["budget"] - 5e-7).abs() < 1e-12);
        assert!((turnover - 5e-7).abs() < 1e-12);

        // 2. Equality constraint violation (|lhs - rhs| = 1e-4 > SLACK_TOL) MUST fail
        //    even though `slack = (lhs - rhs).abs() > 0.0`!
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[eq_budget],
            max_turnover_constraint: None,
            weights: &[0.5 + 1e-4, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("violated Eq constraint must be rejected");
        assert!(err.contains("budget"), "{err}");

        // 3. Violated Le constraint (slack = -1e-4).
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[le_row],
            max_turnover_constraint: None,
            weights: &[0.6001, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("violated Le constraint must be rejected");
        assert!(err.contains("cap"), "{err}");

        // 4. Violated Ge constraint (slack = -1e-4).
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[ge_row],
            max_turnover_constraint: None,
            weights: &[0.1999, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("violated Ge constraint must be rejected");
        assert!(err.contains("floor"), "{err}");

        // 5. Violated MaxTurnover constraint.
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[],
            max_turnover_constraint: Some((Some("turn"), 0.05)),
            weights: &[0.6, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("violated MaxTurnover must be rejected");
        assert!(err.contains("turn"), "{err}");

        // 6. Violated variable box bound and violated held lock.
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[],
            max_turnover_constraint: None,
            weights: &[0.81, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("violated upper bound must be rejected");
        assert!(err.contains("upper weight bound"), "{err}");

        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[],
            max_turnover_constraint: None,
            weights: &[0.5, 0.51],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("violated held lock must be rejected");
        assert!(err.contains("held weight lock"), "{err}");

        // 7. Negative VWA denominator must be rejected.
        let mut short_feats = feats;
        short_feats[0].min_weight = -1.0;
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &short_feats,
            current_weights: &current,
            lp_constraints: &[vwa_row],
            max_turnover_constraint: None,
            weights: &[-0.2, 0.5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("negative VWA denominator must be rejected");
        assert!(
            err.contains("vwa_floor") && err.contains("negative"),
            "{err}"
        );
    }

    #[test]
    fn post_solve_feasibility_verifier_scales_tolerance_and_rejects_large_scale_violations() {
        use crate::position::PositionUnit;
        use crate::types::{EntityId, PositionId};

        let items = vec![
            DecisionItem {
                position_id: PositionId::from("A"),
                entity_id: EntityId::from("ENT"),
                is_existing: true,
                is_held: false,
                current_quantity: 1.0,
                unit: PositionUnit::Units,
                metrics_failed: false,
                missing_inputs: false,
            },
            DecisionItem {
                position_id: PositionId::from("B"),
                entity_id: EntityId::from("ENT"),
                is_existing: true,
                is_held: true,
                current_quantity: 1.0,
                unit: PositionUnit::Units,
                metrics_failed: false,
                missing_inputs: false,
            },
        ];
        let feats = vec![
            DecisionFeatures {
                pv_base: 1e10,
                pv_per_unit: 1e10,
                deal_notional_abs: 0.0,
                measures: IndexMap::new(),
                measure_bases: std::sync::Arc::default(),
                money_scale: None,
                attributes: IndexMap::new(),
                min_weight: 0.0,
                max_weight: 1e10,
                min_weight_label: None,
                max_weight_label: None,
            },
            DecisionFeatures {
                pv_base: 1e10,
                pv_per_unit: 1e10,
                deal_notional_abs: 0.0,
                measures: IndexMap::new(),
                measure_bases: std::sync::Arc::default(),
                money_scale: None,
                attributes: IndexMap::new(),
                min_weight: 0.0,
                max_weight: 1e10,
                min_weight_label: None,
                max_weight_label: None,
            },
        ];
        let current = IndexMap::from([(PositionId::from("A"), 0.5), (PositionId::from("B"), 1e10)]);

        // Scale 1e10: feasibility_tol(1e10) = 1e-6 + 1e-10 * 1e10 = 1.000001.
        // 1. Sub-ULP / small solver residual (3e-5) passes standard Eq, VWA Ge/Eq, and held lock.
        let big_eq = LpConstraint {
            coefficients: vec![1e10, 0.0],
            relation: Inequality::Eq,
            rhs: 1e10,
            name: "big_eq".to_string(),
            vwa: None,
        };
        let big_vwa_ge = LpConstraint {
            coefficients: vec![-3e-5, 0.0],
            relation: Inequality::Ge,
            rhs: 0.0,
            name: "big_vwa_ge".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, false],
                bound_rhs: 1e10,
            }),
        };
        let big_vwa_eq = LpConstraint {
            coefficients: vec![3e-5, 0.0],
            relation: Inequality::Eq,
            rhs: 0.0,
            name: "big_vwa_eq".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, false],
                bound_rhs: 1e10,
            }),
        };
        let VerifiedSolution {
            constraint_slacks: mut slacks,
            constraint_tolerances: tolerances,
            ..
        } = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[big_eq.clone(), big_vwa_ge, big_vwa_eq],
            max_turnover_constraint: None,
            weights: &[1.0 - 3e-15, 1e10 + 3e-5],
            implied_quantities: &[1.0, 1.0],
        })
        .expect("large-scale ULP residual within relative tolerance must pass");
        assert!(slacks["big_eq"] < 1e-4);
        assert!((slacks["big_vwa_ge"] + 3e-5).abs() < 1e-12);
        assert!((slacks["big_vwa_eq"] - 3e-5).abs() < 1e-12);
        let binding = binding_constraint_names(&mut slacks, &tolerances);
        assert_eq!(
            binding,
            vec![
                "big_eq".to_string(),
                "big_vwa_ge".to_string(),
                "big_vwa_eq".to_string()
            ]
        );
        for name in ["big_eq", "big_vwa_ge", "big_vwa_eq"] {
            assert_eq!(slacks[name].to_bits(), 0.0_f64.to_bits());
        }

        // 2. Large-scale upper box bound & MaxTurnover (scale 1e10): 3e-5 passes, 1e3 fails.
        let zero_current =
            IndexMap::from([(PositionId::from("A"), 0.0), (PositionId::from("B"), 1e10)]);
        verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &zero_current,
            lp_constraints: &[],
            max_turnover_constraint: Some((Some("big_turn"), 1e10)),
            weights: &[1e10 + 3e-5, 1e10],
            implied_quantities: &[1.0, 1.0],
        })
        .expect("3e-5 residual on 1e10 box bound and MaxTurnover must pass");

        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &zero_current,
            lp_constraints: &[],
            max_turnover_constraint: None,
            weights: &[1e10 + 1e3, 1e10],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("1e3 violation on 1e10 upper bound must be rejected");
        assert!(err.contains("upper weight bound"), "{err}");

        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &zero_current,
            lp_constraints: &[],
            max_turnover_constraint: Some((Some("big_turn"), 1e10 - 1e3)),
            weights: &[1e10, 1e10],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("1e3 violation on 1e10 MaxTurnover must be rejected");
        assert!(err.contains("big_turn"), "{err}");

        // 3. Genuine large-scale violation (1e3 >> tol ≈ 1.000001) MUST fail on standard & VWA rows.
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[big_eq],
            max_turnover_constraint: None,
            weights: &[1.0 + 1e-7, 1e10],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("1e3 violation at 1e10 scale must be rejected");
        assert!(err.contains("big_eq"), "{err}");

        let big_vwa_violated = LpConstraint {
            coefficients: vec![-1e3, 0.0],
            relation: Inequality::Ge,
            rhs: 0.0,
            name: "big_vwa_violated".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, false],
                bound_rhs: 1e10,
            }),
        };
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &current,
            lp_constraints: &[big_vwa_violated],
            max_turnover_constraint: None,
            weights: &[1.0, 1e10],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("1e3 VWA violation at 1e10 scale must be rejected");
        assert!(err.contains("big_vwa_violated"), "{err}");

        // 4. Vacuous VWA (denom == 0) at scale 1e10: 3e-5 residual passes (NaN slack), 1e3 fails.
        let mut signed_feats = feats.clone();
        signed_feats[0].min_weight = -1.0;
        let vacuous_current =
            IndexMap::from([(PositionId::from("A"), -1.0), (PositionId::from("B"), 1.0)]);
        let vacuous_ok = LpConstraint {
            coefficients: vec![1e10, 1e10 + 3e-5],
            relation: Inequality::Le,
            rhs: 0.0,
            name: "vacuous_vwa".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, true],
                bound_rhs: 1e10,
            }),
        };
        let VerifiedSolution {
            constraint_slacks: slacks,
            ..
        } = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &signed_feats,
            current_weights: &vacuous_current,
            lp_constraints: &[vacuous_ok],
            max_turnover_constraint: None,
            weights: &[-1.0, 1.0],
            implied_quantities: &[1.0, 1.0],
        })
        .expect("3e-5 vacuous VWA residual at 1e10 scale must pass");
        assert!(slacks["vacuous_vwa"].is_nan());

        let vacuous_bad = LpConstraint {
            coefficients: vec![1e10, 1e10 + 1e3],
            relation: Inequality::Le,
            rhs: 0.0,
            name: "vacuous_vwa_bad".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, true],
                bound_rhs: 1e10,
            }),
        };
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &signed_feats,
            current_weights: &vacuous_current,
            lp_constraints: &[vacuous_bad],
            max_turnover_constraint: None,
            weights: &[-1.0, 1.0],
            implied_quantities: &[1.0, 1.0],
        })
        .expect_err("1e3 vacuous VWA residual at 1e10 scale must be rejected");
        assert!(err.contains("vacuous_vwa_bad"), "{err}");

        // 5. Cancelling extreme terms (+1e308 + -1e308 == 0.0) whose abs_sum overflows to +inf
        //    must fall back to finite max_term so feasibility_tol stays finite and passes.
        let cancelling_extreme = LpConstraint {
            coefficients: vec![1e308, -1e308],
            relation: Inequality::Eq,
            rhs: 0.0,
            name: "cancelling_extreme".to_string(),
            vwa: None,
        };
        let unit_current =
            IndexMap::from([(PositionId::from("A"), 1.0), (PositionId::from("B"), 1.0)]);
        let VerifiedSolution {
            constraint_slacks: slacks,
            ..
        } = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &items,
            decision_features: &feats,
            current_weights: &unit_current,
            lp_constraints: &[cancelling_extreme],
            max_turnover_constraint: None,
            weights: &[1.0, 1.0],
            implied_quantities: &[1.0, 1.0],
        })
        .expect("cancelling extreme terms must keep tolerance scale finite");
        assert_eq!(slacks["cancelling_extreme"], 0.0);
    }

    #[test]
    fn post_solve_feasibility_verifier_rejects_long_short_vwa_tiny_denom_and_trojan_bypass() {
        use crate::position::PositionUnit;
        use crate::types::{EntityId, PositionId};

        let mk_item = |id: &str, qty: f64| DecisionItem {
            position_id: PositionId::from(id),
            entity_id: EntityId::from("ENT"),
            is_existing: true,
            is_held: false,
            current_quantity: qty,
            unit: PositionUnit::Units,
            metrics_failed: false,
            missing_inputs: false,
        };
        let mk_feat =
            |min_weight: f64, max_weight: f64, min_label: Option<&str>| DecisionFeatures {
                pv_base: 100.0,
                pv_per_unit: 100.0,
                deal_notional_abs: 0.0,
                measures: IndexMap::new(),
                measure_bases: std::sync::Arc::default(),
                money_scale: None,
                attributes: IndexMap::new(),
                min_weight,
                max_weight,
                min_weight_label: min_label.map(str::to_string),
                max_weight_label: None,
            };

        // 1. Long-short VWA with tiny positive denominator (denom = 1.1e-9..1.5e-9):
        //    all 4 cases (unlevered 0.6 Le -7.0, m=50 Le -47.0, Ge -7.0, Eq +7.0)
        //    MUST be rejected because capped-share scaling bounds tolerance in metric units.
        let two_items = vec![mk_item("A", 1.0), mk_item("B", 1.0)];
        let two_feats = vec![mk_feat(-10.0, 10.0, None), mk_feat(-10.0, 10.0, None)];
        let two_current =
            IndexMap::from([(PositionId::from("A"), 0.5), (PositionId::from("B"), 0.5)]);

        let long_short_cases = [
            (
                "unlevered_le",
                7.0,
                3.0,
                Inequality::Le,
                [0.6, -0.6 + 1.1e-9],
            ),
            ("m50_le", 47.0, 3.0, Inequality::Le, [1.0, -1.0 + 1.5e-9]),
            ("ge", -7.0, 17.0, Inequality::Ge, [1.0, -1.0 + 1.5e-9]),
            ("eq", 7.0, 3.0, Inequality::Eq, [1.0, -1.0 + 1.5e-9]),
        ];
        for (name, coef, rhs, relation, weights) in long_short_cases {
            let vwa_row = LpConstraint {
                coefficients: vec![coef, coef],
                relation,
                rhs: 0.0,
                name: name.to_string(),
                vwa: Some(VwaBoundInfo {
                    filter_mask: vec![true, true],
                    bound_rhs: rhs,
                }),
            };
            let err = verify_solution_and_slacks(&PostSolveInputs {
                decision_items: &two_items,
                decision_features: &two_feats,
                current_weights: &two_current,
                lp_constraints: &[vwa_row],
                max_turnover_constraint: None,
                weights: &weights,
                implied_quantities: &[1.0, 1.0],
            })
            .expect_err("infeasible long-short VWA must be rejected");
            assert!(err.contains(name), "{name}: {err}");
        }

        // 2. Trojan tiny-weight giant-metric outlier + long-short cancellation:
        //    A (m = 1e15, w = 1e-25), B (m = 10, w = 0.6), C (m = 10, w = -0.6 + 1.1e-9), rhs = 3.0.
        //    Capped-share scaling scales A's term by (1e-25 / 1.1e-9) * (1e15 - 3) ≈ 0.0909 (not 1e15),
        //    so slack = -7.0909 is rejected.
        let three_items = vec![mk_item("A", 1.0), mk_item("B", 1.0), mk_item("C", 1.0)];
        let three_feats = vec![
            mk_feat(-10.0, 10.0, None),
            mk_feat(-10.0, 10.0, None),
            mk_feat(-10.0, 10.0, None),
        ];
        let three_current = IndexMap::from([
            (PositionId::from("A"), 0.0),
            (PositionId::from("B"), 0.5),
            (PositionId::from("C"), 0.5),
        ]);
        let trojan_row = LpConstraint {
            coefficients: vec![1e15 - 3.0, 7.0, 7.0],
            relation: Inequality::Le,
            rhs: 0.0,
            name: "trojan_vwa".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, true, true],
                bound_rhs: 3.0,
            }),
        };
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &three_items,
            decision_features: &three_feats,
            current_weights: &three_current,
            lp_constraints: &[trojan_row],
            max_turnover_constraint: None,
            weights: &[1e-25, 0.6, -0.6 + 1.1e-9],
            implied_quantities: &[1.0, 1.0, 1.0],
        })
        .expect_err("Trojan giant-metric outlier must not inflate VWA tolerance");
        assert!(err.contains("trojan_vwa"), "{err}");

        // 3. Simplex dust (w = 1e-16) on a 1e12 outlier inside filter F at normal denom = 1.0:
        //    A (m = 1e12, w = 1e-16), B (m = 10, w = 1.0), C (m = 10, w = 0.0), rhs = 3.0.
        //    Capped-share scaling scales A's term to 1e-4, so slack = -7.0001 is rejected.
        let dust_row = LpConstraint {
            coefficients: vec![1e12 - 3.0, 7.0, 7.0],
            relation: Inequality::Le,
            rhs: 0.0,
            name: "dust_vwa".to_string(),
            vwa: Some(VwaBoundInfo {
                filter_mask: vec![true, true, true],
                bound_rhs: 3.0,
            }),
        };
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &three_items,
            decision_features: &three_feats,
            current_weights: &three_current,
            lp_constraints: &[dust_row],
            max_turnover_constraint: None,
            weights: &[1e-16, 1.0, 0.0],
            implied_quantities: &[1.0, 1.0, 1.0],
        })
        .expect_err("1e-16 dust on 1e12 outlier must not swallow -7.0 VWA violation");
        assert!(err.contains("dust_vwa"), "{err}");

        // 4. Institutional box-bound inclusive ±tol boundary:
        //    min_weight = 1e14 -> tol = feasibility_tol(1e14) = 10000.000001.
        //    Exact boundary slack = -10000.0 (within tol) passes and clamps to +0.0;
        //    violation -20000.0 is rejected.
        let box_items = vec![mk_item("A", 1.0)];
        let box_feats = vec![mk_feat(1e14, 2e14, Some("wb"))];
        let box_current = IndexMap::from([(PositionId::from("A"), 1e14)]);
        let VerifiedSolution {
            constraint_slacks: mut slacks,
            constraint_tolerances: tolerances,
            ..
        } = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &box_items,
            decision_features: &box_feats,
            current_weights: &box_current,
            lp_constraints: &[],
            max_turnover_constraint: None,
            weights: &[1e14 - 10_000.0],
            implied_quantities: &[1.0],
        })
        .expect("box-bound residual inside scale-aware tol must pass");
        let binding = binding_constraint_names(&mut slacks, &tolerances);
        assert_eq!(binding, vec!["wb[A].min".to_string()]);
        assert_eq!(slacks["wb[A].min"].to_bits(), 0.0_f64.to_bits());

        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &box_items,
            decision_features: &box_feats,
            current_weights: &box_current,
            lp_constraints: &[],
            max_turnover_constraint: None,
            weights: &[1e14 - 20_000.0],
            implied_quantities: &[1.0],
        })
        .expect_err("box-bound violation beyond scale-aware tol must be rejected");
        assert!(err.contains("lower weight bound"), "{err}");

        // 5. Non-finite delta_quantity (qty - current_quantity = +inf) must be rejected.
        let flip_items = vec![mk_item("A", -1e308)];
        let flip_feats = vec![mk_feat(0.0, 1.0, None)];
        let flip_current = IndexMap::from([(PositionId::from("A"), 0.5)]);
        let err = verify_solution_and_slacks(&PostSolveInputs {
            decision_items: &flip_items,
            decision_features: &flip_feats,
            current_weights: &flip_current,
            lp_constraints: &[],
            max_turnover_constraint: None,
            weights: &[0.5],
            implied_quantities: &[1e308],
        })
        .expect_err("overflowing delta_quantity must be rejected");
        assert!(err.contains("quantity change"), "{err}");
    }

    #[test]
    fn compute_objective_value_handles_zero_reporting_budget_and_non_finite_overflow() {
        // 1. Degenerate zero reporting_budget returns NaN directly without dividing by 1-ULP noise.
        let zero_budget_vwa = ObjectiveVwaInfo {
            reporting_mask: vec![true, true, false],
            reporting_budget: 0.0,
        };
        let noisy_pos = compute_objective_value(
            &[10.0, 2.0, 0.0],
            &[1e10, -1e10 + 3.576_278_7e-7, 1.0],
            Some(&zero_budget_vwa),
        )
        .expect("zero reporting_budget must return NaN rather than bogus finite quotient");
        assert!(noisy_pos.is_nan());

        let noisy_neg = compute_objective_value(
            &[10.0, 2.0, 0.0],
            &[1e9, -1e9 - 5.960_464_5e-8, 1.0],
            Some(&zero_budget_vwa),
        )
        .expect("zero reporting_budget must return NaN rather than spurious negative-weight error");
        assert!(noisy_neg.is_nan());

        // 2. WeightedSum objective accumulation overflow returns Err (mapped to Status::Error).
        let err = compute_objective_value(&[1e308, 1e308], &[1.0, 1.0], None)
            .expect_err("WeightedSum overflow must fail closed");
        assert!(err.contains("non-finite objective"), "{err}");

        // 3. VWA objective quotient overflow (1e307 / 1e-8 = +inf) returns Err.
        let tiny_pos_vwa = ObjectiveVwaInfo {
            reporting_mask: vec![true, true, false],
            reporting_budget: 1e-8,
        };
        let err = compute_objective_value(
            &[1e307, 0.0, 0.0],
            &[1.0, -1.0 + 1e-8, 1.0 - 1e-8],
            Some(&tiny_pos_vwa),
        )
        .expect_err("VWA quotient overflow to +inf must fail closed");
        assert!(err.contains("overflowed to non-finite"), "{err}");

        // 4. Negative solved reporting_weight when reporting_budget > 1e-9 fails closed.
        let err = compute_objective_value(
            &[10.0, 2.0, 0.0],
            &[0.0, -5e-8, 1.0 + 5e-8],
            Some(&tiny_pos_vwa),
        )
        .expect_err("negative solved reporting weight must fail closed");
        assert!(err.contains("negative or non-finite"), "{err}");
    }
}
