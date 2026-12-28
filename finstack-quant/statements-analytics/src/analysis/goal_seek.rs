//! Qualified point-in-time goal seek over a forecast cell, full forecast path,
//! or parallel interest-rate curve shift against a cell or horizon-extreme target.

use std::collections::HashSet;

use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_statements::evaluator::{CellSource, Evaluator, RunProvenance, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeValueType};
use finstack_quant_statements::{Error, Result};

use super::scenarios::sensitivity::{apply_forecast_path_shock, rate_shock_to_bump};
use super::scenarios::types::{PathShockMode, RateShockCurveKind};

/// Direction of an extreme over a multi-period horizon target.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ExtremeKind {
    /// Minimum value across the target horizon (e.g., minimum liquidity or minimum DSCR).
    Min,
    /// Maximum value across the target horizon (e.g., peak leverage).
    Max,
}

/// Editable driver solved by [`goal_seek`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GoalSeekDriver {
    /// Single explicit editable assumption cell in a forecast period.
    Cell {
        /// Exact node identifier in the prepared financial statement.
        node: String,
        /// Existing forecast period identifier.
        period: PeriodId,
    },
    /// Uniform shock applied across every forecast period of `node` relative
    /// to its baseline evaluated path (`Absolute`, `Additive`, or
    /// `MultiplicativePct` where `-15.0` = -15% haircut).
    ForecastPath {
        /// Exact statement node identifier (explicit, forecast, or calculated).
        node: String,
        /// Transformation applied to every forecast period's baseline value.
        mode: PathShockMode,
    },
    /// Parallel interest-rate curve shift in basis points (`100.0` = +100 bp)
    /// applied to the supplied [`MarketContext`].
    CurveParallelBp {
        /// Curve identifier in the supplied market context (e.g., `"USD-SOFR-3M"`).
        curve_id: String,
        /// Whether the curve is a forward or discount curve.
        curve_kind: RateShockCurveKind,
    },
}

/// Target metric matched by [`goal_seek`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GoalSeekTarget {
    /// Single cell at `(node, period)`.
    Cell {
        /// Exact target node identifier.
        node: String,
        /// Target period identifier.
        period: PeriodId,
    },
    /// Minimum or maximum of `node` across an explicit non-empty horizon of
    /// periods (e.g., minimum cash or minimum DSCR across `2025Q2..2027Q4`).
    HorizonExtreme {
        /// Exact target node identifier.
        node: String,
        /// Distinct model periods defining the monitoring horizon.
        periods: Vec<PeriodId>,
        /// Whether to target the horizon minimum or maximum.
        extreme: ExtremeKind,
    },
}

/// Caller-elected policy for finding the root bracket in driver units.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GoalSeekSearch {
    /// One preselected bracket with finite ordered endpoints.
    Bracket {
        /// Lower end of the driver range.
        lower: f64,
        /// Upper end of the driver range.
        upper: f64,
    },
    /// Bounded expansion with explicitly approved endpoints and budget.
    Bounded {
        /// Lowest driver value the solver may evaluate.
        lower: f64,
        /// Highest driver value the solver may evaluate.
        upper: f64,
        /// Starting driver value in the admitted domain.
        start: f64,
        /// Initial positive bracket half-width in driver units.
        initial_half_width: f64,
        /// Maximum number of bracket expansions.
        max_expansions: u32,
    },
}

impl GoalSeekSearch {
    /// Outer limits of the driver values the search may evaluate, low then high.
    pub(crate) fn bounds(&self) -> [f64; 2] {
        match *self {
            Self::Bracket { lower, upper } | Self::Bounded { lower, upper, .. } => [lower, upper],
        }
    }

    /// Check the limits and, for a bounded search, its start, width and budget.
    pub(crate) fn validate(&self) -> Result<()> {
        if let Self::Bounded {
            lower,
            upper,
            start,
            initial_half_width,
            max_expansions,
        } = *self
            && (!(lower..=upper).contains(&start)
                || !initial_half_width.is_finite()
                || initial_half_width <= 0.0
                || max_expansions == 0)
        {
            return Err(Error::invalid_input(
                "Goal seek expansion requires an admitted start, positive width and nonzero budget",
            ));
        }
        let [lower, upper] = self.bounds();
        if !lower.is_finite() || !upper.is_finite() || lower >= upper {
            return Err(Error::invalid_input(
                "Goal seek bounds must be finite and strictly increasing",
            ));
        }
        Ok(())
    }

