//! Measurement units, parameter coordinates and diagnostics for structural inference.
//!
//! Data rows advance the model clock even when fully masked. Parameters and
//! reported derivatives use natural units. Sampler step sizes live on the
//! unbounded coordinates induced by the parameter domains.

use crate::{DrawSummary, LinearStateFit, ModelSpec, SamplingSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dated loading in one measurement equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObservationTerm {
    /// Exact endogenous variable label.
    pub variable: String,
    /// Shift in model periods. Negative selects a lag, zero the current level
    /// and positive a conditional forecast, without reading future data.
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
    /// Nonempty list of weighted dated levels, or deviations if demeaned.
    pub terms: Vec<ObservationTerm>,
    /// Known constant in measurement units. Defaults to zero.
    #[serde(default)]
    pub offset: f64,
    /// Known linear increment in measurement units per period. The first row
    /// is date zero, so its trend adjustment is zero. Defaults to zero.
    #[serde(default)]
    pub trend: f64,
    /// Standard deviation of independent measurement noise. Zero means exact.
    #[serde(default)]
    pub error_sd: f64,
    /// Remove this column’s observed sample mean after offsets and trends
    /// and use model deviations. Missing cells do not enter the sample mean.
    /// Likelihood then refers to the prefiltered series. Defaults to false.
    #[serde(default)]
    pub demean: bool,
}

/// Scale of a declared white innovation before application of the policy impact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InnovationScale {
    /// Exact innovation name from the structural declaration, independent of list order.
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
        /// Finite location of the unbounded normal in natural parameter units.
        mean: f64,
        /// Positive finite standard deviation before truncation, in the same units as the mean.
        sd: f64,
    },
}

/// Structural coefficient selected for inference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EstimatedParameter {
    /// Exact model parameter name. The supplied value initializes estimation.
    pub name: String,
    /// Independent density. Required for posterior modes, MCMC and tempering.
    /// Omit for a pure likelihood evaluation or fit without prior diagnostics.
    pub prior: Option<StructuralPrior>,
}

/// Point at which to report likelihood, identification and smoothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EstimationMethod {
    /// Evaluate at declared coefficients with no optimization, retaining any requested sensitivities.
    #[default]
    Evaluate,
    /// Maximize the likelihood using the model bounds.
    MaximumLikelihood,
    /// Maximize posterior density with respect to natural parameter units.
    PosteriorMode,
}

/// Transition kernel on unconstrained coordinates with identity mass matrix.
///
/// # References
///
/// Hoffman and Gelman (2014), [The No-U-Turn Sampler: Adaptively Setting
/// Path Lengths in Hamiltonian Monte Carlo](https://www.jmlr.org/papers/v15/hoffman14a.html).
/// The slice variant chooses a trajectory length with the supplied fixed
/// step size and tree depth cap.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelKernel {
    /// Propose symmetric Gaussian increments with common scale across free coordinates.
    RandomWalk,
    /// Simulate a fixed number of leapfrog steps with a Metropolis correction.
    Hmc {
        /// Positive leapfrog step count per transition, at most 1024.
        steps: usize,
    },
    /// Grow a slice-based trajectory until a U-turn, divergence or depth limit.
    Nuts {
        /// Positive cap on binary tree depth, at most 10.
        max_depth: usize,
    },
}

/// Posterior simulation and evidence controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSampler {
    /// Equal-length chains with independent PCG64 stream selectors. Raw draw
    /// retention controls storage separately from evidence and summaries.
    pub sampling: SamplingSpec,
    /// Transition applied in each chain on the unconstrained parameter scale.
    pub kernel: ModelKernel,
    /// Positive finite Gaussian proposal standard deviation for random walks
    /// or fixed leapfrog step size for HMC and NUTS, in unconstrained coordinates.
    pub step_size: f64,
}

