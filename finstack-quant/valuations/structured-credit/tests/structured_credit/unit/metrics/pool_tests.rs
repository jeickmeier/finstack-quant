//! Unit tests for pool characteristic metrics.
//!
//! Tests cover:
//! - WAC/WAS calculations
//! - Default rate aggregation
//! - Basic pool stats output consistency

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, calculate_pool_stats,
};
use time::Month;

fn maturity_date() -> finstack_quant_core::dates::Date {
    finstack_quant_core::dates::Date::from_calendar_date(2030, Month::December, 31).unwrap()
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
