//! Cross-sectional statistical analysis for peer sets.
//!
//! Pure functions on `&[f64]` slices consistent with the `analytics` crate
//! style. Provides descriptive statistics, percentile ranking, z-scores,
//! and single-factor OLS regression for fair-value estimation.

use finstack_quant_core::math::stats::{OnlineCovariance, OnlineStats, mean, quantile_sorted};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use serde::{Deserialize, Serialize};

/// Descriptive statistics for a peer set metric.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PeerStats {
    /// Number of observations.
    pub count: usize,
    /// Arithmetic mean.
    pub mean: f64,
    /// Median (50th percentile).
    pub median: f64,
    /// Sample standard deviation.
    pub std_dev: f64,
    /// Minimum value.
    pub min: f64,
    /// Maximum value.
    pub max: f64,
    /// 25th percentile.
    pub q1: f64,
    /// 75th percentile.
    pub q3: f64,
    /// Interquartile range (`q3 - q1`).
    pub iqr: f64,
}

impl PeerStats {
    /// Export peer statistics as one row, with nonfinite values represented as null.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the observation count does not fit in an Int64 column.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let count = i64::try_from(self.count).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "column 'count' expected int64 or null, got {}",
                self.count
            ))
        })?;
        let count_column =
            TableColumn::new("count", TableColumnData::NullableInt64(vec![Some(count)]));
        let mut columns: Vec<_> = [
            ("mean", self.mean),
            ("median", self.median),
            ("std_dev", self.std_dev),
            ("min", self.min),
            ("max", self.max),
            ("q1", self.q1),
            ("q3", self.q3),
            ("iqr", self.iqr),
        ]
        .into_iter()
        .map(|(name, value)| {
            TableColumn::new(
                name,
                TableColumnData::NullableFloat64(vec![value.is_finite().then_some(value)]),
            )
        })
        .collect();
        columns.insert(0, count_column);
        TableEnvelope::new(columns, Default::default())
    }
}

/// Compute descriptive statistics on a slice of values.
///
/// Non-finite inputs (NaN, ±inf) are filtered out before computation so a
/// single bad observation cannot poison the mean and standard deviation;
/// `count` reflects the number of finite observations used.
///
/// Returns `None` if no finite values remain or a computed statistic is
/// non-finite. The slice is not modified;
/// an internal sorted copy is used for percentile computations.
///
/// # Arguments
///
/// * `values` - Peer metric observations; NaN and infinite entries are ignored
///   before calculating descriptive statistics.
pub fn peer_stats(values: &[f64]) -> Option<PeerStats> {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return None;
    }
    let mut sorted = finite.clone();
    sorted.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let n = sorted.len();
    let m = mean(&finite).ok()??;
    let median = quantile_sorted(&sorted, 0.50).ok()??;
    let q1 = quantile_sorted(&sorted, 0.25).ok()??;
    let q3 = quantile_sorted(&sorted, 0.75).ok()??;

    let mut os = OnlineStats::new();
    for &v in &finite {
        os.update(v).ok()?;
    }

    let stats = PeerStats {
        count: n,
        mean: m,
        median,
        std_dev: os.get_std_dev().ok()?.unwrap_or(0.0),
        min: sorted[0],
        max: sorted[n - 1],
        q1,
        q3,
        iqr: q3 - q1,
    };
    [
        stats.mean,
        stats.median,
        stats.std_dev,
        stats.min,
        stats.max,
        stats.q1,
        stats.q3,
        stats.iqr,
    ]
    .iter()
    .all(|value| value.is_finite())
    .then_some(stats)
}

/// Percentile rank of `value` within a peer set (0.0 = lowest, 1.0 = highest).
///
/// Whether a high rank means rich or cheap depends on the metric's sign
/// convention (spread-like: high = cheap; multiple-like: high = rich).
///
/// Uses the "percentage of values less than or equal" convention.
/// The input `values` slice need not be sorted. Non-finite peer values
/// are ignored.
///
/// Returns `None` if no finite peer values remain or `value` is non-finite.
///
/// # Arguments
///
/// * `values` - Peer observations used as the finite comparison universe.
/// * `value` - Subject value whose inclusive percentile rank is required.
pub fn percentile_rank(values: &[f64], value: f64) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let total = values.iter().filter(|v| v.is_finite()).count();
    if total == 0 {
        return None;
    }
    let count_le = values
        .iter()
        .filter(|&&v| v.is_finite() && v <= value)
        .count();
    Some(count_le as f64 / total as f64)
}

