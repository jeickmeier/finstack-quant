use crate::{
    SarimaCriterion, SarimaFit, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch, SarimaTerm,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Decomposition of regression-adjusted observations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonalMethod {
    /// X-11 moving averages with model-based or asymmetric endpoints.
    X11,
    /// Canonical SEATS extraction with diffuse initial trend and seasonal levels.
    Seats,
}

/// Transformation before regression and decomposition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonalTransform {
    /// Work in observed units.
    Additive,
    /// Work in natural logarithms and return multiplicative factors.
    Log,
    /// Compare level and log likelihoods on the observed scale when all levels are positive.
    Auto,
}

/// How observed components combine on the original scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonalScale {
    /// Add effects in observation units.
    Additive,
    /// Multiply positive trend levels and dimensionless factors.
    Multiplicative,
}

/// Regressors derived from the Gregorian calendar for flow series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalCalendar {
    /// Monday through Saturday counts minus the Sunday count, in weekday order.
    pub trading_days: bool,
    /// Include February day count less 28.25 in the period containing February.
    pub leap_year: bool,
    /// Number of days immediately preceding Easter Sunday, from one through 25.
    pub easter_days: Option<usize>,
}

/// Intervention profile on transformed levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonalKind {
    /// A pulse at the event date.
    AdditiveOutlier,
    /// A permanent step beginning at the event date.
    LevelShift,
    /// A pulse followed by geometric decay.
    TemporaryChange,
}

/// Dated deterministic effect in the level regression.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalIntervention {
    /// Gregorian year of the first affected observation.
    pub year: i32,
    /// One-based month or quarter within that year.
    pub period: usize,
    /// Shape of the intervention.
    pub kind: SeasonalKind,
    /// Per-period retention in (0,1), required only for temporary changes.
    pub decay: Option<f64>,
}

/// Iterative conditional innovation screening with a full refit after each inclusion.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalDetection {
    /// Minimum absolute standardized innovation score, strictly positive.
    pub threshold: f64,
    /// Maximum number of newly selected intervention dates.
    pub limit: usize,
    /// Retention in (0,1) for the temporary-change candidates.
    pub decay: f64,
}

/// Specification for one consecutive flow series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalSpec {
    /// At least four years of finite consecutive levels in observation units.
    pub y: Vec<f64>,
    /// Observations per Gregorian year, either four or twelve.
    pub period: usize,
    /// Gregorian year of the first observation.
    pub start_year: i32,
    /// One-based quarter or month of the first observation.
    pub start_period: usize,
    /// Requested decomposition. An unsuccessful extraction reports a diagnostic.
    pub method: SeasonalMethod,
    /// Transformation of original levels before fitting.
    pub transform: SeasonalTransform,
    /// Explicit candidates. An empty list compares the four airline submodels with
    /// ordinary and seasonal differencing and zero or one MA lag in each factor.
    pub orders: Vec<SarimaOrder>,
    /// Optional HEGY and KPSS selection. Candidate differences then specify
    /// upper bounds. Incompatible with fixed parameters.
    pub differencing: Option<crate::SarimaDifferencing>,
    /// Optional X-11 controls. Omission uses symmetric 3×5 and Henderson
    /// 5 quarterly or 13 monthly with no irregular downweighting.
    pub x11: Option<X11Spec>,
    /// Conditional, exact or conditional-start Gaussian estimation.
    pub estimation: SarimaMethod,
    /// SARIMA constant convention on transformed data.
    pub term: SarimaTerm,
    /// Grid search or stepwise search from the first candidate.
    pub search: SarimaSearch,
    /// Information criterion minimized across candidate orders.
    pub criterion: SarimaCriterion,
    /// Optional fixed model for one order and explicit transformation without detection.
    pub fixed: Option<SarimaFixed>,
    /// Optional calendar columns before any intervention regressors.
    pub calendar: Option<SeasonalCalendar>,
    /// Events in coefficient order, with unique in-sample dates.
    pub interventions: Vec<SeasonalIntervention>,
    /// Optional automatic intervention search after transformation selection.
    pub detect: Option<SeasonalDetection>,
    /// Number of chronological forecasts and backcasts, at least one.
    pub horizon: usize,
    /// Also estimate on the prefix ending one year earlier, requiring five years.
    pub revise: bool,
}

/// Aligned decomposition supplied for reconstruction on the original scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalReconstructionSpec {
    /// Addition in observed units or multiplication by positive factors.
    pub scale: SeasonalScale,
    /// Nonempty trend levels in chronological order.
    pub trend: Vec<f64>,
    /// Periodic component in level units or as a positive factor.
    pub seasonal: Vec<f64>,
    /// Irregular component in level units or as a positive factor.
    pub irregular: Vec<f64>,
    /// Optional calendar adjustment, default zero for addition and one for multiplication.
    pub calendar: Option<Vec<f64>>,
}

