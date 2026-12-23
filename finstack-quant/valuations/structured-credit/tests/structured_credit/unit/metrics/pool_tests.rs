//! Unit tests for pool characteristic metrics.
//!
//! Tests cover:
//! - WAC/WAS calculations
//! - Default rate aggregation
//! - Basic pool stats output consistency

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CdrCalculator, CloWarfCalculator, CprCalculator, DealType, PoolAsset,
    StructuredCredit, Tranche, TrancheStructure, calculate_pool_stats, pool_report,
};
use std::sync::Arc;
use time::Month;

fn maturity_date() -> finstack_quant_core::dates::Date {
    finstack_quant_core::dates::Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn tranche_structure() -> TrancheStructure {
    let tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(8_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed { rate: 0.04 },
        maturity_date(),
    )
    .unwrap();
    TrancheStructure::new(vec![tranche]).unwrap()
}

fn metric_context(instrument: StructuredCredit) -> MetricContext {
    MetricContext::new(
        Arc::new(instrument),
        Arc::new(MarketContext::new()),
        as_of(),
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    )
}

#[test]
fn test_pool_stats_weighted_spread_and_coupon() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        DayCount::Act360,
        2,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        maturity_date(),
        DayCount::Thirty360,
    ));

    let stats = calculate_pool_stats(&pool, maturity_date()).expect("stats");

    // Fixed-rate B1 has no explicit spread component, so it is excluded
    // from WAS (no rate × 10⁴ fallback): only L1's 400bps contributes.
    let expected_was = 400.0;
    assert!(
        (stats.weighted_avg_spread_bp.expect("spread balance") - expected_was).abs() < 1e-6,
        "Weighted avg spread should match balance-weighted spreads over \
         assets that carry a spread"
    );
    assert!(
        stats.wac.expect("fixed-rate balance") > 0.0,
        "Weighted avg coupon should be positive for fixed/floating assets"
    );
}

#[test]
fn test_pool_stats_default_rate() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    let mut defaulted = PoolAsset::fixed_rate_bond(
        "D1",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        maturity_date(),
        DayCount::Thirty360,
    );
    defaulted.defaulted = true;

    pool.assets.push(defaulted);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "D2",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        maturity_date(),
        DayCount::Thirty360,
    ));

    let stats = calculate_pool_stats(&pool, maturity_date()).expect("stats");
    assert!(
        (stats.defaulted_balance_pct - 33.333333).abs() < 1e-3,
        "Default rate should reflect defaulted balance share"
    );
}

#[test]
fn test_clo_warf_calculator_matches_weighted_average_factors() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(
        PoolAsset::fixed_rate_bond(
            "B1",
            Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity_date(),
            DayCount::Thirty360,
        )
        .with_rating(CreditRating::BB),
    );
    pool.assets.push(
        PoolAsset::fixed_rate_bond(
            "B2",
            Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"),
            0.08,
            maturity_date(),
            DayCount::Thirty360,
        )
        .with_rating(CreditRating::B),
    );

    let instrument = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CLO_WARF".into(),
            pool,
            tranches: tranche_structure(),
            closing_date: as_of(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let mut context = metric_context(instrument);

    let warf = CloWarfCalculator.calculate(&mut context).unwrap();
    // Hand-weighted rating factors 1,350 (BB) and 2,720 (B), 5:3 by face.
    let expected = 1_863.75;

    assert!(
        (warf - expected).abs() < 1e-10,
        "Expected WARF {expected}, got {warf}"
    );
}

#[test]
fn test_pool_report_warf_equals_the_clo_warf_metric() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    let bond = |id: &str, balance: f64| {
        PoolAsset::fixed_rate_bond(
            id,
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity_date(),
            DayCount::Thirty360,
        )
    };
    pool.assets
        .push(bond("BB", 500.0).with_rating(CreditRating::BB));
    pool.assets.push(bond("UNRATED", 300.0));
    let mut defaulted = bond("DEFAULTED", 200.0).with_rating(CreditRating::CCC);
    defaulted.defaulted = true;
    defaulted.default_date = Some(as_of());
    defaulted.recovery_amount = Some(Money::new(50.0, Currency::USD).expect("valid money fixture"));
    pool.assets.push(defaulted);
    let report = pool_report(&pool, as_of()).expect("report");

    let instrument = StructuredCredit::new_standard(
        DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_POOL_REPORT_WARF".into(),
            pool,
            tranches: tranche_structure(),
            closing_date: as_of(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let metric = CloWarfCalculator
        .calculate(&mut metric_context(instrument))
        .unwrap();

    // Weights 500 BB and 300 unrated on the performing balance.
    assert_eq!(report.warf, Some(2_212.5));
    assert_eq!(metric, 2_212.5);
}

#[test]
fn test_clo_warf_calculator_uses_default_factor_for_missing_ratings() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "UNRATED",
        Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
        0.07,
        maturity_date(),
        DayCount::Thirty360,
    ));

    let instrument = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CLO_UNRATED".into(),
            pool,
            tranches: tranche_structure(),
            closing_date: as_of(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let mut context = metric_context(instrument);

    let warf = CloWarfCalculator.calculate(&mut context).unwrap();
    assert!(
        (warf - 3650.0).abs() < 1e-10,
        "Missing ratings should fall back to 3650, got {warf}"
    );
}

#[test]
fn test_rmbs_cpr_and_cdr_use_current_deal_seasoning() {
    let mut pool = AssetPool::new("POOL", DealType::Rmbs, Currency::USD);
    // Seasoning is weighted over actual collateral, so supply the mortgage
    // whose six-month age is being measured rather than an empty pool.
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "MORTGAGE",
        Money::from((1_000_000_i64, Currency::USD)),
        0.05,
        maturity_date(),
        DayCount::Thirty360,
    ));
    let mut instrument = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_RMBS_SPEEDS".into(),
            pool,
            tranches: tranche_structure(),
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    instrument.credit_model.prepayment_spec = PrepaymentModelSpec::psa(1.0).expect("valid model");
    instrument.credit_model.default_spec = DefaultModelSpec::sda(1.0).expect("valid model");

    let mut context = MetricContext::new(
        Arc::new(instrument),
        Arc::new(MarketContext::new()),
        Date::from_calendar_date(2025, Month::July, 1).unwrap(),
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );

    let cpr = CprCalculator.calculate(&mut context).unwrap();
    let cdr = CdrCalculator.calculate(&mut context).unwrap();

    assert!(
        (cpr - 0.012).abs() < 1e-12,
        "six-month 100 PSA CPR should be 1.2%, got {cpr}"
    );
    assert!(
        (cdr - 0.0012).abs() < 1e-12,
        "six-month 100 SDA CDR should be 0.12%, got {cdr}"
    );
}
