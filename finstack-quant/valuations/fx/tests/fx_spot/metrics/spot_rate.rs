//! Spot rate metric tests.

use super::super::common::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{currency::Currency, money::Money};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_spot_rate_derived_from_pv() {
    // spot_rate = quote_amount / base_amount = PV / notional
    let fx = eurusd_with_notional(2_000_000.0, 1.22);

    let rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();

    // PV = 2M * 1.22 = 2.44M, so rate = 2.44M / 2M = 1.22
    approx_eq(rate, 1.22, EPSILON, "Derived spot rate");
}

#[test]
fn test_spot_rate_default_notional() {
    let fx = FxSpot {
        quoted_spot: Some(1.18),
        ..sample_eurusd()
    };

    let rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();
    approx_eq(rate, 1.18, EPSILON, "Default notional spot rate");
}

#[test]
fn test_spot_rate_independent_of_zero_notional() {
    // Spot rate reports the market outright quote (quote per base),
    // independent of base notional size or settlement discounting.
    let fx = FxSpot {
        notional: Money::new(0.0, Currency::EUR).expect("valid money fixture"),
        quoted_spot: Some(1.20),
        ..sample_eurusd()
    };

    let rate = calculate_metric(&fx, test_date(), MetricId::SpotRate)
        .expect("market spot rate is defined regardless of notional");
    approx_eq(rate, 1.20, EPSILON, "Market spot rate");
}

#[test]
fn test_spot_rate_various_rates() {
    let rates = vec![0.5, 0.9, 1.0, 1.2, 1.5, 2.0, 100.0];

    for expected_rate in rates {
        let fx = eurusd_with_notional(1_000_000.0, expected_rate);

        let calculated_rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();
        approx_eq(
            calculated_rate,
            expected_rate,
            EPSILON,
            &format!("Spot rate {}", expected_rate),
        );
    }
}

#[test]
fn test_spot_rate_various_currencies() {
    // GBPUSD = 1.40
    let gbp_fx = FxSpot {
        notional: Money::new(500_000.0, Currency::GBP).expect("valid money fixture"),
        quoted_spot: Some(1.40),
        ..sample_gbpusd()
    };
    approx_eq(
        calculate_metric(&gbp_fx, test_date(), MetricId::SpotRate).unwrap(),
        1.40,
        EPSILON,
        "GBP/USD rate",
    );

    // USDJPY = 110.0
    let jpy_fx = FxSpot {
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        quoted_spot: Some(110.0),
        ..sample_usdjpy()
    };
    approx_eq(
        calculate_metric(&jpy_fx, test_date(), MetricId::SpotRate).unwrap(),
        110.0,
        EPSILON,
        "USD/JPY rate",
    );
}

#[test]
fn test_spot_rate_independent_of_notional_size() {
    let rate = 1.22;

    let notionals = vec![1.0, 1000.0, 1_000_000.0, 1_000_000_000.0];

    for notional in notionals {
        let fx = eurusd_with_notional(notional, rate);

        let calculated_rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();
        approx_eq(
            calculated_rate,
            rate,
            LARGE_EPSILON,
            &format!("Rate for notional {}", notional),
        );
    }
}

#[test]
fn test_spot_rate_independent_of_date() {
    let fx = eurusd_with_notional(1_000_000.0, 1.20);

    let dates = vec![d(2025, 1, 15), d(2025, 6, 15), d(2026, 1, 15)];

    for date in dates {
        let rate = calculate_metric(&fx, date, MetricId::SpotRate).unwrap();

        approx_eq(rate, 1.20, EPSILON, &format!("Rate on {:?}", date));
    }
}

#[test]
fn test_spot_rate_fractional_values() {
    let fx = eurusd_with_notional(1_234_567.89, 1.23456789);

    let rate = calculate_metric(&fx, test_date(), MetricId::SpotRate).unwrap();
    approx_eq(rate, 1.23456789, LARGE_EPSILON, "Fractional rate"); // Relaxed for f64 precision
}

#[test]
fn test_spot_rate_relationship_with_amounts() {
    // Verify: spot_rate = quote_amount / base_amount
    let fx = eurusd_with_notional(1_500_000.0, 1.25);
    let result = fx
        .price_with_metrics(
            &MarketContext::new(),
            test_date(),
            &[MetricId::BaseAmount, MetricId::SpotRate],
            Default::default(),
        )
        .expect("EUR/USD quote");
    approx_eq(
        result.metric(MetricId::BaseAmount).expect("base"),
        1_500_000.0,
        EPSILON,
        "EUR",
    );
    approx_eq(result.value.amount(), 1_875_000.0, EPSILON, "USD");
    approx_eq(
        result.metric(MetricId::SpotRate).expect("spot"),
        1.25,
        EPSILON,
        "USD per EUR",
    );
}