/// Observed sample, structural equations and inference controls.
///
/// Start with a declared system and measurements for [`crate::estimate_model()`].
/// With no free coefficients or simulation controls, the default `Evaluate`
/// computes likelihood and histories at fixed values. Selecting coefficients
/// also requests their sensitivities and local identification checks, even
/// when the method leaves those values unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EstimationSpec {
    /// Fixed and initial parameters with strict optional bounds. The bijection
    /// is identity, log distance to one bound, or logit between two bounds.
    pub model: ModelSpec,
    /// One uniquely named measurement equation per data column in the same order.
    pub observables: Vec<ModelObservation>,
    /// Nonempty rectangular dates × observables in measurement units.
    /// `None` masks a cell. A whole row may be missing, but each column
    /// needs at least one finite observation.
    pub data: Vec<Vec<Option<f64>>>,
    /// One to 32 distinct free coefficient names in output order. May be empty
    /// only for `Evaluate` without a sampler or tempering.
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
    /// Optional adaptive tempered SMC from a continuous prior, independent
    /// of the MCMC request. For finite calibrations see [`crate::tempered_smc()`].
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
///
/// Bridge and Geweke estimates both require at least 20 retained draws
/// across chains and a positive move rate in every chain. Each estimator
/// then applies its own feasibility checks. A missing estimate leaves
/// the other diagnostics available. Suppressing storage of raw draws
/// still allows evidence calculations on the retained sample.
///
/// # References
///
/// - Meng and Wong (1996), [Simulating Ratios of Normalizing Constants via a
///   Simple Identity: A Theoretical Exploration](https://www3.stat.sinica.edu.tw/statistica/j6n4/j6n43/j6n43.htm).
///   The bridge here pairs equal numbers of prior and posterior draws.
/// - Geweke (1999), [Using simulation methods for Bayesian econometric models:
///   inference, development, and communication](https://doi.org/10.1080/07474939908800428).
///   The reciprocal estimator uses separate fitting and evaluation draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelPosterior {
    /// Means, variances, R-hat, batch ESS and standard errors in natural units.
    pub summary: DrawSummary,
    /// Natural parameter vectors in chain-major order with columns in free
    /// parameter order. Omitted when sample retention is disabled.
    pub draws: Option<Vec<Vec<f64>>>,
    /// Fraction of transitions changing state in each chain, including warm-up.
    pub move_rate: Vec<f64>,
    /// Trajectories with invalid dynamics or energy loss above 1000 by chain.
    pub divergences: Vec<usize>,
    /// Fraction of prior proposals yielding usable stationary likelihoods.
    pub prior_feasible: f64,
    /// Prior importance ESS divided by proposal count, zero without feasible
    /// draws. Infeasible proposals contribute zero likelihood mass and
    /// remain in the denominator. [`crate::ParticleFit`] uses discrete overlap.
    pub prior_overlap: f64,
    /// Conditional predictive probability that the replicated whitened innovation sum of
    /// squares exceeds the observed one. Averages feasible prior draws only,
    /// and is absent if none are feasible.
    pub prior_predictive: Option<f64>,
    /// Same discrepancy probability averaged over posterior draws.
    pub posterior_predictive: f64,
    /// Bridge log marginal density with the normalized prior as reference.
    /// Requires at least one feasible prior proposal and convergence of
    /// the bridge iteration within 128 steps.
    pub bridge: Option<f64>,
    /// Geweke log marginal density with a truncated Gaussian reference in
    /// unconstrained coordinates. Withheld if any prior draw is infeasible
    /// or the held-out reciprocal estimate cannot be resolved. With `d` free
    /// coefficients, the first half must include at least `10 × (d + 1)` draws
    /// with positive definite covariance. At least five held-out draws must
    /// fall inside the fitted Gaussian’s central 50% ellipsoid.
    pub geweke: Option<f64>,
    /// Flags prior overlap below 0.05 or feasibility below 90%, a chain
    /// with no moves, divergence, R-hat above 1.1 or missing ESS or ESS below 50.
    /// Evidence warnings include missing bridge or Geweke estimates and
    /// absolute differences above one log unit from the bridge.
    pub warnings: Vec<String>,
}

/// Stationary likelihood and historical reconstruction evaluated at one point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EstimationFit {
    /// Variable names in declaration order for levels and historical effects.
    pub variables: Vec<String>,
    /// Shock names in model order for smoothed innovations and contributions.
    pub shocks: Vec<String>,
    /// Measurement labels in data-column order for innovations and centers.
    pub observables: Vec<String>,
    /// Selected coefficient names in input order, empty for a fully fixed model.
    pub parameters: Vec<String>,
    /// One natural value per free parameter at the evaluation point or fitted optimum.
    pub values: Vec<f64>,
    /// Accepted quasi-Newton updates, zero for a supplied calibration.
    pub iterations: usize,
    /// Log density of observed, prefiltered cells only.
    pub log_likelihood: f64,
    /// Sum of supplied independent log priors at the estimate.
    pub log_prior: f64,
    /// Log absolute Jacobian from unconstrained to natural coordinates.
    pub log_jacobian: f64,
    /// Log marginal density by Laplace approximation for a posterior mode.
    /// Absent for fixed evaluation and maximum likelihood.
    pub laplace: Option<f64>,
    /// One likelihood derivative per free parameter, excluding prior and Jacobian terms.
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
    /// Chain summaries and evidence diagnostics when a sampler was requested.
    pub posterior: Option<ModelPosterior>,
    /// Posterior population and log marginal density only when tempering was requested.
    pub tempered: Option<TemperedEstimate>,
}

/// Adaptive likelihood tempering from the continuous structural prior.
///
/// Two or more prior particles must yield usable likelihoods. Remaining
/// infeasible mass reduces the evidence estimate. Every positive power,
/// including one, ends in systematic resampling and a random-walk proposal
/// for each particle. The discrete-prior [`crate::tempered_smc()`] retains
/// weighted particles at the endpoint instead.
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
    /// Seed for the PCG64 stream used for prior draws, resampling and proposals.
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
    /// One row per final particle in free parameter order. Omitted when
    /// [`ModelTempering::retain`] is false.
    pub draws: Option<Vec<Vec<f64>>>,
    /// Low overlap, poor mixing or disagreements with other evidence measures.
    pub warnings: Vec<String>,
}
