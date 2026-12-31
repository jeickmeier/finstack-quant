//! Core portfolio and builder tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::{AttributeValue, DUMMY_ENTITY_ID, Entity};
use finstack_quant_portfolio::valuation::value_portfolio;
use finstack_quant_portfolio::{Error, Portfolio};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;

#[test]
fn getters_and_tag_filters() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(1);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let p = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units)
        .unwrap()
        .with_attribute("sector", "Tech");

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(p)
        .build()
        .unwrap();

    assert!(portfolio.get_position("P").is_some());
    assert_eq!(
        portfolio
            .positions()
            .iter()
            .filter(|position| position.entity_id.as_str() == "E")
            .count(),
        1
    );
    assert_eq!(
        portfolio
            .positions()
            .iter()
            .filter(|position| position.attributes.get("sector")
                == Some(&AttributeValue::Text("Tech".to_string())))
            .count(),
        1
    );
}

#[test]
fn validate_unknown_entity_fails() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(1);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let p = Position::new("P", "UNKNOWN", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();

    let err = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(p)
        .build()
        .unwrap_err();
    match err {
        Error::UnknownEntity { .. } => {}
        other => panic!("unexpected error: {:?}", other),
    }
}

#[test]
fn explicit_position_mutators_keep_lookup_index_in_sync() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(1);

    let dep1 = Deposit::builder()
        .id("D1".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    let dep2 = Deposit::builder()
        .id("D2".into())
        .notional(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pos1 = Position::new("P1", "E", "D1", Arc::new(dep1), 1.0, PositionUnit::Units).unwrap();
    let pos2 = Position::new("P2", "E", "D2", Arc::new(dep2), 1.0, PositionUnit::Units).unwrap();

    let mut portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .build()
        .unwrap();

    portfolio.add_position(pos1).unwrap();
    assert_eq!(portfolio.positions().len(), 1);
    assert!(portfolio.get_position("P1").is_some());

    portfolio.set_positions(vec![pos2]).unwrap();
    assert_eq!(portfolio.positions().len(), 1);
    assert!(portfolio.get_position("P1").is_none());
    assert!(portfolio.get_position("P2").is_some());
}

#[test]
fn set_positions_rejects_duplicate_position_ids() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(1);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pos = Position::new("P1", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();

    let mut portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .build()
        .unwrap();

    let err = portfolio
        .set_positions(vec![pos.clone(), pos])
        .expect_err("duplicate position IDs should be rejected");
    assert!(err.to_string().contains("Duplicate position ID: P1"));
    assert!(portfolio.positions().is_empty());
}

#[test]
fn builder_required_fields_and_dummy_auto_create() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(1);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let p = Position::new(
        "P",
        DUMMY_ENTITY_ID,
        "D",
        Arc::new(dep),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    // Missing base_currency
    assert!(Portfolio::builder("P").as_of(as_of).build().is_err());
    // Missing as_of
    assert!(
        Portfolio::builder("P")
            .base_currency(Currency::USD)
            .build()
            .is_err()
    );

    // Dummy should be auto-created because position references it
    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(p)
        .build()
        .unwrap();
    assert!(portfolio.entities().contains_key(DUMMY_ENTITY_ID));
}

#[test]
fn notional_two_lot_deposit_native_pv_is_twice_one_lot() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(30);
    let market = market_with_usd();
    let config = FinstackConfig::default();

    let deposit = Deposit::builder()
        .id("DEP_1M".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let one_lot = Position::new(
        "POS_1LOT",
        "E",
        "DEP_1M",
        Arc::new(deposit.clone()),
        1.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )
    .unwrap();
    let two_lot = Position::new(
        "POS_2LOT",
        "E",
        "DEP_1M",
        Arc::new(deposit),
        2.0,
        PositionUnit::Notional(Some(Currency::USD)),
    )
    .unwrap();

    let portfolio = Portfolio::builder("P")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(one_lot)
        .position(two_lot)
        .build()
        .unwrap();

    let valuation = value_portfolio(&portfolio, &market, &config, &Default::default()).unwrap();
    let pv_one = valuation
        .get_position_value("POS_1LOT")
        .unwrap()
        .value_native
        .amount();
    let pv_two = valuation
        .get_position_value("POS_2LOT")
        .unwrap()
        .value_native
        .amount();

    // Single and double holder-view maturity proceeds, ACT/360, no discount.
    assert_eq!(pv_one, 1_003_750.0);
    assert_eq!(pv_two, 2_007_500.0);
}

#[test]
fn value_portfolio_propagates_notional_currency_mismatch() {
    let as_of = base_date();
    let maturity = as_of + time::Duration::days(30);
    let market = market_with_usd();
    let config = FinstackConfig::default();

    let deposit = Deposit::builder()
        .id("DEP_USD".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deposit");

    let mismatched = Position::new(
        "POS_MISMATCH",
        "E",
        "DEP_USD",
        Arc::new(deposit),
        1.0,
        PositionUnit::Notional(Some(Currency::EUR)),
    )
    .expect("position");

    let portfolio = Portfolio::builder("MISMATCH")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(mismatched)
        .build()
        .expect("portfolio");

    let err = value_portfolio(&portfolio, &market, &config, &Default::default())
        .expect_err("Notional(Some(EUR)) on a USD deposit must fail valuation");
    assert!(
        matches!(
            err,
            Error::Core(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::EUR,
                actual: Currency::USD
            })
        ),
        "expected CurrencyMismatch, got {err:?}"
    );
}
