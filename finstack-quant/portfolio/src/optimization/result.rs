//! Optimization result envelope, trade-list derivation, and portfolio rebalancing.

use super::types::{SLACK_TOL, WEIGHT_TOL};
use super::universe::CandidatePosition;
use crate::Portfolio;
use crate::error::{Error, Result};
use crate::position::Position;
use crate::types::{Entity, PositionId};
use finstack_quant_core::config::ResultsMeta;
use finstack_quant_core::wire::SchemaVersion;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Status of an optimization run.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OptimizationStatus {
    /// Found optimal solution.
    Optimal,

    /// No feasible solution exists. The LP backend does not expose an
    /// irreducible infeasible subset, so no conflicting constraints are named.
    Infeasible,

    /// Objective is unbounded.
    Unbounded,

    /// Solver error.
    Error {
        /// Error message describing what went wrong.
        message: String,
    },
}

impl OptimizationStatus {
    /// Check if the status represents a usable solution.
    ///
    /// # Returns
    ///
    /// `true` only for [`OptimizationStatus::Optimal`], the one status whose
    /// result carries a portfolio that downstream helpers may consume.
    #[must_use]
    pub fn is_feasible(&self) -> bool {
        matches!(self, Self::Optimal)
    }
}

/// Direction of a trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TradeDirection {
    /// Increase the signed instrument quantity, including covering a short.
    Buy,
    /// Decrease the signed instrument quantity, including increasing a short.
    Sell,
    /// No change in instrument quantity.
    Hold,
}

/// Whether a trade is for an existing position or a new candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TradeType {
    /// Adjusting an existing portfolio position.
    Existing,
    /// Adding a new position from the candidate universe.
    NewPosition,
    /// Closing out an existing position entirely.
    CloseOut,
}

/// Trade specification for a single position.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TradeSpec {
    /// Position identifier in the optimized portfolio.
    pub position_id: PositionId,
    /// Underlying instrument identifier (or candidate id).
    pub instrument_id: String,
    /// Trade type (existing, new position, close‑out).
    pub trade_type: TradeType,
    /// Pre‑trade quantity.
    pub current_quantity: f64,
    /// Post‑trade quantity.
    pub target_quantity: f64,
    /// Quantity change (`target - current`).
    pub delta_quantity: f64,
    /// Buy / Sell / Hold classification from the sign of `delta_quantity`.
    pub direction: TradeDirection,
    /// Pre‑trade weight.
    pub current_weight: f64,
    /// Post‑trade weight.
    pub target_weight: f64,
}

