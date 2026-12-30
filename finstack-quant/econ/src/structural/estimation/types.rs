use crate::{DrawSummary, LinearStateFit, ModelSpec, SamplingSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dated loading in one measurement equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObservationTerm {
    /// Exact endogenous variable label.
    pub variable: String,
    /// Lag if negative, current at zero, conditional forecast horizon if positive.
    pub shift: i32,
    /// Multiplier converting levels to measurement units.
    pub weight: f64,
}

/// Affine measurement with independent white Gaussian error.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelObservation {
    /// Unique label matching this data column.
    pub name: String,
    /// Weighted sum of dated levels, or deviations if demeaned.
    pub terms: Vec<ObservationTerm>,
    /// Known constant in measurement units. Defaults to zero.
    #[serde(default)]
    pub offset: f64,
    /// Known linear increment per model period from date zero. Defaults to zero.
    #[serde(default)]
    pub trend: f64,
    /// Standard deviation of independent measurement noise. Zero means exact.
    #[serde(default)]
    pub error_sd: f64,
    /// Remove observed sample mean after offsets and trends and use model deviations.
    /// Likelihood then refers to the prefiltered series. Defaults to false.
    #[serde(default)]
    pub demean: bool,
}

/// Scale of a declared white innovation before application of the policy impact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InnovationScale {
    /// Exact model shock label.
    pub shock: String,
    /// Positive standard deviation in the innovation's equation units.
    pub sd: f64,
}

/// Proper prior in natural parameter units conditional on the model bounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StructuralPrior {
    /// Uniform between two required finite bounds.
    Uniform,
    /// Normal distribution truncated to any declared open bounds.
    Normal {
        /// Untruncated location.
        mean: f64,
        /// Positive untruncated standard deviation.
        sd: f64,
    },
}

/// Structural coefficient selected for inference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EstimatedParameter {
    /// Exact model parameter name. The supplied value initializes estimation.
    pub name: String,
    /// Independent density. Mandatory for posterior estimation and sampling.
    pub prior: Option<StructuralPrior>,
}

/// Point at which to report likelihood, identification and smoothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EstimationMethod {
    /// Use supplied parameter values.
    #[default]
    Evaluate,
    /// Maximize the likelihood using the model bounds.
    MaximumLikelihood,
    /// Maximize posterior density with respect to natural parameter units.
    PosteriorMode,
}

/// Transition kernel on unconstrained coordinates with identity mass matrix.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelKernel {
    /// Symmetric isotropic Gaussian proposal.
    RandomWalk,
    /// Metropolis-corrected Hamiltonian dynamics.
    Hmc {
        /// Positive leapfrog step count per transition, at most 1024.
        steps: usize,
    },
    /// Slice-based no-U-turn sampler.
    Nuts {
        /// Positive cap on binary tree depth, at most 10.
        max_depth: usize,
    },
}

/// Posterior simulation and evidence controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSampler {
    /// Equal length chains with independent PCG64 stream selectors.
    pub sampling: SamplingSpec,
    /// Proposal family.
    pub kernel: ModelKernel,
    /// Positive proposal standard deviation or leapfrog step size.
    pub step_size: f64,
}

/// Observed sample, structural equations and inference controls.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EstimationSpec {
    /// Fixed and initial parameters with strict optional bounds. The bijection
    /// is identity, log distance to one bound, or logit between two bounds.
    pub model: ModelSpec,
    /// Unique labels in data-column order.
    pub observables: Vec<ModelObservation>,
    /// Consecutive dates × observables in measurement units. Null marks a missing cell.
    pub data: Vec<Vec<Option<f64>>>,
    /// Free parameters in output order. May be empty for a fixed evaluation.
    #[serde(default)]
    pub parameters: Vec<EstimatedParameter>,
    /// Supply one positive scale per shock, or omit all for unit innovations.
    #[serde(default)]
    pub shock_scales: Vec<InnovationScale>,
    /// Point estimator. Default evaluates the supplied calibration.
    #[serde(default)]
    pub method: EstimationMethod,
    /// Optional MCMC and predictive diagnostics at the selected starting point.
    pub sampler: Option<ModelSampler>,
    /// Optional adaptive tempered SMC with a continuous parameter prior.
    pub tempering: Option<ModelTempering>,
}

/// Local derivatives per natural unit of a free parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicySensitivity {
    /// Derivative of the equilibrium level vector.
    pub levels: Vec<f64>,
    /// Row-major derivative of the transition on deviations.
    pub transition: Vec<f64>,
    /// Row-major derivative of the impact of standardized shocks.
    pub impact: Vec<f64>,
}

