//! Method-specific controls for [`crate::unit_root()`] and metadata needed to interpret the
//! resulting marginal tests.
//!
//! Unused options generally must be absent. The significance level is the rejection
//! probability, so a 5% test uses 0.05. This differs from an upper critical quantile such
//! as the level in [`crate::BubbleSpec`].

use crate::AdfRegression;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Choice of statistic, deterministic regressors and null process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootMethod {
    /// Augmented Dickey–Fuller lagged-level t statistic.
    Adf,
    /// Stationary-null KPSS with a Bartlett long-run variance.
    Kpss,
    /// Phillips–Perron corrected t and normalized coefficient statistics.
    PhillipsPerron,
    /// Dickey–Fuller t statistic after local-to-unity GLS detrending.
    DfGls,
    /// Elliott–Rothenberg–Stock feasible point-optimal statistic.
    Ers,
    /// Ng–Perron MZ-alpha, MZ-t, MSB and modified point-optimal statistics.
    NgPerron,
    /// HEGY root tests at zero, seasonal and Nyquist frequencies when present.
    Hegy,
    /// Minimum ADF t statistic over one unknown deterministic break.
    ZivotAndrews,
    /// Minimum ADF t statistic over two ordered unknown deterministic breaks.
    TwoBreakAdf,
    /// Minimum LM t statistic with zero, one or two shifts in the deterministic terms.
    MinimumLm,
    /// Augmented Dickey–Fuller regression including one Fourier sine–cosine pair.
    FourierAdf,
    /// Stationary-null KPSS after removing one Fourier sine–cosine pair.
    FourierKpss,
}

/// Common-sample lag search criterion, minimized over orders zero through lags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootLagSearch {
    /// Akaike information criterion, with a penalty of two per additional lag.
    Aic,
    /// Schwarz information criterion, penalizing each additional lag by the log of the common
    /// sample size.
    Bic,
}

/// Deterministic changes permitted at each break date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootShift {
    /// An intercept shift from the reported break period onward, keeping the trend slope
    /// unchanged.
    Level,
    /// Change in trend slope with a continuous linear spline.
    Slope,
    /// Both an intercept step and a change in slope.
    Both,
}

/// Process simulated under the null, using independent standard Gaussian innovations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootNull {
    /// Stationarity around the selected deterministic terms.
    Stationarity,
    /// Ordinary unit root with no drift or deterministic shifts in simulation.
    UnitRoot,
    /// All seasonal roots present, including the root at zero frequency.
    SeasonalUnitRoots,
}

/// Direction of stronger evidence against the null hypothesis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootTail {
    /// Reject for a statistic strictly below the simulated lower critical value.
    Left,
    /// Reject for a statistic strictly above the simulated upper critical value.
    Right,
}

/// Finite-sample test settings for one complete time series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootSpec {
    /// At least four consecutive finite levels in common units, oldest first. The largest
    /// candidate lag and all terms must leave enough observations to estimate the regression.
    pub y: Vec<f64>,
    /// Consecutive signed period codes in row order. Defaults to zero-based row indices.
    pub periods: Option<Vec<i32>>,
    /// Test family defining the null process, statistics and permitted options.
    pub method: RootMethod,
    /// No deterministic term is allowed only for ADF, Phillips–Perron and HEGY. The
    /// unknown-break ADF and minimum LM methods require an intercept with trend. Other families
    /// permit an intercept or intercept with trend.
    pub regression: AdfRegression,
    /// Fixed augmentation order or largest candidate when searching. Zero for PP and KPSS.
    pub lags: usize,
    /// Optional criterion minimized from zero through `lags` on common rows. Omit for a fixed
    /// order and for all Phillips–Perron or KPSS tests.
    pub lag_search: Option<RootLagSearch>,
    /// Largest Bartlett lag in periods. Required for Phillips–Perron and KPSS variants, absent
    /// otherwise. Use less than the number of differences for Phillips–Perron or the level
    /// count for KPSS.
    pub bandwidth: Option<usize>,
    /// Required for HEGY only. Supply a cycle of two through twelve observations shorter than
    /// the sample, for example four for quarterly seasonality.
    pub season: Option<usize>,
    /// Optional HEGY seasonal intercepts, default false. Enabling them requires a deterministic
    /// intercept. Omit the field for other methods.
    pub seasonal_dummies: Option<bool>,
    /// Number of unknown breaks, required only for minimum LM and limited to two.
    pub breaks: Option<usize>,
    /// Type of change at each unknown break, required only for positive break counts.
    pub shift: Option<RootShift>,
    /// Minimum segment fraction in (0, 1), default 0.15 for break scans. The implied count
    /// rounds up, must be at least `lags + 3` and must fit every segment. Omit without breaks.
    pub trim: Option<f64>,
    /// Fixed integer cycles per sample for a Fourier test, positive and below
    /// Nyquist. Omit when searching over frequencies. Fourier tests require
    /// exactly one frequency setting and other methods reject both.
    pub frequency: Option<usize>,
    /// Inclusive upper search limit in cycles per sample, positive and below
    /// Nyquist. Minimize the residual sum of squares over integers from one
    /// through this limit. Omit for a fixed frequency or a non-Fourier test.
    pub max_frequency: Option<usize>,
    /// Number of independent Gaussian null samples replaying the complete specification.
    pub simulations: usize,
    /// Unsigned PCG seed for the independent innovation sequence.
    pub seed: u32,
    /// Marginal significance probability in (0, 1), at least `1 / (simulations + 1)` to allow
    /// rejection.
    pub level: f64,
}

