//! Timing, bounds and diagnostics for [`crate::transition_path()`]. Announcement dates
//! determine the forecasts available to decision makers. Impact dates determine which
//! row of the realized innovation history changes.

use crate::ModelSpec;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dated path equations and treatment of bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TransitionMethod {
    /// Solve the original nonlinear equations without bounds. At each decision use
    /// only shocks announced by then.
    #[default]
    PerfectForesight,
    /// Iterate slack and binding equations around a first-order expansion. Each
    /// steady-state bound must be slack by more than the residual tolerance.
    OccBin,
    /// Solve nonlinear projected equations with at least one variable–equation pair in
    /// `bounds`.
    Complementarity,
}

/// One addition to a dated innovation, in the model's declared shock units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionShock {
    /// Label on the model's innovation axis.
    pub shock: String,
    /// Zero-based impact date strictly inside the path horizon.
    pub date: usize,
    /// First date on which this addition is known, no later than impact.
    pub announced: usize,
    /// Signed increment. Additions on the same date accumulate.
    pub value: f64,
}

/// Pair an equation with a scalar variable for complementarity.
///
/// With the variable at its lower bound, the equation residual must be
/// nonnegative. At the upper bound it must be nonpositive. Interior values
/// require a zero residual. Distinct bounds use distinct equations and variables.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionBound {
    /// Variable name on the model axis.
    pub variable: String,
    /// Residual label, for example an interest-rate rule in actual-minus-shadow units.
    pub equation: String,
    /// Inclusive floor in variable levels. Omit for a ceiling alone. Supply at least
    /// one finite endpoint per pair.
    pub lower: Option<f64>,
    /// Inclusive ceiling in levels. Omit for no ceiling.
    pub upper: Option<f64>,
}

/// Finite-horizon experiment conditional on an initial lag and a terminal lead.
///
/// Use [`crate::transition_path()`] with levels in model order. An announcement before
/// impact changes earlier choices. Announcing on impact makes the innovation a
/// surprise. After the last solved date the chosen terminal condition supplies the
/// missing lead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionSpec {
    /// Checked model supplying the reference steady state and local derivatives.
    pub model: ModelSpec,
    /// Choice of first-order regime switching or nonlinear transition.
    pub method: TransitionMethod,
    /// Positive number of solved dates. Excludes the two boundary dates.
    pub horizon: usize,
    /// Innovations with explicit information dates. Omission means no shocks.
    #[serde(default)]
    pub shocks: Vec<TransitionShock>,
    /// Equation-variable pairs, empty for unconstrained perfect foresight.
    #[serde(default)]
    pub bounds: Vec<TransitionBound>,
    /// Levels one date before the first decision, one entry per model variable in
    /// declaration order. Omit to start at steady state.
    pub initial: Option<Vec<f64>>,
    /// Fixed lead levels in variable order after the final solved date. Omit to use
    /// the stable slack policy under OccBin or the steady state under nonlinear methods.
    pub terminal: Option<Vec<f64>>,
    /// One row of starting levels per date in variable order for nonlinear methods.
    /// Omit to start at steady state. OccBin rejects an explicit guess.
    pub guess: Option<Vec<Vec<f64>>>,
    /// Required consecutive slack periods ending at the last date, default one
    /// under OccBin and zero otherwise. OccBin requires at least one.
    pub return_to_slack: Option<usize>,
    /// Absolute tolerance in (0, 1) on equation, feasibility and complementarity
    /// errors. Defaults to 1e-8.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Maximum Newton updates or regime solves per information vintage, default 100.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
}

pub(super) fn tolerance() -> f64 {
    1e-8
}
pub(super) fn iterations() -> usize {
    100
}

impl Default for TransitionSpec {
    fn default() -> Self {
        Self {
            model: ModelSpec::default(),
            method: TransitionMethod::default(),
            horizon: 0,
            shocks: vec![],
            bounds: vec![],
            initial: None,
            terminal: None,
            guess: None,
            return_to_slack: None,
            tolerance: tolerance(),
            max_iterations: iterations(),
        }
    }
}

/// Realized path and decision-time expectations under successive information sets.
///
/// Compare `vintages` before joining adjacent rows. The lead in an earlier plan can
/// differ from the realized next row. A binding inequality can have a nonzero raw
/// residual even when the multiplier-adjusted equation clears.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionFit {
    /// Chosen method. OccBin reports linearized residuals, other methods use the
    /// original equations.
    pub method: TransitionMethod,
    /// Level columns in the model's solution order.
    pub variables: Vec<String>,
    /// Equation labels indexing the raw and multiplier-adjusted residual columns.
    pub equations: Vec<String>,
    /// Model innovation names indexing the columns of the realized shock history.
    pub shocks: Vec<String>,
    /// Consecutive solved dates from zero, excluding the initial lag and terminal
    /// lead.
    pub dates: Vec<usize>,
    /// Zero-based information date of the plan governing each realized row.
    pub vintages: Vec<usize>,
    /// Realized innovation values by date and shock.
    pub innovations: Vec<Vec<f64>>,
    /// Realized levels by date and variable.
    pub path: Vec<Vec<f64>>,
    /// Next-period levels anticipated at each decision, before subsequent surprises.
    pub leads: Vec<Vec<f64>>,
    /// Raw equation values at decision-time leads. OccBin uses linearized equations.
    pub residuals: Vec<Vec<f64>>,
    /// Raw residuals less lower multipliers plus upper multipliers in equation order.
    pub adjusted_residuals: Vec<Vec<f64>>,
    /// Pair labels for the multiplier and binding-date axes.
    pub bounds: Vec<TransitionBound>,
    /// Nonnegative multipliers in residual units, date by bound.
    pub lower_multipliers: Vec<Vec<f64>>,
    /// Nonnegative multipliers in residual units, date by bound.
    pub upper_multipliers: Vec<Vec<f64>>,
    /// Binding dates including weak equalities, one list per bound.
    pub active_dates: Vec<Vec<usize>>,
    /// Last anticipated lead, at the first date outside the reported path.
    pub terminal: Vec<f64>,
    /// Largest absolute departure of a terminal lead from its boundary equation.
    pub terminal_error: f64,
    /// Largest terminal departure from the reference steady state, in levels.
    pub terminal_distance: f64,
    /// Largest absolute bound violation or complementary slackness product.
    pub complementarity_error: f64,
    /// Maximum of adjusted, projected, complementarity and boundary errors.
    pub max_error: f64,
    /// Total regime solves or Newton updates across all information sets.
    pub iterations: usize,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}
pub(super) fn failure(message: &str) -> Error {
    Error::Computation(message.into())
}

pub(super) fn controls(tol: f64, limit: usize) -> Result<()> {
    if !(tol.is_finite() && tol > 0. && tol < 1. && limit > 0) {
        return Err(invalid(
            "expected tolerance in (0,1) and a positive iteration limit",
        ));
    }
    Ok(())
}

pub(super) fn limits(lower: Option<f64>, upper: Option<f64>) -> Result<()> {
    if lower.is_none() && upper.is_none()
        || lower.into_iter().chain(upper).any(|x| !x.is_finite())
        || lower.zip(upper).is_some_and(|(l, u)| l > u)
    {
        return Err(invalid(
            "expected at least one finite bound and lower <= upper",
        ));
    }
    Ok(())
}