/// Reconstructed observations and adjusted levels in chronological order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalComponents {
    /// Combination rule for each row.
    pub scale: SeasonalScale,
    /// Trend in observed units, including permanent shifts.
    pub trend: Vec<f64>,
    /// Periodic component in observation units or positive factors.
    pub seasonal: Vec<f64>,
    /// Residual component including pulses and temporary effects.
    pub irregular: Vec<f64>,
    /// Trading-day, leap-year and Easter effects.
    pub calendar: Vec<f64>,
    /// Recombined observations in original level units.
    pub original: Vec<f64>,
    /// Trend and irregular components combined, without calendar or seasonal effects.
    pub adjusted: Vec<f64>,
}

/// Transformation comparison on the original measurement scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalChoice {
    /// Candidate transformation.
    pub transform: SeasonalTransform,
    /// Best SARIMA order before any automatic interventions.
    pub order: Option<SarimaOrder>,
    /// Maximized log likelihood including the log-transform Jacobian.
    pub log_likelihood: Option<f64>,
    /// Reason for an unavailable candidate.
    pub diagnostic: Option<String>,
}

/// Change over the last common year after appending one year of new data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalRevision {
    /// Zero-based index of the first comparison in the original sample.
    pub start: usize,
    /// Selected transformation of the earlier vintage.
    pub transform: SeasonalTransform,
    /// Earlier order after repeating the specified search.
    pub order: SarimaOrder,
    /// Earlier adjusted levels in original units over the last common year.
    pub previous: Vec<f64>,
    /// Full-sample adjusted levels minus earlier adjusted levels in original units.
    pub difference: Vec<f64>,
}

/// Regression, decomposition and endpoint revision evidence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeasonalFit {
    /// Number of original levels.
    pub n_obs: usize,
    /// Observations per year.
    pub period: usize,
    /// Year of the first input level.
    pub start_year: i32,
    /// One-based month or quarter of the first input level.
    pub start_period: usize,
    /// Requested extraction method.
    pub requested: SeasonalMethod,
    /// Method actually applied, absent on extraction failure.
    pub method: Option<SeasonalMethod>,
    /// Chosen transformation, always additive or log.
    pub transform: SeasonalTransform,
    /// Candidate transformation likelihoods and failures.
    pub choices: Vec<SeasonalChoice>,
    /// Underlying model on the transformed scale, including the internal filter extension.
    pub model: SarimaFit,
    /// Regression labels in coefficient order.
    pub regressors: Vec<String>,
    /// Explicit interventions followed by detected events in selection order.
    pub interventions: Vec<SeasonalIntervention>,
    /// Observations after transformation and regression removal.
    pub preadjusted: Vec<f64>,
    /// Model predictions following the sample in original units, medians for log fits.
    pub forecasts: Vec<f64>,
    /// Predictions preceding the sample in chronological order, medians for log fits.
    pub backcasts: Vec<f64>,
    /// Original-scale components, absent when the selected decomposition failed.
    pub components: Option<SeasonalComponents>,
    /// Actual X-11 filter spans, endpoint choice and irregular weights.
    pub x11: Option<X11Diagnostics>,
    /// Failure of extraction or revision analysis, absent on success.
    pub diagnostic: Option<String>,
    /// Endpoint comparison when requested and both fits succeeded.
    pub revision: Option<SeasonalRevision>,
}

/// Seasonal and trend filters, endpoint treatment and irregular weighting.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct X11Spec {
    /// Use asymmetric Musgrave endpoint weights on observed data. Otherwise
    /// complete the symmetric filters with regression-based predictions.
    pub asymmetric: bool,
    /// Second span in the final 3×k seasonal average, 3, 5 or 9.
    /// Omit to select using moving seasonality ratios.
    pub seasonal_span: Option<usize>,
    /// Final Henderson length, 5 or 7 quarterly and 9, 13 or 23 monthly.
    /// Omit to select from irregular-to-trend movements.
    pub trend_span: Option<usize>,
    /// Lower and upper irregular standard deviation limits, positive and
    /// strictly increasing. Omit to skip extreme-value weighting.
    pub sigma: Option<[f64; 2]>,
}

/// X-11 decisions before restoring regression effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct X11Diagnostics {
    /// Whether endpoints used asymmetric filters on observed data.
    pub asymmetric: bool,
    /// Selected final seasonal span k in the 3×k filter.
    pub seasonal_span: usize,
    /// Selected final Henderson length in periods.
    pub trend_span: usize,
    /// Moving seasonality ratio used for selection, absent for fixed
    /// controls or zero seasonal movement.
    pub msr: Option<f64>,
    /// Irregular-to-trend movement ratio, absent for a fixed span or zero trend movement.
    pub ic_ratio: Option<f64>,
    /// Final extreme-value weights, one per observation. One retains the observation.
    pub weights: Vec<f64>,
}