    /// Find a driver value at which `objective` is zero.
    pub(crate) fn solve(
        &self,
        solver: &BrentSolver,
        objective: impl FnMut(f64) -> finstack_quant_core::Result<f64>,
    ) -> finstack_quant_core::Result<f64> {
        match *self {
            Self::Bracket { lower, upper } => solver.solve_in_bracket(objective, lower, upper),
            Self::Bounded {
                lower,
                upper,
                start,
                initial_half_width,
                max_expansions,
            } => solver.solve(
                objective,
                start,
                lower,
                upper,
                initial_half_width,
                max_expansions as usize,
            ),
        }
    }
}

/// Check that a target is finite and its absolute tolerance is nonnegative
/// and in the same units.
pub(crate) fn check_target(value: AmountOrScalar, tolerance: AmountOrScalar) -> Result<()> {
    if value.value().is_finite()
        && tolerance.value().is_finite()
        && tolerance.value() >= 0.0
        && value.currency() == tolerance.currency()
    {
        Ok(())
    } else {
        Err(Error::invalid_input(
            "Goal seek requires a finite target and nonnegative absolute tolerance in target units",
        ))
    }
}

/// Dated, typed goal-seek inputs from a single statement snapshot.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoalSeekSpec {
    /// Driver varied by the solver (forecast cell, full forecast path, or
    /// parallel interest-rate curve shock in basis points).
    pub driver: GoalSeekDriver,
    /// Target cell or horizon extreme (`Min` / `Max`) matched to `target_value`.
    pub target: GoalSeekTarget,
    /// Desired amount or scalar, in the target's native units.
    pub target_value: AmountOrScalar,
    /// Absolute residual tolerance in the exact type and units of the target.
    pub target_tolerance: AmountOrScalar,
    /// Finite positive root tolerance in the driver's units.
    pub driver_tolerance: f64,
    /// Budget for the Brent iterations following the bracket check or search.
    pub max_iterations: u32,
    /// Selected range or bounded search in the driver dimension.
    pub search: GoalSeekSearch,
    /// Market pricing day for all trial and final statement evaluations.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Inclusive publication cutoff held fixed throughout the solve.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub observed_through: Date,
    /// Return the validated trial model with the verified driver installed.
    pub update_model: bool,
}

impl GoalSeekSpec {
    /// Validate the explicit search geometry, tolerances and information date.
    ///
    /// # Errors
    /// Rejects invalid, nonfinite or inconsistent dates, target controls,
    /// empty/duplicate horizon periods, blank curve IDs, and invalid search domains.
    pub fn validate(&self) -> Result<()> {
        if self.observed_through > self.as_of {
            return Err(Error::invalid_input(
                "Goal seek observation cutoff follows its pricing date",
            ));
        }
        check_target(self.target_value, self.target_tolerance)?;
        if let GoalSeekDriver::CurveParallelBp { curve_id, .. } = &self.driver
            && curve_id.trim().is_empty()
        {
            return Err(Error::invalid_input(
                "Goal seek CurveParallelBp driver requires a non-empty curve_id",
            ));
        }
        if let GoalSeekTarget::HorizonExtreme { periods, .. } = &self.target {
            if periods.is_empty() {
                return Err(Error::invalid_input(
                    "Goal seek HorizonExtreme target requires at least one period",
                ));
            }
            let mut seen = HashSet::with_capacity(periods.len());
            for &p in periods {
                if !seen.insert(p) {
                    return Err(Error::invalid_input(format!(
                        "Goal seek HorizonExtreme target lists period {p} more than once"
                    )));
                }
            }
        }
        BrentSolver::new(self.driver_tolerance, self.max_iterations as usize)?;
        self.search.validate()
    }
}

/// Verified typed result and statement provenance from a goal-seek run.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoalSeekResult {
    /// Exact reported driver in its native units (node units for `Cell` and
    /// `Absolute`/`Additive` paths; scalar percentage for `MultiplicativePct`;
    /// scalar basis points for `CurveParallelBp`).
    pub solved_value: AmountOrScalar,
    /// Requested amount or scalar in target units.
    pub target_value: AmountOrScalar,
    /// Target observed in a fresh run at the returned driver.
    pub achieved_value: AmountOrScalar,
    /// Achieved target less requested target, in target units.
    pub residual: AmountOrScalar,
    /// Elected absolute tolerance in target units.
    pub target_tolerance: AmountOrScalar,
    /// Root tolerance in driver units.
    pub driver_tolerance: f64,
    /// Total statement evaluations, including original admission and fresh verification.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub evaluations: usize,
    /// Provenance for the input statement run.
    pub original_run: RunProvenance,
    /// Provenance for the fresh run at the reported typed driver.
    pub solved_run: RunProvenance,
    /// Fingerprint of the market snapshot at the verified solution.
    pub market_hash: String,
    /// Verified runnable copy when requested.
    pub model: Option<FinancialModelSpec>,
}

