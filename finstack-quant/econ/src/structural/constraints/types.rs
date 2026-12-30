use crate::ModelSpec;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dated path equations and treatment of bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TransitionMethod {
    /// Solve the original equations with all announced innovations known.
    #[default]
    PerfectForesight,
    /// Iterate slack and binding equations in a first-order expansion at the steady state.
    OccBin,
    /// Solve the nonlinear projected mixed complementarity equations.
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
    /// Inclusive floor in levels. Omit for no floor.
    pub lower: Option<f64>,
    /// Inclusive ceiling in levels. Omit for no ceiling.
    pub upper: Option<f64>,
}

/// Finite-horizon experiment conditional on an initial lag and a terminal lead.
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
    /// Lag immediately before date zero, in model levels. Defaults to steady state.
    pub initial: Option<Vec<f64>>,
    /// Fixed lead after the last date. Omission uses the stable slack policy
    /// under OccBin and the steady state under nonlinear methods.
    pub terminal: Option<Vec<f64>>,
    /// Optional nonlinear starting levels, by date then variable. Defaults to steady state.
    pub guess: Option<Vec<Vec<f64>>>,
    /// Required consecutive slack periods ending at the last date, default one
    /// under OccBin and zero otherwise. OccBin requires at least one.
    pub return_to_slack: Option<usize>,
    /// Absolute tolerance on equation, feasibility and complementarity errors.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionFit {
    /// Solver and interpretation of residuals.
    pub method: TransitionMethod,
    /// Level columns in the model's solution order.
    pub variables: Vec<String>,
    /// Equation columns in residual order.
    pub equations: Vec<String>,
    /// Innovation columns in declaration order.
    pub shocks: Vec<String>,
    /// Dates numbered from zero.
    pub dates: Vec<usize>,
    /// Forecast origin used for each realized date.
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
