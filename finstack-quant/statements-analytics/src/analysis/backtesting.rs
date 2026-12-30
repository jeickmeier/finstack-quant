//! Forecast backtesting and error metrics.
//!
//! This module provides tools to evaluate forecast accuracy by comparing
//! predicted values against actual outcomes using standard error metrics.

use finstack_quant_core::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use finstack_quant_statements::{Error, Result};

/// Forecast accuracy metrics.
///
/// Standard error metrics used to evaluate forecast quality by comparing
/// predictions against actual outcomes.
///
/// [`backtest_forecast`] only returns finite metrics, with an unavailable
/// `mape` or `smape` as `None` (JSON `null`). In the serde form a non-finite
/// `mae` or `rmse` on a hand-built value is written as the string `"nan"`,
/// `"inf"` or `"-inf"`, so the document round-trips; finite values are plain
/// numbers.
///
/// # Example
///
/// ```rust
/// # use finstack_quant_statements_analytics::analysis::backtest_forecast;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let actual = vec![100.0, 110.0, 105.0, 115.0];
/// let forecast = vec![98.0, 112.0, 104.0, 116.0];
///
/// let metrics = backtest_forecast(&actual, &forecast)?;
/// // Absolute errors 2,2,1,1. Only the square root needs rounding.
/// assert_eq!(metrics.mae,1.5);
/// assert!((metrics.rmse-1.5811388300841898).abs()<1e-12);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ForecastMetrics {
    /// Mean Absolute Error: average of |actual - forecast|
    ///
    /// Interpretation: Average magnitude of errors in the same units as the data.
    /// Lower is better. Not sensitive to outliers.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub mae: f64,

    /// Mean Absolute Percentage Error: average of |actual - forecast| / |actual| × 100
    ///
    /// Interpretation: Average error as a percentage. Scale-independent.
    /// Be cautious when actual values are near zero (can produce extreme values).
    /// The implementation treats `actual == 0` as a zero-weight
    /// term and excludes that sample from both the numerator and the count;
    /// [`ForecastMetrics::mape_effective_n`] records how many samples were
    /// used so callers can tell a low MAPE from a MAPE that was computed on
    /// very few points. Very small non-zero actuals can still dominate the
    /// metric. If `mape_effective_n == 0`, `mape` is `None`; prefer
    /// [`ForecastMetrics::smape`] in that case.
    /// Lower is better.
    pub mape: Option<f64>,

    /// Number of samples that actually contributed to MAPE (i.e. had
    /// `actual != 0`). Always `<= n`.
    pub mape_effective_n: usize,

    /// Symmetric Mean Absolute Percentage Error:
    /// `mean( |a - f| / ((|a| + |f|) / 2) ) × 100`.
    ///
    /// Bounded in `[0, 200]` for available observations. Preferred over MAPE
    /// when the actual series contains zeros or near-zeros. Terms whose
    /// denominator is exactly zero are skipped. Returns `None` when
    /// every denominator is zero.
    pub smape: Option<f64>,

    /// Root Mean Squared Error: sqrt(average((actual - forecast)²))
    ///
    /// Interpretation: Penalizes larger errors more heavily than MAE.
    /// Same units as the data. Always >= MAE.
    /// Lower is better.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub rmse: f64,

    /// Number of data points used in the calculation
    pub n: usize,
}

impl finstack_quant_core::wire::NonFiniteFields for ForecastMetrics {
    const NON_FINITE_FIELDS: &'static [&'static str] = &["mae", "rmse"];
}

impl ForecastMetrics {
    /// Format metrics as a human-readable string.
    ///
    /// # Example
    ///
    /// ```rust
    /// # use finstack_quant_statements_analytics::analysis::ForecastMetrics;
    /// let metrics = ForecastMetrics {
    ///     mae: 2.5,
    ///     mape: Some(3.7),
    ///     mape_effective_n: 10,
    ///     smape: Some(3.5),
    ///     rmse: 3.2,
    ///     n: 10,
    /// };
    /// println!("{}", metrics.summary());
    /// ```
    pub fn summary(&self) -> String {
        let mape_str = self
            .mape
            .map_or_else(|| "n/a".to_string(), |v| format!("{v:.2}%"));
        let smape_str = self
            .smape
            .map_or_else(|| "n/a".to_string(), |v| format!("{v:.2}%"));
        format!(
            "MAE: {:.2}, MAPE: {} (eff_n={}), sMAPE: {}, RMSE: {:.2} (n={})",
            self.mae, mape_str, self.mape_effective_n, smape_str, self.rmse, self.n
        )
    }

    /// Export all forecast metrics as a two-column `(metric, forecast_metrics)` table.
    ///
    /// Rows are ordered `mae`, `mape`, `mape_effective_n`, `smape`, `rmse`, `n`.
    /// Unavailable percentage metrics (`None`) are exported as nulls.
    ///
    /// # Errors
    ///
    /// Returns a table-construction error if envelope validation fails.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let metrics = ["mae", "mape", "mape_effective_n", "smape", "rmse", "n"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let values = vec![
            Some(self.mae),
            self.mape,
            Some(self.mape_effective_n as f64),
            self.smape,
            Some(self.rmse),
            Some(self.n as f64),
        ];
        TableEnvelope::new(
            vec![
                TableColumn::new("metric", TableColumnData::String(metrics))
                    .with_role(TableColumnRole::Index),
                TableColumn::new("forecast_metrics", TableColumnData::NullableFloat64(values))
                    .with_role(TableColumnRole::Measure),
            ],
            Default::default(),
        )
    }
}

