//! Bond Future Integration Tests
//!
//! Comprehensive integration tests for bond future pricing, settlement marks,
//! and error handling using realistic UST 10-year contract parameters.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond_future::BondFuturePricer;
use finstack_quant_valuations::instruments::fixed_income::bond_future::{
    BondFuture, BondFutureSpecs, DeliverableBond,
};
use finstack_quant_valuations::instruments::{ListedFutureTerms, Position};
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations::pricer::{InstrumentType, ModelKey};
use time::macros::date;

/// Create a realistic market context with a UST discount curve.
///
/// The curve has approximately 20 tenors covering the full maturity spectrum
/// from overnight to 30 years, representing typical UST curve construction.
fn create_realistic_market() -> MarketContext {
    let base_date = date!(2025 - 01 - 15);

    // Precomputed UST discount factors, 4% nominal paid semiannually.
    let knots = [
        (0.0, 1.0),
        (0.25, 0.9901475429766743),
        (0.5, 0.9803921568627451),
        (1.0, 0.9611687812379854),
        (2.0, 0.9238454260265142),
        (3.0, 0.887971382186192),
        (5.0, 0.8203482998751551),
        (7.0, 0.7578750245882894),
        (10.0, 0.6729713331080575),
        (20.0, 0.45289041518523604),
        (30.0, 0.3047822664590699),
    ];

    let curve = DiscountCurve::builder(CurveId::new("USD-TREASURY"))
        .base_date(base_date)
        .knots(knots)
        .interp(InterpStyle::LogLinear) // Log-linear interpolation for discount factors
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Failed to build realistic discount curve");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Create a test bond with realistic UST parameters.
///
/// # Parameters
///
/// * `bond_id` - Unique identifier (e.g., CUSIP)
/// * `notional` - Face value
/// * `coupon_rate` - Annual coupon rate (e.g., 0.0375 for 3.75%)
/// * `issue` - Issue date
/// * `maturity` - Maturity date
fn create_ust_bond(
    bond_id: &str,
    notional: f64,
    coupon_rate: f64,
    issue: Date,
    maturity: Date,
) -> Bond {
    Bond::fixed(
        bond_id,
        Money::new(notional, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(coupon_rate).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-TREASURY",
    )
    .expect("Test bond creation should succeed")
}

/// Create a realistic deliverable basket for UST 10-year futures.
///
/// Returns a vector of bonds and their conversion factors.
/// In practice, conversion factors are published by the exchange (CBOT).
fn create_deliverable_basket() -> (Vec<Bond>, Vec<DeliverableBond>) {
    // Create 5 realistic deliverable bonds with varying coupons and maturities
    // All bonds must have at least 6.5 years remaining maturity to be deliverable
    // into the 10-year contract

    let bonds = vec![
        // Bond 1: 3.75% coupon, 9.5 years to maturity
        create_ust_bond(
            "US912828XG33",
            100_000.0,
            0.0375,
            date!(2023 - 07 - 15),
            date!(2034 - 07 - 15),
        ),
        // Bond 2: 4.00% coupon, 10 years to maturity
        create_ust_bond(
            "US912828XH15",
            100_000.0,
            0.04,
            date!(2023 - 01 - 15),
            date!(2035 - 01 - 15),
        ),
        // Bond 3: 4.25% coupon, 8 years to maturity
        create_ust_bond(
            "US912828XJ71",
            100_000.0,
            0.0425,
            date!(2024 - 01 - 15),
            date!(2033 - 01 - 15),
        ),
        // Bond 4: 3.50% coupon, 9 years to maturity
        create_ust_bond(
            "US912828XK54",
            100_000.0,
            0.035,
            date!(2023 - 10 - 15),
            date!(2034 - 10 - 15),
        ),
        // Bond 5: 4.50% coupon, 7.5 years to maturity
        create_ust_bond(
            "US912828XL38",
            100_000.0,
            0.045,
            date!(2024 - 07 - 15),
            date!(2032 - 07 - 15),
        ),
    ];

    // March 2025 conversion factors prepared offline per CME IR232.
    let deliverable_bonds = vec![
        DeliverableBond {
            bond_id: InstrumentId::new("US912828XG33"),
            conversion_factor: 0.8420,
        },
        DeliverableBond {
            bond_id: InstrumentId::new("US912828XH15"),
            conversion_factor: 0.8539,
        },
        DeliverableBond {
            bond_id: InstrumentId::new("US912828XJ71"),
            conversion_factor: 0.8927,
        },
        DeliverableBond {
            bond_id: InstrumentId::new("US912828XK54"),
            conversion_factor: 0.8210,
        },
        DeliverableBond {
            bond_id: InstrumentId::new("US912828XL38"),
            conversion_factor: 0.9128,
        },
    ];

    (bonds, deliverable_bonds)
}

/// Helper to create a UST 10Y bond future using the builder pattern.
struct TestBondFutureConfig {
    id: &'static str,
    contracts: f64,
    last_trading_date: Date,
    delivery_start: Date,
    settlement_date: Date,
    entry_price: f64,
    position: Position,
    deliverable_basket: Vec<DeliverableBond>,
    ctd_bond_id: &'static str,
    discount_curve_id: &'static str,
}

fn create_ust_10y_future(config: TestBondFutureConfig) -> BondFuture {
    BondFuture::builder()
        .id(InstrumentId::new(config.id))
        .terms(
            ListedFutureTerms::new(
                config.contracts,
                1_000.0,
                Currency::USD,
                config.entry_price,
                config.last_trading_date,
                config.settlement_date,
                config.position,
            )
            .expect("terms"),
        )
        .delivery_start(config.delivery_start)
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(config.deliverable_basket)
        .ctd_bond_id(InstrumentId::new(config.ctd_bond_id))
        .discount_curve_id(CurveId::new(config.discount_curve_id))
        .attributes(Attributes::new())
        .build()
        .expect("Future construction should succeed")
}

/// Helper to create a UST 10Y bond future with embedded CTD bond.
fn create_ust_10y_future_with_ctd(config: TestBondFutureConfig, ctd_bond: Bond) -> BondFuture {
    BondFuture::builder()
        .id(InstrumentId::new(config.id))
        .terms(
            ListedFutureTerms::new(
                config.contracts,
                1_000.0,
                Currency::USD,
                config.entry_price,
                config.last_trading_date,
                config.settlement_date,
                config.position,
            )
            .expect("terms"),
        )
        .delivery_start(config.delivery_start)
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(config.deliverable_basket)
        .ctd_bond_id(InstrumentId::new(config.ctd_bond_id))
        .ctd_bond(ctd_bond)
        .discount_curve_id(CurveId::new(config.discount_curve_id))
        .attributes(Attributes::new())
        .build()
        .expect("Future construction should succeed")
}

/// Helper to try building a UST 10Y bond future (may fail validation).
fn try_create_ust_10y_future(
    config: TestBondFutureConfig,
) -> finstack_quant_core::Result<BondFuture> {
    BondFuture::builder()
        .id(InstrumentId::new(config.id))
        .terms(ListedFutureTerms::new(
            config.contracts,
            1_000.0,
            Currency::USD,
            config.entry_price,
            config.last_trading_date,
            config.settlement_date,
            config.position,
        )?)
        .delivery_start(config.delivery_start)
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(config.deliverable_basket)
        .ctd_bond_id(InstrumentId::new(config.ctd_bond_id))
        .discount_curve_id(CurveId::new(config.discount_curve_id))
        .attributes(Attributes::new())
        .build()
}

// Integration Tests

#[test]
fn test_realistic_ust_10y_future_full_workflow() {
    // Setup: Create market context and deliverable basket
    let market = create_realistic_market();
    let (bonds, deliverable_bonds) = create_deliverable_basket();

    // CME IR232, 6% notional coupon, 10Y contract, quarterly maturity
    // rounding. The anchor is the delivery month, even when priced in January.
    let specs = BondFutureSpecs::ust_10y();
    let as_of = date!(2025 - 01 - 15);
    let delivery = date!(2025 - 03 - 21);
    assert_eq!(bonds.len(), deliverable_bonds.len());
    for (bond, deliverable) in bonds.iter().zip(&deliverable_bonds) {
        assert_eq!(bond.id, deliverable.bond_id);
        let cf = BondFuturePricer::calculate_conversion_factor(bond, &specs, delivery)
            .expect("March conversion factor");
        assert_eq!(cf, deliverable.conversion_factor, "{}", bond.id);
    }

    // The contract holder supplies the chosen deliverable.
    let ctd_bond = &bonds[0];

    // Create UST 10Y futures contract (TYH5 = March 2025 expiry)
    // Contract specs:
    // - Notional: $1,000,000 (10 contracts × $100,000)
    // - Quoted price: 125.50 (representing 125-16/32 in fractional notation)
    // - Position: Long
    let mut future = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5",
            contracts: 10.0,
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: delivery,
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: deliverable_bonds,
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    let npv = future.value(&market, as_of).expect("live position NPV");
    assert_eq!(npv.currency(), Currency::USD);
    assert!(npv.amount() < 0.0);
    let model_price = future
        .fair_price(&market, as_of)
        .expect("live futures price");
    // Same independent UST carry reference as test_multiple_contracts_scaling.
    assert!((model_price - 116.419_643_483_38).abs() < 1e-9);
    assert!((npv.amount() + 90_803.565_166_174).abs() < 1e-6);

    // Once trading ends the official mark is mandatory. A physical delivery
    // cannot be represented by a cash-only invoice from the entry price.
    use finstack_quant_cashflows::CashflowProvider;
    let settlement = future.terms.settlement_date;
    let err = future
        .mark_price(&market, settlement)
        .expect_err("missing settlement price");
    assert!(err.to_string().contains("requires settlement_price"));
    future.terms.settlement_price = Some(126.25);
    assert_eq!(future.mark_price(&market, settlement).unwrap(), 126.25);
    // Ten long contracts gain USD 750 each on the official 0.75 point move.
    assert_eq!(future.value(&market, settlement).unwrap().amount(), 7_500.0);
    let err = future
        .dated_cashflows(&market, settlement)
        .expect_err("physical delivery");
    assert!(
        err.to_string()
            .contains("physical delivery cannot be represented")
    );
}

#[test]
fn test_bond_future_pricer_registry_ctd_npv() {
    let as_of = date!(2025 - 01 - 15);
    let expiry = date!(2025 - 03 - 20);
    let delivery_start = date!(2025 - 03 - 21);
    let last_delivery_date = date!(2025 - 03 - 31);

    let ctd_bond = create_ust_bond(
        "US912828XG33",
        100_000.0,
        0.05,
        date!(2017 - 03 - 15),
        date!(2033 - 03 - 15),
    );

    let market = create_realistic_market();

    let conversion_factor = BondFuturePricer::calculate_conversion_factor(
        &ctd_bond,
        &BondFutureSpecs::ust_10y(),
        delivery_start,
    )
    .expect("Failed to calculate conversion factor");
    // CME March contract, 16 semiannual 2.5% coupons at 6% nominal.
    assert_eq!(conversion_factor, 0.9372);

    let basket = vec![DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor,
    }];

    let future = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5",
            contracts: 10.0,
            last_trading_date: expiry,
            delivery_start,
            settlement_date: last_delivery_date,
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: basket,
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond,
    );

    let registry = STANDARD.pricers();
    let result = registry
        .price_with_metrics(
            &future,
            ModelKey::BondFutureCleanPriceProxy,
            &market,
            as_of,
            &[],
            Default::default(),
        )
        .expect("Registry pricing should succeed");

    let direct = future.value(&market, as_of).expect("direct CTD pricing");
    // Offline QuantLib 1.43 US Settlement coupon dates, 4% nominal
    // semiannual discounting. The March coupon precedes delivery.
    // March 21 dirty USD 106,835.421308, six 30/360 accrued days.
    assert!((result.value.amount() + 115_946.564_502_619).abs() < 1e-6);
    assert!((direct.amount() + 115_946.564_502_619).abs() < 1e-6);
    assert!((result.value.amount() - direct.amount()).abs() < 1e-8);
}

