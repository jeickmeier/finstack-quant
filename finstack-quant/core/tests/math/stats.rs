//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::math::stats::mean_var;
use finstack_quant_core::math::stats::{
    OhlcParams, RealizedVarMethod, log_returns, realized_variance, realized_variance_ohlc,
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
    assert!((v - 1.6666666666666667).abs() < 1e-12);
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
    assert!((cov - 3.3333333333333335).abs() < 1e-12);
}

#[test]
fn log_returns_and_realized_variance_close_to_close() {
    let prices = [100.0, 102.0, 101.0, 105.0];
    let returns = log_returns(&prices).unwrap();
    // NumPy differences of log prices and the 252-day second moment.
    assert_eq!(returns.len(), 3);
    for (actual, expected) in returns.iter().zip([
        0.019802627296178876,
        -0.009852296443011,
        0.038839833316263395,
    ]) {
        assert!((actual - expected).abs() < 1e-14);
    }

    let rv = realized_variance(&prices, 252.0)
        .expect("valid prices")
        .expect("observed return");
    assert!(rv.is_finite() && rv >= 0.0);
    let expected = 0.16781053338566665;
    assert!(
        (rv - expected).abs() < 1e-12,
        "close-to-close RV should use squared log returns"
    );
}

#[test]
fn realized_variance_close_to_close_rejects_invalid_prices() {
    for prices in [[100.0, 0.0], [100.0, -5.0], [100.0, f64::NAN]] {
        let err =
            realized_variance(&prices, 252.0).expect_err("invalid close prices should be rejected");
        assert!(
            err.to_string()
                .contains("prices must be finite and positive"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn realized_variance_close_to_close_single_price_is_unavailable() {
    let result = realized_variance(&[100.0], 252.0).expect("valid singleton");
    assert_eq!(result, None);
}

#[test]
fn realized_variance_ohlc_estimators_behave() {
    let open = [100.0, 101.0, 102.0];
    let high = [102.0, 103.0, 104.0];
    let low = [99.0, 100.0, 101.0];
    let close = [101.0, 102.0, 103.0];

    // Independent NumPy estimates, including the first overnight interval.
    for (method, anchor, expected) in [
        (
            RealizedVarMethod::CloseToClose,
            Some(100.0),
            0.02446582142365562,
        ),
        (RealizedVarMethod::Parkinson, None, 0.0794279030459377),
        (RealizedVarMethod::GarmanKlass, None, 0.10065944525203621),
        (RealizedVarMethod::RogersSatchell, None, 0.0978822962328893),
        (
            RealizedVarMethod::YangZhang,
            Some(100.0),
            0.08791847191143085,
        ),
    ] {
        let value = realized_variance_ohlc(OhlcParams {
            open: &open,
            high: &high,
            low: &low,
            close: &close,
            method,
            annualization_factor: 252.0,
            previous_close: anchor,
        })
        .expect("realized_variance_ohlc should succeed for valid OHLC input")
        .expect("sufficient target bars");
        assert!((value - expected).abs() < 1e-12);
    }
}

#[test]
fn realized_variance_ohlc_rejects_mismatched_lengths() {
    let err = realized_variance_ohlc(OhlcParams {
        open: &[100.0, 101.0],
        high: &[102.0],
        low: &[99.0, 100.0],
        close: &[101.0, 102.0],
        method: RealizedVarMethod::Parkinson,
        annualization_factor: 252.0,
        previous_close: None,
    })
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
