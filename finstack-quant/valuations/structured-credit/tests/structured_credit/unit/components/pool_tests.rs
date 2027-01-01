//! Unit tests for AssetPool and PoolAsset components.
//!
//! Tests cover:
//! - Asset creation and builder patterns
//! - AssetPool statistics (WAC, WAS, WAM, diversity)
//! - Balance calculations
//! - Default marking and recovery
//! - Edge cases and boundary conditions

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, AssetType, DealType, PoolAsset, PoolStats, calculate_pool_stats,
};
use time::Month;

// Test Helpers

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

// PoolAsset Creation Tests

#[test]
fn test_pool_asset_floating_rate_loan_creation() {
    // Arrange & Act
    let asset = PoolAsset::floating_rate_loan(
        "LOAN001",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        450.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    );

    // Assert
    assert_eq!(asset.id.as_str(), "LOAN001");
    assert_eq!(asset.balance.amount(), 10_000_000.0);
    assert_eq!(asset.spread_bp(), 450.0);
    assert!(asset.forward_curve_id.is_some());
    assert_eq!(asset.forward_curve_id.as_ref().unwrap(), "SOFR-3M");
    assert!(!asset.defaulted);
}

#[test]
fn test_pool_asset_fixed_rate_bond_creation() {
    // Arrange & Act
    let asset = PoolAsset::fixed_rate_bond(
        "BOND001",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.07,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    );

    // Assert
    assert_eq!(asset.id.as_str(), "BOND001");
    assert_eq!(asset.balance.amount(), 5_000_000.0);
    assert_eq!(asset.rate, 0.07);
    assert!(asset.spread_bp.is_none()); // Fixed rate has no separate spread
    assert!(asset.forward_curve_id.is_none());
}

#[test]
fn test_pool_asset_builder_methods() {
    // Arrange & Act
    let asset = PoolAsset {
        industry: Some("Technology".into()),
        obligor_id: Some("OBLIGOR001".into()),
        ..PoolAsset::floating_rate_loan(
            "LOAN002",
            Money::new(15_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            500.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
        .with_rating(CreditRating::BB)
    };

    // Assert
    assert_eq!(asset.rating, Some(CreditRating::BB));
    assert_eq!(asset.industry.as_deref(), Some("Technology"));
    assert_eq!(asset.obligor_id.as_deref(), Some("OBLIGOR001"));
}

#[test]
fn test_pool_asset_spread_bps_fallback_to_rate() {
    // Arrange: Fixed rate bond without explicit spread
    let asset = PoolAsset::fixed_rate_bond(
        "BOND002",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    );

    // Act
    let spread = asset.spread_bp();

    // Assert: Should return rate * 10000 when spread_bp is None
    assert_eq!(spread, 600.0); // 6% = 600bps
}

#[test]
fn test_pool_asset_default_with_recovery() {
    // Arrange
    let mut asset = PoolAsset::fixed_rate_bond(
        "BOND003",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        0.08,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    );

    // Act
    asset.defaulted = true;
    asset.recovery_amount =
        Some(Money::new(400_000.0, Currency::USD).expect("valid money fixture"));
    asset.default_date = Some(test_date());

    // Assert
    assert!(asset.defaulted);
    assert_eq!(asset.recovery_amount.unwrap().amount(), 400_000.0);
}

#[test]
fn test_pool_asset_remaining_term_calculation() {
    // Arrange
    let asset = PoolAsset::fixed_rate_bond(
        "BOND004",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    );

    // Act
    let remaining = asset
        .remaining_term(
            Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            DayCount::Act365F,
        )
        .unwrap();

    // Assert: 5 years remaining
    assert!((remaining - 5.0).abs() < 0.01);
}

// AssetPool Creation and Basic Operations

#[test]
fn test_asset_pool_creation() {
    // Arrange & Act
    let pool = AssetPool::new("TEST_POOL", DealType::Clo, Currency::USD);

    // Assert
    assert_eq!(pool.id.as_str(), "TEST_POOL");
    assert_eq!(pool.deal_type, DealType::Clo);
    assert_eq!(pool.get_currency(), Currency::USD);
    assert_eq!(pool.assets.len(), 0);
    assert_eq!(pool.total_balance().unwrap().amount(), 0.0);
    assert_eq!(pool.wac(), None);
    assert_eq!(pool.diversity_score().expect("summable pool"), None);
}

#[test]
fn test_asset_pool_total_balance_calculation() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L2",
        Money::new(15_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        450.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));

    // Act
    let total = pool.total_balance().unwrap();

    // Assert
    assert_eq!(total.amount(), 25_000_000.0);
}