#[test]
fn test_bond_future_default_model_uses_clean_price_proxy() {
    let mut deliverable_bonds = create_deliverable_basket().1;
    deliverable_bonds[0].conversion_factor = 0.8234;
    let future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5",
        contracts: 10.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: vec![deliverable_bonds[0].clone()],
        ctd_bond_id: "US912828XG33",
        discount_curve_id: "USD-TREASURY",
    });

    assert_eq!(future.default_model(), ModelKey::BondFutureCleanPriceProxy);
}

#[test]
fn test_short_position_npv() {
    // Test that short positions have opposite sign NPV
    let market = create_realistic_market();
    let (bonds, deliverable_bonds) = create_deliverable_basket();
    let as_of = date!(2025 - 01 - 15);

    let ctd_bond = &bonds[0];

    // Create two futures: one long, one short, otherwise identical
    let long_future = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5_LONG",
            contracts: 1.0,
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: date!(2025 - 03 - 21),
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: vec![deliverable_bonds[0].clone()],
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    let short_future = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5_SHORT",
            contracts: 1.0,
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: date!(2025 - 03 - 21),
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Short,
            deliverable_basket: vec![deliverable_bonds[0].clone()],
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    let npv_long = long_future
        .value(&market, as_of)
        .expect("Long NPV should succeed");

    let npv_short = short_future
        .value(&market, as_of)
        .expect("Short NPV should succeed");

    // Independent 30/360 CTD carry calculation described in the
    // multiple-contract test below, USD per long and short position.
    assert!((npv_long.amount() + 9_080.356_516_617).abs() < 1e-6);
    assert!((npv_short.amount() - 9_080.356_516_617).abs() < 1e-6);
}

