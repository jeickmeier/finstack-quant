//! Unit tests for deal-specific metrics (ABS, CMBS, RMBS).
//!
//! Tests cover:
//! - ABS speed, delinquency, charge-off, excess spread
//! - CMBS LTV, DSCR
//! - RMBS WAL sensitivity to PSA speed

// Deal-specific metrics are best tested in integration context
// where we can construct full instruments with realistic data

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;

use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AbsChargeOffCalculator, AbsCreditEnhancementCalculator, AssetPool, CmbsDscrCalculator,
    DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use std::sync::Arc;
use time::Month;

fn rmbs_instrument() -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Rmbs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "MORTGAGE-1",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    let tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.04 },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();

    StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "RMBS-TEST".into(),
            pool,
            tranches: TrancheStructure::new(vec![tranche]).unwrap(),
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse")
}

fn flat_discount_curve(base: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.960_789_439_152_323_2),
            (5.0, 0.818_730_753_077_981_8),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn cmbs_instrument() -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Cmbs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "MORTGAGE-1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    let tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.04 },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let tranches = TrancheStructure::new(vec![tranche]).unwrap();

    StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Cmbs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CMBS-TEST".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
}

fn abs_instrument() -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "AUTO-1",
        Money::new(80_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "AUTO-2",
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    let senior = Tranche::new(
        "A",
        0.0,
        80.0,
        TrancheSeniority::Senior,
        Money::new(80_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.04 },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let subordinate = Tranche::new(
        "B",
        80.0,
        100.0,
        TrancheSeniority::Subordinated,
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.08 },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let tranches = TrancheStructure::new(vec![senior, subordinate]).unwrap();

    StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-TEST".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
}

fn metric_context(instrument: StructuredCredit, as_of: Date) -> MetricContext {
    MetricContext::new(
        Arc::new(instrument),
        Arc::new(MarketContext::new()),
        as_of,
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    )
}

#[test]
fn test_abs_deal_specific_calculators_return_expected_values() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut abs = abs_instrument();
    abs.pool.cumulative_defaults =
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture");

    let charge_off = AbsChargeOffCalculator
        .calculate(&mut metric_context(abs.clone(), as_of))
        .unwrap();
    let credit_enhancement = AbsCreditEnhancementCalculator
        .calculate(&mut metric_context(abs, as_of))
        .unwrap();

    assert_eq!(charge_off, 5.0);
    assert!((credit_enhancement - 20.0).abs() < 1e-12);
}

#[test]
fn test_abs_charge_off_and_credit_enhancement_handle_zero_balances() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut empty_pool = AssetPool::new("EMPTY", DealType::Abs, Currency::USD);
    empty_pool.cumulative_defaults =
        Money::new(10_000.0, Currency::USD).expect("valid money fixture");
    let mut paid_off_tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::from((1_000_000_i64, Currency::USD)),
        RateSpec::Fixed { rate: 0.04 },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    paid_off_tranche.current_balance = Money::from((0_i64, Currency::USD));
    let empty_abs = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-EMPTY".into(),
            pool: empty_pool,
            tranches: TrancheStructure::new(vec![paid_off_tranche]).unwrap(),
            closing_date: as_of,
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");

    let charge_off = AbsChargeOffCalculator
        .calculate(&mut metric_context(empty_abs.clone(), as_of))
        .unwrap();
    let credit_enhancement = AbsCreditEnhancementCalculator
        .calculate(&mut metric_context(empty_abs, as_of))
        .unwrap();

    assert_eq!(charge_off, 0.0);
    assert_eq!(credit_enhancement, 0.0);
}

#[test]
fn test_cmbs_dscr_calculator_uses_loan_level_noi() {
    // The fixture loan is a non-amortizing 5% fixed-rate bond on 10mm par, so
    // its annual debt service is interest only: 10_000_000 * 0.05 = 500_000.
    let mut cmbs = cmbs_instrument();
    cmbs.pool.assets[0].noi =
        Some(Money::new(675_000.0, Currency::USD).expect("valid money fixture"));

    let dscr = CmbsDscrCalculator::new()
        .calculate(&mut metric_context(
            cmbs,
            Date::from_calendar_date(2025, Month::January, 1).unwrap(),
        ))
        .unwrap();

    assert!((dscr - 1.35).abs() < 1e-12);
}

#[test]
fn test_cmbs_dscr_requires_loan_noi_and_matching_currency() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let missing = CmbsDscrCalculator::new()
        .calculate(&mut metric_context(cmbs_instrument(), as_of))
        .expect_err("a pool without loan NOI should be rejected");
    assert!(missing.to_string().contains("pool.assets[].noi"));

    let mut mismatch = cmbs_instrument();
    let mut second = mismatch.pool.assets[0].clone();
    second.id = "MORTGAGE-2".into();
    second.noi = Some(Money::new(675_000.0, Currency::EUR).expect("valid money fixture"));
    mismatch.pool.assets[0].noi =
        Some(Money::new(675_000.0, Currency::USD).expect("valid money fixture"));
    mismatch.pool.assets.push(second);
    let err = CmbsDscrCalculator::new()
        .calculate(&mut metric_context(mismatch, as_of))
        .expect_err("currency mismatch should be rejected");
    assert!(matches!(
        err,
        finstack_quant_core::Error::CurrencyMismatch { .. }
    ));

    let mut zero_service = cmbs_instrument();
    zero_service.pool.assets[0].rate = 0.0;
    zero_service.pool.assets[0].noi =
        Some(Money::new(675_000.0, Currency::USD).expect("valid money fixture"));
    let err = CmbsDscrCalculator::new()
        .calculate(&mut metric_context(zero_service, as_of))
        .expect_err("zero debt service should be rejected");
    assert!(err.to_string().contains("positive loan debt service"));
}

#[test]
fn test_rmbs_wal_adjusts_with_psa_speed() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = MarketContext::new()
        .insert(flat_discount_curve(as_of))
        .expect("insert market curve");

    let wal = |speed| {
        let mut rmbs = rmbs_instrument();
        rmbs.credit_model.prepayment_spec = PrepaymentModelSpec::psa(speed).expect("valid model");
        rmbs.price_with_metrics(&market, as_of, &[MetricId::WAL], PricingOptions::default())
            .unwrap()
            .measures["wal"]
    };

    let wal_base = wal(1.0);
    let wal_fast = wal(2.0);
    assert!(wal_fast < wal_base, "Higher PSA speeds should shorten WAL");
}