#[test]
fn test_asset_pool_empty_pool_balance() {
    // Arrange
    let pool = AssetPool::new("EMPTY", DealType::Abs, Currency::EUR);

    // Act
    let total = pool.total_balance().unwrap();

    // Assert
    assert_eq!(total.amount(), 0.0);
    assert_eq!(total.currency(), Currency::EUR);
    assert_eq!(pool.get_currency(), Currency::EUR);
}

#[test]
fn test_asset_pool_rejects_asset_currency_mismatch() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::EUR).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));

    let err = pool
        .total_balance()
        .expect_err("mixed asset currencies should be rejected");

    assert!(matches!(
        err,
        finstack_quant_core::Error::CurrencyMismatch { .. }
    ));
}

#[test]
fn test_asset_pool_performing_balance_excludes_defaults() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);

    // Add performing asset
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));

    // Add defaulted asset
    let mut defaulted = PoolAsset::floating_rate_loan(
        "L2",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        450.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    );
    defaulted.defaulted = true;
    defaulted.recovery_amount =
        Some(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"));
    defaulted.default_date = Some(test_date());
    pool.assets.push(defaulted);

    // Act
    let performing = pool.performing_balance().unwrap();
    let total = pool.total_balance().unwrap();

    // Assert
    assert_eq!(performing.amount(), 10_000_000.0); // Only performing asset
    assert_eq!(total.amount(), 15_000_000.0); // Both assets
}

// AssetPool Statistics Tests (WAC, WAS, WAM)

#[test]
fn test_pool_weighted_avg_coupon_single_asset() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    // Act
    let wac = pool.wac();

    // Assert
    assert_eq!(wac, Some(0.06));
}

#[test]
fn test_pool_weighted_avg_coupon_multiple_assets() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06, // 6%
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B2",
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        0.09, // 9%
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    // Act
    let wac = pool.wac();

    // Assert: (10M * 6% + 20M * 9%) / 30M = (0.6M + 1.8M) / 30M = 8%
    assert!((wac.expect("fixed-rate balance") - 0.08).abs() < 0.0001);
}

#[test]
fn test_pool_weighted_avg_spread_floating_rate_assets() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0, // 400bps
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L2",
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        500.0, // 500bps
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));

    // Act
    let was = pool.weighted_avg_spread_bp();

    // Assert: (10M * 400 + 20M * 500) / 30M = (4,000M + 10,000M) / 30M = 466.67bps
    assert!((was.expect("spread balance") - 466.666667).abs() < 0.01);
}

#[test]
fn test_pool_weighted_avg_spread_mixed_assets() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);

    // Floating rate with explicit spread
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        450.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));

    // Fixed rate: carries no explicit spread, so it is EXCLUDED from WAS
    // (the all-in coupon is not a spread; no rate × 10⁴ fallback).
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.07, // 700bps all-in coupon, no spread component
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    // Act
    let was = pool.weighted_avg_spread_bp();

    // Assert: only the floating-rate loan contributes → 450bps
    assert!((was.expect("spread balance") - 450.0).abs() < 0.01);
}

#[test]
fn test_pool_weighted_avg_spread_excludes_defaulted() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);

    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));
    let mut defaulted = PoolAsset::floating_rate_loan(
        "L2",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        900.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    );
    defaulted.defaulted = true;
    pool.assets.push(defaulted);

    // Defaulted assets are excluded from numerator AND denominator.
    let was = pool.weighted_avg_spread_bp();
    assert!((was.expect("spread balance") - 400.0).abs() < 0.01);
}

