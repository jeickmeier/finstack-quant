//! Bond Future Integration Tests
//!
//! Comprehensive integration tests for bond future pricing, settlement marks,
//! and error handling using realistic UST 10-year contract parameters.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond_future::{
    BondFuture, DeliverableBond, UstContract, ust_conversion_factor,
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
    {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(coupon_rate).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((bond_id).into())
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-TREASURY".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("Test bond creation should succeed")
}

/// Deliverable basket for the March 2025 UST 10-year future, with conversion
/// factors prepared offline per CME IR232.
///
/// Forward clean price over factor at 21 March on the realistic market, from
/// `.plans/notebook-analyst-remediation/o4-references/bond_future_five_bond_basket.py`:
/// 116.41964348, 117.05031970, 113.80792417, 116.95212493 and 112.96324549.
/// The last bond is the cheapest to deliver.
fn create_deliverable_basket() -> Vec<DeliverableBond> {
    vec![
        DeliverableBond {
            bond: create_ust_bond(
                "US912828XG33",
                100_000.0,
                0.0375,
                date!(2023 - 07 - 15),
                date!(2034 - 07 - 15),
            ),
            conversion_factor: 0.8420,
        },
        DeliverableBond {
            bond: create_ust_bond(
                "US912828XH15",
                100_000.0,
                0.04,
                date!(2023 - 01 - 15),
                date!(2035 - 01 - 15),
            ),
            conversion_factor: 0.8539,
        },
        DeliverableBond {
            bond: create_ust_bond(
                "US912828XJ71",
                100_000.0,
                0.0425,
                date!(2024 - 01 - 15),
                date!(2033 - 01 - 15),
            ),
            conversion_factor: 0.8927,
        },
        DeliverableBond {
            bond: create_ust_bond(
                "US912828XK54",
                100_000.0,
                0.035,
                date!(2023 - 10 - 15),
                date!(2034 - 10 - 15),
            ),
            conversion_factor: 0.8210,
        },
        DeliverableBond {
            bond: create_ust_bond(
                "US912828XL38",
                100_000.0,
                0.045,
                date!(2024 - 07 - 15),
                date!(2032 - 07 - 15),
            ),
            conversion_factor: 0.9128,
        },
    ]
}

/// The 3.75% bond of the basket alone.
fn create_single_bond_basket() -> Vec<DeliverableBond> {
    let mut basket = create_deliverable_basket();
    basket.truncate(1);
    basket
}

/// 5% bond of March 2033 with its CME factor: sixteen semiannual 2.5% coupons
/// at 6% nominal.
fn create_five_percent_basket() -> Vec<DeliverableBond> {
    let bond = create_ust_bond(
        "US912828XG33",
        100_000.0,
        0.05,
        date!(2017 - 03 - 15),
        date!(2033 - 03 - 15),
    );
    let conversion_factor = ust_conversion_factor(UstContract::Zn, &bond, date!(2025 - 03 - 21))
        .expect("conversion factor");
    assert_eq!(conversion_factor, 0.9372);
    vec![DeliverableBond {
        bond,
        conversion_factor,
    }]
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
        .repo_day_count(DayCount::Act360)
        .deliverable_basket(config.deliverable_basket)
        .discount_curve_id(CurveId::new(config.discount_curve_id))
        .repo_curve_id_opt(Some(CurveId::new(config.discount_curve_id)))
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
        .repo_day_count(DayCount::Act360)
        .deliverable_basket(config.deliverable_basket)
        .discount_curve_id(CurveId::new(config.discount_curve_id))
        .repo_curve_id_opt(Some(CurveId::new(config.discount_curve_id)))
        .attributes(Attributes::new())
        .build()
}

// Integration Tests

#[test]
fn test_realistic_ust_10y_future_full_workflow() {
    let market = create_realistic_market();
    let basket = create_deliverable_basket();
    let as_of = date!(2025 - 01 - 15);
    let delivery = date!(2025 - 03 - 21);
    for deliverable in &basket {
        let factor = ust_conversion_factor(UstContract::Zn, &deliverable.bond, delivery)
            .expect("March conversion factor");
        assert_eq!(
            factor, deliverable.conversion_factor,
            "{}",
            deliverable.bond.id
        );
    }

    // Create UST 10Y futures contract (TYH5 = March 2025 expiry)
    // Contract specs:
    // - Notional: $1,000,000 (10 contracts × $100,000)
    // - Quoted price: 125.50 (representing 125-16/32 in fractional notation)
    // - Position: Long
    let mut future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5",
        contracts: 10.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: delivery,
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: basket,
        discount_curve_id: "USD-TREASURY",
    });

    let npv = future.value(&market, as_of).expect("live position NPV");
    assert_eq!(npv.currency(), Currency::USD);
    assert!(npv.amount() < 0.0);
    let model_price = future
        .fair_price(&market, as_of)
        .expect("live futures price");
    // Cheapest of the five independent carry references, times USD 10,000 a
    // point from the 125.50 entry.
    assert!((model_price - 112.963_245_492_703_76).abs() < 1e-9);
    assert!((npv.amount() + 125_367.545_072_962_4).abs() < 1e-6);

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
        .get_settlements(&market, settlement, settlement, true)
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

    let market = create_realistic_market();
    let basket = create_five_percent_basket();

    let future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5",
        contracts: 10.0,
        last_trading_date: expiry,
        delivery_start,
        settlement_date: last_delivery_date,
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: basket,
        discount_curve_id: "USD-TREASURY",
    });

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
    let future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5",
        contracts: 10.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: create_single_bond_basket(),
        discount_curve_id: "USD-TREASURY",
    });

    assert_eq!(future.default_model(), ModelKey::BondFutureCleanPriceProxy);
}

