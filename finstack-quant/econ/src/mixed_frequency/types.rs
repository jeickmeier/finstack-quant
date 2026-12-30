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
        /// Positive definite monthly innovation covariance, row-major.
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
    /// Exact declared series name.
    pub name: String,
    /// Grid or future month ordinal, with a full aggregation window.
    pub month: i32,
}

/// Exact observations of a Gaussian VAR on a monthly grid.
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
    /// at least p initial rows. Rows after p also enter the parameter likelihood.
    pub initial: Vec<f64>,
    /// Positive VAR order p in months.
    pub lags: usize,
    /// Include a separate constant in every monthly equation.
    pub intercept: bool,
    /// Positive number of additional months to forecast.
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
    /// Optionally summarize the predictive distribution for a mapped cell.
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
    /// Response dates, impact at the first future month through horizon H.
    pub response_months: Vec<i32>,
    /// Posterior mean Cholesky responses by horizon, response then shock.
    pub responses: Vec<f64>,
    /// Corresponding measurements on publication dates, null between releases.
    /// Pre-impact changes in the response are zero.
    pub mapped_responses: Vec<Option<f64>>,
    /// Mean coefficient vector, equation-major with optional intercept first.
    pub coefficients: Vec<f64>,
    /// Mean innovation covariance, row-major.
    pub covariance: Vec<f64>,
    /// Largest absolute release discrepancy across conditional paths in published units.
    pub max_release_error: f64,
    /// Number of posterior paths entering the summaries.
    pub draws: usize,
    /// Saved paths in iteration order, omitted in summary mode.
    pub retained: Option<Vec<MixedVarDraw>>,
    /// Requested target summary, absent if no target was requested.
    pub nowcast: Option<MixedNowcast>,
}
