//! Seasonal ARIMA inputs and aligned outputs.
//! The order separates polynomial degrees from lag length. Search compares
//! models only after choosing one differencing operator for the entire grid.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Multiplicative (p,d,q) × (P,D,Q) orders.
///
/// The sum of the four AR and MA degrees may not exceed 32. A seasonal
/// coefficient at index zero acts at lag `period`. Multiplication generates
/// additional cross-lags without adding free parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaOrder {
    /// Number of consecutive ordinary AR coefficients, starting at lag one.
    pub p: usize,
    /// Ordinary differences, zero through two.
    pub d: usize,
    /// Number of consecutive ordinary MA coefficients, starting at lag one.
    pub q: usize,
    /// AR factor degree in seasonal lags.
    pub seasonal_p: usize,
    /// Seasonal differences, zero or one.
    pub seasonal_d: usize,
    /// MA factor degree in seasonal lags.
    pub seasonal_q: usize,
}

/// Treatment of initial innovations and likelihood.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SarimaMethod {
    /// Condition on the common maximum expanded AR lag with zero earlier shocks.
    Css,
    /// Exact stationary Gaussian likelihood of the differenced observations.
    Exact,
    /// Initialize with CSS on the common trimmed sample, then score by exact likelihood.
    CssExact,
}

/// Constant convention after differencing and regressor removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SarimaTerm {
    /// Set the stationary equation intercept to zero.
    None,
    /// Additive constant in the stationary AR equation.
    Intercept,
    /// Mean change per difference interval, requiring exactly one difference.
    Drift,
}

/// Search strategy on the explicit candidate list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SarimaSearch {
    /// Attempt every listed order and compare all defined scores.
    Grid,
    /// Start at the first successful order, descend along unit changes to one factor degree.
    Stepwise,
}

/// Gaussian criteria minimized on common response rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SarimaCriterion {
    /// Akaike criterion with penalty twice the parameter count.
    Aic,
    /// Finite-sample corrected Akaike criterion, requiring n greater than k + 1.
    Aicc,
    /// Bayesian criterion with log sample size penalty per parameter.
    Bic,
    /// Hannan–Quinn information criterion.
    Hq,
}

/// Fully specified parameter point for filtering without optimization.
///
/// Supply finite coefficients for exactly one [`crate::SarimaOrder`]. Match
/// each factor length to its degree and leave absent factors empty. Supply
/// the factors separately, before generating cross-lags by multiplication.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaFixed {
    /// Ordinary AR coefficients in increasing lag order.
    pub ar: Vec<f64>,
    /// Ordinary MA coefficients in increasing lag order, positive shock convention.
    pub ma: Vec<f64>,
    /// Seasonal AR slopes at one, two and subsequent multiples of `period`.
    pub seasonal_ar: Vec<f64>,
    /// Seasonal MA slopes on positive-sign shocks at multiples of `period`,
    /// in increasing lag order starting with one seasonal lag.
    pub seasonal_ma: Vec<f64>,
    /// One slope per level regressor, in supplied column order and in series
    /// units per unit of that regressor. Leave empty for a univariate fit.
    pub regression: Vec<f64>,
    /// Deterministic coefficient under the requested term convention, zero for none.
    pub constant: f64,
    /// Positive one-step shock variance in squared series units.
    pub variance: f64,
}

/// Sequential differencing before candidate ARMA fits. Tests use a 5% size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaDifferencing {
    /// Largest Bartlett lag for each ordinary KPSS test. Zero uses sample variance.
    pub bandwidth: usize,
    /// HEGY Gaussian null draws, at least 19. Unused without seasonal testing.
    pub simulations: usize,
    /// PCG stream-zero seed for HEGY. Unused without seasonal testing.
    pub seed: u32,
}

/// Data and controls for a regression with seasonal ARIMA errors.
///
/// [`crate::sarima()`] removes level regressors before differencing.
/// Specify the same ordinary and seasonal differences across all candidates.
/// For automatic selection those common orders are upper bounds. Drift
/// requires exactly one selected difference, ordinary or seasonal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaSpec {
    /// Finite levels on a complete regular grid, oldest first.
    pub y: Vec<f64>,
    /// Finite level regressors with one row per observation and positive width.
    /// Leave both regressor matrices empty to fit the series alone.
    #[serde(default)]
    pub x: Vec<Vec<f64>>,
    /// Known level regressors for steps one through horizon, in the same column
    /// order and units as `x`. Leave empty when `x` is empty.
    #[serde(default)]
    pub future_x: Vec<Vec<f64>>,
    /// Nonempty list of distinct orders sharing both differencing orders.
    /// Each must have at most 32 AR and MA coefficients combined. Ties favor
    /// the earlier candidate in the supplied list.
    pub orders: Vec<SarimaOrder>,
    /// If present, interpret shared d and seasonal_d as maxima. Choose D by
    /// the joint HEGY seasonal test, then d by level KPSS. A zero maximum
    /// skips its test. At least one maximum must be positive. Omit to keep both
    /// supplied differencing orders fixed.
    #[serde(default)]
    pub differencing: Option<SarimaDifferencing>,
    /// Observations per seasonal cycle, from one through `i32::MAX`. Require
    /// at least two when seasonal factors or differences are present.
    pub period: usize,
    /// Treatment of the initial state and the rows used for scoring.
    pub method: SarimaMethod,
    /// Constant convention for the differenced series after regression removal.
    pub term: SarimaTerm,
    /// Whether to inspect the entire grid or only stepwise neighbors.
    pub search: SarimaSearch,
    /// Selection criterion on a common sample.
    pub criterion: SarimaCriterion,
    /// Positive number of future periods in levels.
    pub horizon: usize,
    /// Pointwise coverage fraction for each forecast interval, strictly between
    /// zero and one. For example, 0.95 requests central 95% limits.
    pub level: f64,
    /// Omit to estimate. A fixed point requires exactly one order, matching
    /// coefficient lengths, one slope per regressor and no automatic differencing.
    #[serde(default)]
    pub fixed: Option<SarimaFixed>,
}