/// Z-score of `value` relative to the peer distribution.
///
/// Non-finite peer values are ignored so they cannot poison the mean
/// and standard deviation.
///
/// Returns `None` if fewer than 2 finite values, standard deviation is
/// zero, or an input subject/computed result is non-finite.
///
/// # Arguments
///
/// * `values` - Peer observations used to calculate finite mean and sample
///   standard deviation.
/// * `value` - Subject value to standardize against the peer distribution.
pub fn z_score(values: &[f64], value: f64) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let mut os = OnlineStats::new();
    for &v in values {
        if v.is_finite() {
            os.update(v).ok()?;
        }
    }
    if os.get_count() < 2 {
        return None;
    }
    let sd = os.get_std_dev().ok()??;
    if !sd.is_finite() || sd < 1e-15 {
        return None;
    }
    let m = os.get_mean().ok()??;
    let score = (value - m) / sd;
    score.is_finite().then_some(score)
}

/// OLS regression result for fair-value estimation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RegressionResult {
    /// Intercept (alpha).
    pub intercept: f64,
    /// Slope coefficient (beta).
    pub slope: f64,
    /// R-squared goodness of fit.
    pub r_squared: f64,
    /// Fitted (fair) value for the subject.
    pub fitted_value: f64,
    /// Residual: actual - fitted. Positive = cheap, negative = rich.
    pub residual: f64,
    /// Number of observations used.
    pub n: usize,
}

impl RegressionResult {
    /// Export the fitted regression as one row, with nonfinite values represented as null.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the observation count does not fit in an Int64 column.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let count = i64::try_from(self.n).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "column 'n' expected int64 or null, got {}",
                self.n
            ))
        })?;
        let count_column = TableColumn::new("n", TableColumnData::NullableInt64(vec![Some(count)]));
        let mut columns: Vec<_> = [
            ("intercept", self.intercept),
            ("slope", self.slope),
            ("r_squared", self.r_squared),
            ("fitted_value", self.fitted_value),
            ("residual", self.residual),
        ]
        .into_iter()
        .map(|(name, value)| {
            TableColumn::new(
                name,
                TableColumnData::NullableFloat64(vec![value.is_finite().then_some(value)]),
            )
        })
        .collect();
        columns.push(count_column);
        TableEnvelope::new(columns, Default::default())
    }
}

/// Single-factor OLS regression of `y_values` on `x_values`, evaluated at `subject_x`.
///
/// Typical usage: regress OAS spread (y) against leverage (x) across
/// peers, then evaluate the fitted spread for the subject's leverage to
/// determine if it trades rich or cheap to the regression line.
///
/// Uses `OnlineCovariance` for numerically stable single-pass computation.
///
/// Requires at least 3 data points. Returns `None` if the regression
/// cannot be computed: unequal lengths, non-finite inputs or outputs, or
/// zero variance in x.
///
/// # Arguments
///
/// * `x_values` - Peer explanatory-variable observations, aligned by index
///   with `y_values`.
/// * `y_values` - Peer dependent-variable observations, aligned by index with
///   `x_values`.
/// * `subject_x` - Subject explanatory-variable value at which the fair value
///   is fitted.
/// * `subject_y` - Observed subject dependent-variable value used to calculate
///   the rich/cheap residual.
pub fn regression_fair_value(
    x_values: &[f64],
    y_values: &[f64],
    subject_x: f64,
    subject_y: f64,
) -> Option<RegressionResult> {
    let n = x_values.len();
    if n != y_values.len()
        || n < 3
        || !subject_x.is_finite()
        || !subject_y.is_finite()
        || x_values
            .iter()
            .chain(y_values)
            .any(|value| !value.is_finite())
    {
        return None;
    }

    // OnlineCovariance.get_optimal_beta() returns Cov(X,Y)/Var(Y), so pass
    // (y_i, x_i) to get slope = Cov(Y,X)/Var(X).
    let mut oc = OnlineCovariance::new();
    for (x, y) in x_values.iter().zip(y_values) {
        oc.update(*y, *x).ok()?;
    }

    let var_y = oc.get_variance_y().ok()??;
    if !var_y.is_finite() || var_y <= 0.0 {
        return None;
    }
    let slope = oc.get_optimal_beta().ok()??;
    let intercept = oc.get_mean_x().ok()?? - slope * oc.get_mean_y().ok()??;
    let corr = oc.get_correlation().ok()?.unwrap_or(0.0);
    let r_squared = corr * corr;
    let fitted_value = intercept + slope * subject_x;
    let residual = subject_y - fitted_value;

    if [slope, intercept, r_squared, fitted_value, residual]
        .iter()
        .any(|value| !value.is_finite())
    {
        return None;
    }
    Some(RegressionResult {
        intercept,
        slope,
        r_squared,
        fitted_value,
        residual,
        n,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_extreme_inputs_cannot_return_non_finite_statistics() {
        assert!(peer_stats(&[-f64::MAX, f64::MAX]).is_none());
        assert!(z_score(&[-f64::MAX, f64::MAX], 0.0).is_none());
    }
}
