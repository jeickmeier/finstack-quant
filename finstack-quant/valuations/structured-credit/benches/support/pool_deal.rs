//! Three-tranche deals of up to 100 assets and their market.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_models::credit::{CalibrationSnapshot, RatingFactorRow, RatingFactorTable};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StandardDealParams, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;
use time::macros::date;

pub(crate) fn test_date() -> Date {
    date!(2025 - 01 - 01)
}

fn maturity_date() -> Date {
    date!(2030 - 12 - 31)
}

fn closing_date() -> Date {
    date!(2024 - 01 - 01)
}

/// Rating factors for WARF, from AAA to CCC-.
fn rating_factors() -> RatingFactorTable {
    use CreditRating::*;
    let rows = [
        (AAA, 1.0),
        (AAPlus, 10.0),
        (AA, 20.0),
        (AAMinus, 40.0),
        (APlus, 70.0),
        (A, 120.0),
        (AMinus, 180.0),
        (BBBPlus, 260.0),
        (BBB, 360.0),
        (BBBMinus, 610.0),
        (BBPlus, 940.0),
        (BB, 1_350.0),
        (BBMinus, 1_766.0),
        (BPlus, 2_220.0),
        (B, 2_720.0),
        (BMinus, 3_490.0),
        (CCCPlus, 4_770.0),
        (CCC, 6_500.0),
        (CCCMinus, 8_070.0),
    ]
    .map(|(rating, factor)| RatingFactorRow {
        source_symbol: rating.to_string(),
        rating,
        factor,
    });
    let snapshot = CalibrationSnapshot {
        id: "bench".into(),
        version: "1".into(),
        source: "Illustrative factors".into(),
        effective_date: date!(2020 - 01 - 01),
        applicability: "Synthetic pools".into(),
    };
    RatingFactorTable::new(
        snapshot,
        "Ordered factors".into(),
        "dimensionless".into(),
        rows.to_vec(),
    )
    .expect("rating factors")
}

// Helper to create a pool with a specified number of assets
fn create_pool(deal_type: DealType, num_assets: usize) -> AssetPool {
    let mut pool =
        AssetPool::new("POOL", deal_type, Currency::USD).with_rating_factor_table(rating_factors());
    let asset_balance = match num_assets {
        10 => 1_000_000.0,
        20 => 500_000.0,
        25 => 400_000.0,
        50 => 200_000.0,
        100 => 100_000.0,
        _ => unreachable!("benchmark pool sizes"),
    };

    for i in 0..num_assets {
        let asset = PoolAsset::fixed_rate_bond(
            format!("ASSET-{:03}", i + 1),
            Money::new(asset_balance, Currency::USD).expect("valid money fixture"),
            0.05 + (i as f64 * 0.001), // Vary rates slightly
            Date::from_calendar_date(2028 + (i % 3) as i32, Month::January, 1)
                .expect("asset maturity"),
            DayCount::Act360,
        )
        .with_rating(CreditRating::BBB);

        pool.assets.push(asset);
    }
    pool
}

// Create tranches with realistic structure
fn create_tranches() -> TrancheStructure {
    let senior = Tranche::new(
        "SENIOR",
        0.0,
        70.0, // 70% senior
        TrancheSeniority::Senior,
        Money::new(7_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(35, 3),
        },
        maturity_date(),
    )
    .expect("tranche");

    let mezz = Tranche::new(
        "MEZZ",
        70.0,
        90.0, // 20% mezzanine
        TrancheSeniority::Mezzanine,
        Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        maturity_date(),
    )
    .expect("tranche");

    let equity = Tranche::new(
        "EQUITY",
        90.0,
        100.0, // 10% equity
        TrancheSeniority::Equity,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(12, 2),
        },
        maturity_date(),
    )
    .expect("tranche");

    TrancheStructure::new(vec![senior, mezz, equity]).expect("tranche structure")
}

pub(crate) fn create_market() -> MarketContext {
    let base = test_date();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96),
            (3.0, 0.88),
            (5.0, 0.78),
            (10.0, 0.60),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

pub(crate) fn create_deal(deal_type: DealType, num_assets: usize) -> StructuredCredit {
    let pool = create_pool(deal_type, num_assets);
    let tranches = create_tranches();

    let id = format!("{deal_type:?}-BENCHMARK");
    let (close, legal) = (closing_date(), maturity_date());
    let mut deal = StructuredCredit::new_standard(
        deal_type,
        StandardDealParams {
            id: id.into(),
            pool,
            tranches,
            closing_date: close,
            maturity: legal,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    // Spread duration and CS01 solve the quoted settlement price's z-spread.
    deal.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    deal
}