#[test]
fn test_error_handling_invalid_dates() {
    // Test validation: last_trading_date must not follow delivery end (settlement_date)
    let (_, deliverable_bonds) = create_deliverable_basket();

    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 04 - 02), // Expiry AFTER delivery end (invalid!)
        delivery_start: date!(2025 - 03 - 21),    // Delivery start
        settlement_date: date!(2025 - 03 - 31),   // Delivery end
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: deliverable_bonds,
        ctd_bond_id: "US912828XG33",
        discount_curve_id: "USD-TREASURY",
    });

    assert!(
        result.is_err(),
        "Should fail validation when last_trading_date > terms.settlement_date"
    );
    let err = result.unwrap_err();
    assert!(
        format!("{}", err).contains("last_trading_date")
            && format!("{}", err).contains("settlement_date"),
        "Error message should mention date ordering: {}",
        err
    );
}

#[test]
fn test_error_handling_invalid_delivery_period() {
    // Test validation: delivery_start must not be after terms.settlement_date
    let (_, deliverable_bonds) = create_deliverable_basket();

    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 31), // Delivery start AFTER delivery end (invalid!)
        settlement_date: date!(2025 - 03 - 21), // Delivery end
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: deliverable_bonds,
        ctd_bond_id: "US912828XG33",
        discount_curve_id: "USD-TREASURY",
    });

    assert!(
        result.is_err(),
        "Should fail validation when delivery_start > terms.settlement_date"
    );
    let err = result.unwrap_err();
    assert!(
        format!("{}", err).contains("delivery_start")
            && format!("{}", err).contains("terms.settlement_date"),
        "Error message should mention delivery period: {}",
        err
    );
}