#[test]
fn test_pool_weighted_avg_maturity() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2028, Month::January, 1).unwrap(), // 3 years
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B2",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2032, Month::January, 1).unwrap(), // 7 years
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    // Act
    let wam = pool
        .weighted_avg_maturity(test_date())
        .expect("wam")
        .expect("balance");

    // Assert: (10M * 3 + 10M * 7) / 20M = 5 years
    assert!((wam - 5.0).abs() < 0.1);
}

/// Every row's remaining term counts, in Act/365F years, whatever its
/// accrual day count. A row under ACT/ACT ICMA (a materialized bond) cannot
/// be measured by its own convention without a coupon schedule; the old code
/// dropped it from the numerator while keeping its balance in the
/// denominator, reporting (10M x 3y + 0) / 20M = 1.5y for 3y and 7y loans.
#[test]
fn test_pool_weighted_avg_maturity_counts_every_row() {
    let first = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let second = Date::from_calendar_date(2032, Month::January, 1).unwrap();
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        first,
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B2",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        second,
        finstack_quant_core::dates::DayCount::ActActIsma,
    ));
    // 2025-01-01 -> 2028-01-01 is 1095 days; -> 2032-01-01 is 2556 days.
    assert_eq!((first - test_date()).whole_days(), 1095);
    assert_eq!((second - test_date()).whole_days(), 2556);
    let expected = 5.001_369_863_013_698;
    let wam = pool
        .weighted_avg_maturity(test_date())
        .expect("wam")
        .expect("balance");
    assert!((wam - expected).abs() < 1e-12, "{wam} vs {expected}");
    assert!((wam - 1.5).abs() > 1.0, "the ICMA row must not be dropped");
    let stats = calculate_pool_stats(&pool, test_date()).expect("stats");
    assert!((stats.weighted_avg_maturity.expect("balance") - expected).abs() < 1e-12);
}

/// A row in a currency other than the pool's base currency makes the pool
/// balance unsummable: the WAM (and the pool stats) must fail rather than
/// report 0.
#[test]
fn test_pool_weighted_avg_maturity_propagates_balance_errors() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(10_000_000.0, Currency::EUR).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    assert!(pool.weighted_avg_maturity(test_date()).is_err());
    assert!(calculate_pool_stats(&pool, test_date()).is_err());
}

// AssetPool Diversity Score Tests

#[test]
fn test_pool_diversity_score_single_obligor() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset {
        obligor_id: Some("OB1".into()),
        ..PoolAsset::floating_rate_loan(
            "L1",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });
    pool.assets.push(PoolAsset {
        obligor_id: Some("OB1".into()),
        ..PoolAsset::floating_rate_loan(
            "L2",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            450.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });

    // Act
    let diversity = pool.diversity_score().expect("summable pool");

    // Assert: Same obligor = score of 1
    assert!((diversity.expect("named obligors") - 1.0).abs() < 0.01);
}

#[test]
fn test_pool_diversity_score_multiple_obligors() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset {
        obligor_id: Some("OB1".into()),
        ..PoolAsset::floating_rate_loan(
            "L1",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });
    pool.assets.push(PoolAsset {
        obligor_id: Some("OB2".into()),
        ..PoolAsset::floating_rate_loan(
            "L2",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            450.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });

    // Act
    let diversity = pool.diversity_score().expect("summable pool");

    // Assert: Two equal obligors = score of 2
    assert!((diversity.expect("named obligors") - 2.0).abs() < 0.01);
}

