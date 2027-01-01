//! Integration tests for calendar handling in structured credit instruments.
//!
//! These tests verify:
//! - Required calendar validation (fail-fast on missing calendar)
//! - Invalid calendar ID detection
//! - Payment schedule respects US holiday calendar
//! - WAL calculations are deterministic with proper calendar

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

// Test Helpers

fn closing_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

fn maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn create_test_pool() -> AssetPool {
    let mut pool = AssetPool::new("TEST_POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::floating_rate_loan(
        "LOAN_1",
        Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        DayCount::Act360,
        2,
    ));
    pool
}

fn create_test_tranches() -> TrancheStructure {
    let senior = Tranche::new(
        "SENIOR_A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        maturity_date(),
    )
    .expect("Failed to create senior tranche");
    TrancheStructure::new(vec![senior]).expect("Failed to create tranche structure")
}

fn create_test_market() -> MarketContext {
    let discount_curve = DiscountCurve::builder("USD_OIS")
        .base_date(test_date())
        .knots(vec![(0.0, 1.0), (0.25, 0.9875), (1.0, 0.95), (5.0, 0.78)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Failed to create discount curve");

    let forward_curve = ForwardCurve::builder("SOFR-3M")
        .base_date(closing_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (0.125, 0.993761726829577),
            (0.25, 0.987546939169827),
            (0.375, 0.98135568375037),
            (0.5, 0.97518800590862),
            (0.625, 0.969043949595689),
            (0.75, 0.962923557382358),
            (0.875, 0.956826870465128),
            (1.0, 0.950753928672327),
            (1.125, 0.944697389993104),
            (1.25, 0.938650099695679),
            (1.375, 0.932612375318451),
            (1.5, 0.926584531468335),
            (1.625, 0.920566879800429),
            (1.75, 0.914559728998251),
            (1.875, 0.90856338475459),
            (2.0, 0.902578149752926),
            (2.1875, 0.893642726250994),
            (2.375, 0.884775025292286),
            (2.5625, 0.875974788465878),
            (2.75, 0.867241755208159),
            (2.9375, 0.85857566284855),
            (3.125, 0.84997624665501),
            (3.3125, 0.841443239879327),
            (3.5, 0.832976373802199),
            (3.6875, 0.824575377778082),
            (3.875, 0.816239979279819),
            (4.0625, 0.807969903943038),
            (4.25, 0.799764875610314),
            (4.4375, 0.79162461637509),
            (4.625, 0.783548846625366),
            (4.8125, 0.775537285087136),
            (5.0, 0.767589648867573),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Failed to create forward curve");

    let fixings = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:SOFR-3M",
        vec![
            (
                Date::from_calendar_date(2023, Month::December, 28).unwrap(),
                0.05,
            ),
            (
                Date::from_calendar_date(2024, Month::March, 28).unwrap(),
                0.05,
            ),
            (
                Date::from_calendar_date(2024, Month::June, 27).unwrap(),
                0.05,
            ),
            (
                Date::from_calendar_date(2024, Month::September, 27).unwrap(),
                0.05,
            ),
            (
                Date::from_calendar_date(2024, Month::October, 2).unwrap(),
                0.05,
            ),
            (
                Date::from_calendar_date(2024, Month::December, 30).unwrap(),
                0.05,
            ),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("SOFR-3M fixing series");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(forward_curve)
        .expect("insert market curve")
        .insert_series(fixings)
}

// Calendar Validation Tests

#[test]
fn test_missing_calendar_fails_with_helpful_message() {
    // Arrange: Create CLO WITHOUT setting calendar_id
    let clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "NO_CALENDAR_CLO".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    // Note: NOT calling .with_calendar_id()

    let market = create_test_market();

    // Act
    let result = clo.get_settlements(&market, test_date(), test_date(), true);

    // Assert: Should fail with a validation error mentioning calendar requirement
    assert!(result.is_err(), "Should fail when calendar is missing");

    let error = result.unwrap_err();
    let error_msg = format!("{}", error);
    assert!(
        error_msg.contains("calendar_id"),
        "Error should mention calendar_id: {}",
        error_msg
    );
}

#[test]
fn test_invalid_calendar_id_fails_with_available_options() {
    // Arrange: Create CLO with an invalid calendar ID
    let clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "INVALID_CALENDAR_CLO".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("NONEXISTENT_CALENDAR");

    let market = create_test_market();

    // Act
    let result = clo.get_settlements(&market, test_date(), test_date(), true);

    // Assert: Should fail through the shared strict calendar resolver.
    assert!(result.is_err(), "Should fail for invalid calendar");

    let error = result.unwrap_err();
    let error_msg = format!("{}", error);

    // Error should identify the invalid calendar.
    assert!(
        error_msg.contains("NONEXISTENT_CALENDAR"),
        "Error should mention the invalid calendar ID: {}",
        error_msg
    );
}

#[test]
fn test_valid_nyse_calendar_succeeds() {
    // Arrange: Create CLO with valid NYSE calendar
    let clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "NYSE_CALENDAR_CLO".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    let market = create_test_market();

    // Act
    let result = clo.get_settlements(&market, test_date(), test_date(), true);

    // Assert: Should succeed
    assert!(
        result.is_ok(),
        "Should succeed with valid NYSE calendar: {:?}",
        result.err()
    );

    let flows = result.unwrap();
    assert!(!flows.is_empty(), "Should generate cashflows");
}

#[test]
fn test_valid_target2_calendar_succeeds() {
    // Arrange: Create CLO with valid TARGET2 calendar (European)
    let clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TARGET2_CALENDAR_CLO".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("target2");

    let market = create_test_market();

    // Act
    let result = clo.get_settlements(&market, test_date(), test_date(), true);

    // Assert: Should succeed
    assert!(
        result.is_ok(),
        "Should succeed with valid TARGET2 calendar: {:?}",
        result.err()
    );
}

// Holiday-Aware Schedule Tests

#[test]
fn test_clo_schedule_avoids_us_holidays() {
    // Arrange: Create CLO spanning a period with US holidays
    // Using a first payment date near July 4th to test holiday adjustment
    let mut clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "HOLIDAY_TEST_CLO".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    clo.first_payment_date = time::macros::date!(2024 - 04 - 04);
    let market = create_test_market();

    // Act
    let flows = clo
        .get_settlements(&market, test_date(), test_date(), true)
        .unwrap();

    // Friday July 4 is closed. Following Monday July 7 is open.
    assert!(
        flows
            .iter()
            .any(|(day, _)| *day == time::macros::date!(2025 - 07 - 07))
    );
    assert!(
        !flows
            .iter()
            .any(|(day, _)| *day == time::macros::date!(2025 - 07 - 04))
    );
    // Assert: No payment dates should fall on weekends
    for (date, _) in &flows {
        let weekday = date.weekday();
        assert!(
            weekday != time::Weekday::Saturday && weekday != time::Weekday::Sunday,
            "Payment date {} falls on weekend",
            date
        );
    }
}

#[test]
fn test_seasoned_clo_keeps_contractual_coupon_grid() {
    let mut clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "SEASONED_CLO".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    clo.first_payment_date = Date::from_calendar_date(2024, Month::April, 1).unwrap();

    let market = create_test_market();
    let as_of = Date::from_calendar_date(2025, Month::February, 15).unwrap();
    let flows = clo
        .get_settlements(&market, as_of, as_of, true)
        .expect("seasoned CLO flows");

    let first_future_flow = flows.first().expect("future flow").0;
    assert_eq!(
        first_future_flow,
        Date::from_calendar_date(2025, Month::April, 1).unwrap(),
        "future schedule should stay on the contractual grid rather than re-anchor from as_of"
    );
}

#[test]
fn test_payment_schedule_is_deterministic_with_calendar() {
    // Arrange: Create two identical CLOs with same calendar
    let clo1 = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "DETERMINISTIC_CLO_1".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    let clo2 = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "DETERMINISTIC_CLO_2".into(),
            pool: create_test_pool(),
            tranches: create_test_tranches(),
            closing_date: closing_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD_OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");

    let market = create_test_market();

    // Act
    let flows1 = clo1
        .get_settlements(&market, test_date(), test_date(), true)
        .unwrap();
    let flows2 = clo2
        .get_settlements(&market, test_date(), test_date(), true)
        .unwrap();

    // Assert: Payment dates should be identical
    assert_eq!(
        flows1.len(),
        flows2.len(),
        "Same structure should produce same number of cashflows"
    );

    for ((date1, _), (date2, _)) in flows1.iter().zip(flows2.iter()) {
        assert_eq!(date1, date2, "Payment dates should be deterministic");
    }
}
