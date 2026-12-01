//! JSON-serializable optimization spec and the spec-driven entry points the
//! bindings call.

use super::{
    CandidatePosition, Constraint, MissingMetricPolicy, Objective, PortfolioOptimizationProblem,
    PortfolioOptimizationResult, TradeUniverse, WeightingScheme, optimize, rebalance,
};
use crate::Result;
use crate::portfolio::{Portfolio, PortfolioSpec};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::market_data::context::MarketContext;
use serde::{Deserialize, Serialize};

/// JSON-serializable specification for a portfolio optimization problem.
///
/// This type bridges the gap between the JSON-first binding pattern and the
/// internal [`PortfolioOptimizationProblem`] which holds a live `Portfolio`.
/// Bindings deserialize this spec, build the `Portfolio` from the embedded
/// [`PortfolioSpec`], and then run the optimizer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PortfolioOptimizationSpec {
    /// Portfolio specification (same format as `value_portfolio`).
    pub portfolio: PortfolioSpec,
    /// Optimization objective.
    pub objective: Objective,
    /// Constraints on the optimized portfolio. Without an explicit budget the
    /// optimizer applies a sum-of-weights budget of one, except under
    /// `unit_scaling` weighting, which requires an explicit budget; duplicate
    /// explicit budgets are rejected.
    #[serde(default)]
    pub constraints: Vec<Constraint>,
    /// How weights are defined.
    #[serde(default)]
    pub weighting: WeightingScheme,
    /// Policy for handling positions missing required metrics.
    #[serde(default)]
    pub missing_metric_policy: MissingMetricPolicy,
    /// Optional label for auditability.
    #[serde(default)]
    pub label: Option<String>,
    /// Optional trade universe (tradeable/held filters and candidate
    /// additions). `None` means every existing position is tradeable and no
    /// candidates are considered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_universe: Option<TradeUniverse>,
}

impl PortfolioOptimizationSpec {
    /// Create a spec with the Rust defaults (no constraints, value weighting,
    /// zero missing-metric policy, no label, full trade universe).
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Serializable portfolio specification to optimize.
    /// * `objective` - Optimization objective.
    #[must_use]
    pub fn new(portfolio: PortfolioSpec, objective: Objective) -> Self {
        Self {
            portfolio,
            objective,
            constraints: Vec::new(),
            weighting: WeightingScheme::default(),
            missing_metric_policy: MissingMetricPolicy::default(),
            label: None,
            trade_universe: None,
        }
    }

    /// Append a constraint in authoring order.
    ///
    /// Constraint and budget combinations are validated when the spec is optimized.
    ///
    /// # Arguments
    ///
    /// * `constraint` - Portfolio constraint to apply in addition to the existing constraints.
    #[must_use]
    pub fn with_constraint(mut self, constraint: Constraint) -> Self {
        self.constraints.push(constraint);
        self
    }

    /// Replace the portfolio optimization objective.
    ///
    /// # Arguments
    ///
    /// * `objective` - Portfolio metric expression to maximize or minimize.
    #[must_use]
    pub fn with_objective(mut self, objective: Objective) -> Self {
        self.objective = objective;
        self
    }

    /// Set how decision weights translate to position quantities.
    ///
    /// # Arguments
    ///
    /// * `weighting` - Use value shares, notional shares, or direct quantity multipliers.
    #[must_use]
    pub fn with_weighting(mut self, weighting: WeightingScheme) -> Self {
        self.weighting = weighting;
        self
    }

    /// Set how the solver handles absent position metrics.
    ///
    /// # Arguments
    ///
    /// * `policy` - Zero-fill coefficients, exclude positions, or reject the input when metrics are missing.
    #[must_use]
    pub fn with_missing_metric_policy(mut self, policy: MissingMetricPolicy) -> Self {
        self.missing_metric_policy = policy;
        self
    }

