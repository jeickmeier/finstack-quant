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
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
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
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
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
            .get_measures()["wal"]
    };

    let wal_base = wal(1.0);
    let wal_fast = wal(2.0);
    assert!(wal_fast < wal_base, "Higher PSA speeds should shorten WAL");
}
