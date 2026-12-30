//! Seasonal ARIMA inputs and aligned outputs.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Multiplicative (p,d,q) × (P,D,Q) orders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaOrder {
    /// Ordinary AR factor degree.
    pub p: usize,
    /// Ordinary differences, zero through two.
    pub d: usize,
    /// Ordinary MA factor degree.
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
    /// Start exact maximum likelihood at the conditional estimate.
    CssExact,
}

/// Constant convention after differencing and regressor removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SarimaTerm {
    /// No deterministic constant.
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
    /// Fit every listed model.
    Grid,
    /// Start at the first successful order, descend along unit changes to one factor degree.
    Stepwise,
}

/// Gaussian criteria minimized on common response rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SarimaCriterion {
    /// Akaike information criterion.
    Aic,
    /// Finite-sample corrected Akaike criterion, requiring n greater than k + 1.
    Aicc,
    /// Bayesian information criterion.
    Bic,
    /// Hannan–Quinn information criterion.
    Hq,
}

/// Fully specified parameter point for filtering without optimization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaFixed {
    /// Ordinary AR coefficients in increasing lag order.
    pub ar: Vec<f64>,
    /// Ordinary MA coefficients in increasing lag order, positive shock convention.
    pub ma: Vec<f64>,
    /// Seasonal AR coefficients starting at one period.
    pub seasonal_ar: Vec<f64>,
    /// Seasonal MA coefficients starting at one period, positive shock convention.
    pub seasonal_ma: Vec<f64>,
    /// Level regressor slopes in supplied column order.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaSpec {
    /// Consecutive finite levels, oldest first.
    pub y: Vec<f64>,
    /// Optional rectangular level regressors with one row per y.
    #[serde(default)]
    pub x: Vec<Vec<f64>>,
    /// Level regressor rows for each horizon, empty if there are no regressors.
    #[serde(default)]
    pub future_x: Vec<Vec<f64>>,
    /// Nonempty list sharing both differencing orders. Ties retain request order.
    pub orders: Vec<SarimaOrder>,
    /// If present, interpret shared d and seasonal_d as maxima. Choose D by
    /// the joint HEGY seasonal test, then d by level KPSS. A zero maximum
    /// skips its test. Omit to estimate the supplied differences exactly.
    #[serde(default)]
    pub differencing: Option<SarimaDifferencing>,
    /// Integer observations per season, at least two for seasonal factors or differences.
    pub period: usize,
    /// Initial state and likelihood convention.
    pub method: SarimaMethod,
    /// Meaning of the reported constant.
    pub term: SarimaTerm,
    /// Candidate traversal strategy.
    pub search: SarimaSearch,
    /// Selection criterion on a common sample.
    pub criterion: SarimaCriterion,
    /// Positive number of future periods in levels.
    pub horizon: usize,
    /// Pointwise prediction coverage strictly between zero and one.
    pub level: f64,
    /// Optional fixed point for one order, otherwise estimate parameters.
    #[serde(default)]
    pub fixed: Option<SarimaFixed>,
}

/// Scoring trace for a visited candidate, including rejected models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaCandidate {
    /// Position in the supplied orders, starting at zero.
    pub index: usize,
    /// Fitted or attempted lag structure.
    pub order: SarimaOrder,
    /// Requested criterion if successfully scored.
    pub score: Option<f64>,
    /// Reason for rejection, absent for successful candidates.
    pub failure: Option<String>,
}

/// Gaussian conditional or exact fit, including forecasts with known future regressors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SarimaFit {
    /// Winning multiplicative order.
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
    /// Seasonal AR factor coefficients.
    pub seasonal_ar: Vec<f64>,
    /// Seasonal MA factor coefficients with positive signs.
    pub seasonal_ma: Vec<f64>,
    /// Stationary AR recursion including multiplicative cross-lags.
    pub expanded_ar: Vec<f64>,
    /// MA recursion including multiplicative cross-lags.
    pub expanded_ma: Vec<f64>,
    /// Largest stationary inverse AR root modulus, excluding differencing.
    pub ar_radius: f64,
    /// Largest inverse MA root modulus.
    pub ma_radius: f64,
    /// Estimated or fixed slopes multiplying original level regressors.
    pub regression: Vec<f64>,
    /// Conditional Gaussian slope covariance holding dynamics fixed, empty at fixed parameters.
    pub regression_covariance: Vec<Vec<f64>>,
    /// Square roots of conditional slope variances.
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
    /// One-step level predictions from start.
    pub fitted: Vec<f64>,
    /// Sum of future expected changes net of drift for each scored date
    /// when d=1 and D=0, excluding level regressor effects. Empty otherwise.
    pub beveridge_nelson: Vec<f64>,
    /// Gaussian log likelihood of the scored rows.
    pub log_likelihood: f64,
    /// Akaike information criterion counting the structural parameters and scale.
    pub aic: f64,
    /// Corrected Akaike criterion when its denominator is positive.
    pub aicc: Option<f64>,
    /// Bayesian information criterion.
    pub bic: f64,
    /// Hannan–Quinn information criterion.
    pub hq: f64,
    /// Accepted nonlinear iterations across estimation phases for this order.
    pub iterations: usize,
    /// Visited candidates in evaluation order.
    pub candidates: Vec<SarimaCandidate>,
    /// HEGY diagnostics before ordinary differencing. The seasonal difference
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