#[test]
fn test_error_handling_empty_basket() {
    // Test validation: deliverable_basket cannot be empty
    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: vec![], // Empty basket (invalid!)
        ctd_bond_id: "US912828XG33",
        discount_curve_id: "USD-TREASURY",
    });

    assert!(
        result.is_err(),
        "Should fail validation with empty deliverable basket"
    );
    let err = result.unwrap_err();
    assert!(
        format!("{}", err).contains("deliverable_basket"),
        "Error message should mention empty basket: {}",
        err
    );
}

#[test]
fn test_error_handling_ctd_not_in_basket() {
    // Test validation: ctd_bond_id must exist in deliverable_basket
    let (_, mut deliverable_bonds) = create_deliverable_basket();

    // Only include one bond in basket, but reference a different one as CTD
    deliverable_bonds.truncate(1);

    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: deliverable_bonds,
        ctd_bond_id: "NONEXISTENT_BOND", // Not in basket!
        discount_curve_id: "USD-TREASURY",
    });

    assert!(
        result.is_err(),
        "Should fail validation when CTD bond not in basket"
    );
    let err = result.unwrap_err();
    assert!(
        format!("{}", err).contains("ctd_bond_id"),
        "Error message should mention CTD not found: {}",
        err
    );
}

#[test]
fn test_error_handling_negative_conversion_factor() {
    // Test validation: conversion_factor must be positive
    let (_, mut deliverable_bonds) = create_deliverable_basket();

    // Set a negative conversion factor (invalid!)
    deliverable_bonds[0].conversion_factor = -0.5;

    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: deliverable_bonds,
        ctd_bond_id: "US912828XG33",
        discount_curve_id: "USD-TREASURY",
    });

    assert!(
        result.is_err(),
        "Should fail validation with negative conversion factor"
    );
    let err = result.unwrap_err();
    assert!(
        format!("{}", err).contains("conversion_factor"),
        "Error message should mention conversion factor: {}",
        err
    );
}

