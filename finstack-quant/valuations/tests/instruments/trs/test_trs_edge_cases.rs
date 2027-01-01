//! Edge case and error handling tests for TRS instruments.
//!
//! Tests boundary conditions, validation failures, missing market data,
//! and other error scenarios.

use super::test_utils::*;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::currency::Currency::*;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::FinancingLegSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::EquityUnderlyingParams;
use finstack_quant_valuations::instruments::equity::equity_trs::EquityTotalReturnSwap;
use finstack_quant_valuations::instruments::fixed_income::IndexUnderlyingParams;
use finstack_quant_valuations::instruments::fixed_income::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_valuations::instruments::{PayReceive, TrsScheduleSpec};
use rust_decimal::Decimal;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

// Currency Mismatch Tests

#[test]
fn test_fi_index_trs_currency_mismatch_validation() {
    // Arrange - Try to create FI index TRS with mismatched currencies
    let notional = Money::new(10_000_000.0, USD).expect("valid money fixture");
    let underlying = IndexUnderlyingParams::new("EUR-INDEX", EUR); // EUR index

    let result = FiIndexTotalReturnSwap::builder()
        .id("TRS-MISMATCH".into())
        .notional(notional) // USD notional
        .underlying(underlying) // EUR index
        .financing_leg(FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::from(100),
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        ))
        .schedule(TrsScheduleSpec::from_params(
            as_of_date(),
            d(2026, 1, 2),
            quarterly_act360(),
        ))
        .build();

    // Assert - Should fail validation
    assert!(result.is_err(), "Should reject currency mismatch");
}

// Missing Market Data Tests

#[test]
fn test_equity_trs_missing_spot_price() {
    // Arrange
    let mut market = MarketContext::new();
    // Add curves but no spot price
    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of_date())
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    market = market.insert(disc).expect("insert market curve");

    let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-SOFR-3M",
        as_of_date(),
        0.02,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();
    market = market.insert(fwd).expect("insert market curve");

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should fail due to missing spot
    assert!(result.is_err(), "Should fail with missing spot price");
}

#[test]
fn test_equity_trs_missing_discount_curve() {
    // Arrange
    let mut market = MarketContext::new();
    // Add spot but no discount curve
    market = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(5000.0).expect("valid scalar"),
    );
    market = market.insert_price(
        "SPX-DIV-YIELD",
        MarketScalar::unitless(0.015).expect("valid scalar"),
    );

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should fail due to missing discount curve
    assert!(result.is_err(), "Should fail with missing discount curve");
}

#[test]
fn test_equity_trs_missing_forward_curve() {
    // Arrange
    let mut market = MarketContext::new();
    market = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(5000.0).expect("valid scalar"),
    );
    market = market.insert_price(
        "SPX-DIV-YIELD",
        MarketScalar::unitless(0.015).expect("valid scalar"),
    );

    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of_date())
        .knots(vec![(0.0, 1.0), (1.0, 0.98)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    market = market.insert(disc).expect("insert market curve");

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should fail due to missing forward curve
    assert!(result.is_err(), "Should fail with missing forward curve");
}

#[test]
fn test_fi_index_trs_builder_validation() {
    // Arrange
    // Try to create TRS without optional yield/duration IDs
    let underlying = IndexUnderlyingParams::new("TEST-INDEX", USD);

    let result = FiIndexTotalReturnSwap::builder()
        .id("TRS-NO-YIELD".into())
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .underlying(underlying)
        .financing_leg(FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::from(100),
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        ))
        .schedule(TrsScheduleSpec::from_params(
            as_of_date(),
            d(2026, 1, 2),
            quarterly_act360(),
        ))
        .build();

    assert!(
        result.is_err(),
        "Builder should reject missing yield/duration ids"
    );
}

// Extreme Market Conditions Tests

#[test]
fn test_equity_trs_with_zero_spot_price() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(0.0).expect("valid scalar"),
    );

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    assert!(
        result.is_err(),
        "Zero spot should be rejected by total return leg"
    );
}

#[test]
fn test_equity_trs_with_negative_dividend_yield() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "SPX-DIV-YIELD",
        MarketScalar::unitless(-0.01).expect("valid scalar"),
    ); // -1%

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should handle negative dividend yield
    assert!(result.is_ok(), "Should handle negative dividend yield");
}