#[test]
fn test_pool_diversity_score_is_independent_of_asset_order() {
    // The score sums per-obligor balances in obligor-id order, so the same
    // pool in any asset order gives the same bits (and the same bits on
    // native and wasm32, whose hash iteration orders differ).
    let balances = [
        1_000_000.00,
        1_012_345.67,
        1_049_382.68,
        1_111_111.03,
        1_197_530.72,
        1_308_641.75,
        1_444_444.12,
        1_604_937.83,
        1_790_122.88,
        1_999_999.27,
        2_234_567.00,
        2_493_826.07,
        2_777_776.48,
        3_086_418.23,
        3_419_751.32,
        3_777_775.75,
        4_160_491.52,
        4_567_898.63,
        4_999_997.08,
        5_456_786.87,
        5_938_268.00,
        6_444_440.47,
        6_975_304.28,
        7_530_859.43,
        8_111_105.92,
        8_716_043.75,
        9_345_672.92,
        9_999_993.43,
        10_679_005.28,
        11_382_708.47,
        12_111_103.00,
        12_864_188.87,
        13_641_966.08,
        14_444_434.63,
        15_271_594.52,
        16_123_445.75,
        16_999_988.32,
        17_901_222.23,
        18_827_147.48,
        19_777_764.07,
    ];
    let asset = |(i, balance): (usize, f64)| PoolAsset {
        obligor_id: Some(format!("OB{i:02}").as_str().into()),
        ..PoolAsset::floating_rate_loan(
            format!("L{i}").as_str(),
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    };
    let mut forward = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    let mut reverse = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    forward
        .assets
        .extend(balances.into_iter().enumerate().map(asset));
    reverse
        .assets
        .extend(balances.into_iter().enumerate().rev().map(asset));
    let score = forward
        .diversity_score()
        .expect("summable pool")
        .expect("named obligors");
    // Decimal reciprocal Herfindahl index for the 40 named obligors.
    assert!((score - 24.789_890_654_587_904).abs() < 1e-12);
    assert_eq!(
        score.to_bits(),
        reverse
            .diversity_score()
            .expect("summable pool")
            .expect("named obligors")
            .to_bits()
    );
}

// AssetPool Filtering and Grouping Tests

#[test]
fn test_pool_assets_by_industry() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset {
        industry: Some("Technology".into()),
        ..PoolAsset::floating_rate_loan(
            "L1",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });
    pool.assets.push(PoolAsset {
        industry: Some("Healthcare".into()),
        ..PoolAsset::floating_rate_loan(
            "L2",
            Money::new(15_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            450.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });
    pool.assets.push(PoolAsset {
        industry: Some("Technology".into()),
        ..PoolAsset::floating_rate_loan(
            "L3",
            Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            500.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });

    // Act
    let tech_assets = pool.assets_by_industry("Technology");

    // Assert
    assert_eq!(tech_assets.len(), 2);
    assert_eq!(tech_assets[0].balance.amount(), 10_000_000.0);
    assert_eq!(tech_assets[1].balance.amount(), 20_000_000.0);
}

#[test]
fn test_pool_assets_by_obligor() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset {
        obligor_id: Some("OB1".into()),
        ..PoolAsset::floating_rate_loan(
            "L1",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });
    pool.assets.push(PoolAsset {
        obligor_id: Some("OB1".into()),
        ..PoolAsset::floating_rate_loan(
            "L2",
            Money::new(15_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            450.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
    });

    // Act
    let ob1_assets = pool.assets_by_obligor("OB1");

    // Assert
    assert_eq!(ob1_assets.len(), 2);
}

// calculate_pool_stats Function Tests

#[test]
fn test_calculate_pool_stats_comprehensive() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);

    // Add diverse assets
    pool.assets.push(PoolAsset {
        industry: Some("Technology".into()),
        obligor_id: Some("OB1".into()),
        ..PoolAsset::floating_rate_loan(
            "L1",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            "SOFR-3M",
            400.0,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Act360,
            2,
        )
        .with_rating(CreditRating::BB)
    });

    pool.assets.push(PoolAsset {
        industry: Some("Healthcare".into()),
        obligor_id: Some("OB2".into()),
        ..PoolAsset::fixed_rate_bond(
            "B1",
            Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
            0.07,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .with_rating(CreditRating::B)
    });

    // Act
    let stats = calculate_pool_stats(&pool, test_date()).expect("stats");

    // Assert
    // Indenture WAC: only the performing fixed-rate B1 (7%) is in the
    // population; the floating L1 is reported through the spread instead.
    let wac = stats.wac.expect("fixed-rate balance");
    assert!((wac - 0.07).abs() < 1e-15, "{wac}");
    assert!(stats.weighted_avg_spread_bp.expect("spread balance") > 0.0);
    assert!(stats.weighted_avg_maturity.expect("balance") > 0.0);
    assert_eq!(stats.num_obligors, 2);
    assert_eq!(stats.num_industries, 2);
    assert_eq!(stats.defaulted_balance_pct, 0.0); // No defaults
}

#[test]
fn test_calculate_pool_stats_with_defaults() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);

    // Add performing asset
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(9_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));

    // Add defaulted asset
    let mut defaulted = PoolAsset::floating_rate_loan(
        "L2",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        450.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    );
    defaulted.defaulted = true;
    defaulted.recovery_amount =
        Some(Money::new(400_000.0, Currency::USD).expect("valid money fixture"));
    defaulted.default_date = Some(test_date());
    pool.assets.push(defaulted);

    // Act
    let stats = calculate_pool_stats(&pool, test_date()).expect("stats");

    // Assert: 1M / 10M = 10% default rate
    assert!((stats.defaulted_balance_pct - 10.0).abs() < 0.01);
}