impl GoalSeekResult {
    /// Load a canonical result and admit its optional solved model.
    ///
    /// # Arguments
    /// * `json` - A serialized result with typed residual, target and original and solved run identities.
    ///
    /// # Errors
    /// Rejects malformed data or inadmissible model contents.
    pub fn from_json(json: &str) -> Result<Self> {
        let mut result: Self = serde_json::from_str(json)
            .map_err(|err| Error::invalid_input(format!("Invalid GoalSeekResult JSON: {err}")))?;
        if let Some(model) = result.model.as_mut() {
            model.validate_semantics()?;
        }
        Ok(result)
    }
}

fn read_cell(
    run: &StatementResult,
    node: &str,
    period: PeriodId,
    assumption: bool,
) -> Result<AmountOrScalar> {
    let cell = run
        .get_cell(node, &period)
        .ok_or_else(|| Error::eval(format!("Goal seek cannot read '{node}' at {period}")))?;
    if assumption && cell.source != Some(CellSource::Value) {
        return Err(Error::eval(format!(
            "Goal seek driver '{node}' at {period} must be a visible selected assumption"
        )));
    }
    cell.value.ok_or_else(|| {
        Error::eval(format!(
            "Goal seek cell '{node}' at {period} is {:?}: {:?}",
            cell.status, cell.reason
        ))
    })
}

fn read_target(run: &StatementResult, target: &GoalSeekTarget) -> Result<AmountOrScalar> {
    match target {
        GoalSeekTarget::Cell { node, period } => read_cell(run, node, *period, false),
        GoalSeekTarget::HorizonExtreme {
            node,
            periods,
            extreme,
        } => {
            let mut best: Option<AmountOrScalar> = None;
            for &period in periods {
                let value = read_cell(run, node, period, false)?;
                best = match best {
                    None => Some(value),
                    Some(current) => {
                        if current.currency() != value.currency() {
                            return Err(Error::eval(format!(
                                "Goal seek horizon target '{node}' changed units at {period}"
                            )));
                        }
                        let take = match extreme {
                            ExtremeKind::Min => value.value() < current.value(),
                            ExtremeKind::Max => value.value() > current.value(),
                        };
                        Some(if take { value } else { current })
                    }
                };
            }
            best.ok_or_else(|| Error::invalid_input("Goal seek horizon target has no periods"))
        }
    }
}

pub(crate) fn checked_difference(
    actual: AmountOrScalar,
    target: AmountOrScalar,
) -> finstack_quant_core::Result<AmountOrScalar> {
    match (actual, target) {
        (AmountOrScalar::Amount(actual), AmountOrScalar::Amount(target)) => {
            actual.checked_sub(target).map(AmountOrScalar::Amount)
        }
        (AmountOrScalar::Scalar(actual), AmountOrScalar::Scalar(target))
            if (actual - target).is_finite() =>
        {
            Ok(AmountOrScalar::Scalar(actual - target))
        }
        _ => Err(finstack_quant_core::Error::Validation(
            "Goal seek target type, currency or numeric domain changed".into(),
        )),
    }
}

pub(crate) fn accepts(residual: AmountOrScalar, tolerance: AmountOrScalar) -> bool {
    match (residual, tolerance) {
        (AmountOrScalar::Amount(residual), AmountOrScalar::Amount(tolerance)) => {
            residual.currency() == tolerance.currency()
                && residual.amount_decimal().abs() <= tolerance.amount_decimal()
        }
        (AmountOrScalar::Scalar(residual), AmountOrScalar::Scalar(tolerance)) => {
            tolerance.is_finite() && residual.abs() <= tolerance
        }
        _ => false,
    }
}

