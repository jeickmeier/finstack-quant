//! Public contract for Bayesian VAR inference.
use crate::{IdentificationMethod, ShockFit, VarSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Minnesota shrinkage with fixed training scales and optional dummy observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MinnesotaPrior {
    /// Prior mean for each first own lag. Other coefficients are centered at zero.
    pub own_lag: Vec<f64>,
    /// Positive innovation standard deviations by series in original units.
    pub scales: Vec<f64>,
    /// Positive overall lag standard deviation multiplier.
    pub tightness: f64,
    /// Nonnegative exponent on lag number in the prior standard deviation denominator.
    pub decay: f64,
    /// Optional positive divisor on k sum-of-coefficients observations. Smaller means tighter.
    pub sum_of_coefficients: Option<f64>,
    /// Optional positive divisor on a joint initial-level observation, including the constant.
    pub co_persistence: Option<f64>,
    /// Omit for a conjugate prior. Supply a positive off-equation SD multiplier
    /// for independent Gaussian coefficients with separate inverse-Wishart covariance.
    pub cross: Option<f64>,
}

/// Prior for an equation system with k series and m predictors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum BayesianVarPrior {
    /// Flat coefficients and covariance density proportional to |Sigma|^(-(k+1)/2).
    /// Requires a full-rank joint design with at least k+2 residual degrees of freedom.
    Diffuse,
    /// Matrix-normal coefficients conditional on inverse-Wishart innovations.
    NormalInverseWishart {
        /// k by m equation rows, optional intercept first then lag-major slopes.
        mean: Vec<f64>,
        /// Positive definite m by m row-major column factor in Sigma ⊗ V.
        term_covariance: Vec<f64>,
        /// Positive definite k by k row-major inverse-Wishart scale in cross-series units.
        scale: Vec<f64>,
        /// Prior inverse-Wishart degrees of freedom, integer at least k+2.
        /// The sum with the training response and predictor counts cannot exceed 100 million.
        df: usize,
    },
    /// Minnesota means and variances in model series order.
    Minnesota(MinnesotaPrior),
}

/// Empirical calibration for a conjugate Minnesota prior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum BayesianVarCalibration {
    /// Select the first maximum of conditional evidence over positive tightnesses.
    Grid(Vec<f64>),
    /// Maximize the joint hyperparameter density in natural units over tightness
    /// and all enabled dummy divisors, holding decay and innovation scales fixed.
    Mode {
        /// Positive common log standard deviation for independent lognormal
        /// hyperpriors with medians equal to the supplied initial settings.
        log_sd: f64,
    },
}

/// Parameter simulation method.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum BayesianVarSampler {
    /// Independent posterior draws using inverse-Wishart then conditional Gaussian sampling.
    Direct,
    /// Alternate Gaussian coefficient and conditional inverse-Wishart updates.
    Gibbs,
}

fn one() -> usize {
    1
}

/// Complete VAR training rows, parameter prior and chain configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BayesianVarSpec {
    /// Series names, positive lag and forecast counts and intercept convention.
    pub model: VarSpec,
    /// Finite, evenly spaced chronological training rows in model series order.
    pub x: Vec<f64>,
    /// Coefficient and innovation covariance prior.
    pub prior: BayesianVarPrior,
    /// Optional conjugate Minnesota calibration on the training sample.
    pub calibration: Option<BayesianVarCalibration>,
    /// Draw method. Independent Minnesota coefficients require Gibbs.
    pub sampler: BayesianVarSampler,
    /// Unsigned PCG64 seed shared across independent parameter and future-shock streams.
    pub seed: u32,
    /// Independent chains, default one.
    #[serde(default = "one")]
    pub chains: usize,
    /// Discard this many initial iterations per chain, default zero.
    #[serde(default)]
    pub burn_in: usize,
    /// Keep every thin-th iteration after burn-in, default one.
    #[serde(default = "one")]
    pub thin: usize,
    /// Candidate draws per chain after burn-in and thinning, at least two.
    pub draws: usize,
    /// Discard unstable candidates from summaries without changing chain transitions, default false.
    #[serde(default)]
    pub stable_only: bool,
    /// Return individual parameters and paths in chain then iteration order, default false.
    #[serde(default)]
    pub retain_draws: bool,
    /// Optional structural restrictions evaluated at each selected draw.
    /// Historical dates start at zero for the first fitted observation.
    pub identification: Option<IdentificationMethod>,
}