#[test]
fn test_equity_trs_with_very_high_spot() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(1_000_000.0).expect("valid scalar"),
    ); // Very high

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
    assert!(result.unwrap().amount().is_finite());
}

#[test]
fn test_fi_index_trs_with_negative_yield() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "HY-INDEX-YIELD",
        MarketScalar::unitless(-0.01).expect("valid scalar"),
    ); // -1%

    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should handle negative yield
    assert!(result.is_ok(), "Should handle negative yield");
}

#[test]
fn test_fi_index_trs_with_very_high_duration() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "HY-INDEX-DURATION",
        MarketScalar::unitless(20.0).expect("valid scalar"),
    ); // 20 years

    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
    assert!(result.unwrap().amount().is_finite());
}

#[test]
fn test_fi_index_trs_with_zero_duration() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "HY-INDEX-DURATION",
        MarketScalar::unitless(0.0).expect("valid scalar"),
    );

    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should handle zero duration
    assert!(result.is_ok(), "Should handle zero duration");
}

// Extreme Notional Tests

#[test]
fn test_equity_trs_with_zero_notional() {
    // Arrange
    let market = create_market_context();
    let trs = TestEquityTrsBuilder::new()
        .notional(Money::new(0.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().amount(),
        0.0,
        "Zero notional should give zero NPV"
    );
}

#[test]
fn test_fi_index_trs_with_tiny_notional() {
    // Arrange
    let market = create_market_context();
    let trs = TestFIIndexTrsBuilder::new()
        .notional(Money::new(0.01, USD).expect("valid money fixture")) // 1 cent
        .build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
    assert!(result.unwrap().amount().abs() < 1.0);
}

#[test]
fn test_equity_trs_with_huge_notional() {
    // Arrange
    let market = create_market_context();
    let trs = TestEquityTrsBuilder::new()
        .notional(Money::new(1e12, USD).expect("valid money fixture")) // $1 trillion
        .build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
    assert!(result.unwrap().amount().is_finite());
}

// Extreme Spread Tests

#[test]
fn test_equity_trs_with_zero_spread() {
    // Arrange
    let market = create_market_context();
    let trs = TestEquityTrsBuilder::new().spread_bp(0.0).build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
}

#[test]
fn test_equity_trs_with_negative_spread() {
    // Arrange
    let market = create_market_context();
    let trs = TestEquityTrsBuilder::new()
        .spread_bp(-50.0) // Negative spread
        .build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert - Should handle negative spread
    assert!(result.is_ok(), "Should handle negative spread");
}

#[test]
fn test_equity_trs_with_very_large_spread() {
    // Arrange
    let market = create_market_context();
    let trs = TestEquityTrsBuilder::new()
        .spread_bp(10000.0) // 100% spread
        .build();

    // Act
    let result = trs.value(&market, as_of_date());

    // Assert
    assert!(result.is_ok());
    assert!(result.unwrap().amount().is_finite());
}

// Date Edge Cases

#[test]
fn test_equity_trs_with_past_start_date() {
    // Arrange
    let market = create_market_context();
    let as_of = d(2025, 6, 1);
    let start = d(2025, 1, 1); // Start date in the past
    let end = d(2026, 1, 1);

    let underlying =
        EquityUnderlyingParams::new("SPX", "SPX-SPOT", USD).with_div_yield_id("SPX-DIV-YIELD");

    let trs = EquityTotalReturnSwap::builder()
        .id("TRS-PAST-START".into())
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .underlying(underlying)
        .financing_leg(FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::from(25),
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        ))
        .schedule(TrsScheduleSpec::from_params(
            start,
            end,
            quarterly_act360(),
        ))
        .side(PayReceive::Receive)
        .dividend_settlement(
            finstack_quant_valuations::instruments::equity::equity_trs::TrsDividendSettlement::OnDividendDate,
        )
        .build()
        .unwrap();

    // Act - Some periods are in the past
    let result = trs.value(&market, as_of);

    assert!(
        result.is_err(),
        "Past start date should be rejected as invalid"
    );
}

