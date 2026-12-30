//! A vintage fixes which historical measurements condition the monthly VAR.
//! Paths extend through H future months, while the separate response grid
//! includes both the initial impact and H subsequent monthly responses.

use crate::{FactorRelease, FactorSeries, MinnesotaPrior};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditioning information for a monthly mixed-frequency VAR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MixedVarParameters {
    /// Hold both the monthly VAR and innovation distribution fixed.
    Fixed {
        /// Equation-major, each row beginning with the optional intercept
        /// then series in order at lags one through p.
        coefficients: Vec<f64>,
        /// Positive definite monthly innovation covariance, one row and column
        /// per series. Flatten by row in declared series order, using products
        /// of monthly innovation units.
        covariance: Vec<f64>,
    },
    /// Gibbs estimation with supplied innovation scales. A cross multiplier
    /// selects independent Litterman shrinkage, omission selects conjugacy.
    Minnesota(MinnesotaPrior),
}

/// One monthly or quarter-end cell to predict at the selected cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedTarget {
    /// Exact series label whose measurement rule determines target eligibility.
    pub name: String,
    /// Grid or future month ordinal, with a full aggregation window.
    pub month: i32,
}

/// Exact observations of a Gaussian VAR on a monthly grid.
///
/// The initial rows fix monthly states even for quarterly measurements.
/// Supply releases in the units of their aggregation rules and keep publication
/// days separate from month ordinals. See [`crate::mixed_var()`] for an example.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedVarSpec {
    /// Series in VAR and Cholesky order, each with an explicit measurement rule.
    pub series: Vec<FactorSeries>,
    /// Unsorted publication archive. Latest publication per cell at cutoff wins.
    pub releases: Vec<FactorRelease>,
    /// First month of the fixed initial history, equal to 3q + 2 at quarter end.
    pub first_month: i32,
    /// Last estimation month inclusive, including unreleased cells.
    pub last_month: i32,
    /// Inclusive publication day in days since 1970-01-01.
    pub cutoff: i32,
    /// Complete monthly values from the first month, date then series. Provide
    /// at least p initial rows within the grid. Rows after p also enter the
    /// parameter likelihood. Every fixed window must agree with any exact
    /// release selected for it.
    pub initial: Vec<f64>,
    /// Positive VAR order p in months.
    pub lags: usize,
    /// Include a separate constant in every monthly equation.
    pub intercept: bool,
    /// Positive number of additional months to forecast. Leave room in the
    /// month ordinal for the final response at `last_month + horizon + 1`.
    pub horizon: usize,
    /// Fixed coefficients or a Litterman prior on monthly coefficients.
    pub parameters: MixedVarParameters,
    /// Number of iterations discarded before recording results, default zero.
    #[serde(default)]
    pub burn_in: usize,
    /// Positive number of draws after burn-in.
    pub draws: usize,
    /// Seed for separate conditional path, parameter and prediction streams.
    pub seed: u32,
    /// Return full saved draws in addition to summaries, default false.
    #[serde(default)]
    pub retain_draws: bool,
    /// Optional target in the historical or forecast grid. Omit to skip the
    /// single-cell predictive summary while keeping the full paths of means.
    pub target: Option<MixedTarget>,
}

/// One posterior state and predictive path in original series units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedVarDraw {
    /// Monthly coefficients by equation, optional intercept then lag blocks.
    pub coefficients: Vec<f64>,
    /// Monthly innovation covariance in row-major order.
    pub covariance: Vec<f64>,
    /// Monthly history and stochastic forecast, date then series.
    pub monthly: Vec<f64>,
    /// Measurements of this path, null outside a complete eligible window.
    pub mapped: Vec<Option<f64>>,
}

/// Predictive summary for one publication at the information cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedNowcast {
    /// Target measured at its declared frequency.
    pub target: MixedTarget,
    /// Selected release ID if observed, null for an unreleased target.
    pub observed_id: Option<String>,
    /// Average of conditional predictions in published units.
    pub value: f64,
    /// Predictive variance in squared published units, combining the conditional
    /// Kalman variance and the dispersion of conditional means across draws.
    pub variance: f64,
    /// Empirical 5th, 50th and 95th percentiles in published units.
    pub quantiles: [f64; 3],
}

/// Conditional monthly paths and mapped structural responses at one vintage.
///
/// Use `months` for the path, its estimation prefix for `source_ids`, and
/// `response_months` for both response arrays. Their final month is one
/// month beyond the path because impact is indexed by horizon zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedVarFit {
    /// Series labels and measurement rules in column order.
    pub series: Vec<FactorSeries>,
    /// Inclusive information cutoff in days since 1970-01-01.
    pub cutoff: i32,
    /// Month ordinals, including the fixed history and H forecast months.
    pub months: Vec<i32>,
    /// Source IDs by estimation month then series, null for no visible release.
    pub source_ids: Vec<Option<String>>,
    /// Average conditional means in monthly units by month then series.
    pub monthly: Vec<f64>,
    /// Mapped means, null outside eligible dates or incomplete windows.
    pub mapped: Vec<Option<f64>>,
    /// Reference months `last_month + 1` through `last_month + 1 + H`, inclusive.
    pub response_months: Vec<i32>,
    /// Posterior mean Cholesky responses by horizon, response then shock.
    pub responses: Vec<f64>,
    /// Aggregated responses by horizon, response series, then shock. Horizon
    /// zero is the first month after the sample. Ineligible reference months
    /// are null and pre-impact changes contribute zero. Publication delays
    /// leave this grid unchanged.
    pub mapped_responses: Vec<Option<f64>>,
    /// Mean coefficient vector, equation-major with optional intercept first.
    pub coefficients: Vec<f64>,
    /// Posterior mean monthly innovation covariance, series by series in
    /// row-major order, in products of monthly units.
    pub covariance: Vec<f64>,
    /// Largest absolute release discrepancy across conditional paths in published units.
    pub max_release_error: f64,
    /// Number of posterior paths entering the summaries.
    pub draws: usize,
    /// Saved paths in post-burn-in iteration order, serialized as null in summary mode.
    pub retained: Option<Vec<MixedVarDraw>>,
    /// Requested target summary, absent if no target was requested.
    pub nowcast: Option<MixedNowcast>,
}