/// Exact conjugate posterior moments before stability selection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BayesianVarMoments {
    /// Posterior coefficient mean by equation then predictor.
    pub coefficients: Vec<f64>,
    /// Row-major term factor V for the conditional covariance Sigma ⊗ V.
    pub term_covariance: Vec<f64>,
    /// Row-major posterior mean innovation covariance.
    pub covariance: Vec<f64>,
    /// Posterior inverse-Wishart degrees of freedom.
    pub df: usize,
    /// Log training evidence conditional on any dummy observations. Absent for the diffuse prior.
    pub log_evidence: Option<f64>,
    /// Recursive path at the posterior mean coefficients with zero future innovations, step by series.
    pub forecasts: Vec<f64>,
}

/// Empirical, coordinatewise posterior summaries in original units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BayesianVarSummary {
    /// Monte Carlo average across selected draws.
    pub mean: Vec<f64>,
    /// Sample standard deviation with divisor accepted minus one.
    pub sd: Vec<f64>,
    /// Tenth percentile with linear order-statistic interpolation.
    pub p10: Vec<f64>,
    /// Median with linear interpolation.
    pub p50: Vec<f64>,
    /// Ninetieth percentile with linear interpolation.
    pub p90: Vec<f64>,
}

/// Parameter and path draw conditional on the selected prior hyperparameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BayesianVarDraw {
    /// Zero-based chain identifier.
    pub chain: usize,
    /// One-based iteration including burn-in and skipped iterations.
    pub iteration: usize,
    /// Coefficients by equation then optional intercept and lag blocks.
    pub coefficients: Vec<f64>,
    /// Row-major innovation covariance.
    pub covariance: Vec<f64>,
    /// Maximum absolute eigenvalue of the companion matrix.
    pub spectral_radius: f64,
    /// Zero-shock fixed-coefficient forecasts by step then series.
    pub forecasts: Vec<f64>,
    /// Future innovations in model units by step then series.
    pub innovations: Vec<f64>,
    /// Forecast path including those innovations by step then series.
    pub predictive: Vec<f64>,
    /// Optional identification and historical reconstruction at this draw.
    pub structural: Option<ShockFit>,
}

/// Structural decompositions summarized across parameter draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BayesianVarStructural {
    /// Responses from impact through H by response then shock.
    pub responses: BayesianVarSummary,
    /// Forecast error variance shares at steps one through H by response then shock.
    pub fevd: BayesianVarSummary,
    /// Historical contributions by fitted date, response and shock.
    pub contributions: BayesianVarSummary,
}

/// Bayesian VAR posterior, retained sample diagnostics and predictive summaries.
/// Reported sample means and SDs describe finite simulated draws. Higher-order
/// path moments may not exist, especially under short diffuse samples.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BayesianVarFit {
    /// Fitted series, lag order, constant flag and horizon.
    pub model: VarSpec,
    /// Number of actual fitted dates excluding initial lags and dummy observations.
    pub nobs: usize,
    /// Prior after any hyperparameter fitting.
    pub prior: BayesianVarPrior,
    /// Log training evidence by grid candidate, empty without a grid.
    pub grid_evidence: Vec<f64>,
    /// BFGS iterations when fitting the joint hyperparameter mode.
    pub mode_iterations: Option<usize>,
    /// Unrestricted analytic moments. Absent with independent Minnesota coefficients.
    pub posterior: Option<BayesianVarMoments>,
    /// Method used for parameter simulation.
    pub sampler: BayesianVarSampler,
    /// Reproducibility seed.
    pub seed: u32,
    /// Number of warm-up iterations per chain.
    pub burn_in: usize,
    /// Iteration spacing between candidates.
    pub thin: usize,
    /// Candidates per chain.
    pub candidates: usize,
    /// Number of candidates at or outside the stability boundary.
    pub unstable: usize,
    /// Whether unstable draws were excluded from the empirical summaries.
    pub stable_only: bool,
    /// Number selected in each zero-based chain.
    pub chain_counts: Vec<usize>,
    /// Total number selected.
    pub accepted: usize,
    /// Parameters in equation-major order, intercept first when present.
    pub coefficients: BayesianVarSummary,
    /// Chain diagnostics on coefficient candidates before any stability filtering.
    pub diagnostics: crate::DrawSummary,
    /// Innovation covariance by row then column.
    pub covariance: BayesianVarSummary,
    /// Paths including future shocks, step then series.
    pub predictive: BayesianVarSummary,
    /// Draw-wise structural results, when identification was requested.
    pub structural: Option<BayesianVarStructural>,
    /// Selected draws in chain order or empty under summary-only retention.
    pub draws: Vec<BayesianVarDraw>,
}
