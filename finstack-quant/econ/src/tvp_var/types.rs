//! Time-varying VAR data layout and sampling controls.
//!
//! Dates in a response request index the complete input. Stored states
//! start at the first post-training date. Forecasts begin after the last
//! smoothed row, each step containing one value per model series.
use crate::{DrawSummary, VarSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Gaussian random walks centered initially on the training fit.
///
/// The initial spread describes uncertainty at the training boundary.
/// The increment spread controls movement between successive dates. A
/// missing `innovation_df` keeps that spread fixed while parameters drift.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TvpDrift {
    /// Positive prior standard deviation at the first post-training date, in parameter units.
    pub initial_sd: f64,
    /// Positive standard deviation of each subsequent one-period parameter increment.
    pub innovation_sd: f64,
    /// Optional inverse-Wishart degrees of freedom, strictly greater than
    /// block dimension plus one. Use all stacked coefficients for the slope
    /// block and the largest row width (k − 1) for loading drift.
    /// Its prior mean is innovation_sd² times
    /// identity. Null fixes the process covariance at that matrix.
    pub innovation_df: Option<usize>,
}

/// Stationary log structural variances and optional drifting recursive loadings.
///
/// Changing the recursive order changes the contemporaneous regressions.
/// Loading drift requires two or more series. For a fixed covariance block
/// omit the entire volatility specification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TvpVolatility {
    /// AR(1) coefficient strictly between minus one and one. Each series reverts
    /// to the log of its recursive innovation variance from training.
    pub persistence: f64,
    /// Positive per-period standard deviation of independent log variance shocks.
    pub sigma: f64,
    /// Optional inverse-chi-square degrees of freedom above two for each
    /// log variance innovation variance, with prior mean sigma². Null fixes sigma.
    pub sigma_df: Option<usize>,
    /// Random walks for the regressions of innovations on earlier innovations
    /// in shock order. Null fixes these loadings at training values.
    pub loading_drift: Option<TvpDrift>,
}

/// Screen complete post-training parameter paths using frozen-date companion roots.
///
/// Selection after thinning affects all dates of the same draw together.
/// Future simulated paths are unrestricted under every rule. A locally
/// stable matrix alone cannot establish path stability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TvpStability {
    /// Keep all paths, including locally explosive dynamics.
    All,
    /// Require a stable final observed parameter vector.
    Terminal,
    /// Require a stable parameter vector at every post-training observation.
    EveryDate,
}

/// A time-varying parameter VAR initialized from a disjoint training sample.
///
/// The first `training` rows must support an identifiable VAR with positive
/// lag order. Leave at least one complete row for smoothing. If both drift
/// and stochastic volatility are disabled, future observation shocks still
/// generate predictive dispersion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TvpVarSpec {
    /// Series in recursive order, positive lag order, intercept and positive horizon.
    pub model: VarSpec,
    /// Finite equally spaced observations flattened by date then series, oldest first.
    pub x: Vec<f64>,
    /// Number of initial rows used only for the OLS training fit and lag conditioning.
    pub training: usize,
    /// Coefficient drift prior. Null fixes each slope and intercept at its training value.
    pub coefficients: Option<TvpDrift>,
    /// Stochastic covariance prior. Null fixes the entire training covariance.
    pub volatility: Option<TvpVolatility>,
    /// Strictly increasing zero-based input rows for frozen-parameter responses.
    /// The first eligible index is `training`. Empty skips response calculations.
    pub response_dates: Vec<usize>,
    /// Eligibility rule for retained draws. Future simulated states are unrestricted.
    pub stability: TvpStability,
    /// Reproducible unsigned seed for independent parameter and prediction streams.
    pub seed: u32,
    /// Number of initial sweeps discarded before thinning.
    pub burn_in: usize,
    /// Positive number of sweeps between candidate paths.
    pub thin: usize,
    /// Positive number of candidate paths after burn-in and thinning, before stability selection.
    pub draws: usize,
    /// Retain complete eligible draws in addition to posterior means and quantiles.
    pub retain_draws: bool,
}

/// Frozen-date recursive response paths and forecast error variance shares.
///
/// With horizon H and k series there are (H + 1) × k² responses but
/// H × k² variance shares. All horizons use the parameter vector at the
/// requested sample row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TvpResponse {
    /// Zero-based input row at which dynamics and contemporaneous impact are frozen.
    pub date: usize,
    /// Original-unit responses to unit variance shocks from impact through horizon,
    /// flattened by horizon, response and shock.
    pub irf: Vec<f64>,
    /// Variance shares at steps one through horizon, then response and shock.
    pub fevd: Vec<f64>,
}

