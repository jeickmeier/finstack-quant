//! Directional FX and native scalar differences.
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::diff::{
    FxQuoteDiffParams, ProportionalDiffScale, measure_fx_quote_diff, measure_price_scalar_diff,
    measure_scalar_proportional_diff, measure_unitless_scalar_diff,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::{
    Money,
    fx::{FxConversionPolicy, FxMatrix, FxProvider},
};
use std::sync::Arc;
use time::Month;

// Test Helpers

fn sample_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date")
}

struct EuroUsd {
    opening: f64,
    closing: f64,
}

impl FxProvider for EuroUsd {
    fn rate(
        &self,
        from: Currency,
        to: Currency,
        on: Date,
        _policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        assert_eq!((from, to), (Currency::EUR, Currency::USD));
        if on == sample_date() {
            Ok(self.opening)
        } else {
            assert_eq!(on, sample_date().next_day().expect("next day"));
            Ok(self.closing)
        }
    }
}

fn euro_usd(opening: f64, closing: f64) -> MarketContext {
    let quotes = EuroUsd { opening, closing };
    MarketContext::new().insert_fx(FxMatrix::new(Arc::new(quotes), None))
}

fn market_with_price(id: &'static str, scalar: MarketScalar) -> MarketContext {
    MarketContext::new().insert_price(id, scalar)
}

#[test]
fn fx_strengthening_uses_each_valuation_date() {
    let t0 = sample_date();
    let t1 = t0.next_day().expect("next day should exist");

    let market = euro_usd(1.10, 1.101);
    let meas = measure_fx_quote_diff(
        &FxQuoteDiffParams {
            base: Currency::EUR,
            quote: Currency::USD,
            date_t0: t0,
            policy_t0: FxConversionPolicy::CashflowDate,
            date_t1: t1,
            policy_t1: FxConversionPolicy::CashflowDate,
            scale: ProportionalDiffScale::Percent,
        },
        &market,
        &market,
    )
    .expect("valid FX change");

    assert!((meas.diff - 1.0 / 11.0).abs() < 1e-12);
    assert_eq!(meas.rate_t0, 1.10);
    assert!((meas.rate_t1 - 1.101).abs() < 1e-12);
}

#[test]
fn test_fx_shift_zero_baseline_errors() {
    let market = euro_usd(0.0, 1.101);
    let result = measure_fx_quote_diff(
        &FxQuoteDiffParams {
            base: Currency::EUR,
            quote: Currency::USD,
            date_t0: sample_date(),
            policy_t0: FxConversionPolicy::CashflowDate,
            date_t1: sample_date().next_day().expect("next day"),
            policy_t1: FxConversionPolicy::CashflowDate,
            scale: ProportionalDiffScale::Percent,
        },
        &market,
        &market,
    );

    assert!(result.is_err(), "zero t0 FX rate should be rejected");
}

// Scalar Shift Tests

#[test]
fn test_scalar_price_shift() {
    let price_t0 = Money::new(100.0, Currency::USD).expect("valid money fixture");
    let price_t1 = Money::new(110.0, Currency::USD).expect("valid money fixture");

    let market_t0 = market_with_price("EQUITY-SPX", MarketScalar::price(price_t0));
    let market_t1 = market_with_price("EQUITY-SPX", MarketScalar::price(price_t1));

    let shift = measure_scalar_proportional_diff(
        "EQUITY-SPX",
        "EQUITY-SPX",
        &market_t0,
        &market_t1,
        ProportionalDiffScale::Percent,
    )
    .expect("Should measure shift");

    // (110 / 100 - 1) * 100 = 10%
    assert!((shift - 10.0).abs() < 1e-12, "Expected 10%, got {}", shift);

    let native = measure_price_scalar_diff("EQUITY-SPX", "EQUITY-SPX", &market_t0, &market_t1)
        .expect("Should measure exact money diff");
    assert_eq!(
        native,
        Money::new(10.0, Currency::USD).expect("expected delta")
    );
}

#[test]
fn test_scalar_unitless_shift() {
    let market_t0 = market_with_price(
        "COMMODITY-GOLD",
        MarketScalar::unitless(1800.0).expect("finite unitless quote"),
    );
    let market_t1 = market_with_price(
        "COMMODITY-GOLD",
        MarketScalar::unitless(1900.0).expect("finite unitless quote"),
    );

    let shift = measure_scalar_proportional_diff(
        "COMMODITY-GOLD",
        "COMMODITY-GOLD",
        &market_t0,
        &market_t1,
        ProportionalDiffScale::Percent,
    )
    .expect("Should measure shift");

    assert!((shift - 100.0 / 18.0).abs() < 1e-12);
}

#[test]
fn test_scalar_shift_zero_baseline_errors() {
    let market_t0 = market_with_price(
        "ZERO",
        MarketScalar::unitless(0.0).expect("finite unitless quote"),
    );
    let market_t1 = market_with_price(
        "ZERO",
        MarketScalar::unitless(100.0).expect("finite unitless quote"),
    );

    let result = measure_scalar_proportional_diff(
        "ZERO",
        "ZERO",
        &market_t0,
        &market_t1,
        ProportionalDiffScale::Percent,
    );
    assert!(
        result.is_err(),
        "Zero baseline should produce validation error"
    );
}

#[test]
fn test_scalar_missing_error() {
    let market_t0 = MarketContext::new();
    let market_t1 = MarketContext::new();

    let result = measure_scalar_proportional_diff(
        "MISSING",
        "MISSING",
        &market_t0,
        &market_t1,
        ProportionalDiffScale::Percent,
    );

    assert!(result.is_err(), "Should error on missing scalar");
}

#[test]
fn test_scalar_absolute_shift_returns_native_unit_difference() {
    let market_t0 = market_with_price(
        "EQUITY-SPX",
        MarketScalar::unitless(100.0).expect("finite unitless quote"),
    );
    let market_t1 = market_with_price(
        "EQUITY-SPX",
        MarketScalar::unitless(112.5).expect("finite unitless quote"),
    );

    let shift = measure_unitless_scalar_diff("EQUITY-SPX", "EQUITY-SPX", &market_t0, &market_t1)
        .expect("Should measure unitless diff");

    assert_eq!(shift, 12.5);
}

#[test]
fn test_scalar_shift_non_finite_results_error() {
    assert!(MarketScalar::unitless(f64::INFINITY).is_err());

    let rel_t0 = market_with_price(
        "BAD",
        MarketScalar::unitless(1e-14).expect("finite unitless quote"),
    );
    let rel_t1 = market_with_price(
        "BAD",
        MarketScalar::unitless(f64::MAX).expect("finite unitless quote"),
    );
    assert!(
        measure_scalar_proportional_diff(
            "BAD",
            "BAD",
            &rel_t0,
            &rel_t1,
            ProportionalDiffScale::Percent,
        )
        .is_err()
    );

    let abs_t0 = market_with_price(
        "BAD",
        MarketScalar::unitless(-f64::MAX).expect("finite unitless quote"),
    );
    let abs_t1 = market_with_price(
        "BAD",
        MarketScalar::unitless(f64::MAX).expect("finite unitless quote"),
    );
    assert!(measure_unitless_scalar_diff("BAD", "BAD", &abs_t0, &abs_t1).is_err());
}