// Edge Cases and Boundary Conditions

#[test]
fn test_pool_zero_balance_asset() {
    // Arrange
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(0.0, Currency::USD).expect("valid money fixture"), // Zero balance
        0.06,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    // Act
    let wac = pool.wac();
    let was = pool.weighted_avg_spread_bp();

    // Assert: Should handle gracefully
    assert_eq!(wac, None);
    assert_eq!(was, None);
}

#[test]
fn test_pool_negative_days_remaining_term() {
    // Arrange
    let asset = PoolAsset::fixed_rate_bond(
        "B1",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2020, Month::January, 1).unwrap(), // Past maturity
        finstack_quant_core::dates::DayCount::Thirty360,
    );

    // Act
    let remaining = asset.remaining_term(test_date(), DayCount::Act365F);

    // Assert: Should handle past maturity
    assert!(remaining.is_ok());
}

#[test]
fn test_pool_asset_type_classification() {
    // Arrange & Act
    let first_lien = PoolAsset {
        day_count: finstack_quant_core::dates::DayCount::Act360,
        id: "L1".to_string().into(),
        asset_type: AssetType::FirstLienLoan {},
        balance: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        rate: 0.07,
        spread_bp: Some(450.0),
        forward_curve_id: Some("SOFR-3M".to_string()),
        index_floor_bp: None,
        reset_lag_days: Some(2),
        maturity: maturity_date(),
        rating: Some(CreditRating::BB),
        industry: Some("Technology".to_string()),
        obligor_id: Some("OB1".to_string()),
        defaulted: false,
        recovery_amount: None,
        default_date: None,
        purchase_price: None,
        acquisition_date: None,
        origination_date: None,
        smm_override: None,
        mdr_override: None,
        recovery_rate: None,
        commitment: None,
        contractual_payment: None,
        amortization_term_months: None,
        io_months: None,
        market_price_pct: None,
        delinquency_buckets: None,
        arrears_interest: None,
        arrears_principal: None,
        advances: None,
        balloon: None,
        prepayment_penalty: None,
        special_servicing: None,
        noi: None,
        liquidation: None,
    };

    // Assert
    assert_eq!(first_lien.asset_type, AssetType::FirstLienLoan {});
    assert_eq!(first_lien.industry.as_deref(), Some("Technology"));
}