/// A complete eligible posterior state path and one future predictive trajectory.
///
/// The state arrays cover only post-training rows. With k series there
/// are k(k − 1)/2 contemporaneous loadings per date. Step covariance
/// parameters apply to the entire path, including future increments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TvpVarDraw {
    /// One-based sweep number including burn-in and skipped sweeps.
    pub iteration: usize,
    /// Date, equation, optional intercept and then lag-major series.
    pub coefficients: Vec<f64>,
    /// Date then row-major reduced innovation covariance in squared series units.
    pub covariance: Vec<f64>,
    /// Date then series, natural log of each structural innovation variance.
    pub log_variance: Vec<f64>,
    /// Date then strictly lower triangle by row of recursive innovation regressions.
    pub loadings: Vec<f64>,
    /// Coefficient random-walk covariance in row-major equation/term order,
    /// empty for fixed coefficients. The fit reports the posterior mean.
    pub coefficient_steps: Vec<f64>,
    /// Innovation covariance of each loading row in row-major order, beginning
    /// at equation two. Empty for fixed loadings. The fit reports posterior means.
    pub loading_steps: Vec<Vec<f64>>,
    /// Log variance innovation variances in series order, empty for fixed
    /// covariance. The fit reports posterior means.
    pub volatility_steps: Vec<f64>,
    /// Frozen-date companion spectral radii, one per post-training row.
    pub spectral_radius: Vec<f64>,
    /// Frozen-parameter structural analysis at requested dates.
    pub responses: Vec<TvpResponse>,
    /// Terminal-parameter conditional path without future shocks, step then series.
    pub forecasts: Vec<f64>,
    /// Future simulation including state changes and observation shocks, step then series.
    pub predictive: Vec<f64>,
}

/// Posterior summaries conditional on the training fit and path selection policy.
///
/// The fit uses one chain and averages the eligible paths. Missing R-hat
/// entries are expected. Retrospective state means use the whole sample.
/// Compare the frozen terminal forecast with predictive quantiles to assess
/// future shocks and drift together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TvpVarFit {
    /// Series, lag order, intercept and horizon used throughout.
    pub model: VarSpec,
    /// Number of rows used to initialize parameters before smoothing.
    pub training: usize,
    /// Count of smoothed post-training dates, excluding the entire training prefix.
    pub n_obs: usize,
    /// OLS training coefficients, equation then optional intercept and lag-major series.
    pub training_coefficients: Vec<f64>,
    /// Training innovation covariance, row-major, using the ML divisor.
    pub training_covariance: Vec<f64>,
    /// Smoothed coefficient means by date, equation and term, beginning at training.
    pub coefficients: Vec<f64>,
    /// Mean reduced innovation covariance by post-training date then row-major series.
    pub covariance: Vec<f64>,
    /// Smoothed log structural variance means by date then series.
    pub log_variance: Vec<f64>,
    /// Smoothed recursive loadings by date then strict lower triangle in row order.
    pub loadings: Vec<f64>,
    /// Coefficient random-walk covariance in row-major equation/term order,
    /// empty for fixed coefficients. The fit reports the posterior mean.
    pub coefficient_steps: Vec<f64>,
    /// Innovation covariance of each loading row in row-major order, beginning
    /// at equation two. Empty for fixed loadings. The fit reports posterior means.
    pub loading_steps: Vec<Vec<f64>>,
    /// Log variance innovation variances in series order, empty for fixed
    /// covariance. The fit reports posterior means.
    pub volatility_steps: Vec<f64>,
    /// Fraction of eligible paths locally stable at each post-training date.
    pub stable_probability: Vec<f64>,
    /// Means of draw-specific responses and shares, in requested date order.
    pub responses: Vec<TvpResponse>,
    /// Mean conditional path freezing each draw's final parameters, step then series.
    pub forecasts: Vec<f64>,
    /// Selected terminal coefficients in equation and term order, with sampling diagnostics.
    pub terminal: DrawSummary,
    /// Future paths including state and observation shocks, step then series.
    /// Batch diagnostics refer to the eligible draw sequence.
    pub predictive: DrawSummary,
    /// Pointwise predictive tenth percentiles by horizon then series.
    pub p10: Vec<f64>,
    /// Pointwise predictive medians by horizon then series.
    pub p50: Vec<f64>,
    /// Pointwise predictive ninetieth percentiles by horizon then series.
    pub p90: Vec<f64>,
    /// Selection rule applied to complete parameter paths.
    pub stability: TvpStability,
    /// Seed used for the chain and future trajectories.
    pub seed: u32,
    /// Markov transitions discarded before the thinning schedule begins.
    pub burn_in: usize,
    /// Sweeps between candidates, including those later rejected for instability.
    pub thin: usize,
    /// Eligible path count used for all summaries.
    pub retained: usize,
    /// Number of thinned paths excluded by the stability rule.
    pub rejected: usize,
    /// Eligible draws by sweep, empty when retention was disabled.
    pub draws: Vec<TvpVarDraw>,
}