/// Compute forecast error metrics by comparing actual vs forecast values.
///
/// # Arguments
///
/// * `actual` - Non-empty finite observed values in consistent units. Negative
///   observations are accepted; only exact zeros do not contribute to MAPE.
/// * `forecast` - Finite predictions in the same units, aligned one-for-one with
///   `actual` and of equal length.
///
/// # Returns
///
/// [`ForecastMetrics`] containing MAE and RMSE in input units and optional
/// MAPE/sMAPE in percent. Percentage metrics are `None` when no sample has an
/// eligible denominator; JSON serializes those values as `null`.
///
/// # Errors
///
/// Returns an error if:
/// - Arrays have different lengths
/// - Arrays are empty
/// - Either array contains a non-finite value
/// - Metric arithmetic overflows to a non-finite value
///
/// # Example
///
/// ```rust
/// # use finstack_quant_statements_analytics::analysis::backtest_forecast;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let actual = vec![100.0, 110.0, 105.0, 115.0];
/// let forecast = vec![98.0, 112.0, 104.0, 116.0];
///
/// let metrics = backtest_forecast(&actual, &forecast)?;
///
/// println!("Forecast accuracy: {}", metrics.summary());
/// // Absolute errors 2,2,1,1. Only the square root needs rounding.
/// assert_eq!(metrics.mae,1.5);
/// assert!((metrics.rmse-1.5811388300841898).abs()<1e-12);
/// # Ok(())
/// # }
/// ```
pub fn backtest_forecast(actual: &[f64], forecast: &[f64]) -> Result<ForecastMetrics> {
    if actual.len() != forecast.len() {
        return Err(Error::forecast(format!(
            "Actual and forecast arrays must have same length: {} vs {}",
            actual.len(),
            forecast.len()
        )));
    }

    if actual.is_empty() {
        return Err(Error::forecast("Cannot compute metrics on empty arrays"));
    }
    if actual.iter().chain(forecast).any(|v| !v.is_finite()) {
        return Err(Error::forecast("Actual and forecast values must be finite"));
    }

    let n = actual.len();

    let errors: Vec<f64> = actual
        .iter()
        .zip(forecast.iter())
        .map(|(a, f)| a - f)
        .collect();
    if errors.iter().any(|e| !e.is_finite()) {
        return Err(Error::forecast("Forecast metric arithmetic overflowed"));
    }
    let abs_errors: Vec<f64> = errors.iter().map(|e| e.abs()).collect();

    // Mean Absolute Error
    let mae = finstack_quant_core::math::stats::mean(&abs_errors)
        .map_err(|_| Error::forecast("Forecast metric arithmetic overflowed"))?
        .unwrap_or(0.0);

    // Mean Absolute Percentage Error (excludes exact-zero actuals).
    let (mape_sum, mape_effective_n) =
        actual
            .iter()
            .zip(forecast.iter())
            .fold((0.0_f64, 0_usize), |(sum, count), (a, f)| {
                if *a == 0.0 {
                    (sum, count)
                } else {
                    (sum + ((a - f).abs() / a.abs()) * 100.0, count + 1)
                }
            });
    let mape = (mape_effective_n > 0).then(|| mape_sum / mape_effective_n as f64);

    // Symmetric MAPE: well-defined even when some `a` are zero, so we
    // report it alongside MAPE as a second-line defence. Skip terms
    // where both `a` and `f` are exactly zero (no information).
    let (smape_sum, smape_count) =
        actual
            .iter()
            .zip(forecast.iter())
            .fold((0.0_f64, 0_usize), |(sum, count), (a, f)| {
                let scale = a.abs().max(f.abs());
                if scale == 0.0 {
                    (sum, count)
                } else {
                    // Scale first so even half a subnormal magnitude is retained.
                    let denom = a.abs() / scale + f.abs() / scale;
                    (sum + ((a - f).abs() / scale / denom) * 200.0, count + 1)
                }
            });
    let smape = (smape_count > 0).then(|| smape_sum / smape_count as f64);

    // Root Mean Squared Error
    let rmse = finstack_quant_core::math::summation::scaled_rms(&errors)
        .map_err(|_| Error::forecast("Forecast metric arithmetic overflowed"))?;
    if !mae.is_finite()
        || !rmse.is_finite()
        || mape.is_some_and(|v| !v.is_finite())
        || smape.is_some_and(|v| !v.is_finite())
    {
        return Err(Error::forecast("Forecast metric arithmetic overflowed"));
    }

    Ok(ForecastMetrics {
        mae,
        mape,
        mape_effective_n,
        smape,
        rmse,
        n,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::wire::NonFiniteFields;

    /// `NON_FINITE_FIELDS` names exactly the keys that serialize as sentinel
    /// strings when every `f64` metric is NaN.
    #[test]
    fn non_finite_fields_match_the_serde_attributes() {
        let metrics = ForecastMetrics {
            mae: f64::NAN,
            mape: None,
            mape_effective_n: 0,
            smape: None,
            rmse: f64::NAN,
            n: 0,
        };
        let json = serde_json::to_value(&metrics).expect("serialize");
        let mut sentinels: Vec<&str> = json
            .as_object()
            .expect("object")
            .iter()
            .filter(|(_, value)| value.is_string())
            .map(|(key, _)| key.as_str())
            .collect();
        sentinels.sort_unstable();
        let mut expected = ForecastMetrics::NON_FINITE_FIELDS.to_vec();
        expected.sort_unstable();
        assert_eq!(sentinels, expected);
    }

    /// An unavailable MAPE (every actual at zero) is `None` and writes JSON
    /// `null`; the serde form round-trips.
    #[test]
    fn unavailable_mape_round_trips_through_json_as_null() {
        let metrics = backtest_forecast(&[0.0, 0.0], &[1.0, 2.0]).expect("metrics");
        assert_eq!(metrics.mape, None);
        let json = serde_json::to_value(&metrics).expect("serialize");
        assert!(json["mape"].is_null());
        assert_eq!(json["mae"], serde_json::json!(1.5));
        let back: ForecastMetrics = serde_json::from_value(json).expect("null deserializes");
        assert_eq!(back, metrics);
    }

    #[test]
    fn test_perfect_forecast() {
        let actual = vec![100.0, 110.0, 120.0];
        let forecast = vec![100.0, 110.0, 120.0];

        let metrics = backtest_forecast(&actual, &forecast).expect("test should succeed");

        assert_eq!(metrics.mae, 0.0);
        assert_eq!(metrics.mape, Some(0.0));
        assert_eq!(metrics.rmse, 0.0);
        assert_eq!(metrics.n, 3);
    }

    #[test]
    fn test_constant_error() {
        let actual = vec![100.0, 110.0, 120.0];
        let forecast = vec![98.0, 108.0, 118.0]; // Consistently 2.0 low

        let metrics = backtest_forecast(&actual, &forecast).expect("test should succeed");

        assert!((metrics.mae - 2.0).abs() < 1e-10);
        assert!((metrics.rmse - 2.0).abs() < 1e-10); // Constant error: RMSE = MAE
    }

    #[test]
    fn test_rmse_greater_than_mae_with_outliers() {
        let actual = vec![100.0, 100.0, 100.0, 100.0];
        let forecast = vec![101.0, 101.0, 101.0, 110.0]; // One large error

        let metrics = backtest_forecast(&actual, &forecast).expect("test should succeed");

        // MAE: (1+1+1+10)/4 = 3.25
        assert!((metrics.mae - 3.25).abs() < 1e-10);

        // RMSE penalizes the large error more: sqrt((1+1+1+100)/4) = sqrt(25.75) ≈ 5.07
        assert!(metrics.rmse > metrics.mae);
        assert!((metrics.rmse - 5.07444578254611).abs() < 1e-10);
    }

    #[test]
    fn test_mape_calculation() {
        let actual = vec![100.0, 200.0];
        let forecast = vec![90.0, 180.0]; // 10% and 10% errors

        let metrics = backtest_forecast(&actual, &forecast).expect("test should succeed");

        // MAPE: (10/100 + 20/200) * 100 / 2 = (0.1 + 0.1) * 100 / 2 = 10.0
        assert!((metrics.mape.expect("MAPE available") - 10.0).abs() < 1e-10);
    }

    #[test]
    fn percentages_retain_subnormal_actuals() {
        let tiny = f64::from_bits(1);
        let metrics = backtest_forecast(&[tiny, 0.0], &[0.0, 0.0]).expect("finite errors");
        assert_eq!(metrics.mape_effective_n, 1);
        assert_eq!(metrics.mape, Some(100.0));
        assert_eq!(metrics.smape, Some(200.0));
    }

    #[test]
    fn test_near_zero_actuals_handled() {
        let actual = vec![0.001, 100.0];
        let forecast = vec![1.0, 110.0]; // Large error on near-zero value

        // Should not panic or produce inf/nan
        let metrics = backtest_forecast(&actual, &forecast).expect("test should succeed");
        // 0.001 exceeds the zero cutoff. Its error is 99,900%.
        assert_eq!(metrics.mape_effective_n, 2);
        assert!((metrics.mape.unwrap() - 49955.0).abs() < 1e-10);
        assert!((metrics.mae - 5.4995).abs() < 1e-12);
        assert!((metrics.rmse - 7.106264876853381).abs() < 1e-12);
    }

    #[test]
    fn test_extreme_and_zero_forecast_errors_scale_cleanly() {
        for mag in [1.0e-240, 1.0e-200, 1.0e200, 1.0e240, 0.0] {
            let metrics = backtest_forecast(&[0.0], &[mag]).expect("scaled error should succeed");
            assert_eq!(metrics.mae, mag);
            assert_eq!(metrics.rmse, mag);
        }
    }
}