/// Monte Carlo diagnostics at retained parameter values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelPosterior {
    /// Means, variances, R-hat, batch ESS and standard errors in natural units.
    pub summary: DrawSummary,
    /// Retained natural values in chain-major order if requested.
    pub draws: Option<Vec<Vec<f64>>>,
    /// Fraction of transitions changing state in each chain, including warm-up.
    pub move_rate: Vec<f64>,
    /// Trajectories with invalid dynamics or energy loss above 1000 by chain.
    pub divergences: Vec<usize>,
    /// Fraction of prior proposals yielding usable stationary likelihoods.
    pub prior_feasible: f64,
    /// Prior importance effective sample size divided by draw count.
    pub prior_overlap: f64,
    /// Conditional predictive probability that the replicated whitened innovation sum of
    /// squares exceeds the observed one, conditional on feasible prior draws.
    pub prior_predictive: Option<f64>,
    /// Same discrepancy probability averaged over posterior draws.
    pub posterior_predictive: f64,
    /// Bridge log marginal density with the normalized prior as reference.
    pub bridge: Option<f64>,
    /// Geweke log marginal density with a truncated Gaussian reference in
    /// unconstrained coordinates. Absent if the reference is unresolved.
    pub geweke: Option<f64>,
    /// Flags low overlap, chain failures and untrustworthy evidence.
    pub warnings: Vec<String>,
}

/// Stationary likelihood and historical reconstruction evaluated at one point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EstimationFit {
    /// Structural variable axis.
    pub variables: Vec<String>,
    /// Standardized shock axis.
    pub shocks: Vec<String>,
    /// Measurement axis.
    pub observables: Vec<String>,
    /// Free coefficient axis.
    pub parameters: Vec<String>,
    /// Selected natural parameter values.
    pub values: Vec<f64>,
    /// Accepted quasi-Newton updates.
    pub iterations: usize,
    /// Log density of observed, prefiltered cells only.
    pub log_likelihood: f64,
    /// Sum of supplied independent log priors at the estimate.
    pub log_prior: f64,
    /// Log absolute Jacobian from unconstrained to natural coordinates.
    pub log_jacobian: f64,
    /// Log marginal density by Laplace approximation at an interior posterior mode.
    pub laplace: Option<f64>,
    /// Likelihood derivative in natural coordinates.
    pub score: Vec<f64>,
    /// Negative Hessian of the selected objective in natural units, row-major.
    pub curvature: Vec<f64>,
    /// Numerical rank of the stationary measurement moment Jacobian.
    pub identification_rank: usize,
    /// Singular values of the column-normalized moment Jacobian.
    pub singular_values: Vec<f64>,
    /// Structural policy derivatives in parameter order.
    pub sensitivity: Vec<PolicySensitivity>,
    /// Date-major standardized marginal prediction errors, missing for masked cells.
    pub innovations: Vec<Option<f64>>,
    /// Sum of squared jointly whitened prediction errors.
    pub innovation_ss: f64,
    /// Demeaning constants in observation order, zero where disabled.
    pub centers: Vec<f64>,
    /// Gaussian paths on lagged policy inputs before the oldest measurement
    /// lag, in variable order, then standardized shocks from oldest to current.
    /// Data exclude known trends.
    pub filter: LinearStateFit,
    /// Date-major conditional means of structural levels.
    pub smoothed_levels: Vec<f64>,
    /// Date-major conditional means of standardized innovations.
    pub smoothed_shocks: Vec<f64>,
    /// Date-major deviations attributable to conditions preceding date zero.
    pub initial_effect: Vec<f64>,
    /// Date × variable × shock contributions in level units, excluding initial effects.
    pub contributions: Vec<f64>,
    /// Optional simulation report.
    pub posterior: Option<ModelPosterior>,
    /// Optional tempered posterior population and log marginal density.
    pub tempered: Option<TemperedEstimate>,
}

/// Adaptive likelihood tempering from the continuous structural prior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelTempering {
    /// Number of independent prior proposals, at least two.
    pub particles: usize,
    /// Stop with an error if this many positive-temperature stages cannot reach one.
    pub max_stages: usize,
    /// Target effective fraction in (0,1) before systematic resampling.
    pub ess_fraction: f64,
    /// Positive isotropic proposal standard deviation in unconstrained units.
    pub step_size: f64,
    /// Reproducible PCG64 stream seed.
    pub seed: u32,
    /// Include every equally weighted natural parameter draw at the endpoint.
    pub retain: bool,
}

/// Structural posterior population at unit likelihood power.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemperedEstimate {
    /// Fraction of prior proposals with a usable stationary likelihood.
    pub prior_feasible: f64,
    /// Positive likelihood powers ending at one.
    pub temperatures: Vec<f64>,
    /// Effective particle counts before each resampling.
    pub ess: Vec<f64>,
    /// Fraction of accepted random-walk moves following each resampling.
    pub move_rate: Vec<f64>,
    /// Accumulated log marginal density, including infeasible prior mass.
    pub log_evidence: f64,
    /// Natural posterior means in parameter order.
    pub mean: Vec<f64>,
    /// Final natural parameter vectors in particle order if requested.
    pub draws: Option<Vec<Vec<f64>>>,
    /// Low overlap, poor mixing or disagreements with other evidence measures.
    pub warnings: Vec<String>,
}
