//! Contracts for balanced factor panels.
//!
//! A complete measurement matrix is shared by the standalone quantile fits
//! and the augmented VAR. The latter takes observed transition variables
//! separately and appends them after the latent factors in shock order.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Common input panel for low-rank measurements.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorPanelData {
    /// Distinct nonblank series identifiers in measurement column order.
    pub names: Vec<String>,
    /// Complete, equally spaced observations by date then series. Keep comparable units.
    pub values: Vec<Vec<f64>>,
    /// Positive latent dimension strictly below both panel dimensions.
    pub rank: usize,
}

/// Unit-scale convolution kernels for smooth check loss.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FactorSmoothingKernel {
    /// Gaussian convolution with standard deviation equal to the bandwidth.
    Gaussian,
    /// Logistic convolution with scale equal to the bandwidth.
    Logistic,
    /// Parabolic density supported within one bandwidth of zero.
    Epanechnikov,
}

/// Conditional objective for alternating regressions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorQuantileSolver {
    /// Standard check loss via primal-dual regression.
    Exact,
    /// Convolve the loss with a symmetric continuous distribution.
    Smooth {
        /// Distribution scaled by the residual bandwidth.
        kernel: FactorSmoothingKernel,
    },
}

/// Paired bootstrap test of equal loading subspaces across endpoint probabilities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorBlockTest {
    /// Number of independent resampled panels, at least two.
    pub replications: usize,
    /// Length of each circular time block, positive and below sample length.
    pub block_length: usize,
    /// PCG seed for the shared circular block starts at both probabilities.
    pub seed: u32,
}

/// Distributional regression for future growth conditional on current factors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorGrowthSpec {
    /// Aligned growth series, already measured in the desired forecast units.
    pub target: Vec<f64>,
    /// Positive lead h in sample periods. Pair factors at t with the target at
    /// t + h, leaving more than `rank + 1` aligned dates after shifting.
    pub horizon: usize,
    /// Lower-tail probability covered by the quantile grid.
    pub alpha: f64,
    /// Sort predicted values into ascending order after recording crossings.
    pub rearrange: bool,
}

/// Quantile factors with optional shared panel coefficients and distributional forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileFactorsSpec {
    /// Unscaled panel. No intercept or time demeaning is implicit.
    pub panel: FactorPanelData,
    /// Strictly increasing probabilities in (0,1).
    pub quantiles: Vec<f64>,
    /// Objective used in the conditional fits.
    pub solver: FactorQuantileSolver,
    /// Positive maximum sweeps per alternating fit.
    pub iterations: usize,
    /// Relative objective tolerance strictly between zero and one.
    pub tolerance: f64,
    /// Positive residual kernel scale for loading uncertainty and optional convolution.
    pub bandwidth: f64,
    /// Bartlett lag count in periods below the panel length.
    pub hac_lags: usize,
    /// Optional finite regressors by date then series then regressor. Match
    /// the panel's first two axes. Use a common positive width smaller than
    /// the number of panel cells. Slopes are shared across series and dates.
    pub covariates: Option<Vec<Vec<Vec<f64>>>>,
    /// Optional test comparing the first and final loading spaces.
    pub block_test: Option<FactorBlockTest>,
    /// Optional direct prediction of a separate growth series.
    pub growth: Option<FactorGrowthSpec>,
}

/// Criterion path from rank zero through the fitted maximum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileFactorRank {
    /// Mean unsmoothed check loss at each candidate dimension.
    pub losses: Vec<f64>,
    /// IC1 to IC3 minimizing dimensions with logarithmic mean loss.
    pub selected: Vec<usize>,
    /// Ordered eigenvalues of the loading cross-product divided by series count.
    pub strengths: Vec<f64>,
    /// Threshold for the rank counting rule in squared panel units.
    pub threshold: f64,
    /// Count of strengths above the threshold.
    pub count: usize,
}