    /// Attach a human-readable audit label to the specification.
    ///
    /// # Arguments
    ///
    /// * `label` - Label persisted alongside the objective and constraints.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Restrict the optimizer to a trade universe.
    ///
    /// # Arguments
    ///
    /// * `universe` - Tradeable/held filters plus candidate additions.
    #[must_use]
    pub fn with_trade_universe(mut self, universe: TradeUniverse) -> Self {
        self.trade_universe = Some(universe);
        self
    }
}

/// Run portfolio optimization from a JSON-friendly spec.
///
/// Builds the `Portfolio` from the embedded `PortfolioSpec`, constructs the
/// optimization problem with exactly the spec's constraints, and solves it
/// with [`optimize`].
///
/// # Arguments
///
/// * `spec` - Complete optimization specification containing portfolio,
///   objective, constraints, weighting, and missing-metric policy.
/// * `market` - Market context used to resolve any market-dependent metrics
///   required by the objective or constraints.
/// * `config` - Finstack configuration passed through to optimization and
///   valuation helpers.
///
/// # Errors
///
/// Propagates invalid portfolio-spec, objective, constraint (see
/// [`Constraint::validate`]), weighting, and missing-metric-policy inputs —
/// including `unit_scaling` weighting without an explicit budget — along with
/// optimization and market-dependent valuation failures.
pub fn optimize_portfolio(
    spec: &PortfolioOptimizationSpec,
    market: &MarketContext,
    config: &FinstackConfig,
) -> Result<PortfolioOptimizationResult> {
    let portfolio = Portfolio::from_spec(spec.portfolio.clone())?;
    let mut problem = PortfolioOptimizationProblem::new(portfolio, spec.objective.clone());
    problem.weighting = spec.weighting;
    problem.missing_metric_policy = spec.missing_metric_policy;
    problem.label = spec.label.clone();
    problem.constraints = spec.constraints.clone();
    if let Some(universe) = &spec.trade_universe {
        problem = problem.with_trade_universe(universe.clone());
    }

    optimize(&problem, market, config)
}

/// Rebalance a spec's portfolio to a serialized optimization solution.
///
/// Spec form of [`rebalance`] for results that crossed a host boundary: the
/// portfolio is rebuilt from `spec.portfolio`, candidates come from
/// `spec.trade_universe`, and the same rebalancing rules apply.
///
/// # Arguments
///
/// * `spec` - The optimization specification that produced `result`; its
///   portfolio is the starting point and its trade-universe candidates may be
///   added as new positions.
/// * `result` - The solver outcome for `spec`, whose `status`,
///   `implied_quantities` and `optimal_weights` are applied.
///
/// # Returns
///
/// A validated portfolio with held quantities set to the implied quantities
/// and candidates with a non-negligible target weight and quantity added.
///
/// # Errors
///
/// Returns [`crate::Error::InvalidInput`] if the solution is infeasible or a
/// key of `result.implied_quantities` / `result.optimal_weights` is neither a
/// position of `spec.portfolio` nor a trade-universe candidate (a result
/// paired with the wrong spec), and propagates portfolio-spec and position
/// validation failures.
pub fn rebalance_from_spec(
    spec: &PortfolioOptimizationSpec,
    result: &PortfolioOptimizationResult,
) -> Result<Portfolio> {
    let candidates: &[CandidatePosition] = spec
        .trade_universe
        .as_ref()
        .map_or(&[], |universe| universe.candidates.as_slice());
    let known = |id: &crate::types::PositionId| {
        spec.portfolio
            .positions
            .iter()
            .any(|p| &p.position_id == id)
            || candidates.iter().any(|c| &c.id == id)
    };
    if let Some(unknown) = result
        .implied_quantities
        .keys()
        .chain(result.optimal_weights.keys())
        .find(|id| !known(id))
    {
        return Err(crate::Error::invalid_input(format!(
            "optimization result names position '{unknown}', which is neither in the spec \
             portfolio nor a trade-universe candidate"
        )));
    }
    rebalance(
        Portfolio::from_spec(spec.portfolio.clone())?,
        candidates,
        result,
    )
}