/// Solution of an optimization problem, and its canonical JSON wire contract.
///
/// Built by [`super::optimize`]: the trade list, turnover and binding
/// constraint names are computed from the solve when the result is built, so
/// the result needs no echo of the problem and round-trips through serde.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioOptimizationResult {
    /// Configuration and numerical provenance from the solve.
    pub meta: ResultsMeta,
    /// Required numeric v1 marker.
    pub schema_version: SchemaVersion,
    /// Solver outcome; see [`OptimizationStatus::is_feasible`].
    pub status: OptimizationStatus,
    /// Objective value at the solution.
    ///
    /// `NaN` when the solve is not feasible; non-finite values travel as the
    /// string sentinels `"nan"`, `"inf"` and `"-inf"` so the result round-trips.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub objective_value: f64,
    /// Gross turnover (sum of absolute weight changes).
    ///
    /// `NaN` when the solve is not feasible — there is no solution, so "no
    /// turnover" would be indistinguishable from "already optimal"; encoded
    /// like `objective_value`.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub turnover: f64,
    /// Optimal weights per position (for positions in the universe).
    /// Non‑universe positions implicitly keep weight = current_weight.
    pub optimal_weights: IndexMap<PositionId, f64>,
    /// Pre‑trade weights (current portfolio state).
    pub current_weights: IndexMap<PositionId, f64>,
    /// Weight changes (`optimal - current`).
    pub weight_deltas: IndexMap<PositionId, f64>,
    /// Implied target quantities for each position (units / face / notional).
    ///
    /// Reconstruction depends on the weighting scheme and is always written
    /// in `Position::quantity` units (lots, shares, face multiplier, or
    /// percentage points):
    /// - `ValueWeight`: convert the target PV share through `pv_per_unit`
    ///   (base PV per 1.0 of `scale_factor()`) and map scale back to quantity
    /// - `NotionalWeight`: convert the target notional share through
    ///   `|instrument.notional().amount()|` and map scale back to quantity
    /// - `UnitScaling`: treat the optimized weight as a quantity multiplier of
    ///   the existing position (the scheme admits no candidates)
    ///
    /// Held existing positions retain their exact current quantity under every
    /// scheme, including positions with zero or negligible present value.
    pub implied_quantities: IndexMap<PositionId, f64>,
    /// Executable trade list, largest absolute quantity change first.
    ///
    /// Covers existing positions and candidate additions whose weight change
    /// is materially non-zero. Empty for an infeasible solve, which is not the
    /// same as "nothing to trade"; check [`Self::is_feasible`] first.
    pub trades: Vec<TradeSpec>,
    /// Constraint slack values (positive = slack, zero ≈ binding); undefined
    /// averages use the `"nan"` sentinel.
    ///
    /// Keyed by the constraint's label; an unlabeled metric bound reports as
    /// `metric_bound[<index>]` (its index in the problem's constraint list),
    /// the budget as `budget` and an unlabeled turnover cap as `turnover`.
    /// Each declared weight bound of a traded position reports per side as
    /// `<label>[<position_id>].min` (slack `w - min`) or `.max` (slack
    /// `max - w`): `<label>` is the `WeightBounds` label (`weight_bounds`
    /// when unlabeled) or `candidate_bounds` for a candidate's own bounds.
    /// Default boxes and held positions report none.
    #[serde(with = "slack_values")]
    #[schemars(with = "IndexMap<String, finstack_quant_core::wire::NonFiniteF64Wire>")]
    pub constraint_slacks: IndexMap<String, f64>,
    /// Names of the approximately binding constraints (slack within the row's
    /// scale-aware feasibility tolerance of zero, stored as canonical `0.0` in
    /// `constraint_slacks`), in slack order, including any position held at a
    /// declared weight bound (`position_limits[BBB].max`); empty for an
    /// infeasible solve.
    pub binding_constraints: Vec<String>,
    /// Positions whose pricing failed, so that their PV came from the PV-only
    /// fallback and they reported no metrics: any metric the problem reads
    /// entered as missing (see [`Self::missing_metric_positions`]). Only under
    /// the `Zero` and `Exclude` policies; `Strict` fails instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub degraded_positions: Vec<PositionId>,
    /// Positions missing an input the objective or a metric bound reads, in
    /// decision order: under `Zero` the coefficient was filled with 0, under
    /// `Exclude` the position was frozen at its current weight. A position on
    /// [`Self::degraded_positions`] is listed here when it lacks such an input.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_metric_positions: Vec<PositionId>,
    /// Optional user-supplied problem label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl finstack_quant_core::wire::NonFiniteFields for PortfolioOptimizationResult {
    // Top-level scalars only; the `constraint_slacks` map values use the same
    // encoding and are decoded by hosts separately.
    const NON_FINITE_FIELDS: &'static [&'static str] = &["objective_value", "turnover"];
}

impl PortfolioOptimizationResult {
    /// Whether the solution can be consumed (the status is
    /// [`OptimizationStatus::Optimal`]).
    ///
    /// # Returns
    ///
    /// `self.status.is_feasible()`; derived from `status`, never stored.
    #[must_use]
    pub fn is_feasible(&self) -> bool {
        self.status.is_feasible()
    }

    /// Executable trade list, largest absolute quantity change first.
    ///
    /// # Returns
    ///
    /// The stored `trades`; empty for an infeasible solve, which is not the
    /// same as "nothing to trade" — check [`Self::is_feasible`] first.
    #[must_use]
    pub fn to_trade_list(&self) -> &[TradeSpec] {
        &self.trades
    }

    /// Trades whose `trade_type` is [`TradeType::NewPosition`], in trade-list
    /// order.
    ///
    /// # Returns
    ///
    /// The matching trades; empty for an infeasible solve.
    #[must_use]
    pub fn new_position_trades(&self) -> Vec<TradeSpec> {
        self.trades
            .iter()
            .filter(|t| t.trade_type == TradeType::NewPosition)
            .cloned()
            .collect()
    }