/// Results for one probability in a quantile factor panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileFactorSlice {
    /// Requested probability in (0, 1) for this decomposition.
    pub probability: f64,
    /// Factor scores by date and factor, with identity sample second moment.
    pub factors: Vec<Vec<f64>>,
    /// Series by factor. Largest absolute loading per axis has positive sign.
    pub loadings: Vec<Vec<f64>>,
    /// Common slopes, empty when no additional regressors were supplied.
    pub slopes: Vec<f64>,
    /// Common component plus observed-regressor effects by date and series.
    pub fitted: Vec<Vec<f64>>,
    /// Loading standard errors conditional on scores, by series then factor.
    /// Absent for a series whose conditional covariance is unresolved.
    pub loading_errors: Vec<Option<Vec<f64>>>,
    /// Score standard errors conditional on loadings, by date then factor.
    /// Absent for dates whose conditional covariance is unresolved.
    pub factor_errors: Vec<Option<Vec<f64>>>,
    /// Fraction of each score's centered variation explained by the PCA subspace.
    pub spanning_r2: Vec<Option<f64>>,
    /// Principal angle cosines of the fitted factor and PCA spaces.
    pub canonical_correlations: Vec<f64>,
    /// Rank diagnostics through the chosen dimension.
    pub rank: QuantileFactorRank,
    /// Conditional objective per cell at the end of every sweep.
    pub trace: Vec<f64>,
    /// True if the final relative change met tolerance.
    pub converged: bool,
}

/// Paired, centered circular block bootstrap of loading projectors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoadingSubspaceTest {
    /// Squared Frobenius distance between endpoint projectors.
    pub statistic: f64,
    /// Distances of centered bootstrap projector contrasts.
    pub bootstrap: Vec<f64>,
    /// Upper-tail fraction including the observed statistic.
    pub p_value: f64,
}

/// Direct conditional growth forecasts in target units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorGrowthFit {
    /// Date by probability, through the last in-sample target.
    pub fitted: Vec<Vec<f64>>,
    /// Raw forecast at the end of the panel in input probability order.
    pub raw: Vec<f64>,
    /// Forecast in probability order, sorted by value if rearrangement was requested.
    pub forecast: Vec<f64>,
    /// Adjacent inversions in the raw forecast.
    pub crossings: usize,
    /// Conditional quantile at alpha, absent for unrearranged crossing curves.
    pub growth_at_risk: Option<f64>,
    /// Average quantile from zero through alpha with constant lower extrapolation.
    /// Absent when raw quantiles cross and rearrangement is disabled.
    pub expected_shortfall: Option<f64>,
}

/// Distributional decomposition of a balanced panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileFactorsFit {
    /// Number of complete panel dates entering the factor regression.
    pub n_obs: usize,
    /// Series labels shared by loading rows and fitted measurement columns.
    pub names: Vec<String>,
    /// Mean check losses, without smoothing, in quantile order.
    pub losses: Vec<f64>,
    /// Count of fitted adjacent inversions before rearrangement.
    pub crossings: usize,
    /// One decomposition for each requested probability, in increasing order.
    pub fits: Vec<QuantileFactorSlice>,
    /// Optional paired bootstrap comparing the endpoint probabilities.
    pub subspace: Option<LoadingSubspaceTest>,
    /// Direct target forecasts and tail estimates, absent without growth settings.
    pub growth: Option<FactorGrowthFit>,
}