#[test]
fn test_pool_wac_excludes_floating_and_defaulted_collateral() {
    // Independent reference: hand WAC of the performing fixed rows,
    // (10M × 6% + 20M × 9%) / 30M = 8%. The pre-unification definition
    // averaged every row (floating rows at `spread_bp / 1e4`, defaulted rows
    // included) over the full 65M balance: (0.6M + 1.8M + 30M × 4% +
    // 5M × 12%) / 65M ≈ 6.462%.
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    for (id, balance, rate) in [("B1", 10_000_000.0, 0.06), ("B2", 20_000_000.0, 0.09)] {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            id,
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            rate,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Thirty360,
        ));
    }
    pool.assets.push(PoolAsset::floating_rate_loan(
        "L1",
        Money::new(30_000_000.0, Currency::USD).expect("valid money fixture"),
        "SOFR-3M",
        400.0,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Act360,
        2,
    ));
    let mut defaulted = PoolAsset::fixed_rate_bond(
        "D1",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.12,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    );
    defaulted.defaulted = true;
    pool.assets.push(defaulted);

    // Rounding only: two products, one sum and one division.
    let wac = pool.wac().expect("fixed-rate balance");
    assert!((wac - 0.08).abs() < 1e-15, "{wac}");
    let stats = calculate_pool_stats(&pool, test_date()).expect("stats");
    assert_eq!(stats.wac, Some(wac));
    assert_eq!(stats.weighted_avg_spread_bp, Some(400.0));
    // 5M of 65M carried as defaulted, in percent points.
    assert!((stats.defaulted_balance_pct - 7.692_307_692_307_692).abs() < 1e-12);
}

#[test]
// schema-rejection-test: PoolStats weighted_avg_coupon (now wac), weighted_avg_spread (now weighted_avg_spread_bp), cumulative_default_rate (now defaulted_balance_pct), removed stubs weighted_avg_rating_factor / recovery_rate / prepayment_rate
fn test_pool_stats_rejects_retired_keys() {
    let pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    let base = serde_json::to_value(calculate_pool_stats(&pool, test_date()).expect("stats"))
        .expect("serialize");
    for retired in [
        "weighted_avg_coupon",
        "weighted_avg_spread",
        "cumulative_default_rate",
        "weighted_avg_rating_factor",
        "recovery_rate",
        "prepayment_rate",
    ] {
        let mut value = base.clone();
        value
            .as_object_mut()
            .expect("object")
            .insert(retired.into(), serde_json::json!(0.0));
        let err = serde_json::from_value::<PoolStats>(value)
            .expect_err("retired PoolStats key must be rejected");
        assert!(
            err.to_string().contains("unknown field"),
            "{retired}: {err}"
        );
    }
}

// PoolReport Tests

