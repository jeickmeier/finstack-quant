//! Tests for forecast backtesting and error metrics.

use finstack_quant_statements_analytics::analysis::{ForecastMetrics, backtest_forecast};

// Independent sample means of absolute, squared and percentage errors.
// MAPE uses absolute actuals, sMAPE the mean of both magnitudes.
const METRICS_TOLERANCE: f64 = 1e-10;

fn assert_close(actual: f64, expected: f64, tolerance: f64, message: &str) {
    let diff = (actual - expected).abs();
    assert!(
        diff < tolerance,
        "{}: expected {}, got {} (diff: {}, tolerance: {})",
        message,
        expected,
        actual,
        diff,
        tolerance
    );
}

// Basic Metrics Tests

#[test]
fn test_backtest_perfect_forecast() {
    let actual = vec![100.0, 110.0, 120.0, 130.0];
    let forecast = vec![100.0, 110.0, 120.0, 130.0];

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_eq!(metrics.mae, 0.0);
    assert_eq!(metrics.mape, Some(0.0));
    assert_eq!(metrics.rmse, 0.0);
    assert_eq!(metrics.n, 4);
}

#[test]
fn test_backtest_constant_bias() {
    let actual = vec![100.0, 110.0, 120.0];
    let forecast = vec![95.0, 105.0, 115.0]; // Consistently 5.0 low

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_close(metrics.mae, 5.0, METRICS_TOLERANCE, "MAE should be 5.0");
    assert_close(
        metrics.rmse,
        5.0,
        METRICS_TOLERANCE,
        "RMSE should equal MAE for constant error",
    );
}

#[test]
fn test_backtest_mae_vs_rmse() {
    let actual = vec![100.0, 100.0, 100.0, 100.0];
    let forecast = vec![99.0, 99.0, 99.0, 90.0]; // One large error

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    // MAE: (1+1+1+10)/4 = 3.25
    assert_close(metrics.mae, 3.25, METRICS_TOLERANCE, "MAE calculation");

    // RMSE: sqrt((1+1+1+100)/4) = sqrt(25.75) ≈ 5.074
    assert!(
        metrics.rmse > metrics.mae,
        "RMSE should be > MAE with outliers"
    );
    assert_close(metrics.rmse, 5.074, 0.01, "RMSE calculation");
}

#[test]
fn test_backtest_mape_calculation() {
    let actual = vec![100.0, 200.0, 50.0];
    let forecast = vec![110.0, 180.0, 55.0];

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    // MAPE: ((10/100 + 20/200 + 5/50) / 3) * 100 = ((0.1 + 0.1 + 0.1) / 3) * 100 = 10.0
    assert_close(
        metrics.mape.unwrap(),
        10.0,
        METRICS_TOLERANCE,
        "MAPE calculation",
    );
}

// Edge Cases

#[test]
fn test_backtest_single_datapoint() {
    let actual = vec![100.0];
    let forecast = vec![95.0];

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_eq!(metrics.mae, 5.0);
    assert_eq!(metrics.rmse, 5.0);
    assert_close(
        metrics.mape.unwrap(),
        5.0,
        METRICS_TOLERANCE,
        "MAPE for single point",
    );
    assert_eq!(metrics.n, 1);
}

#[test]
fn test_backtest_negative_values() {
    let actual = vec![-100.0, -110.0, -120.0];
    let forecast = vec![-95.0, -115.0, -118.0];

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_close(metrics.mae, 4.0, METRICS_TOLERANCE, "mae");
    assert_close(metrics.rmse, 4.242640687119285, METRICS_TOLERANCE, "rmse");
    assert_close(
        metrics.mape.unwrap(),
        3.7373737373737375,
        METRICS_TOLERANCE,
        "mape",
    );
    assert_close(
        metrics.smape.unwrap(),
        3.751107280519045,
        METRICS_TOLERANCE,
        "smape",
    );
}

#[test]
fn test_backtest_near_zero_actuals() {
    let actual = vec![0.001, 100.0, 200.0];
    let forecast = vec![10.0, 110.0, 210.0];

    // Should not panic or produce inf/nan despite near-zero actual
    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_close(metrics.mae, 9.999666666666666, METRICS_TOLERANCE, "mae");
    assert_close(metrics.rmse, 9.999666677778148, METRICS_TOLERANCE, "rmse");
    assert_close(metrics.mape.unwrap(), 333305.0, METRICS_TOLERANCE, "mape");
    assert_close(
        metrics.smape.unwrap(),
        71.45395410129913,
        METRICS_TOLERANCE,
        "smape",
    );
}

// Error Cases