#[test]
fn test_short_position_npv() {
    // Test that short positions have opposite sign NPV
    let market = create_realistic_market();
    let as_of = date!(2025 - 01 - 15);

    // Create two futures: one long, one short, otherwise identical
    let long_future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5_LONG",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: create_single_bond_basket(),
        discount_curve_id: "USD-TREASURY",
    });

    let short_future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5_SHORT",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Short,
        deliverable_basket: create_single_bond_basket(),
        discount_curve_id: "USD-TREASURY",
    });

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
    let deliverable_bonds = create_deliverable_basket();

    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 04 - 02), // Expiry AFTER delivery end (invalid!)
        delivery_start: date!(2025 - 03 - 21),    // Delivery start
        settlement_date: date!(2025 - 03 - 31),   // Delivery end
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: deliverable_bonds,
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
    let deliverable_bonds = create_deliverable_basket();

    let result = try_create_ust_10y_future(TestBondFutureConfig {
        id: "INVALID",
        contracts: 1.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 31), // Delivery start AFTER delivery end (invalid!)
        settlement_date: date!(2025 - 03 - 21), // Delivery end
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: deliverable_bonds,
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
fn test_error_handling_negative_conversion_factor() {
    // Test validation: conversion_factor must be positive
    let mut deliverable_bonds = create_deliverable_basket();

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
    let as_of = date!(2025 - 01 - 15);

    // Create futures with 1, 5, and 10 contracts
    let future_1_contract = create_ust_10y_future(TestBondFutureConfig {
        id: "TY_1",
        contracts: 1.0, // 1 contract
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: create_single_bond_basket(),
        discount_curve_id: "USD-TREASURY",
    });

    let future_5_contracts = create_ust_10y_future(TestBondFutureConfig {
        id: "TY_5",
        contracts: 5.0, // 5 contracts
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: create_single_bond_basket(),
        discount_curve_id: "USD-TREASURY",
    });

    let future_10_contracts = create_ust_10y_future(TestBondFutureConfig {
        id: "TY_10",
        contracts: 10.0, // 10 contracts
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: create_single_bond_basket(),
        discount_curve_id: "USD-TREASURY",
    });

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

    let market = create_realistic_market();
    let basket = create_five_percent_basket();

    // Create bond future (10 contracts = $1M notional)
    let future = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5",
        contracts: 10.0,
        last_trading_date: expiry,
        delivery_start,
        settlement_date: last_delivery_date,
        entry_price: 125.50, // Quoted futures price
        position: Position::Long,
        deliverable_basket: basket,
        discount_curve_id: "USD-TREASURY",
    });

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

    let market = create_realistic_market();
    let basket = create_five_percent_basket();

    // Create long position
    let future_long = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5_LONG",
        contracts: 10.0,
        last_trading_date: expiry,
        delivery_start,
        settlement_date: last_delivery_date,
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: basket.clone(),
        discount_curve_id: "USD-TREASURY",
    });

    // Create short position
    let future_short = create_ust_10y_future(TestBondFutureConfig {
        id: "TYH5_SHORT",
        contracts: 10.0,
        last_trading_date: expiry,
        delivery_start,
        settlement_date: last_delivery_date,
        entry_price: 125.50,
        position: Position::Short,
        deliverable_basket: basket,
        discount_curve_id: "USD-TREASURY",
    });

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
/// values for the bond the basket ranking selects.
#[test]
fn test_futures_price_and_conversion_factor_metrics_match_pricer() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::{MetricContext, MetricId};
    use std::sync::Arc;

    let market = create_realistic_market();
    let basket = create_deliverable_basket();
    let as_of = date!(2025 - 01 - 15);

    let future = create_ust_10y_future(TestBondFutureConfig {
        id: "TY-METRICS",
        contracts: 10.0,
        last_trading_date: date!(2025 - 03 - 20),
        delivery_start: date!(2025 - 03 - 21),
        settlement_date: date!(2025 - 03 - 31),
        entry_price: 125.50,
        position: Position::Long,
        deliverable_basket: basket,
        discount_curve_id: "USD-TREASURY",
    });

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
        round_trip.get_metric_conventions()["futures_price"].denominator,
        Some(finstack_quant_valuations::metrics::MetricDenominator::ContractFace)
    );

    // Direct model price (same basket, market, valuation + delivery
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

    // Independent carry mark and factor of the cheapest of the five bonds.
    assert!((metric_price - 112.963_245_492_703_76).abs() < 1e-9);
    assert!((direct - 112.963_245_492_703_76).abs() < 1e-9);
    assert_eq!(metric_cf, 0.9128);
    // FuturesPrice metric must match the direct model-price calculation.
    assert!(
        (metric_price - direct).abs() < 1e-9,
        "FuturesPrice metric ({metric_price}) should match fair_price ({direct})"
    );
}