#[test]
fn test_multiple_contracts_scaling() {
    // Test that NPV scales correctly with number of contracts
    let market = create_realistic_market();
    let (bonds, deliverable_bonds) = create_deliverable_basket();
    let as_of = date!(2025 - 01 - 15);

    let ctd_bond = &bonds[0];
    // Create futures with 1, 5, and 10 contracts
    let future_1_contract = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TY_1",
            contracts: 1.0, // 1 contract
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: date!(2025 - 03 - 21),
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: vec![deliverable_bonds[0].clone()],
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    let future_5_contracts = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TY_5",
            contracts: 5.0, // 5 contracts
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: date!(2025 - 03 - 21),
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: vec![deliverable_bonds[0].clone()],
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    let future_10_contracts = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TY_10",
            contracts: 10.0, // 10 contracts
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: date!(2025 - 03 - 21),
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: vec![deliverable_bonds[0].clone()],
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    let npv_1 = future_1_contract
        .value(&market, as_of)
        .expect("1-contract NPV should succeed");

    let npv_5 = future_5_contracts
        .value(&market, as_of)
        .expect("5-contract NPV should succeed");

    let npv_10 = future_10_contracts
        .value(&market, as_of)
        .expect("10-contract NPV should succeed");

    // Offline semiannual USD 1,875 coupon ledger, QuantLib 1.43 US
    // Settlement modified following, 4% nominal semiannual ACT/365F.
    // Spot dirty USD 98,019.0685443 carried to March 21, 66 days accrued
    // on 30/360, CME factor 0.8420. Futures fair quote 116.41964348338.
    assert!((npv_1.amount() + 9_080.356_516_617).abs() < 1e-6);
    assert!((npv_5.amount() + 45_401.782_583_087).abs() < 1e-6);
    assert!((npv_10.amount() + 90_803.565_166_174).abs() < 1e-6);
}

#[test]
fn test_conversion_factor_calculation_accuracy() {
    // Test that conversion factor calculation produces reasonable values
    // for bonds with different coupons relative to the 6% standard
    let as_of = date!(2025 - 01 - 15);

    // Create three bonds: one below par (3%), one at par (6%), one above par (9%)
    let bond_below_par = create_ust_bond(
        "BELOW_PAR",
        100_000.0,
        0.03, // 3% coupon
        date!(2023 - 01 - 15),
        date!(2035 - 01 - 15),
    );

    let bond_at_par = create_ust_bond(
        "AT_PAR",
        100_000.0,
        0.06, // 6% coupon (standard)
        date!(2023 - 01 - 15),
        date!(2035 - 01 - 15),
    );

    let bond_above_par = create_ust_bond(
        "ABOVE_PAR",
        100_000.0,
        0.09, // 9% coupon
        date!(2023 - 01 - 15),
        date!(2035 - 01 - 15),
    );

    let cf_below = BondFuturePricer::calculate_conversion_factor(
        &bond_below_par,
        &BondFutureSpecs::ust_10y(),
        as_of,
    )
    .expect("CF for 3% bond should succeed");

    let cf_at = BondFuturePricer::calculate_conversion_factor(
        &bond_at_par,
        &BondFutureSpecs::ust_10y(),
        as_of,
    )
    .expect("CF for 6% bond should succeed");

    let cf_above = BondFuturePricer::calculate_conversion_factor(
        &bond_above_par,
        &BondFutureSpecs::ust_10y(),
        as_of,
    )
    .expect("CF for 9% bond should succeed");

    println!("3% coupon bond CF: {:.4}", cf_below);
    println!("6% coupon bond CF: {:.4}", cf_at);
    println!("9% coupon bond CF: {:.4}", cf_above);

    // Bonds with coupons below the standard should have CF < 1.0
    assert!(
        cf_below < 1.0,
        "3% bond should have CF < 1.0, got {}",
        cf_below
    );

    // Bonds with coupons at the standard should have CF ≈ 1.0
    assert!(
        (cf_at - 1.0).abs() < 0.05,
        "6% bond should have CF ≈ 1.0, got {}",
        cf_at
    );

    // Bonds with coupons above the standard should have CF > 1.0
    assert!(
        cf_above > 1.0,
        "9% bond should have CF > 1.0, got {}",
        cf_above
    );

    // Ordering: CF should increase with coupon
    assert!(cf_below < cf_at, "CF should increase with coupon rate");
    assert!(cf_at < cf_above, "CF should increase with coupon rate");
}