    /// Approximately binding constraints and their slack values.
    ///
    /// Reads the stored `binding_constraints` names and looks each one up in
    /// `constraint_slacks`, so the accessor and the JSON wire report the same
    /// list. A position held at a declared weight bound is listed as
    /// `<label>[<position_id>].min` or `.max`.
    ///
    /// # Returns
    ///
    /// `(name, slack)` pairs in `binding_constraints` order; the slack is
    /// `NaN` for a name absent from `constraint_slacks` (only possible for a
    /// hand-edited result). Empty for an infeasible solve.
    #[must_use]
    pub fn binding_constraints(&self) -> Vec<(&str, f64)> {
        self.binding_constraints
            .iter()
            .map(|name| {
                let slack = self
                    .constraint_slacks
                    .get(name)
                    .copied()
                    .unwrap_or(f64::NAN);
                (name.as_str(), slack)
            })
            .collect()
    }
}

/// Build the trade list from current to target state, largest absolute
/// quantity change first.
///
/// Positions whose weight change is below `WEIGHT_TOL` (or non-finite) are
/// skipped. Instrument ids come from the held position, else from the
/// matching trade-universe candidate.
pub(crate) fn trade_list(
    portfolio: &Portfolio,
    candidates: &[CandidatePosition],
    current_weights: &IndexMap<PositionId, f64>,
    optimal_weights: &IndexMap<PositionId, f64>,
    implied_quantities: &IndexMap<PositionId, f64>,
) -> Vec<TradeSpec> {
    let mut trades: Vec<TradeSpec> = optimal_weights
        .iter()
        .filter_map(|(pos_id, &target_weight)| {
            let current_weight = current_weights.get(pos_id).copied().unwrap_or(0.0);
            let delta_weight = target_weight - current_weight;

            // Skip positions with negligible change.
            // See `optimization::types::WEIGHT_TOL` for the rationale
            // behind the chosen scale.
            if !delta_weight.is_finite() || delta_weight.abs() < WEIGHT_TOL {
                return None;
            }

            let existing_position = portfolio.get_position(pos_id.as_str());
            let is_candidate = existing_position.is_none();

            let current_qty = existing_position.map(|p| p.quantity).unwrap_or(0.0);
            let target_qty = implied_quantities.get(pos_id).copied().unwrap_or(0.0);

            let trade_type = if is_candidate && target_weight.abs() > WEIGHT_TOL {
                TradeType::NewPosition
            } else if !is_candidate && target_weight.abs() < WEIGHT_TOL {
                TradeType::CloseOut
            } else {
                TradeType::Existing
            };

            let instrument_id = existing_position
                .map(|p| p.instrument_id.clone())
                .or_else(|| {
                    candidates
                        .iter()
                        .find(|c| c.id == *pos_id)
                        .map(|c| c.instrument.id().to_string())
                })
                .unwrap_or_default();

            let delta_quantity = target_qty - current_qty;
            let direction = if delta_quantity > 0.0 {
                TradeDirection::Buy
            } else if delta_quantity < 0.0 {
                TradeDirection::Sell
            } else {
                TradeDirection::Hold
            };

            Some(TradeSpec {
                position_id: pos_id.clone(),
                instrument_id,
                trade_type,
                current_quantity: current_qty,
                target_quantity: target_qty,
                delta_quantity,
                direction,
                current_weight,
                target_weight,
            })
        })
        .collect();

    trades.sort_by(|a, b| b.delta_quantity.abs().total_cmp(&a.delta_quantity.abs()));

    trades
}