/// Scoring trace for a visited candidate, including rejected models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaCandidate {
    /// Position in the supplied orders, starting at zero.
    pub index: usize,
    /// Attempted order after common differencing selection.
    pub order: SarimaOrder,
    /// Value minimized by the search, absent if the candidate was rejected.
    pub score: Option<f64>,
    /// Reason for rejection, absent for successful candidates.
    pub failure: Option<String>,
}

/// Gaussian conditional or exact fit, including forecasts with known future regressors.
///
/// The `n_obs` scored observations start at input row `start`. Forecast
/// arrays start one period after the final input row. Bounds condition on
/// the selected order, parameters and the entire future regressor path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaFit {
    /// Winning order with the actual differences used for estimation.
    pub order: SarimaOrder,
    /// Observations per season.
    pub period: usize,
    /// Requested likelihood convention.
    pub method: SarimaMethod,
    /// Number of scored innovations.
    pub n_obs: usize,
    /// Zero-based input row of the first scored observation.
    pub start: usize,
    /// Ordinary AR coefficients starting at lag one.
    pub ar: Vec<f64>,
    /// Ordinary MA coefficients with positive signs.
    pub ma: Vec<f64>,
    /// AR coefficients at consecutive multiples of the seasonal period.
    pub seasonal_ar: Vec<f64>,
    /// Positive-sign MA coefficients at consecutive multiples of the seasonal period.
    pub seasonal_ma: Vec<f64>,
    /// Stationary AR recursion by lag starting at one, including zero entries
    /// for skipped lags and the multiplicative cross-lag coefficients.
    pub expanded_ar: Vec<f64>,
    /// Positive-sign MA coefficients for lags one through `q + period × seasonal_q`,
    /// including zero entries for skipped lags and multiplicative cross-lags.
    pub expanded_ma: Vec<f64>,
    /// Largest stationary inverse AR root modulus, excluding differencing.
    pub ar_radius: f64,
    /// Largest inverse MA root modulus.
    pub ma_radius: f64,
    /// Estimated or fixed slopes multiplying original level regressors.
    pub regression: Vec<f64>,
    /// Conditional Gaussian slope covariance holding dynamics fixed, empty at fixed parameters.
    pub regression_covariance: Vec<Vec<f64>>,
    /// Conditional slope standard errors in regressor order, empty at fixed parameters.
    pub regression_std_errors: Vec<f64>,
    /// Constant in the requested term convention.
    pub constant: f64,
    /// Additive constant in the expanded stationary equation.
    pub intercept: f64,
    /// Unconditional mean of differenced, regression-adjusted levels.
    pub mean: f64,
    /// Innovation variance in squared series units.
    pub variance: f64,
    /// Unstandardized one-step prediction errors from start.
    pub innovations: Vec<f64>,
    /// One-step prediction error variances including initial uncertainty.
    pub innovation_variance: Vec<f64>,
    /// One-step predictions in original level units. Entry `i` predicts input
    /// row `start + i` and shares its position with `innovations[i]`.
    pub fitted: Vec<f64>,
    /// Sum of future expected changes net of drift for each scored date
    /// when d=1 and D=0, excluding level regressor effects. Empty otherwise.
    pub beveridge_nelson: Vec<f64>,
    /// Gaussian log likelihood of the scored rows.
    pub log_likelihood: f64,
    /// Akaike information criterion counting the structural parameters and scale.
    pub aic: f64,
    /// Corrected Akaike criterion, absent when the scored sample has at most
    /// one more observation than the parameter count including variance.
    pub aicc: Option<f64>,
    /// Bayesian information criterion.
    pub bic: f64,
    /// Hannan–Quinn information criterion.
    pub hq: f64,
    /// Accepted nonlinear iterations across estimation phases for this order.
    pub iterations: usize,
    /// Visited candidates in evaluation order, including failures. Stepwise
    /// search omits unvisited orders. Use each `index` to recover request order.
    pub candidates: Vec<SarimaCandidate>,
    /// HEGY diagnostics, absent when seasonal testing was skipped. The seasonal difference
    /// is used when the joint f_seasonal test does not reject seasonal roots.
    pub seasonal_test: Option<crate::RootFit>,
    /// KPSS results starting after seasonal differencing, in increasing d order.
    /// Stop at the first non-rejection or once the maximum d is reached.
    pub ordinary_tests: Vec<crate::KpssTest>,
    /// Forecast conditional means restored to original levels.
    pub forecasts: Vec<f64>,
    /// Conditional error variances including filtered state and future shocks.
    pub forecast_variance: Vec<f64>,
    /// Pointwise lower Gaussian limits excluding parameter uncertainty.
    pub lower: Vec<f64>,
    /// Pointwise upper Gaussian limits excluding parameter uncertainty.
    pub upper: Vec<f64>,
}