// DV01 Calculation Tests

/// Test that DV01 calculation works correctly for bond futures.
///
/// This test verifies:
/// 1. DV01 can be calculated via the metrics registry
/// 2. DV01 has the correct sign (negative for long positions when rates rise)
/// 3. Bucketed DV01 sums to total DV01 within reasonable tolerance
/// 4. DV01 magnitude is reasonable for a 10-year futures contract
#[test]
fn test_bond_future_dv01_calculation() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::{MetricContext, MetricId};
    use std::sync::Arc;

    // Setup market and instruments
    let as_of = date!(2025 - 01 - 15);
    let expiry = date!(2025 - 03 - 20);
    let delivery_start = date!(2025 - 03 - 21);
    let last_delivery_date = date!(2025 - 03 - 31);

    // Create CTD bond (5% coupon, maturing in ~8 years)
    let ctd_bond = create_ust_bond(
        "US912828XG33",
        100_000.0,
        0.05,
        date!(2017 - 03 - 15),
        date!(2033 - 03 - 15),
    );

    // Create market context (CTD bond is embedded in the instrument itself)
    let market = create_realistic_market();

    // Calculate conversion factor
    let conversion_factor = BondFuturePricer::calculate_conversion_factor(
        &ctd_bond,
        &BondFutureSpecs::ust_10y(),
        delivery_start,
    )
    .expect("Failed to calculate conversion factor");

    println!("Conversion factor: {:.4}", conversion_factor);

    // Create deliverable basket
    let basket = vec![DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor,
    }];

    // Create bond future (10 contracts = $1M notional)
    let future = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5",
            contracts: 10.0,
            last_trading_date: expiry,
            delivery_start,
            settlement_date: last_delivery_date,
            entry_price: 125.50, // Quoted futures price
            position: Position::Long,
            deliverable_basket: basket,
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond,
    );

    // Calculate NPV
    let pv = future
        .value(&market, as_of)
        .expect("Failed to calculate NPV");

    println!("Bond future NPV: ${:.2}", pv.amount());

    // Create metric context
    let mut context = MetricContext::new(
        Arc::new(future),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    // Get metrics registry
    let registry = STANDARD.metrics();

    // Compute DV01
    let metrics_to_compute = vec![MetricId::Dv01, MetricId::BucketedDv01];
    let results = registry
        .compute(&metrics_to_compute, &mut context)
        .expect("Failed to compute metrics");

    // Independent USD 2,500 coupon carry ledger as in the registry
    // test, shocked by +/-1 bp continuously compounded ACT/365F shifts.
    // The triangular shocks are applied to each coupon and the March
    // delivery funding date. USD/bp, allowing for differencing roundoff.
    assert!((results[&MetricId::Dv01] + 767.202_256_221).abs() < 1e-6);
    assert!((results[&MetricId::BucketedDv01] + 767.202_206_713).abs() < 1e-6);
    let targets = [
        ("3m", 20.300_347_831),
        ("6m", -1.164_474_512),
        ("1y", -4.473_695_431),
        ("2y", -9.902_706_739),
        ("3y", -23.372_824_375),
        ("5y", -43.853_139_949),
        ("7y", -447.279_748_366),
        ("10y", -257.455_965_172),
        ("15y", 0.0),
        ("20y", 0.0),
        ("30y", 0.0),
    ];
    assert_eq!(
        context
            .computed
            .keys()
            .filter(|id| id.as_str().starts_with("bucketed_dv01::USD-TREASURY::"))
            .count(),
        targets.len()
    );
    for (tenor, expected) in targets {
        let id = MetricId::composite(&MetricId::BucketedDv01, &["USD-TREASURY", tenor]);
        assert!((context.computed[&id] - expected).abs() < 1e-6, "{id:?}");
    }
}

