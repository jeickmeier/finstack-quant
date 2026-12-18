//! Base amount metric tests.

use super::super::common::*;
use finstack_quant_core::{currency::Currency, money::Money};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_base_amount_default_notional() {
    let fx = FxSpot {
        quoted_spot: Some(1.20),
        ..sample_eurusd()
    };

    let amount = calculate_metric(&fx, test_date(), MetricId::BaseAmount).unwrap();
    approx_eq(amount, 1.0, EPSILON, "Default notional");
}

#[test]
fn test_base_amount_various_currencies() {
    // EUR base
    let eur_fx = eurusd_with_notional(5_000_000.0, 1.20);
    approx_eq(
        calculate_metric(&eur_fx, test_date(), MetricId::BaseAmount).unwrap(),
        5_000_000.0,
        EPSILON,
        "EUR base",
    );

    // GBP base
    let gbp_fx = FxSpot {
        notional: Money::new(2_500_000.0, Currency::GBP).expect("valid money fixture"),
        quoted_spot: Some(1.40),
        ..sample_gbpusd()
    };
    approx_eq(
        calculate_metric(&gbp_fx, test_date(), MetricId::BaseAmount).unwrap(),
        2_500_000.0,
        EPSILON,
        "GBP base",
    );
}

#[test]
fn test_base_amount_zero_notional() {
    let fx = FxSpot {
        notional: Money::new(0.0, Currency::EUR).expect("valid money fixture"),
        quoted_spot: Some(1.20),
        ..sample_eurusd()
    };

    let amount = calculate_metric(&fx, test_date(), MetricId::BaseAmount).unwrap();
    approx_eq(amount, 0.0, EPSILON, "Zero notional");
}

#[test]
fn test_base_amount_large_notional() {
    let fx = eurusd_with_notional(1_000_000_000.0, 1.20);

    let amount = calculate_metric(&fx, test_date(), MetricId::BaseAmount).unwrap();
    approx_eq(amount, 1_000_000_000.0, 1.0, "Large notional");
}

#[test]
fn test_base_amount_fractional_notional() {
    let fx = eurusd_with_notional(1_234_567.89, 1.20);

    let amount = calculate_metric(&fx, test_date(), MetricId::BaseAmount).unwrap();
    approx_eq(amount, 1_234_567.89, EPSILON, "Fractional notional");
}

#[test]
fn test_base_amount_independent_of_rate() {
    let fx1 = eurusd_with_notional(1_000_000.0, 1.10);
    let fx2 = eurusd_with_notional(1_000_000.0, 1.50);

    let amount1 = calculate_metric(&fx1, test_date(), MetricId::BaseAmount).unwrap();
    let amount2 = calculate_metric(&fx2, test_date(), MetricId::BaseAmount).unwrap();

    approx_eq(amount2, 1_000_000.0, EPSILON, "Independent of rate");
    approx_eq(amount1, 1_000_000.0, EPSILON, "Base amount");
}

#[test]
fn test_base_amount_independent_of_date() {
    let fx = eurusd_with_notional(1_000_000.0, 1.20);

    let amount1 = calculate_metric(&fx, d(2025, 1, 15), MetricId::BaseAmount).unwrap();
    let amount2 = calculate_metric(&fx, d(2025, 6, 15), MetricId::BaseAmount).unwrap();
    let amount3 = calculate_metric(&fx, d(2026, 1, 15), MetricId::BaseAmount).unwrap();

    for amount in [amount1, amount2, amount3] {
        approx_eq(amount, 1_000_000.0, EPSILON, "Date independence");
    }
}

#[test]
fn test_base_amount_returns_base_currency_amount() {
    // Verify that base_amount always returns the amount in base currency,
    // not quote currency
    let fx = eurusd_with_notional(1_000_000.0, 1.20);

    let base_amount = calculate_metric(&fx, test_date(), MetricId::BaseAmount).unwrap();

    // Base amount should be 1M EUR (base currency)
    approx_eq(base_amount, 1_000_000.0, EPSILON, "Base currency amount");

    // Not 1.2M USD (quote currency value)
    assert!((base_amount - 1_200_000.0).abs() > 1.0);
}
