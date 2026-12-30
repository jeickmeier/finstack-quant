//! Coefficient and simulation conventions for [`crate::perturbation()`]. Supply
//! standardized draws and an impulse in standard deviations. The common scale converts
//! both into model innovations.

use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn unit() -> f64 {
    1.
}

/// Gaussian perturbation around a deterministic steady state.
///
/// [`crate::perturbation()`] adds the impact impulse to the shocked member of each
/// pair. Supply deviations for the initial condition and standardized innovations for
/// any explicit draws. The baseline simulation returns levels.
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
    /// Seed for per-path PCG streams. When `innovations` is supplied all draws come
    /// from that array instead.
    pub seed: u32,
    /// Optional finite standard draws in path, date, shock order.
    /// Supply `paths × horizon × shock_count` entries or omit to generate
    /// independent normals from `seed`.
    pub innovations: Option<Vec<f64>>,
}

/// Pruned Taylor solution and matched-path responses. Coefficient columns
/// index ordinary monomials in lag deviations followed by current scaled
/// innovations, with each repeated-index factorial already divided out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerturbationFit {
    /// Model variable names indexing levels, coefficient rows and response columns.
    pub variables: Vec<String>,
    /// Names of innovations following the lag axes.
    pub shocks: Vec<String>,
    /// Deterministic steady-state levels by variable, before adding any risk
    /// correction.
    pub levels: Vec<f64>,
    /// Highest retained total Taylor degree shared by the policy and pruned paths.
    pub order: usize,
    /// Common standard deviation applied to both baseline and impulse innovations.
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
    /// Stationary covariance with both axes in `variables` order, through the
    /// requested Taylor degree. Odd Gaussian moments vanish, so higher corrections
    /// first enter at degree four.
    /// Absent when the first-order law is nonstationary.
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
    /// Number of baseline and shocked pairs contributing to each response row.
    pub paths: usize,
    /// Maximum normalized residual across higher-order coefficient recursions.
    pub residual: f64,
}
