//! Inverse rate metric tests.

use super::super::common::*;
use finstack_quant_core::{currency::Currency, money::Money};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_inverse_rate_basic() {
    let fx = eurusd_with_notional(1_000_000.0, 1.20);

    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();
    let expected = 0.833_333_333_333_333_4;
    approx_eq(inv_rate, expected, EPSILON, "Inverse rate");
}

#[test]
fn test_inverse_rate_various_rates() {
    let rates = [
        (0.5, 2.0),
        (1.0, 1.0),
        (1.2, 0.833_333_333_333_333_4),
        (1.5, 0.666_666_666_666_666_6),
        (2.0, 0.5),
        (110.0, 0.009_090_909_090_909_09),
    ];

    for (rate, expected) in rates {
        let fx = eurusd_with_notional(1_000_000.0, rate);

        let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();

        approx_eq(
            inv_rate,
            expected,
            LARGE_EPSILON,
            &format!("Inverse of {}", rate),
        );
    }
}

#[test]
fn test_inverse_rate_zero_notional_errors() {
    // Zero base notional makes the inverse rate ill-defined; the calculator
    // surfaces a Validation error rather than silently returning zero.
    let fx = FxSpot {
        notional: Money::new(0.0, Currency::EUR).expect("valid money fixture"),
        quoted_spot: Some(1.20),
        ..sample_eurusd()
    };

    let err = calculate_metric(&fx, test_date(), MetricId::InverseRate)
        .expect_err("zero notional should not silently return 0");
    let msg = err.to_string();
    assert!(
        msg.contains("base notional"),
        "expected base-notional error, got: {msg}"
    );
}

#[test]
fn test_inverse_rate_unity() {
    // Rate of 1.0 has inverse of 1.0
    let fx = eurusd_with_notional(1_000_000.0, 1.0);

    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();
    approx_eq(inv_rate, 1.0, EPSILON, "Inverse of unity");
}

#[test]
fn test_inverse_rate_symmetry() {
    // If EUR/USD = r, then USD/EUR = 1/r
    // And inverse(inverse(r)) = r
    let fx = eurusd_with_notional(1_000_000.0, 1.25);

    let spot_rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();
    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();

    approx_eq(inv_rate, 0.8, EPSILON, "Inverse symmetry");
    approx_eq(spot_rate, 1.25, EPSILON, "spot rate");
    let reverse_fx = eurusd_with_notional(1_000_000.0, 0.8);
    let twice = calculate_metric(&reverse_fx, test_date(), MetricId::InverseRate).unwrap();
    approx_eq(twice, 1.25, EPSILON, "Double inverse");
}

#[test]
fn test_inverse_rate_large_rate() {
    // USD/JPY = 110.0, so JPY/USD = 1/110 ≈ 0.009091
    let fx = FxSpot {
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        quoted_spot: Some(110.0),
        ..sample_usdjpy()
    };

    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();
    approx_eq(
        inv_rate,
        0.009_090_909_090_909_09,
        LARGE_EPSILON,
        "Large rate inverse",
    );
}

#[test]
fn test_inverse_rate_small_rate() {
    // Small rate (less than 1)
    let fx = eurusd_with_notional(1_000_000.0, 0.5);

    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();
    approx_eq(inv_rate, 2.0, EPSILON, "Small rate inverse");
}

#[test]
fn test_inverse_rate_independent_of_notional_size() {
    let rate = 1.25;
    let expected_inv = 0.8;

    let notionals = vec![1.0, 1000.0, 1_000_000.0, 1_000_000_000.0];

    for notional in notionals {
        let fx = eurusd_with_notional(notional, rate);

        let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();
        approx_eq(
            inv_rate,
            expected_inv,
            LARGE_EPSILON,
            &format!("Inverse for notional {}", notional),
        );
    }
}

#[test]
fn test_inverse_rate_independent_of_date() {
    let fx = eurusd_with_notional(1_000_000.0, 1.20);
    let expected_inv = 0.833_333_333_333_333_4;

    let dates = vec![d(2025, 1, 15), d(2025, 6, 15), d(2026, 1, 15)];

    for date in dates {
        let inv_rate = calculate_metric(&fx, date, MetricId::InverseRate).unwrap();

        approx_eq(
            inv_rate,
            expected_inv,
            EPSILON,
            &format!("Inverse on {:?}", date),
        );
    }
}

#[test]
fn test_spot_and_inverse_rate_match_reciprocal_quotes() {
    let fx = eurusd_with_notional(1_500_000.0, 1.23456);

    let spot_rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();
    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();

    approx_eq(spot_rate, 1.23456, EPSILON, "spot");
    approx_eq(inv_rate, 0.810_005_184_033_177_8, EPSILON, "inverse");
}

#[test]
fn test_inverse_rate_fractional_precision() {
    let fx = eurusd_with_notional(1_000_000.0, 1.23456789);

    let inv_rate = calculate_metric(&fx, test_date(), MetricId::InverseRate).unwrap();
    let expected = 0.810_000_007_371_000_1;
    approx_eq(inv_rate, expected, EPSILON, "Fractional precision");
}