/// Names of the constraints whose slack is within their binding tolerance of
/// zero, in slack order, with each such slack set to exactly `0.0`.
///
/// Each constraint uses its per-row scale-aware tolerance from `tolerances`
/// (falling back to [`SLACK_TOL`] when absent), matching post-solve primal
/// feasibility verification. Any finite slack with `slack.abs() <= tol` is
/// treated as solver rounding and clamped to `+0.0`; non-finite slacks (`NaN`,
/// `±inf`) are left untouched and never marked binding.
pub(crate) fn binding_constraint_names(
    slacks: &mut IndexMap<String, f64>,
    tolerances: &IndexMap<String, f64>,
) -> Vec<String> {
    slacks
        .iter_mut()
        .filter(|(name, slack)| {
            let tol = tolerances.get(name.as_str()).copied().unwrap_or(SLACK_TOL);
            slack.is_finite() && slack.abs() <= tol
        })
        .map(|(name, slack)| {
            *slack = 0.0;
            name.clone()
        })
        .collect()
}

/// Apply an optimization solution to a portfolio.
///
/// The single owner of the rebalancing rules, shared by the typed path and
/// [`super::rebalance_from_spec`]. Held positions take their
/// `implied_quantities`; a candidate is added (with its entity created when
/// missing) only when both its target weight and its target quantity are at
/// least `WEIGHT_TOL` in magnitude; the result is validated.
///
/// # Arguments
///
/// * `portfolio` - The portfolio that was optimized (the problem's
///   `portfolio`); consumed and returned rebalanced.
/// * `candidates` - The trade-universe candidates of the problem that
///   produced `result`; selected candidates become new positions.
/// * `result` - The solver outcome whose `status`, `implied_quantities` and
///   `optimal_weights` are applied.
///
/// # Returns
///
/// A validated portfolio with held quantities set to the implied quantities
/// and selected candidates added.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if:
/// - the solution is not feasible;
/// - `result.implied_quantities` or `result.optimal_weights` names a position ID
///   that is neither in `portfolio` nor in `candidates`;
/// - any optimal weight is non-finite; or
/// - any existing or candidate implied quantity fails position quantity
///   validation (non-finite or out-of-range `PositionUnit::Percentage`,
///   including candidates below `WEIGHT_TOL`).
///
/// Propagates position-construction and portfolio validation failures (including
/// pre-existing invalid book memberships on `portfolio`).
pub fn rebalance(
    mut portfolio: Portfolio,
    candidates: &[CandidatePosition],
    result: &PortfolioOptimizationResult,
) -> Result<Portfolio> {
    if !result.is_feasible() {
        return Err(Error::invalid_input(
            "cannot generate rebalanced portfolio from infeasible solution",
        ));
    }

    // Validate the incoming portfolio before `set_positions` rebuilds book
    // memberships so pre-existing broken book references fail closed.
    portfolio.validate()?;

    let known = |id: &PositionId| {
        portfolio.get_position(id.as_str()).is_some() || candidates.iter().any(|c| &c.id == id)
    };
    if let Some(unknown) = result
        .implied_quantities
        .keys()
        .chain(result.optimal_weights.keys())
        .find(|id| !known(id))
    {
        return Err(Error::invalid_input(format!(
            "optimization result names position '{unknown}', which is neither in the portfolio \
             nor a trade-universe candidate"
        )));
    }

    for (position_id, &weight) in &result.optimal_weights {
        if !weight.is_finite() {
            return Err(Error::invalid_input(format!(
                "optimization result has non-finite optimal weight ({weight}) for position '{position_id}'"
            )));
        }
    }

    let mut updated_positions = portfolio.positions().to_vec();
    for position in &mut updated_positions {
        if let Some(&qty) = result.implied_quantities.get(&position.position_id) {
            position.quantity = qty;
        }
    }

    for candidate in candidates {
        let Some(target_qty) = result.implied_quantities.get(&candidate.id).copied() else {
            continue;
        };
        // Validate candidate quantity before skipping small target weights so
        // NaN/Inf or out-of-range percentage quantities cannot bypass checks.
        crate::position::validate_position_quantity(target_qty, candidate.unit).map_err(|err| {
            match err {
                Error::InvalidInput(msg) => {
                    Error::invalid_input(format!("{msg} (position_id: {})", candidate.id))
                }
                other => other,
            }
        })?;
        let target_weight = result
            .optimal_weights
            .get(&candidate.id)
            .copied()
            .unwrap_or(0.0);
        if target_weight.abs() < WEIGHT_TOL || target_qty.abs() < WEIGHT_TOL {
            continue;
        }

        portfolio
            .entities
            .entry(candidate.entity_id.clone())
            .or_insert_with(|| Entity::new(candidate.entity_id.clone()));
        let mut position = Position::new(
            candidate.id.clone(),
            candidate.entity_id.clone(),
            candidate.instrument.id(),
            std::sync::Arc::clone(&candidate.instrument),
            target_qty,
            candidate.unit,
        )?;
        position.attributes = candidate.attributes.clone();
        updated_positions.push(position);
    }

    portfolio.set_positions(updated_positions)?;
    portfolio.validate()?;
    Ok(portfolio)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade(position_id: &str, trade_type: TradeType) -> TradeSpec {
        TradeSpec {
            position_id: PositionId::new(position_id),
            instrument_id: position_id.to_string(),
            trade_type,
            current_quantity: 0.0,
            target_quantity: 1.0,
            delta_quantity: 1.0,
            direction: TradeDirection::Buy,
            current_weight: 0.0,
            target_weight: 0.5,
        }
    }

    fn result() -> PortfolioOptimizationResult {
        let mut constraint_slacks = IndexMap::new();
        constraint_slacks.insert("budget".to_string(), 0.0);
        constraint_slacks.insert("max_weight".to_string(), 0.25);
        PortfolioOptimizationResult {
            meta: ResultsMeta::default(),
            schema_version: SchemaVersion::CURRENT,
            status: OptimizationStatus::Optimal,
            objective_value: 1.0,
            turnover: 0.0,
            optimal_weights: IndexMap::new(),
            current_weights: IndexMap::new(),
            weight_deltas: IndexMap::new(),
            implied_quantities: IndexMap::new(),
            trades: vec![
                trade("OLD", TradeType::Existing),
                trade("NEW", TradeType::NewPosition),
            ],
            constraint_slacks,
            binding_constraints: vec!["budget".to_string()],
            degraded_positions: Vec::new(),
            missing_metric_positions: Vec::new(),
            label: None,
        }
    }

    #[test]
    fn new_position_trades_keeps_only_candidates() {
        let trades = result().new_position_trades();
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].position_id.as_str(), "NEW");
    }

    #[test]
    fn binding_slacks_within_tolerance_are_stored_as_zero() {
        let mut slacks = IndexMap::new();
        slacks.insert("budget".to_string(), 1.1102230246251565e-16);
        slacks.insert("floor".to_string(), -5e-7);
        slacks.insert("cap".to_string(), 0.25);
        let names = binding_constraint_names(&mut slacks, &IndexMap::new());
        assert_eq!(names, vec!["budget".to_string(), "floor".to_string()]);
        assert_eq!(slacks["budget"].to_bits(), 0.0_f64.to_bits());
        assert_eq!(slacks["floor"].to_bits(), 0.0_f64.to_bits());
        assert_eq!(slacks["cap"], 0.25);
    }

    #[test]
    fn binding_constraint_names_uses_per_constraint_tolerances_and_clamps_inclusive_boundary() {
        let mut slacks = IndexMap::new();
        slacks.insert("institutional_ge".to_string(), -1.907_349e-6);
        slacks.insert("exact_neg_tol".to_string(), -1.0);
        slacks.insert("exact_pos_tol".to_string(), 1.0);
        slacks.insert("neg_zero".to_string(), -0.0);
        slacks.insert("outside_tol".to_string(), 1.000_001);
        slacks.insert("fallback_exact_neg".to_string(), -SLACK_TOL);
        slacks.insert("fallback_outside".to_string(), 2.0 * SLACK_TOL);
        slacks.insert("vacuous_nan".to_string(), f64::NAN);
        slacks.insert("overflow_inf".to_string(), f64::INFINITY);

        let mut tolerances = IndexMap::new();
        tolerances.insert("institutional_ge".to_string(), 1.0);
        tolerances.insert("exact_neg_tol".to_string(), 1.0);
        tolerances.insert("exact_pos_tol".to_string(), 1.0);
        tolerances.insert("neg_zero".to_string(), 1.0);
        tolerances.insert("outside_tol".to_string(), 1.0);
        tolerances.insert("vacuous_nan".to_string(), 1.0);
        tolerances.insert("overflow_inf".to_string(), f64::INFINITY);

        let names = binding_constraint_names(&mut slacks, &tolerances);
        assert_eq!(
            names,
            vec![
                "institutional_ge".to_string(),
                "exact_neg_tol".to_string(),
                "exact_pos_tol".to_string(),
                "neg_zero".to_string(),
                "fallback_exact_neg".to_string(),
            ]
        );
        for binding in [
            "institutional_ge",
            "exact_neg_tol",
            "exact_pos_tol",
            "neg_zero",
            "fallback_exact_neg",
        ] {
            assert_eq!(
                slacks[binding].to_bits(),
                0.0_f64.to_bits(),
                "{binding} must clamp to exact +0.0"
            );
        }
        assert_eq!(slacks["outside_tol"], 1.000_001);
        assert_eq!(slacks["fallback_outside"], 2.0 * SLACK_TOL);
        assert!(slacks["vacuous_nan"].is_nan());
        assert!(slacks["overflow_inf"].is_infinite() && slacks["overflow_inf"].is_sign_positive());
    }

    #[test]
    fn binding_constraints_read_the_stored_names() {
        let mut solved = result();
        assert_eq!(solved.binding_constraints(), vec![("budget", 0.0)]);
        assert_eq!(
            binding_constraint_names(&mut solved.constraint_slacks.clone(), &IndexMap::new()),
            solved.binding_constraints
        );

        // The accessor reports the stored list, the same one the JSON wire
        // carries; a name without a slack reports NaN.
        solved.binding_constraints = vec!["max_weight".to_string(), "gone".to_string()];
        let binding = solved.binding_constraints();
        assert_eq!(binding[0], ("max_weight", 0.25));
        assert_eq!(binding[1].0, "gone");
        assert!(binding[1].1.is_nan());
    }

    #[test]
    fn is_feasible_derives_from_status() {
        let mut solved = result();
        assert!(solved.is_feasible());
        solved.status = OptimizationStatus::Infeasible;
        assert!(!solved.is_feasible());
        let json = serde_json::to_value(&solved).expect("serialize");
        assert_eq!(json["status"], serde_json::json!("infeasible"));
        assert!(json.get("is_feasible").is_none());
    }

    #[test]
    fn non_finite_fields_name_exactly_the_sentinel_scalars() {
        use finstack_quant_core::wire::NonFiniteFields;
        let mut infeasible = result();
        infeasible.objective_value = f64::NAN;
        infeasible.turnover = f64::NAN;
        let json = serde_json::to_value(&infeasible).expect("serialize");
        let mut sentinels: Vec<&str> = json
            .as_object()
            .expect("object")
            .iter()
            .filter(|(_, v)| {
                v.as_str()
                    .and_then(finstack_quant_core::wire::non_finite_f64::parse_sentinel)
                    .is_some()
            })
            .map(|(k, _)| k.as_str())
            .collect();
        sentinels.sort_unstable();
        assert_eq!(sentinels, PortfolioOptimizationResult::NON_FINITE_FIELDS);
    }

    #[test]
    fn infeasible_result_round_trips_nan_objective_and_turnover() {
        // An infeasible solve reports NaN for both fields; serde_json used to
        // write them as `null` and then refuse to read its own output.
        let mut infeasible = result();
        infeasible.status = OptimizationStatus::Infeasible;
        infeasible.objective_value = f64::NAN;
        infeasible.turnover = f64::NAN;

        infeasible
            .constraint_slacks
            .insert("undefined_average".to_string(), f64::NAN);

        let json = serde_json::to_string(&infeasible).expect("serialize");
        assert!(json.contains(r#""objective_value":"nan""#), "{json}");
        assert!(json.contains(r#""turnover":"nan""#), "{json}");
        let decoded: PortfolioOptimizationResult =
            serde_json::from_str(&json).expect("deserialize");
        assert!(decoded.objective_value.is_nan());
        assert!(decoded.turnover.is_nan());
        assert!(decoded.constraint_slacks["undefined_average"].is_nan());
        assert_eq!(
            serde_json::to_value(&decoded.meta).expect("metadata"),
            serde_json::to_value(&infeasible.meta).expect("metadata")
        );

        // Finite values keep the plain JSON number form.
        let feasible = serde_json::to_value(result()).expect("serialize");
        assert_eq!(feasible["objective_value"], serde_json::json!(1.0));
        assert_eq!(feasible["turnover"], serde_json::json!(0.0));
    }

    #[test]
    fn rebalance_bumps_state_id_preserves_books_and_validates_inputs() {
        use crate::book::{Book, BookId};
        use crate::position::PositionUnit;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_valuations::instruments::equity::spot::Equity;
        use std::sync::Arc;
        use time::macros::date;

        let as_of = date!(2024 - 01 - 01);
        let eq_a = Equity::new("EQ_A", "EQ_A", Currency::USD, "USD").with_quoted_spot(100.0);
        let eq_c = Equity::new("EQ_C", "EQ_C", Currency::USD, "USD").with_quoted_spot(50.0);
        let mut pos_a = Position::new(
            "POS_A",
            "ENT_A",
            "EQ_A",
            Arc::new(eq_a),
            2.0,
            PositionUnit::Units,
        )
        .expect("pos_a");
        pos_a.book_id = Some(BookId::new("BOOK_CORE"));

        let portfolio = Portfolio::builder("REBAL_TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENT_A"))
            .book(Book::new("BOOK_CORE", Some("Core Book".to_string())))
            .position(pos_a)
            .tag("desk", "macro")
            .build()
            .expect("portfolio builds");
        let original_state_id = portfolio.evaluation_state_id;

        // 1. Existing-only rebalance bumps evaluation_state_id and preserves book/tags/entities.
        let mut ok_res = result();
        ok_res.optimal_weights = IndexMap::from([(PositionId::new("POS_A"), 1.0)]);
        ok_res.implied_quantities = IndexMap::from([(PositionId::new("POS_A"), 3.5)]);
        let rebalanced = rebalance(portfolio.clone(), &[], &ok_res).expect("rebalance succeeds");
        assert_ne!(
            rebalanced.evaluation_state_id, original_state_id,
            "rebalance must bump evaluation_state_id even when no candidates are added"
        );
        assert_eq!(rebalanced.positions[0].quantity, 3.5);
        assert_eq!(
            rebalanced.tags.get("desk").map(String::as_str),
            Some("macro")
        );
        assert_eq!(
            rebalanced
                .books
                .get(&BookId::new("BOOK_CORE"))
                .expect("book preserved")
                .position_ids,
            vec![PositionId::new("POS_A")]
        );

        // 2. Unknown position ID in implied_quantities or optimal_weights is rejected directly.
        let mut bad_unknown = ok_res.clone();
        bad_unknown
            .implied_quantities
            .insert(PositionId::new("GHOST"), 1.0);
        let err = rebalance(portfolio.clone(), &[], &bad_unknown)
            .expect_err("unknown implied_quantities ID must fail");
        assert!(
            matches!(err, Error::InvalidInput(_)) && err.to_string().contains("GHOST"),
            "{err}"
        );

        let mut bad_unknown_w = ok_res.clone();
        bad_unknown_w
            .optimal_weights
            .insert(PositionId::new("GHOST_W"), 0.5);
        let err = rebalance(portfolio.clone(), &[], &bad_unknown_w)
            .expect_err("unknown optimal_weights ID must fail");
        assert!(
            matches!(err, Error::InvalidInput(_)) && err.to_string().contains("GHOST_W"),
            "{err}"
        );

        // 3. Non-finite optimal_weight is rejected.
        let mut bad_weight = ok_res.clone();
        bad_weight
            .optimal_weights
            .insert(PositionId::new("POS_A"), f64::NAN);
        let err = rebalance(portfolio.clone(), &[], &bad_weight)
            .expect_err("non-finite optimal_weight must fail");
        assert!(matches!(err, Error::InvalidInput(_)), "{err}");

        // 4. Candidate quantity validation runs BEFORE WEIGHT_TOL skip:
        //    target_weight = 0.0 with NaN or 150% Percentage quantity MUST fail.
        let cand_pct = CandidatePosition::new(
            "CAND_PCT",
            "ENT_A",
            Arc::new(eq_c),
            PositionUnit::Percentage,
        );
        for bad_qty in [f64::NAN, f64::INFINITY, 150.0, -100.01] {
            let mut bad_cand_res = ok_res.clone();
            bad_cand_res
                .optimal_weights
                .insert(PositionId::new("CAND_PCT"), 0.0);
            bad_cand_res
                .implied_quantities
                .insert(PositionId::new("CAND_PCT"), bad_qty);
            let err = rebalance(
                portfolio.clone(),
                std::slice::from_ref(&cand_pct),
                &bad_cand_res,
            )
            .expect_err("invalid skipped candidate quantity must fail");
            assert!(
                matches!(err, Error::InvalidInput(_)) && err.to_string().contains("CAND_PCT"),
                "bad_qty={bad_qty}: {err}"
            );
        }

        // 5. Pre-existing invalid book membership must fail closed (not be silently healed).
        let mut broken = portfolio;
        broken
            .books
            .get_mut(&BookId::new("BOOK_CORE"))
            .expect("book")
            .position_ids
            .push(PositionId::new("MISSING_POS"));
        let err = rebalance(broken, &[], &ok_res)
            .expect_err("pre-existing broken book membership must fail rebalance");
        assert!(err.to_string().contains("MISSING_POS"), "{err}");
    }

    #[test]
    fn trade_list_sort_uses_total_order_and_preserves_insertion_order_on_ties() {
        use crate::position::PositionUnit;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_valuations::instruments::equity::spot::Equity;
        use std::sync::Arc;
        use time::macros::date;

        let as_of = date!(2024 - 01 - 01);
        let mk_pos = |id: &str| {
            Position::new(
                id,
                "ENT_A",
                id,
                Arc::new(Equity::new(id, id, Currency::USD, "USD").with_quoted_spot(100.0)),
                1.0,
                PositionUnit::Units,
            )
            .expect("pos")
        };
        let portfolio = Portfolio::builder("TIE_SORT")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENT_A"))
            .position(mk_pos("FIRST_TIE"))
            .position(mk_pos("SECOND_TIE"))
            .position(mk_pos("BIGGER"))
            .build()
            .expect("portfolio");

        let current_w = IndexMap::from([
            (PositionId::new("FIRST_TIE"), 0.3),
            (PositionId::new("SECOND_TIE"), 0.3),
            (PositionId::new("BIGGER"), 0.4),
        ]);
        let optimal_w = IndexMap::from([
            (PositionId::new("FIRST_TIE"), 0.4),
            (PositionId::new("SECOND_TIE"), 0.2),
            (PositionId::new("BIGGER"), 0.4 + 0.1),
        ]);
        let implied_q = IndexMap::from([
            (PositionId::new("FIRST_TIE"), 3.0),   // delta = +2.0
            (PositionId::new("SECOND_TIE"), -1.0), // delta = -2.0 (tie with FIRST_TIE)
            (PositionId::new("BIGGER"), 6.0),      // delta = +5.0
        ]);

        let trades = trade_list(&portfolio, &[], &current_w, &optimal_w, &implied_q);
        let ids: Vec<&str> = trades.iter().map(|t| t.position_id.as_str()).collect();
        assert_eq!(ids, vec!["BIGGER", "FIRST_TIE", "SECOND_TIE"]);
    }
}

// Each map value uses the core non-finite scalar contract.
mod slack_values {
    use indexmap::IndexMap;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    struct Value(#[serde(with = "finstack_quant_core::wire::non_finite_f64")] f64);

    /// Serialize ordered slack values with the core non-finite encoding.
    ///
    /// # Arguments
    ///
    /// * `values` - Ordered constraint names and slack values; NaN denotes an undefined average.
    /// * `serializer` - Serde output receiving finite numbers or core sentinel strings.
    pub fn serialize<S: serde::Serializer>(
        values: &IndexMap<String, f64>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_map(values.iter().map(|(key, value)| (key, Value(*value))))
    }

    /// Decode finite or sentinel-encoded constraint slacks.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Serde input containing an ordered constraint-to-slack map.
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<IndexMap<String, f64>, D::Error> {
        Ok(IndexMap::<String, Value>::deserialize(deserializer)?
            .into_iter()
            .map(|(key, value)| (key, value.0))
            .collect())
    }
}
