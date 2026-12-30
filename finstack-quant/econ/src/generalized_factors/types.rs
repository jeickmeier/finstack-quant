//! Public conventions for dynamic principal components.
//!
//! Dates refer to the original observation grid. Factor extraction can remove
//! an initial level or a pilot window. Use the returned period labels to
//! align recovered components and the supplied levels.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Onatski (2009) spectral spacing test at a single prespecified interior frequency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicRankSpec {
    /// Number of dynamic factors under the null, possibly zero.
    pub null_rank: usize,
    /// Upper alternative, above the null and at most the series count minus two.
    pub max_rank: usize,
    /// Interior bin from one to the Bartlett bandwidth, excluding zero frequency.
    pub bin: usize,
    /// Optional positive maximum-ratio cutoff for the chosen alternative width.
    /// Supply exactly one of `critical_value` and `size`.
    pub critical_value: Option<f64>,
    /// Optional upper-tail probability 0.10, 0.05 or 0.01. The tabulated
    /// cutoffs support one through eight alternative ranks.
    pub size: Option<f64>,
}

/// Observed spacings and decision at the effective cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicRankFit {
    /// Hypotheses, frequency bin and calibration request.
    pub test: DynamicRankSpec,
    /// Adjacent spacings ratio for each rank from null plus one through max rank.
    pub ratios: Vec<f64>,
    /// Largest ratio over the specified alternatives.
    pub statistic: f64,
    /// Effective threshold, either supplied directly or looked up at the requested size.
    pub critical_value: f64,
    /// True for strict exceedance of the effective cutoff.
    pub reject: bool,
}

/// Generalized dynamic factors from a single panel vintage.
///
/// Omit both window settings for one full-sample filter, specify `local_window`
/// for rolling endpoints, or let `auto_window` choose a span using a pilot.
/// In each case the caller determines which releases enter the vintage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralizedFactorsSpec {
    /// Distinct nonblank series labels in data column order.
    pub names: Vec<String>,
    /// Chronological rows of finite levels in original units. Null marks a missing observation.
    pub values: Vec<Vec<Option<f64>>>,
    /// Optional consecutive increasing integer periods. Defaults to zero-based row indexes.
    pub periods: Option<Vec<i32>>,
    /// Dynamic principal components retained at every frequency, positive and below panel width.
    pub rank: usize,
    /// Bartlett lag limit below the transformed window length. Zero selects automatically.
    pub bandwidth: usize,
    /// Divide each centered series by its observed population standard deviation.
    pub standardize: bool,
    /// Estimate on first differences and accumulate fitted changes from an
    /// observed level. Requires all series to have a first-row anchor.
    pub integrated: bool,
    /// Optional trailing estimation span of at least three transformed rows. Emit each endpoint.
    pub local_window: Option<usize>,
    /// Optional set of at least two distinct trailing spans of three or more
    /// rows, mutually exclusive with `local_window`.
    /// The longest span plus its floored square root forms a pilot excluded from reported endpoints.
    pub auto_window: Option<Vec<usize>>,
    /// Optional Johansen system on an ordered subset of reconstructed integrated common levels.
    pub cointegration: Option<crate::JohansenSpec>,
    /// Optional singular block VAR lag order from one through the effective bandwidth.
    pub block_lags: Option<usize>,
    /// Inclusive frequency interval in cycles per period between zero and 0.5.
    /// Include at least one grid frequency `k / (2 × bandwidth + 1)` for
    /// the effective bandwidth. Omit for all bins.
    pub band: Option<[f64; 2]>,
    /// Number of lagged panel rows to include in the one-sided projection. Defaults to zero.
    pub history: Option<usize>,
    /// Positive number of generalized directions for one-sided projection,
    /// bounded by the number of series. Omit for all estimable directions.
    pub static_rank: Option<usize>,
    /// Optional spacing-ratio test applied to the final window.
    pub rank_test: Option<DynamicRankSpec>,
    /// Future periods for common projections, from zero to the Bartlett lag limit minus history.
    pub horizon: usize,
}