/// Estimation method for an augmented VAR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorVarMethod {
    /// PCA after removing contemporaneous observables and intercept.
    TwoStep,
    /// Gaussian conditional Gibbs draws with leading series anchored to identity loadings.
    Gibbs {
        /// Number of initial Gibbs sweeps discarded before retaining consecutive draws.
        burn: usize,
        /// Retained consecutive sweeps, at least two.
        draws: usize,
        /// PCG seed for reproducing the posterior sampling stream.
        seed: u32,
        /// Positive Minnesota prior lag standard deviation at lag one.
        tightness: f64,
    },
    /// Estimate quantile-specific measurements by exact alternating regressions.
    Quantile {
        /// Strictly increasing probabilities in (0,1).
        quantiles: Vec<f64>,
        /// Positive limit on alternating sweeps for each quantile regression.
        iterations: usize,
        /// Relative objective tolerance in (0,1).
        tolerance: f64,
    },
    /// Mean-field asymmetric Laplace measurement model followed by a joint VAR.
    Variational {
        /// Strictly increasing probabilities in (0,1).
        quantiles: Vec<f64>,
        /// Positive limit on mean-field updates for each probability.
        iterations: usize,
        /// Relative fitted-component tolerance in (0,1).
        tolerance: f64,
        /// Positive fixed asymmetric Laplace scale in measurement units.
        scale: f64,
    },
}

/// A balanced panel with observed macro variables in the transition system.
///
/// For p lags and k transition variables, the number of dates after the
/// first p must exceed `k × (p + 1)`. Count each observable once and
/// `panel.rank` factors for each probability, or one factor block for
/// Gaussian measurements. See [`crate::factor_var()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorVarSpec {
    /// Complete measurements, distinct from the observed transition variables.
    pub panel: FactorPanelData,
    /// Nonempty unique observable labels in recursive order.
    pub observed_names: Vec<String>,
    /// Aligned rows of observed transition variables, oldest first.
    pub observed: Vec<Vec<f64>>,
    /// Positive count of equally spaced lags included for every transition variable.
    pub lags: usize,
    /// Positive forecast length. Impulse responses include impact through this horizon.
    pub horizon: usize,
    /// Measurement estimator, including its prior or probability grid where applicable.
    pub method: FactorVarMethod,
}

/// Measurement equation and corresponding panel projections.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorMeasurement {
    /// Quantile probability, absent for a Gaussian model.
    pub probability: Option<f64>,
    /// One additive intercept in original units per panel series.
    pub intercept: Vec<f64>,
    /// Coefficients by panel series and full system variable.
    pub loadings: Vec<Vec<f64>>,
    /// Predicted observations by date and series.
    pub fitted: Vec<Vec<f64>>,
    /// Recursive forecasts projected into panel units by future date and series.
    pub forecasts: Vec<Vec<f64>>,
    /// Impulses by horizon, panel series and system shock.
    pub responses: Vec<Vec<Vec<f64>>>,
    /// Variational standard deviations of the signals by date and series, otherwise empty.
    pub signal_errors: Vec<Vec<f64>>,
    /// Number of measurement sweeps, one for Gaussian measurement paths.
    pub iterations: usize,
    /// Whether the iterative measurement fit attained its stopping criterion.
    pub converged: bool,
}

/// Latent and observed dynamics for one parameter realization or point estimate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorVarPath {
    /// Training states by date, factors first and observables last.
    pub states: Vec<Vec<f64>>,
    /// Transition coefficients by equation then constant and lag-major series.
    pub coefficients: Vec<Vec<f64>>,
    /// System innovation covariance by response then response.
    pub covariance: Vec<Vec<f64>>,
    /// Recursive system forecasts by step and system variable.
    pub forecasts: Vec<Vec<f64>>,
    /// Orthogonalized system impulses by horizon, variable and shock.
    pub responses: Vec<Vec<Vec<f64>>>,
    /// Single Gaussian measurement or one measurement per probability.
    pub measurements: Vec<FactorMeasurement>,
}

/// Estimated vector dynamics and mappings back into measurement space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorVarFit {
    /// Number of transition response dates after removing the initial lags.
    pub n_obs: usize,
    /// Measurement labels in the column order of projected panel forecasts.
    pub panel_names: Vec<String>,
    /// Factor and observable labels in recursive shock order.
    pub system_names: Vec<String>,
    /// Point fit or componentwise posterior means including derived quantities.
    pub path: FactorVarPath,
    /// Number of adjacent inversions across quantile panel forecasts.
    pub crossings: usize,
    /// All retained Gibbs paths, empty for other methods.
    pub draws: Vec<FactorVarPath>,
}