/// Test DV01 sign convention for short positions.
///
/// DV01 should have opposite sign for short vs long positions.
#[test]
fn test_bond_future_dv01_sign_convention() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::{MetricContext, MetricId};
    use std::sync::Arc;

    let as_of = date!(2025 - 01 - 15);
    let expiry = date!(2025 - 03 - 20);
    let delivery_start = date!(2025 - 03 - 21);
    let last_delivery_date = date!(2025 - 03 - 31);

    // Create CTD bond
    let ctd_bond = create_ust_bond(
        "US912828XG33",
        100_000.0,
        0.05,
        date!(2017 - 03 - 15),
        date!(2033 - 03 - 15),
    );

    // Create market context (CTD bond is embedded in the instrument itself)
    let market = create_realistic_market();

    let conversion_factor = BondFuturePricer::calculate_conversion_factor(
        &ctd_bond,
        &BondFutureSpecs::ust_10y(),
        delivery_start,
    )
    .expect("Failed to calculate conversion factor");
    // CME March contract, 16 semiannual 2.5% coupons at 6% nominal.
    assert_eq!(conversion_factor, 0.9372);

    let basket = vec![DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor,
    }];

    // Create long position
    let future_long = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5_LONG",
            contracts: 10.0,
            last_trading_date: expiry,
            delivery_start,
            settlement_date: last_delivery_date,
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: basket.clone(),
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond.clone(),
    );

    // Create short position
    let future_short = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TYH5_SHORT",
            contracts: 10.0,
            last_trading_date: expiry,
            delivery_start,
            settlement_date: last_delivery_date,
            entry_price: 125.50,
            position: Position::Short,
            deliverable_basket: basket,
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond,
    );

    // Calculate DV01 for long position
    let pv_long = future_long.value(&market, as_of).unwrap();
    let mut context_long = MetricContext::new(
        Arc::new(future_long),
        Arc::new(market.clone()),
        as_of,
        pv_long,
        MetricContext::default_config(),
    );

    let registry = STANDARD.metrics();
    let results_long = registry
        .compute(&[MetricId::Dv01], &mut context_long)
        .expect("Failed to compute DV01 for long position");
    let dv01_long = *results_long.get(&MetricId::Dv01).unwrap();

    // Calculate DV01 for short position
    let pv_short = future_short.value(&market, as_of).unwrap();
    let mut context_short = MetricContext::new(
        Arc::new(future_short),
        Arc::new(market),
        as_of,
        pv_short,
        MetricContext::default_config(),
    );

    let results_short = registry
        .compute(&[MetricId::Dv01], &mut context_short)
        .expect("Failed to compute DV01 for short position");
    let dv01_short = *results_short.get(&MetricId::Dv01).unwrap();

    // Signed USD per bp from the independent CTD shocks above.
    assert!((dv01_long + 767.202_256_221).abs() < 1e-6);
    assert!((dv01_short - 767.202_256_221).abs() < 1e-6);
}