/// Spectral diagnostics at one nonnegative Fourier frequency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralizedSpectrum {
    /// Cycles per period on the odd grid of length twice the bandwidth plus one.
    pub frequency: f64,
    /// Descending nonnegative eigenvalues of the two-sided density per cycle in estimation units.
    pub eigenvalues: Vec<f64>,
    /// Real part of the orthogonal dynamic projector, series by series.
    pub projector_real: Vec<Vec<f64>>,
    /// Imaginary part under a negative-exponent forward transform.
    pub projector_imag: Vec<Vec<f64>>,
    /// Sum of magnitudes of negative eigenvalues removed after pairwise estimation.
    pub clipped_mass: f64,
}

/// Generalized dynamic principal components in series order and endpoint diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralizedFactorsFit {
    /// Series order for all observation rows and covariance matrices.
    pub names: Vec<String>,
    /// Bartlett lag limit actually used, including automatic selection.
    pub bandwidth: usize,
    /// Trailing window used after any selection, absent for a single global fit.
    pub selected_window: Option<usize>,
    /// Optional Johansen cointegrating directions on the requested common level columns.
    pub cointegration: Option<crate::JohansenTest>,
    /// Optional structural model of the final window's common component.
    pub block_var: Option<SingularBlockVar>,
    /// Input rows before differencing or trimming.
    pub n_obs: usize,
    /// Periods of recovered rows, excluding the initial integrated anchor and local warmup.
    pub periods: Vec<i32>,
    /// Two-sided common levels, using centered zero padding at window boundaries.
    pub common: Vec<Vec<f64>>,
    /// Common levels from generalized projections using current and requested lagged observations.
    pub nowcasts: Vec<Vec<f64>>,
    /// Original levels with missing entries replaced by the one-sided common estimates.
    pub completed: Vec<Vec<f64>>,
    /// Zero-mean filter contributions in original units, in first differences for integrated panels.
    pub cycles: Vec<Vec<f64>>,
    /// One-sided common deviations in the selected band, in original units or first differences.
    pub band_nowcasts: Vec<Vec<f64>>,
    /// Equal-weight average of one-sided common deviations divided by observed series deviations.
    pub coincident: Vec<f64>,
    /// Future common levels in original units, earliest first, conditional on final available columns.
    pub forecasts: Vec<Vec<f64>>,
    /// Last window's observed means of levels or first differences.
    pub means: Vec<f64>,
    /// Last window's divisors in estimation order, one without standardization.
    pub scales: Vec<f64>,
    /// Minimum pair count over all ordered pairs, lags and windows.
    pub min_overlap: usize,
    /// Last window's spectral estimates, including DC and omitting negative conjugates.
    pub spectrum: Vec<GeneralizedSpectrum>,
    /// Last window's common lag-zero covariance in estimation units.
    pub common_covariance: Vec<Vec<f64>>,
    /// Last window's integrated common power as a fraction of total positive power.
    pub common_share: f64,
    /// Optional dynamic rank test result for the final window.
    pub rank_test: Option<DynamicRankFit>,
}

/// Fixed-order singular block representation of common dynamics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SingularBlockVar {
    /// Zero-based series indexes of each block in estimation order.
    pub blocks: Vec<Vec<usize>>,
    /// Centered equation coefficients in input units, response by lag then series.
    pub coefficients: Vec<Vec<f64>>,
    /// Maximum absolute companion root of the assembled system.
    pub spectral_radius: f64,
    /// Fraction of innovation variance retained in the dynamic-rank structural shocks, in estimation units.
    pub retained_share: f64,
    /// Centered unit sample variance principal shocks, final window after lag trimming.
    pub shocks: Vec<Vec<f64>>,
    /// From impact at zero through horizon, then panel series by principal shock in descending variance order.
    /// Units are levels for stationary fits and changes for integrated fits.
    pub responses: Vec<Vec<Vec<f64>>>,
}
