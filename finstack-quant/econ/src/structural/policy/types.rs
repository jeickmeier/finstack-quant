//! Method choice, generalized roots and equilibrium diagnostics for
//! [`crate::solve_policy()`]. Existence, uniqueness and stationarity are separate
//! checks. A marginal graph may be unique.

use crate::ModelSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Solution method for the first-order rational expectations system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMethod {
    /// Infer the policy from the stable right deflating subspace.
    #[default]
    Klein,
    /// Impose the unstable left-coordinate restrictions on forecast errors.
    Sims,
    /// Suppress unstable coordinates by solving for the jump variables.
    BlanchardKahn,
}

/// Classification of the bounded equilibrium conditional on arbitrary lagged states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolicyStatus {
    /// The lag and innovation responses are unique and the policy is stationary.
    Unique,
    /// A unique graph exists but contains a unit root.
    Marginal,
    /// Stable degrees of freedom remain after fixing the lagged states.
    Indeterminate,
    /// The admissible subspace fails to span all initial states or innovations.
    NoSolution,
    /// No regular pencil could be identified at numerical precision.
    SingularPencil,
}

/// Generalized root of the transition pencil, listed in stable-first order.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyRoot {
    /// Real coordinate of the generalized root. All three coordinates are absent for
    /// an infinite root.
    pub real: Option<f64>,
    /// Signed imaginary part, absent at infinity.
    pub imaginary: Option<f64>,
    /// Absolute value per model period, absent at infinity.
    pub modulus: Option<f64>,
}

fn boundary() -> f64 {
    1e-8
}
fn tolerance() -> f64 {
    1e-9
}
fn reduce() -> bool {
    true
}

/// Linearization, timing and numerical controls for a policy solve.
///
/// Start with [`crate::PolicySpec::new()`] and pass the request to
/// [`crate::solve_policy()`]. Changing the lag ordering affects the internal pencil
/// and reported state indices. Output matrices retain the model's variable order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicySpec {
    /// Variables, innovations and dated equilibrium equations to linearize. The
    /// steady-state controls in the model govern the expansion point.
    pub model: ModelSpec,
    /// Method for deriving the policy graph from the generalized eigenvalue problem.
    /// Defaults to the Klein right-subspace construction.
    #[serde(default)]
    pub method: PolicyMethod,
    /// Half-width in (0, 1) around unit modulus for flagging sensitive finite roots.
    /// Default 1e-8.
    /// The flag does not move the stability cutoff.
    #[serde(default = "boundary")]
    pub boundary: f64,
    /// Maximum normalized equation and Schur residual in (0,1e-4]. Default 1e-9.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Drop unused lag coordinates from the pencil before solving. Defaults to true.
    /// The reported transition always restores all variable columns.
    #[serde(default = "reduce")]
    pub reduce: bool,
    /// Each variable with a nonzero lag derivative exactly once, in the order used for
    /// lifted state coordinates. Omit for declaration order.
    pub state_order: Option<Vec<String>>,
}
impl PolicySpec {
    /// Request a reduced Klein solution with default numerical tolerances.
    ///
    /// # Arguments
    ///
    /// * `model` - Owned [`crate::ModelSpec`] containing the declared variables, dated
    ///   equilibrium residuals, innovation names and steady-state controls. Variable
    ///   order defines the level and policy axes, and shock order defines impact
    ///   columns. Enter coefficients in the units used by the residual expressions.
    ///   Construction preserves the declarations and defers validation to the solver.
    ///
    /// # Returns
    ///
    /// A request owning the supplied model, with state reduction enabled and
    /// lagged variables in declaration order. [`crate::solve_policy()`] performs
    /// validation and computes the equilibrium classification.
    ///
    /// # Examples
    ///
    /// Choose a different graph construction before solving the published model
    /// example.
    ///
    /// ```
    /// use finstack_quant_core::schema::find_schema_artifact;
    /// use finstack_quant_econ::{PolicyMethod, PolicySpec, schema::ARTIFACTS, solve_policy};
    ///
    /// let document = find_schema_artifact(ARTIFACTS, "model_spec.schema.json")?.generate()?;
    /// let mut request = PolicySpec::new(serde_json::from_value(document["examples"][0].clone())?);
    /// request.method = PolicyMethod::Sims;
    /// let fit = solve_policy(&request)?;
    /// assert!(fit.unique);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(model: ModelSpec) -> Self {
        Self {
            model,
            method: PolicyMethod::Klein,
            boundary: boundary(),
            tolerance: tolerance(),
            reduce: true,
            state_order: None,
        }
    }
}

