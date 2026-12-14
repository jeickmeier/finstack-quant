//! Numerical stability tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::{Error, Portfolio};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use time::Duration;

fn deposit_position(id: &str, notional: f64, quantity: f64) -> Position {
    let as_of = base_date();
    let deposit = Deposit::builder()
        .id(format!("DEP_{id}").into())
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(30))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .build()
        .unwrap();
    Position::new(
        format!("POS_{id}"),
        "ENTITY_A",
        format!("DEP_{id}"),
        Arc::new(deposit),
        quantity,
        PositionUnit::Units,
    )
    .unwrap()
}

fn total_of(positions: Vec<Position>) -> f64 {
    let mut builder = Portfolio::builder("BOOK")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("ENTITY_A"));
    for position in positions {
        builder = builder.position(position);
    }
    finstack_quant_portfolio::valuation::value_portfolio(
        &builder.build().unwrap(),
        &market_with_usd(),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .unwrap()
    .total_base_currency
    .amount()
}

#[test]
fn test_compensated_summation_large_portfolio() {
    // A huge long, a small position, and the same huge position short, in that
    // order. The huge pair cancels exactly, so the book is worth exactly the
    // small position. Naive left-to-right summation rounds the small value into
    // the huge one's last bit (ulp ~0.5 at 1e15) and comes back with a multiple
    // of that ulp instead.
    let small = total_of(vec![deposit_position("SMALL", 1_000.0, 1.0)]);
    let huge = total_of(vec![deposit_position("HUGE", 1e18, 1.0)]);
    assert!(
        huge.abs() > 1e14,
        "the huge leg must dwarf the small one: {huge}"
    );
    let naive = huge + small - huge;
    assert_ne!(naive, small, "the case must defeat naive summation");

    let total = total_of(vec![
        deposit_position("HUGE_LONG", 1e18, 1.0),
        deposit_position("SMALL", 1_000.0, 1.0),
        deposit_position("HUGE_SHORT", 1e18, -1.0),
    ]);
    assert_eq!(total, small);
}

#[test]
fn test_inf_quantity_rejected() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let deposit = Deposit::builder()
        .id("DEP_INF".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .build()
        .unwrap();

    // Try to create position with Inf quantity
    let result = Position::new(
        "POS_INF",
        "ENTITY_A",
        "DEP_INF",
        Arc::new(deposit),
        f64::INFINITY,
        PositionUnit::Units,
    );

    assert!(
        result.is_err(),
        "Position::new() should reject Inf quantity"
    );

    match result {
        Err(Error::InvalidInput(msg)) => {
            assert!(
                msg.contains("finite"),
                "Error message should mention 'finite'"
            );
        }
        other => panic!("Expected InvalidInput error, got: {:?}", other),
    }
}

#[test]
fn test_nan_quantity_rejected() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let deposit = Deposit::builder()
        .id("DEP_NAN".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .build()
        .unwrap();

    // Try to create position with NaN quantity
    let result = Position::new(
        "POS_NAN",
        "ENTITY_A",
        "DEP_NAN",
        Arc::new(deposit),
        f64::NAN,
        PositionUnit::Units,
    );

    assert!(
        result.is_err(),
        "Position::new() should reject NaN quantity"
    );

    match result {
        Err(Error::InvalidInput(msg)) => {
            assert!(
                msg.contains("finite"),
                "Error message should mention 'finite'"
            );
        }
        other => panic!("Expected InvalidInput error, got: {:?}", other),
    }
}

#[test]
fn test_neumaier_sum_accuracy() {
    // 1e16 + 1 rounds back to 1e16 (ulp 2), so naive summation loses the 1.
    let values = [1e16, 1.0, -1e16];
    let naive: f64 = values.iter().sum();
    assert_eq!(naive, 0.0);
    assert_eq!(
        neumaier_sum(values.iter().copied()).expect("finite sum"),
        1.0
    );
}
