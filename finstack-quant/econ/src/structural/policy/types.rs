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
    /// Unique stationary policy.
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
    /// Real part, absent at infinity.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicySpec {
    /// Validated model declarations and equilibrium controls.
    pub model: ModelSpec,
    /// Graph construction method. Defaults to Klein.
    #[serde(default)]
    pub method: PolicyMethod,
    /// Positive half-width below one for flagging near-unit roots. Default 1e-8.
    /// The flag does not move the stability cutoff.
    #[serde(default = "boundary")]
    pub boundary: f64,
    /// Maximum normalized equation and Schur residual in (0,1e-4]. Default 1e-9.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Drop unused lag coordinates before solving. Defaults to true.
    #[serde(default = "reduce")]
    pub reduce: bool,
    /// Permutation of the variables with nonzero lag columns. Defaults to model order.
    pub state_order: Option<Vec<String>>,
}
impl PolicySpec {
    /// Request a reduced Klein solution with default numerical tolerances.
    ///
    /// # Arguments
    ///
    /// * `model` - Owned model with dated equations, declared variables, white
    ///   innovations and a steady-state specification. Order is preserved.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyFit {
    /// Variable axis for levels, transition rows and columns, and impact rows.
    pub variables: Vec<String>,
    /// Innovation axis for impact columns, in declaration order.
    pub shocks: Vec<String>,
    /// Steady-state levels in model units.
    pub levels: Vec<f64>,
    /// Unique n by n transition on deviations, row-major, including zero lag columns.
    pub transition: Option<Vec<f64>>,
    /// Unique n by k impact on the declared innovations, row-major.
    pub impact: Option<Vec<f64>>,
    /// n by n propagation of anticipated future deviations, row-major.
    pub anticipation: Option<Vec<f64>>,
    /// Chosen graph construction.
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
    /// Maximum normalized backward error of the generalized Schur pair.
    pub schur_residual: Option<f64>,
    /// Real orthogonal projector onto admissible right coordinates, row-major.
    /// Axes are the lifted lags followed by current variables. Unreduced
    /// systems append unused lags after the requested states.
    pub stable_projector: Option<Vec<f64>>,
    /// Maximum normalized transition and innovation equation discrepancy.
    pub residual: Option<f64>,
}
