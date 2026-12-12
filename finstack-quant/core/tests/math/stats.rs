//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::math::stats::mean_var;
use finstack_quant_core::math::stats::{
    RealizedVarMethod, log_returns, realized_variance, realized_variance_ohlc,
};
use finstack_quant_core::math::stats::{correlation, covariance, mean, variance};

#[test]
fn mean_and_variance_basic() {
    let xs = [1.0, 2.0, 3.0, 4.0];
    let m = mean(&xs).unwrap().unwrap();
    let v = variance(&xs).unwrap().unwrap();
    let (m2, v2) = mean_var(&xs).unwrap();
    assert!((m - 2.5).abs() < 1e-12);
    // Sample variance of [1,2,3,4]: SS=5, n-1=3, var=5/3
    assert!((v - 5.0 / 3.0).abs() < 1e-12);
    assert!((m - m2.unwrap()).abs() < 1e-12);
    assert!((v - v2.unwrap()).abs() < 1e-12);
}

#[test]
fn covariance_and_correlation() {
    let x = [1.0, 2.0, 3.0, 4.0];
    let y = [2.0, 4.0, 6.0, 8.0];
    let cov = covariance(&x, &y).unwrap().unwrap();
    let corr = correlation(&x, &y).unwrap().unwrap();
    // Perfect linear relationship ⇒ correlation 1
    assert!((corr - 1.0).abs() < 1e-12);
    // Covariance should be positive and consistent with scaling
    assert!(cov > 0.0);
}

#[test]
fn log_returns_and_realized_variance_close_to_close() {
    let prices = [100.0, 102.0, 101.0, 105.0];
    let returns = log_returns(&prices).unwrap();
    assert_eq!(returns.len(), prices.len() - 1);

    let rv = realized_variance(&prices, Some(252.0))
        .expect("valid prices")
        .expect("observed return");
    assert!(rv.is_finite() && rv >= 0.0);
    let expected = returns.iter().map(|r| r * r).sum::<f64>() / returns.len() as f64 * 252.0;
    assert!(
        (rv - expected).abs() < 1e-12,
        "close-to-close RV should use squared log returns"
    );

    // OHLC-only methods must be rejected on the close-only API
}

#[test]
fn realized_variance_close_to_close_rejects_invalid_prices() {
    for prices in [[100.0, 0.0], [100.0, -5.0], [100.0, f64::NAN]] {
        let err = realized_variance(&prices, Some(252.0))
            .expect_err("invalid close prices should be rejected");
        assert!(
            err.to_string()
                .contains("prices must be finite and positive"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn realized_variance_close_to_close_single_price_is_unavailable() {
    let result = realized_variance(&[100.0], Some(252.0)).expect("valid singleton");
    assert_eq!(result, None);
}

#[test]
fn realized_variance_ohlc_estimators_behave() {
    let open = [100.0, 101.0, 102.0];
    let high = [102.0, 103.0, 104.0];
    let low = [99.0, 100.0, 101.0];
    let close = [101.0, 102.0, 103.0];

    for method in [
        RealizedVarMethod::CloseToClose,
        RealizedVarMethod::Parkinson,
        RealizedVarMethod::GarmanKlass,
        RealizedVarMethod::RogersSatchell,
        RealizedVarMethod::YangZhang,
    ] {
        let value = realized_variance_ohlc(
            &open,
            &high,
            &low,
            &close,
            Some(method),
            Some(252.0),
            matches!(
                method,
                RealizedVarMethod::YangZhang | RealizedVarMethod::CloseToClose
            )
            .then_some(100.0),
        )
        .expect("realized_variance_ohlc should succeed for valid OHLC input")
        .expect("sufficient target bars");
        assert!(value.is_finite() && value >= 0.0);
    }
}

#[test]
fn realized_variance_ohlc_rejects_mismatched_lengths() {
    let err = realized_variance_ohlc(
        &[100.0, 101.0],
        &[102.0],
        &[99.0, 100.0],
        &[101.0, 102.0],
        Some(RealizedVarMethod::Parkinson),
        Some(252.0),
        None,
    )
    .expect_err("mismatched OHLC vectors should be rejected");

    assert!(
        err.to_string().contains("same length"),
        "unexpected error: {err}"
    );
}

#[test]
fn regression_covariance_cancellation() {
    let x = [2.0_f64.powi(54), 0., 1.];
    let y = [0., 1., -1.];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        assert_eq!(
            covariance(&order.map(|i| x[i]), &order.map(|i| y[i])).unwrap(),
            Some(-0.5)
        );
    }
    assert_eq!(covariance(&[1., 2., 3.], &[1., 0., 1.]).unwrap(), Some(0.));
    assert_eq!(covariance(&[1.], &[2.]).unwrap(), None);
    for limit in [f64::MAX, f64::MIN_POSITIVE] {
        assert!(covariance(&[0., limit], &[0., limit]).is_err());
    }
}