#[test]
fn test_bucketed_dv01_registration() {
    // Verify that BucketedDv01 metric is correctly registered for BondFuture
    //
    // NOTE: This test only verifies metric registration, not end-to-end calculation.
    // Full bucketed DV01 calculation requires BondFuture::value() to resolve the CTD
    // bond from the MarketContext instrument registry.

    use finstack_quant_valuations::metrics::MetricId;

    let registry = STANDARD.metrics();

    // Verify BondFuture has metrics registered
    let bond_future_metrics = registry.metrics_for_instrument(InstrumentType::BondFuture);

    assert!(
        bond_future_metrics.contains(&MetricId::Dv01),
        "DV01 metric should be registered for BondFuture"
    );

    assert!(
        bond_future_metrics.contains(&MetricId::BucketedDv01),
        "BucketedDv01 metric should be registered for BondFuture"
    );

    assert!(
        bond_future_metrics.contains(&MetricId::Theta),
        "Theta metric should be registered for BondFuture"
    );

    println!("✓ BucketedDv01 metric is correctly registered for BondFuture");
    println!("  - Uses UnifiedDv01Calculator with triangular_key_rate() configuration");
    println!("  - Provides standard IR buckets: 3M, 6M, 1Y, 2Y, 3Y, 5Y, 7Y, 10Y, 15Y, 20Y, 30Y");
    println!("  - Conversion factor scaling is automatic via pricing formula");
}

/// The registered `FuturesPrice` and `ConversionFactor` metrics dispatch through
/// the registry but were previously only exercised via the direct pricer
/// methods. These confirm the registry path returns exactly the direct-call
/// values: `ConversionFactor` == the CTD's basket CF, and `FuturesPrice` ==
/// `BondFuture::fair_price` for the embedded CTD.
#[test]
fn test_futures_price_and_conversion_factor_metrics_match_pricer() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::{MetricContext, MetricId};
    use std::sync::Arc;

    let market = create_realistic_market();
    let (bonds, deliverable_bonds) = create_deliverable_basket();
    let as_of = date!(2025 - 01 - 15);
    let ctd_bond = bonds[0].clone();
    let ctd_cf = deliverable_bonds[0].conversion_factor;

    let future = create_ust_10y_future_with_ctd(
        TestBondFutureConfig {
            id: "TY-METRICS",
            contracts: 10.0,
            last_trading_date: date!(2025 - 03 - 20),
            delivery_start: date!(2025 - 03 - 21),
            settlement_date: date!(2025 - 03 - 31),
            entry_price: 125.50,
            position: Position::Long,
            deliverable_basket: deliverable_bonds,
            ctd_bond_id: "US912828XG33",
            discount_curve_id: "USD-TREASURY",
        },
        ctd_bond,
    );

    let priced = future
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FuturesPrice],
            Default::default(),
        )
        .expect("priced lifecycle mark");
    let round_trip: finstack_quant_valuations::results::ValuationResult =
        serde_json::from_str(&serde_json::to_string(&priced).unwrap()).unwrap();
    assert_eq!(
        round_trip.metric_units()["futures_price"].as_str(),
        "price_points"
    );
    assert_eq!(
        round_trip.metric_conventions["futures_price"].denominator,
        Some(finstack_quant_valuations::metrics::MetricDenominator::ContractFace)
    );

    // Direct model price (same embedded CTD, market, valuation + delivery
    // date the metric calculator uses) — computed before `future`/`market`
    // are moved.
    let direct = future
        .fair_price(&market, as_of)
        .expect("direct model price");

    let pv = future.value(&market, as_of).expect("future should value");
    let mut ctx = MetricContext::new(
        Arc::new(future),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();
    let results = registry
        .compute(
            &[MetricId::FuturesPrice, MetricId::ConversionFactor],
            &mut ctx,
        )
        .expect("FuturesPrice/ConversionFactor metrics should compute");
    let metric_cf = *results.get(&MetricId::ConversionFactor).unwrap();
    let metric_price = *results.get(&MetricId::FuturesPrice).unwrap();

    // Independent carry mark and CME factor from the 3.75% CTD case.
    assert!((metric_price - 116.419_643_483_38).abs() < 1e-9);
    assert!((direct - 116.419_643_483_38).abs() < 1e-9);
    assert_eq!(metric_cf, 0.8420);
    // ConversionFactor metric returns the CTD bond's basket conversion factor.
    assert!(
        (metric_cf - ctd_cf).abs() < 1e-12,
        "ConversionFactor metric ({metric_cf}) should equal the CTD basket CF ({ctd_cf})"
    );
    // FuturesPrice metric must match the direct model-price calculation.
    assert!(
        (metric_price - direct).abs() < 1e-9,
        "FuturesPrice metric ({metric_price}) should match fair_price ({direct})"
    );
}
