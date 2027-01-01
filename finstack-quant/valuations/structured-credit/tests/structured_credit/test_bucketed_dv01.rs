//! Structured credit key-rate and credit-spread sensitivities.
//!
//! Offline Python reference with QuantLib 1.43 NYSE Following dates.
//! From 2025-01-01, project the USD 5m note at 3.5% ACT/360 on
//! opening par, 1.5% ABS speed from month 12 and 2% annual CDR.
//! Pay 45% recoveries after 12 months. Discount at 4% ACT/365F.
//! DV01 uses the central change for a 1 bp triangular yield shock.
//! CS01 widens the semiannually compounded spread by 1 bp and allocates the
//! P&L by payment tenor. All amounts are USD. The 1e-6 USD tolerance covers subtraction of million-dollar PVs.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn create_simple_pool() -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool
}

fn create_simple_tranches() -> TrancheStructure {
    let senior = Tranche::new(
        "SENIOR",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(35, 3),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    TrancheStructure::new(vec![senior]).unwrap()
}

fn inputs() -> (StructuredCredit, MarketContext, Date) {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::December, 31).unwrap();

    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[
            (0.0, 0.04),
            (0.5, 0.04),
            (1.0, 0.04),
            (2.0, 0.04),
            (5.0, 0.04),
            (10.0, 0.04),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    (sc, market, as_of)
}

#[test]
fn test_structured_credit_bucketed_dv01_computed() {
    let (sc, market, as_of) = inputs();
    let result = sc
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            Default::default(),
        )
        .expect("bucketed DV01");
    assert_eq!(result.metric_series(&MetricId::BucketedDv01).len(), 11);
    // Independent 58-digit Python Decimal projection with live recovery tail
    // (no $100 pool cleanup threshold, Rec 14).
    assert!((result.value.amount() - 4_859_296.365_062_223).abs() < 1e-6);
    assert!((result.get_measures()["bucketed_dv01"] - (-1_015.661_403_617_969)).abs() < 1e-6);
    for (tenor, expected) in [
        ("3m", -8.963_127_948_939),
        ("6m", -25.743_862_525_587),
        ("1y", -100.984_096_151_202),
        ("2y", -214.407_309_889_078),
        ("3y", -476.705_863_787_448),
        ("5y", -188.856_603_606_643),
        ("7y", -0.000_539_709_071),
        ("10y", 0.0),
        ("15y", 0.0),
        ("20y", 0.0),
        ("30y", 0.0),
    ] {
        let key = format!("bucketed_dv01::USD-OIS::{tenor}");
        assert!(
            (result.get_measures()[key.as_str()] - expected).abs() < 1e-6,
            "{key}"
        );
    }
}

#[test]
fn test_structured_credit_bucketed_cs01_reconciles_to_parallel() {
    let (mut sc, market, as_of) = inputs();
    sc.zero_z_spread_cs01 = true;
    let result = sc
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            Default::default(),
        )
        .expect("credit sensitivity at model value");
    assert_eq!(result.metric_series(&MetricId::BucketedCs01).len(), 11);
    // Independent 58-digit Python Decimal projection with live recovery tail
    // (Rec 14) and covering upper-bound cash-band CS01 allocation (Rec 21).
    for key in ["cs01", "cs01::TEST_ABS", "bucketed_cs01"] {
        assert!(
            (result.get_measures()[key] - (-995.385_353_179)).abs() < 1e-6,
            "{key}"
        );
    }
    for (tenor, expected) in [
        ("3m", -5.093_280_137),
        ("6m", -12.233_810_681),
        ("1y", -35.901_466_303),
        ("2y", -161.956_398_128),
        ("3y", -247.736_993_533),
        ("5y", -532.270_363_415),
        ("7y", -0.193_040_981),
        ("10y", 0.0),
        ("15y", 0.0),
        ("20y", 0.0),
        ("30y", 0.0),
    ] {
        let key = format!("bucketed_cs01::TEST_ABS::{tenor}");
        assert!(
            (result.get_measures()[key.as_str()] - expected).abs() < 1e-6,
            "{key}"
        );
    }
}