/// Solve for the driver value (forecast cell, forecast path shock, or parallel
/// interest-rate curve shift) that drives a cell or horizon-extreme target to
/// `spec.target_value`, then verify the root in a fresh run.
///
/// # Arguments
///
/// * `model` - Statement model with a source snapshot and the targeted periods.
/// * `spec` - Dated driver, target, absolute acceptance tolerances, and
///   bounded search policy.
/// * `market` - Held capital-structure market data (or an empty market for
///   unlinked models). Bumped per trial when `spec.driver` is
///   [`GoalSeekDriver::CurveParallelBp`].
///
/// # Errors
///
/// Rejects unavailable or masked assumptions, unit or currency mismatches,
/// invalid search domains, failed trials, market bump errors, and verified
/// residuals outside the elected target tolerance.
pub fn goal_seek(
    model: &FinancialModelSpec,
    spec: &GoalSeekSpec,
    market: &MarketContext,
) -> Result<GoalSeekResult> {
    spec.validate()?;

    // Validate period addresses against the model plan.
    let driver_period_idx = match &spec.driver {
        GoalSeekDriver::Cell { period, .. } => {
            let idx = model
                .periods
                .iter()
                .position(|p| p.get_id() == *period && !p.is_actual())
                .ok_or_else(|| {
                    Error::invalid_input("Goal seek driver must be in an existing forecast period")
                })?;
            Some(idx)
        }
        GoalSeekDriver::ForecastPath { node, .. } => {
            if !model.nodes.contains_key(node.as_str()) {
                return Err(Error::invalid_input(format!(
                    "Goal seek driver node '{node}' is not in the model"
                )));
            }
            if !model.periods.iter().any(|p| !p.is_actual()) {
                return Err(Error::invalid_input(
                    "Goal seek ForecastPath driver requires at least one forecast period",
                ));
            }
            None
        }
        GoalSeekDriver::CurveParallelBp { .. } => None,
    };

    match &spec.target {
        GoalSeekTarget::Cell { period, .. } => {
            let target_idx = model
                .periods
                .iter()
                .position(|p| p.get_id() == *period)
                .ok_or_else(|| Error::invalid_input("Goal seek target period is absent"))?;
            if let Some(driver_idx) = driver_period_idx
                && target_idx < driver_idx
            {
                return Err(Error::invalid_input(
                    "Goal seek target must be in the same or a later period than the editable assumption",
                ));
            }
        }
        GoalSeekTarget::HorizonExtreme { periods, .. } => {
            let mut max_target_idx = 0usize;
            for &period in periods {
                let idx = model
                    .periods
                    .iter()
                    .position(|p| p.get_id() == period)
                    .ok_or_else(|| {
                        Error::invalid_input(format!(
                            "Goal seek horizon period {period} is absent from the model"
                        ))
                    })?;
                max_target_idx = max_target_idx.max(idx);
            }
            if let Some(driver_idx) = driver_period_idx
                && max_target_idx < driver_idx
            {
                return Err(Error::invalid_input(
                    "Goal seek horizon must include at least one period on or after the driver period",
                ));
            }
        }
    }

    let mut evaluator = Evaluator::new();
    let prepared = evaluator.prepare(model)?;
    let initial = evaluator.evaluate_prepared_at(
        model,
        &prepared,
        market,
        spec.as_of,
        spec.observed_through,
    )?;
    let original_run = initial
        .provenance
        .clone()
        .ok_or_else(|| Error::eval("Missing original goal-seek run provenance"))?;
    let initial_market_hash = original_run
        .market_content_hash
        .clone()
        .ok_or_else(|| Error::eval("Goal seek requires a coherent captured market snapshot"))?;

    // Check initial driver/target compatibility before entering Brent.
    let driver_currency = match &spec.driver {
        GoalSeekDriver::Cell { node, period } => {
            read_cell(&initial, node, *period, true)?.currency()
        }
        GoalSeekDriver::ForecastPath { node, mode } => match mode {
            PathShockMode::Absolute | PathShockMode::Additive => {
                match model
                    .nodes
                    .get(node.as_str())
                    .and_then(|n| n.value_type)
                    .or_else(|| initial.node_value_types.get(node.as_str()).copied())
                {
                    Some(NodeValueType::Monetary { currency }) => Some(currency),
                    _ => None,
                }
            }
            PathShockMode::MultiplicativePct => None,
        },
        GoalSeekDriver::CurveParallelBp { .. } => None,
    };
    checked_difference(read_target(&initial, &spec.target)?, spec.target_value)?;

    let mut working = model.clone();
    let mut path_prepared: Option<finstack_quant_statements::evaluator::PreparedEvaluation> = None;
    let mut evaluations = 1usize;

    let mut trial = |candidate: f64| -> Result<(AmountOrScalar, AmountOrScalar, StatementResult)> {
        let driver_typed = if let Some(currency) = driver_currency {
            AmountOrScalar::amount(candidate, currency)?
        } else {
            AmountOrScalar::Scalar(candidate)
        };

        let result = match &spec.driver {
            GoalSeekDriver::Cell { node, period } => {
                let slot = working
                    .nodes
                    .get_mut(node.as_str())
                    .and_then(|n| n.values.as_mut())
                    .and_then(|values| values.get_mut(period))
                    .ok_or_else(|| Error::eval("Admitted goal-seek assumption slot disappeared"))?;
                *slot = driver_typed;
                evaluations += 1;
                let res = evaluator.evaluate_prepared_at(
                    &working,
                    &prepared,
                    market,
                    spec.as_of,
                    spec.observed_through,
                )?;
                if res
                    .provenance
                    .as_ref()
                    .and_then(|run| run.market_content_hash.as_ref())
                    != Some(&initial_market_hash)
                {
                    return Err(Error::eval(
                        "Goal seek trial used a different or unavailable market snapshot",
                    ));
                }
                if read_cell(&res, node, *period, true)? != driver_typed {
                    return Err(Error::eval(
                        "Goal seek evaluation did not select the supplied typed driver",
                    ));
                }
                res
            }
            GoalSeekDriver::ForecastPath { node, mode } => {
                working = model.clone();
                apply_forecast_path_shock(&mut working, &initial, node, *mode, candidate)?;
                let plan = match &path_prepared {
                    Some(plan) => plan,
                    None => path_prepared.insert(evaluator.prepare(&working)?),
                };
                evaluations += 1;
                let res = evaluator.evaluate_prepared_at(
                    &working,
                    plan,
                    market,
                    spec.as_of,
                    spec.observed_through,
                )?;
                if res
                    .provenance
                    .as_ref()
                    .and_then(|run| run.market_content_hash.as_ref())
                    != Some(&initial_market_hash)
                {
                    return Err(Error::eval(
                        "Goal seek trial used a different or unavailable market snapshot",
                    ));
                }
                res
            }
            GoalSeekDriver::CurveParallelBp {
                curve_id,
                curve_kind,
            } => {
                let bump = rate_shock_to_bump(curve_id, *curve_kind, candidate);
                let bumped_market = market
                    .bump([bump])
                    .map_err(|err| Error::eval(format!("Goal seek market bump failed: {err}")))?;
                evaluations += 1;
                evaluator.evaluate_prepared_at(
                    model,
                    &prepared,
                    &bumped_market,
                    spec.as_of,
                    spec.observed_through,
                )?
            }
        };

        let achieved = read_target(&result, &spec.target)?;
        Ok((driver_typed, achieved, result))
    };

    let mut objective = |candidate| -> finstack_quant_core::Result<f64> {
        let (_, achieved, _) = trial(candidate).map_err(|err| {
            finstack_quant_core::Error::Validation(format!(
                "Goal seek trial at driver {candidate} failed: {err}"
            ))
        })?;
        Ok(checked_difference(achieved, spec.target_value)?.value())
    };
    let solver = BrentSolver::new(spec.driver_tolerance, spec.max_iterations as usize)?;
    let solution = spec.search.solve(&solver, &mut objective)?;
    let (driver, achieved, verified) = trial(solution)?;
    let residual = checked_difference(achieved, spec.target_value)?;
    if !accepts(residual, spec.target_tolerance) {
        return Err(Error::eval(format!(
            "Goal-seek verified target miss at {solution}: residual {} exceeds absolute tolerance {}",
            residual.value(),
            spec.target_tolerance.value()
        )));
    }
    let solved_run = verified
        .provenance
        .ok_or_else(|| Error::eval("Missing solved goal-seek run provenance"))?;
    let market_hash = solved_run
        .market_content_hash
        .clone()
        .unwrap_or(initial_market_hash);
    Ok(GoalSeekResult {
        solved_value: driver,
        target_value: spec.target_value,
        achieved_value: achieved,
        residual,
        target_tolerance: spec.target_tolerance,
        driver_tolerance: spec.driver_tolerance,
        evaluations,
        original_run,
        solved_run,
        market_hash,
        model: spec.update_model.then_some(working),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::types::FinancialStatementInstrument;
    use time::macros::date;

    #[test]
    fn checked_goal_seek_verifies_a_typed_forecast_cell_without_mutating_input() {
        let first = PeriodId::quarter(2025, 1).unwrap();
        let last = PeriodId::quarter(2025, 2).unwrap();
        let mut builder = ModelBuilder::new("held-forecast");
        builder.periods("2025Q1..Q2", None).unwrap();
        builder.source_snapshot("forecast-2024-12-31");
        builder.value_scalar("driver", &[(first, 6.0), (last, 7.0)]);
        builder.compute("target", "driver * 3.0").unwrap();
        let model = builder.build().unwrap();
        let original_hash = model.content_hash().unwrap();
        let spec = GoalSeekSpec {
            driver: GoalSeekDriver::Cell {
                node: "driver".into(),
                period: last,
            },
            target: GoalSeekTarget::Cell {
                node: "target".into(),
                period: last,
            },
            target_value: AmountOrScalar::Scalar(27.0),
            target_tolerance: AmountOrScalar::Scalar(1e-9),
            driver_tolerance: 1e-12,
            max_iterations: 64,
            search: GoalSeekSearch::Bracket {
                lower: 0.0,
                upper: 12.0,
            },
            as_of: date!(2024 - 12 - 31),
            observed_through: date!(2024 - 12 - 31),
            update_model: true,
        };
        let result = goal_seek(&model, &spec, &MarketContext::new()).unwrap();
        assert!((result.solved_value.value() - 9.0).abs() < 1e-12);
        assert!(result.residual.value().abs() <= spec.target_tolerance.value());
        assert_eq!(result.original_run.model_content_hash, original_hash);
        assert_ne!(result.solved_run.model_content_hash, original_hash);
        assert_eq!(model.content_hash().unwrap(), original_hash);
        assert_eq!(
            result.model.unwrap().content_hash().unwrap(),
            result.solved_run.model_content_hash
        );
    }

    #[test]
    fn forecast_path_ebitda_haircut_solves_horizon_minimum_cash_breakeven() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let q3 = PeriodId::quarter(2025, 3).unwrap();
        let q4 = PeriodId::quarter(2025, 4).unwrap();

        // Quarterly model: Q1 actual (EBITDA=100), Q2-Q4 forecast (baseline EBITDA = 100 each).
        // Fixed debt service = 80/quarter; opening cash = 30.
        // Under uniform EBITDA haircut h% (in [-100, 0]):
        //   EBITDA_q = 100 * (1 + h/100) for Q2..Q4
        //   Quarterly FCF = EBITDA_q - 80
        //   Cumulative cash at Q4 (minimum over Q2..Q4 when FCF < 0):
        //     30 + 3 * (100 * (1 + h/100) - 80) = 0  =>  100*(1+h/100) = 70  =>  h = -30%.
        let mut builder = ModelBuilder::new("liquidity-breakeven");
        builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        builder.source_snapshot("credit-forecast-2025-03-31");
        builder.value_scalar(
            "revenue",
            &[(q1, 400.0), (q2, 400.0), (q3, 400.0), (q4, 400.0)],
        );
        builder
            .availability_dates("revenue", &[(q1, date!(2025 - 03 - 31))])
            .unwrap();
        builder.compute("ebitda", "revenue * 0.25").unwrap();
        builder.compute("cash_flow", "ebitda - 80.0").unwrap();
        builder
            .compute(
                "ending_cash",
                "coalesce(lag(ending_cash, 1), 30.0) + cash_flow",
            )
            .unwrap();
        let model = builder.build().unwrap();

        // Note: Q1 actual has cash_flow = 20 -> Q1 ending_cash = 50.
        // Wait: Q2..Q4 starts from Q1 ending_cash = 50!
        // So 50 + 3 * (100*(1+h/100) - 80) = 0 => 300*(1+h/100) = 190 => 1+h/100 = 19/30 => h = -36.666667%.
        let expected_h = -36.666666666666664;
        let spec = GoalSeekSpec {
            driver: GoalSeekDriver::ForecastPath {
                node: "ebitda".into(),
                mode: PathShockMode::MultiplicativePct,
            },
            target: GoalSeekTarget::HorizonExtreme {
                node: "ending_cash".into(),
                periods: vec![q2, q3, q4],
                extreme: ExtremeKind::Min,
            },
            target_value: AmountOrScalar::Scalar(0.0),
            target_tolerance: AmountOrScalar::Scalar(1e-6),
            driver_tolerance: 1e-9,
            max_iterations: 64,
            search: GoalSeekSearch::Bracket {
                lower: -80.0,
                upper: 0.0,
            },
            as_of: date!(2025 - 03 - 31),
            observed_through: date!(2025 - 03 - 31),
            update_model: false,
        };
        let solved = goal_seek(&model, &spec, &MarketContext::new()).unwrap();
        assert!(
            (solved.solved_value.value() - expected_h).abs() < 1e-6,
            "expected {expected_h}, got {}",
            solved.solved_value.value()
        );
        assert!(solved.achieved_value.value().abs() <= 1e-6);
    }

    #[test]
    fn curve_parallel_bp_driver_solves_horizon_min_dscr_breakeven() {
        use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};

        let base_date = date!(2024 - 12 - 15);
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let q3 = PeriodId::quarter(2025, 3).unwrap();
        let q4 = PeriodId::quarter(2025, 4).unwrap();

        let coupon = CashflowSpec::floating(
            "USD-SOFR-3M",
            300.0,
            Tenor::quarterly(),
            DayCount::Act360,
            Some(0),
        )
        .expect("floating coupon resetting at the accrual start");
        let flt_bond = Bond::builder()
            .id(InstrumentId::new("FLT-FRN"))
            .notional(Money::new(10_000_000.0, Currency::USD).expect("notional"))
            .issue_date(base_date)
            .maturity(date!(2027 - 12 - 15))
            .cashflow_spec(coupon)
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect("floating rate note");

        let ois = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (5.0, 0.8187307530779818)])
            .build()
            .unwrap();
        let sofr = ForwardCurve::flat("USD-SOFR-3M", base_date, 0.04, DayCount::Act360).unwrap();
        let market = MarketContext::new()
            .insert(ois)
            .unwrap()
            .insert(sofr)
            .unwrap();

        let mut builder = ModelBuilder::new("rate-breakeven");
        builder.periods("2025Q1..Q4", None).unwrap();
        builder.source_snapshot("rate-breakeven-2024-12-15");
        builder.value_money(
            "ebitda",
            &[
                (q1, Money::new(300_000.0, Currency::USD).unwrap()),
                (q2, Money::new(300_000.0, Currency::USD).unwrap()),
                (q3, Money::new(300_000.0, Currency::USD).unwrap()),
                (q4, Money::new(300_000.0, Currency::USD).unwrap()),
            ],
        );
        builder.add_debt("FLT-FRN", FinancialStatementInstrument::Bond(flt_bond));
        builder
            .compute("dscr", "ratio(ebitda, cs.interest_expense_cash.FLT-FRN)")
            .unwrap();
        let model = builder.build().unwrap();

        let spec = GoalSeekSpec {
            driver: GoalSeekDriver::CurveParallelBp {
                curve_id: "USD-SOFR-3M".into(),
                curve_kind: RateShockCurveKind::Forward,
            },
            target: GoalSeekTarget::HorizonExtreme {
                node: "dscr".into(),
                periods: vec![q1, q2, q3, q4],
                extreme: ExtremeKind::Min,
            },
            target_value: AmountOrScalar::Scalar(1.0),
            target_tolerance: AmountOrScalar::Scalar(1e-4),
            driver_tolerance: 1e-4,
            max_iterations: 64,
            search: GoalSeekSearch::Bracket {
                lower: 0.0,
                upper: 1000.0,
            },
            as_of: base_date,
            observed_through: base_date,
            update_model: false,
        };
        let solved = goal_seek(&model, &spec, &market).unwrap();
        // Decimal worksheet, USD 10m. Q2 has 92 ACT/360 coupon days
        // and a 93-day SOFR deposit (March 19 to June 20 after the
        // Juneteenth roll), making it the binding quarter. At 300k
        // interest, deduct the 300bp margin from the annualized coupon
        // and convert this simple rate over the 93-day index window.
        // Required continuous rate 8.6419427759%, base 4%. A 1e-4
        // tolerance on coverage corresponds to at most 0.12bp here.
        let shock = solved.solved_value.value();
        assert!((shock - 464.1942775902904).abs() < 0.12, "{shock} bp");
        assert!((solved.achieved_value.value() - 1.0).abs() <= 1e-4);
    }
}