#[test]
fn test_backtest_length_mismatch_error() {
    let actual = vec![100.0, 110.0];
    let forecast = vec![100.0];

    let result = backtest_forecast(&actual, &forecast);
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("same length"));
}

#[test]
fn test_backtest_empty_arrays_error() {
    let actual: Vec<f64> = vec![];
    let forecast: Vec<f64> = vec![];

    let result = backtest_forecast(&actual, &forecast);
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("empty"));
}

// Metrics Summary Tests

#[test]
fn test_forecast_metrics_summary() {
    let metrics = ForecastMetrics {
        mae: 2.5,
        mape: Some(3.7),
        mape_effective_n: 10,
        smape: Some(3.5),
        rmse: 3.2,
        n: 10,
    };

    let summary = metrics.summary();
    assert!(summary.contains("MAE"));
    assert!(summary.contains("MAPE"));
    assert!(summary.contains("RMSE"));
    assert!(summary.contains("2.50"));
    assert!(summary.contains("3.70%"));
    assert!(summary.contains("n=10"));
}

// Practical Forecasting Scenarios

#[test]
fn test_backtest_seasonal_forecast_scenario() {
    // Simulate a seasonal pattern where forecast captures trend but misses variance
    let actual = vec![100.0, 90.0, 110.0, 80.0, 105.0, 95.0];
    let forecast = vec![100.0, 95.0, 105.0, 85.0, 100.0, 95.0];

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_close(metrics.mae, 3.3333333333333335, METRICS_TOLERANCE, "mae");
    assert_close(metrics.rmse, 4.08248290463863, METRICS_TOLERANCE, "rmse");
    assert_close(
        metrics.mape.unwrap(),
        3.518819143819144,
        METRICS_TOLERANCE,
        "mape",
    );
    assert_close(
        metrics.smape.unwrap(),
        3.499203839532824,
        METRICS_TOLERANCE,
        "smape",
    );
    assert_eq!(metrics.n, 6);
}

#[test]
fn test_backtest_trending_series() {
    // Upward trend with forecast lag
    let actual = vec![100.0, 105.0, 110.0, 115.0, 120.0];
    let forecast = vec![100.0, 103.0, 108.0, 113.0, 118.0];

    let metrics = backtest_forecast(&actual, &forecast).unwrap();

    assert_close(metrics.mae, 1.6, METRICS_TOLERANCE, "mae");
    assert_close(metrics.rmse, 1.7888543819998317, METRICS_TOLERANCE, "rmse");
    assert_close(
        metrics.mape.unwrap(),
        1.4257481648785997,
        METRICS_TOLERANCE,
        "mape",
    );
    assert_close(
        metrics.smape.unwrap(),
        1.4385995084435736,
        METRICS_TOLERANCE,
        "smape",
    );
}

#[test]
fn test_zero_forecast_metrics_round_trip() {
    let metrics = backtest_forecast(&[0.0, 0.0], &[0.0, 0.0]).unwrap();
    assert_eq!(metrics.mae, 0.0);
    assert_eq!(metrics.rmse, 0.0);
    assert_eq!(metrics.mape, None);
    assert_eq!(metrics.smape, None);
    assert_eq!(metrics.mape_effective_n, 0);
    let json = serde_json::to_value(&metrics).unwrap();
    assert!(json["mape"].is_null());
    assert!(json["smape"].is_null());
    assert_eq!(
        serde_json::from_value::<ForecastMetrics>(json).unwrap(),
        metrics
    );
    assert!(metrics.summary().contains("sMAPE: n/a"));
}

#[test]
fn test_zero_actual_has_unavailable_mape_and_defined_smape() {
    let metrics = backtest_forecast(&[0.0], &[1.0]).unwrap();
    assert_eq!(metrics.mape, None);
    assert_eq!(metrics.smape, Some(200.0));
}

#[test]
fn test_backtest_rejects_nonfinite_input_and_overflow() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(backtest_forecast(&[value], &[0.0]).is_err());
        assert!(backtest_forecast(&[0.0], &[value]).is_err());
    }
    assert!(backtest_forecast(&[f64::MAX], &[-f64::MAX]).is_err());
    let huge = backtest_forecast(&[1e200], &[0.0]).unwrap();
    assert_eq!(huge.mae, 1e200);
    assert_eq!(huge.rmse, 1e200);
    // Perfect large observations still have finite, zero errors; the sMAPE
    // denominator must not overflow just because both observations are large.
    let metrics = backtest_forecast(&[f64::MAX], &[f64::MAX]).unwrap();
    assert_eq!(metrics.smape, Some(0.0));
}
