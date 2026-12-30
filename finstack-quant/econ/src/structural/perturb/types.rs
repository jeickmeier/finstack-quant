use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn unit() -> f64 {
    1.
}

/// Gaussian perturbation around a deterministic steady state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerturbationSpec {
    /// Dated equations and first-order solution settings. At least one shock is required.
    pub policy: PolicySpec,
    /// Highest total Taylor degree, either two or three.
    pub order: usize,
    /// Common nonnegative innovation standard deviation, default one.
    #[serde(default = "unit")]
    pub scale: f64,
    /// Initial first-order deviations in variable order. Omit for the steady state.
    pub initial: Option<Vec<f64>>,
    /// Additional impact innovation in standard deviations in declared shock order.
    pub impulse: Vec<f64>,
    /// Positive count of simulated dates including the impulse date.
    pub horizon: usize,
    /// Positive number of paired paths with common innovations.
    pub paths: usize,
    /// Reproducible seed for the independent PCG stream of each path.
    pub seed: u32,
    /// Optional standard draws in flat path, date, shock order replacing generated draws.
    pub innovations: Option<Vec<f64>>,
}

/// Pruned Taylor solution and matched-path responses. Coefficient columns
/// index ordinary monomials in lag deviations followed by current scaled
/// innovations, with each repeated-index factorial already divided out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerturbationFit {
    /// Variable names in output order.
    pub variables: Vec<String>,
    /// Names of innovations following the lag axes.
    pub shocks: Vec<String>,
    /// Deterministic steady state levels.
    pub levels: Vec<f64>,
    /// Highest retained total degree.
    pub order: usize,
    /// Common innovation standard deviation.
    pub scale: f64,
    /// Linear lag effect, row-major variable by variable.
    pub transition: Vec<f64>,
    /// Linear effect per unit scaled innovation, row-major variable by shock.
    pub impact: Vec<f64>,
    /// Nondecreasing zero-based pairs indexing quadratic columns.
    pub quadratic_terms: Vec<Vec<usize>>,
    /// Quadratic polynomial multipliers, variable by term.
    pub quadratic: Vec<Vec<f64>>,
    /// Nondecreasing zero-based triples indexing cubic columns. Empty at order two.
    pub cubic_terms: Vec<Vec<usize>>,
    /// Cubic polynomial multipliers by variable, with zero columns at order two.
    pub cubic: Vec<Vec<f64>>,
    /// Second-order constant correction by variable, including scale squared.
    pub risk: Vec<f64>,
    /// Third-order slope corrections including scale squared, by variable and axis.
    /// Zero at order two.
    pub risk_slope: Vec<Vec<f64>>,
    /// Stationary mean levels through the requested order. Absent for a nonstationary law.
    pub mean: Option<Vec<f64>>,
    /// Stationary covariance by variable through the requested order. Gaussian odd
    /// moments vanish, so higher corrections first enter at degree four.
    pub covariance: Option<Vec<Vec<f64>>>,
    /// First-order deviations on the first baseline path, date by variable.
    pub first: Vec<Vec<f64>>,
    /// Second-order deviations including the risk constant on the same path.
    pub second: Vec<Vec<f64>>,
    /// Third-order deviations on the same path, zero at order two.
    pub third: Vec<Vec<f64>>,
    /// Simulated levels on the first baseline path, date by variable.
    pub simulation: Vec<Vec<f64>>,
    /// Average paired response in model units, date by variable starting on impact.
    pub response: Vec<Vec<f64>>,
    /// Number of paired paths averaged.
    pub paths: usize,
    /// Maximum normalized residual across higher-order coefficient recursions.
    pub residual: f64,
}