#[test]
fn test_equity_trs_with_very_short_tenor_1_day() {
    // Arrange
    let market = create_market_context();
    let start = as_of_date();
    let end = start + time::Duration::days(1);

    let underlying =
        EquityUnderlyingParams::new("SPX", "SPX-SPOT", USD).with_div_yield_id("SPX-DIV-YIELD");

    let trs = EquityTotalReturnSwap::builder()
        .id("TRS-1DAY".into())
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .underlying(underlying)
        .financing_leg(FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::from(25),
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        ))
        .schedule(TrsScheduleSpec::from_params(
            start,
            end,
            quarterly_act360(),
        ))
        .side(PayReceive::Receive)
        .dividend_settlement(
            finstack_quant_valuations::instruments::equity::equity_trs::TrsDividendSettlement::OnDividendDate,
        )
        .build()
        .unwrap();

    // Act
    let result = trs.value(&market, start);

    // Assert
    assert!(result.is_ok());
}

#[test]
fn test_fi_index_trs_maturity_equals_valuation_date() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let start = as_of - time::Duration::days(365);
    let end = as_of; // Maturity = valuation date

    let underlying = IndexUnderlyingParams::new("HY-INDEX", USD)
        .with_yield_id("HY-INDEX-YIELD")
        .with_duration_id("HY-INDEX-DURATION");

    let trs = FiIndexTotalReturnSwap::builder()
        .id("TRS-MATURE".into())
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .underlying(underlying)
        .financing_leg(FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::from(100),
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        ))
        .schedule(TrsScheduleSpec::from_params(start, end, quarterly_act360()))
        .side(PayReceive::Receive)
        .build()
        .unwrap();

    // With zero payment lag, the final cashflow is settled on the maturity
    // date and no residual value remains.
    let result = trs.value(&market, as_of).expect("matured TRS");
    assert_eq!(result.amount(), 0.0);
}

// Metric Calculation Edge Cases

#[test]
fn test_par_spread_with_tiny_annuity() {
    // Arrange - Very short tenor gives tiny annuity
    let market = create_market_context();
    let as_of = as_of_date();

    let trs = TestEquityTrsBuilder::new()
        .tenor_months(1) // Very short
        .spread_bp(0.0)
        .build();

    // Act
    let result = trs.price_with_metrics(
        &market,
        as_of,
        &[finstack_quant_valuations::metrics::MetricId::ParSpread],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    let valuation = result.expect("Tiny annuity should still return par spread");
    let par_spread = *valuation.get_measures().get("par_spread").unwrap();
    assert!(par_spread.is_finite());
}

#[test]
fn test_index_delta_with_very_small_spot() {
    // Arrange
    let mut market = create_market_context();
    market = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(0.01).expect("valid scalar"),
    ); // Tiny spot

    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs.price_with_metrics(
        &market,
        as_of_date(),
        &[finstack_quant_valuations::metrics::MetricId::Delta],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    let valuation = result.expect("Tiny but positive spot should still compute delta");
    let delta = *valuation.get_measures().get("delta").unwrap();
    assert!(delta.is_finite());
}

// Cash notional is the sole scale of both legs.
#[test]
fn equity_trs_scales_both_legs_with_cash_notional() {
    let market = create_market_context();
    let trs = super::test_utils::TestEquityTrsBuilder::new().build();
    let doubled = super::test_utils::TestEquityTrsBuilder::new()
        .notional(Money::new(20_000_000.0, USD).expect("USD 20m"))
        .build();
    // QuantLib 1.43 log-linear equity carry, forwards and discounts.
    // Quarterly ACT/360 financing includes 25 bp over the term fixings. The
    // Saturday Jan 4 start is observed on Monday Jan 6.
    for (swap, expected_return, expected_financing) in [
        (&trs, 197_802.962_776_403_3, 239_202.027_156_975),
        (&doubled, 395_605.925_552_806_6, 478_404.054_313_95),
    ] {
        let total_return = swap
            .pv_total_return_leg(&market, as_of_date())
            .expect("return");
        let financing = swap
            .pv_financing_leg(&market, as_of_date())
            .expect("financing");
        assert!((total_return.amount() - expected_return).abs() < 1e-8);
        assert!((financing.amount() - expected_financing).abs() < 1e-8);
    }
    let mut obsolete = serde_json::to_value(&trs).expect("serialized");
    obsolete["underlying"]["contract_size"] = serde_json::json!(100.0);
    assert!(serde_json::from_value::<EquityTotalReturnSwap>(obsolete).is_err());
}