/// Policy of all variables in deviations from the reported steady state.
/// The transition multiplies the previous deviation and impact multiplies
/// the current innovation. Neither matrix is emitted for a nonunique graph.
///
/// A successful solve can return diagnostics alone. Both unique and marginal graphs
/// supply the policy matrices. Only a stationary graph supports unconditional second
/// moments under [`crate::dynamics()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyFit {
    /// Variable axis for levels, transition rows and columns, and impact rows.
    pub variables: Vec<String>,
    /// Innovation axis for impact columns, in declaration order.
    pub shocks: Vec<String>,
    /// Steady-state levels to add back to propagated deviations, in variable order.
    pub levels: Vec<f64>,
    /// Row-major n by n transition on lagged deviations, including unused zero
    /// columns. Absent without a unique graph.
    pub transition: Option<Vec<f64>>,
    /// Row-major n by k response to current innovations in shock order. Absent without
    /// a unique graph.
    pub impact: Option<Vec<f64>>,
    /// Row-major n by n effect of anticipated next-period deviations on current
    /// variables. Absent without a unique graph.
    pub anticipation: Option<Vec<f64>>,
    /// Requested graph construction, including on diagnostic fits.
    pub method: PolicyMethod,
    /// Zero-based model indices of lagged variables in the requested order.
    pub states: Vec<usize>,
    /// Classification of the generalized eigenvalue and rank conditions.
    pub status: PolicyStatus,
    /// Whether all lagged states and innovation directions are admissible.
    pub exists: bool,
    /// Whether the equilibrium graph is uniquely pinned down.
    pub unique: bool,
    /// Whether a unique policy has all its roots strictly inside the unit disk.
    pub stationary: bool,
    /// Dimension of the solved companion pencil, including lifted lags.
    pub reduced_order: usize,
    /// Ordered generalized roots, empty for a singular pencil.
    pub roots: Vec<PolicyRoot>,
    /// Number of finite roots strictly inside the unit disk.
    pub stable: usize,
    /// Number of finite roots strictly outside the unit disk.
    pub unstable: usize,
    /// Number of roots at infinity, distinct from zero-over-zero pairs.
    pub infinite: usize,
    /// Numerical normal-rank deficit for a singular pencil, indicating coincident zeros.
    pub coincident_zero: usize,
    /// Numerically unit-modulus roots retained for marginal solutions.
    pub unit: usize,
    /// Number of roots within the requested sensitivity band.
    pub near_boundary: usize,
    /// Numerical rank of the admissible subspace projected onto lagged states.
    pub rank: usize,
    /// Rank of the forecast-error coefficients in the explosive restrictions.
    pub expectational_rank: usize,
    /// Maximum normalized backward error of the generalized Schur pair. Absent for a
    /// singular pencil.
    pub schur_residual: Option<f64>,
    /// Real orthogonal projector onto admissible right coordinates, row-major. Absent
    /// for a singular pencil.
    /// Axes are the lifted lags followed by current variables. Unreduced
    /// systems append unused lags after the requested states.
    pub stable_projector: Option<Vec<f64>>,
    /// Maximum normalized discrepancy across transition, impact and anticipation
    /// equations. Absent without a unique graph.
    pub residual: Option<f64>,
}