mod pool_report_tests {
    use super::*;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        PoolConcentrationEntry, PoolReport, RepLine, pool_report,
    };

    fn row(
        id: &str,
        balance: f64,
        obligor: Option<&str>,
        industry: Option<&str>,
        rating: Option<CreditRating>,
    ) -> PoolAsset {
        let mut asset = PoolAsset::fixed_rate_bond(
            id,
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            0.05,
            maturity_date(),
            DayCount::Thirty360,
        );
        asset.obligor_id = obligor.map(str::to_string);
        asset.industry = industry.map(str::to_string);
        asset.rating = rating;
        asset
    }

    /// Total 1000: obligors X 400 (two rows), Y 300, Z 200, none 100; the Z row
    /// is defaulted.
    fn small_pool() -> AssetPool {
        let mut defaulted = row(
            "D",
            200.0,
            Some("Z"),
            Some("Retail"),
            Some(CreditRating::CCC),
        );
        defaulted.defaulted = true;
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets = vec![
            row("A", 300.0, Some("X"), Some("Tech"), Some(CreditRating::BB)),
            defaulted,
            row("B", 300.0, Some("Y"), Some("Tech"), Some(CreditRating::B)),
            row(
                "C",
                100.0,
                Some("X"),
                Some("Retail"),
                Some(CreditRating::BB),
            ),
            row("E", 100.0, None, None, None),
        ];
        pool
    }

    fn keys(rows: &[PoolConcentrationEntry]) -> Vec<Option<&str>> {
        rows.iter().map(|row| row.key.as_deref()).collect()
    }

    fn shares(rows: &[PoolConcentrationEntry]) -> Vec<f64> {
        rows.iter().map(|row| row.balance_pct).collect()
    }

    #[test]
    fn shares_are_percent_points_of_the_whole_pool_and_sum_to_100() {
        let report = pool_report(&small_pool(), test_date()).expect("report");
        assert_eq!(report.total_balance.amount(), 1000.0);

        assert_eq!(
            keys(&report.by_obligor),
            [Some("X"), Some("Y"), Some("Z"), None]
        );
        assert_eq!(shares(&report.by_obligor), [40.0, 30.0, 20.0, 10.0]);
        assert_eq!(
            report
                .by_obligor
                .iter()
                .map(|row| row.asset_count)
                .collect::<Vec<_>>(),
            [2, 1, 1, 1]
        );
        assert_eq!(report.by_obligor[0].balance.amount(), 400.0);
        assert_eq!(report.by_obligor[0].balance.currency(), Currency::USD);

        assert_eq!(shares(&report.by_industry), [60.0, 30.0, 10.0]);
        assert_eq!(shares(&report.by_rating), [40.0, 30.0, 20.0, 10.0]);
    }

    #[test]
    fn ties_order_by_key_with_the_unassigned_row_first() {
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets = vec![
            row("A", 100.0, Some("B"), None, None),
            row("B", 200.0, Some("C"), None, None),
            row("C", 100.0, None, None, None),
            row("D", 100.0, Some("A"), None, None),
        ];
        let report = pool_report(&pool, test_date()).expect("report");
        assert_eq!(
            keys(&report.by_obligor),
            [Some("C"), None, Some("A"), Some("B")]
        );

        pool.assets.reverse();
        let reversed = pool_report(&pool, test_date()).expect("report");
        assert_eq!(reversed.by_obligor, report.by_obligor);
    }

    #[test]
    fn rating_keys_are_the_wire_form_and_unrated_stays_apart_from_nr() {
        let mut pool = small_pool();
        pool.assets
            .push(row("R", 100.0, None, None, Some(CreditRating::BBPlus)));
        pool.assets
            .push(row("N", 50.0, None, None, Some(CreditRating::NR)));
        let report = pool_report(&pool, test_date()).expect("report");
        let keys = keys(&report.by_rating);
        assert!(keys.contains(&Some("BB+")), "{keys:?}");
        assert!(keys.contains(&Some("NR")), "{keys:?}");
        assert!(keys.contains(&None), "{keys:?}");
        for row in report.by_rating.iter().filter(|row| row.key.is_some()) {
            let wire: CreditRating =
                serde_json::from_value(serde_json::json!(row.key)).expect("rating wire form");
            assert_eq!(row.key.as_deref(), Some(wire.to_string().as_str()));
        }
    }

    #[test]
    fn warf_requires_coverage_of_all_positive_performing_rows() {
        let mut pool =
            small_pool().with_rating_factor_table(crate::structured_credit::rating_factors());
        for status in [None, Some(CreditRating::NR), Some(CreditRating::D)] {
            pool.assets[4].rating = status;
            assert_eq!(pool_report(&pool, test_date()).expect("report").warf, None);
        }
        // Equal BB and B performing balances. The defaulted CCC row is excluded.
        pool.assets[4].rating = Some(CreditRating::B);
        let wire = serde_json::to_string(&pool).unwrap();
        let restored: AssetPool = serde_json::from_str(&wire).unwrap();
        assert_eq!(
            pool_report(&restored, test_date()).unwrap().warf,
            Some(2035.0)
        );
        pool.rating_factor_table = None;
        assert_eq!(pool_report(&pool, test_date()).unwrap().warf, None);
    }

    #[test]
    fn warf_distinguishes_a_zero_factor_from_a_gap_in_the_selected_table() {
        let table = serde_json::from_str(
            r#"{
            "snapshot":{"id":"zero","version":"1","source":"Synthetic test data",
                        "effective_date":"2020-01-01","applicability":"Test bonds"},
            "methodology":"Zero-factor case","units":"dimensionless",
            "rows":[{"source_symbol":"Top","rating":"AAA","factor":0.0}]
        }"#,
        )
        .unwrap();
        let mut pool = AssetPool::new("TEST", DealType::Clo, Currency::USD)
            .with_rating_factor_table(table)
            .with_assets(vec![row("A", 100.0, None, None, Some(CreditRating::AAA))]);
        assert_eq!(pool_report(&pool, test_date()).unwrap().warf, Some(0.0));
        pool.assets
            .push(row("B", 50.0, None, None, Some(CreditRating::BB)));
        assert_eq!(pool_report(&pool, test_date()).unwrap().warf, None);
    }

    #[test]
    fn stats_come_from_calculate_pool_stats() {
        let pool = small_pool();
        let report = pool_report(&pool, test_date()).expect("report");
        let stats: PoolStats = calculate_pool_stats(&pool, test_date()).expect("stats");
        assert_eq!(
            serde_json::to_value(&report.stats).expect("serialize"),
            serde_json::to_value(&stats).expect("serialize")
        );
        assert_eq!(report.stats.defaulted_balance_pct, 20.0);
    }

    /// A floating-only pool has no WAC and an all-fixed pool no spread: each is
    /// missing, not zero, and the other average is still reported.
    #[test]
    fn an_empty_population_reports_a_missing_average_not_zero() {
        let mut floating = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        let mut loan = PoolAsset::fixed_rate_bond(
            "L",
            Money::new(100.0, Currency::USD).expect("money"),
            0.08,
            maturity_date(),
            finstack_quant_core::dates::DayCount::Thirty360,
        );
        loan.forward_curve_id = Some("USD-SOFR".into());
        loan.reset_lag_days = Some(0);
        loan.spread_bp = Some(350.0);
        floating.assets.push(loan);
        let report = pool_report(&floating, test_date()).expect("report");
        assert_eq!(report.stats.wac, None);
        assert_eq!(report.stats.weighted_avg_spread_bp, Some(350.0));
        // No asset names an obligor or an industry: nothing to measure diversity on.
        assert_eq!(report.stats.diversity_score, None);
        assert_eq!(report.stats.num_obligors, 0);
        assert_eq!(report.stats.num_industries, 0);
    }

    #[test]
    fn empty_pool_reports_zeros_and_empty_tables() {
        let pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        let report = pool_report(&pool, test_date()).expect("report");
        assert_eq!(report.total_balance.amount(), 0.0);
        assert_eq!(report.warf, None);
        assert_eq!(report.stats.wac, None);
        assert_eq!(report.stats.weighted_avg_spread_bp, None);
        assert_eq!(report.stats.weighted_avg_maturity, None);
        assert_eq!(report.stats.diversity_score, None);
        assert!(report.by_obligor.is_empty());
        assert!(report.by_industry.is_empty());
        assert!(report.by_rating.is_empty());
    }

    #[test]
    fn representative_lines_land_in_the_unassigned_rows() {
        let mut pool = AssetPool::new("POOL", DealType::Rmbs, Currency::USD);
        pool.rep_lines = Some(vec![RepLine::new(
            "LINE",
            Money::new(500.0, Currency::USD).expect("valid money fixture"),
            0.05,
            maturity_date(),
            DayCount::Thirty360,
            AssetType::FirstLienLoan {},
        )]);
        let report = pool_report(&pool, test_date()).expect("report");
        assert_eq!(report.total_balance.amount(), 500.0);
        for table in [&report.by_obligor, &report.by_industry, &report.by_rating] {
            assert_eq!(keys(table), [None]);
            assert_eq!(shares(table), [100.0]);
        }
        assert_eq!(report.warf, None);
    }

    #[test]
    fn report_round_trips_through_its_wire_form() {
        let report = pool_report(&small_pool(), test_date()).expect("report");
        let wire = serde_json::to_string(&report).expect("serialize");
        let back: PoolReport = serde_json::from_str(&wire).expect("deserialize");
        assert_eq!(back.by_rating, report.by_rating);
        assert!(wire.contains("\"key\":null"), "{wire}");
    }
}