/// A single marginal decision and finite-sample critical value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootStatistic {
    /// Statistic label. HEGY harmonics count cycles within one seasonal period.
    pub name: String,
    /// Dimensionless statistic in the original test's normalization.
    pub statistic: f64,
    /// Direction of evidence against the simulated null, used to count exceedances and choose
    /// the critical value.
    pub tail: RootTail,
    /// Strict rejection threshold from the corresponding simulated order statistic.
    pub critical_value: f64,
    /// Simulated statistics at least as extreme as observed, counting ties.
    pub exceedances: usize,
    /// Plus-one Monte Carlo probability, with minimum 1 / (simulations + 1).
    pub p_value: f64,
    /// Whether the simulated marginal probability is at most the supplied level.
    pub reject: bool,
}

/// Finite-sample inference, row alignment and selection history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootFit {
    /// Test family determining the reported statistics and the reference null.
    pub method: RootMethod,
    /// Joint reference process, including all seasonal roots for HEGY calibration.
    pub null: RootNull,
    /// Deterministic specification before shift, seasonal or Fourier augmentation.
    pub regression: AdfRegression,
    /// Number of effective rows in the final estimating regression.
    pub n_obs: usize,
    /// First period of the final estimating regression, after differencing and lags.
    pub first_period: i32,
    /// Final period in the sample, inclusive.
    pub last_period: i32,
    /// Selected or fixed lag count in periods.
    pub lags: usize,
    /// Information criterion, absent for fixed lags.
    pub lag_search: Option<RootLagSearch>,
    /// Common-sample information scores minus their minimum in order zero through
    /// maximum. Empty for fixed lags.
    pub lag_scores: Vec<f64>,
    /// Bartlett lag limit, absent where no HAC calculation is used.
    pub bandwidth: Option<usize>,
    /// Seasonal period in observations, present only for HEGY.
    pub season: Option<usize>,
    /// Whether the fitted regression includes seasonal dummies.
    pub seasonal_dummies: bool,
    /// Permitted change at each break date, absent with no breaks.
    pub shift: Option<RootShift>,
    /// Effective trimming fraction, absent without a break search.
    pub trim: Option<f64>,
    /// First affected period of each selected shift in chronological order.
    pub break_periods: Vec<i32>,
    /// Selected or fixed cycles per sample for the fitted sine–cosine pair, absent for
    /// non-Fourier methods.
    pub frequency: Option<usize>,
    /// Largest Fourier candidate, absent for a fixed frequency.
    pub max_frequency: Option<usize>,
    /// Ordered marginal statistics. Decisions have no multiplicity correction.
    pub tests: Vec<RootStatistic>,
    /// Simulation law, initialization and search convention.
    pub calibration: String,
    /// Independent null replicates used for every statistic.
    pub simulations: usize,
    /// PCG64 seed used on stream zero to reproduce the null paths.
    pub seed: u32,
    /// Marginal significance level as a fraction.
    pub level: f64,
}
