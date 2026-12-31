//! Bond, contract and market fixtures shared by the bond-future tests.

use crate::fi::BondConvention;
use crate::fi::bond::Bond;
use crate::fi::bond_future::{BondFuture, DeliverableBond};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
use time::macros::date;

/// USD 100,000 of a Treasury on market conventions: ACT/ACT ICMA semiannual
/// coupons on the Fed calendar and T+1 settlement.
pub(super) fn treasury(id: &str, coupon: f64, issue: Date, maturity: Date) -> Bond {
    Bond::with_convention(
        id,
        Money::from((100_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(coupon).expect("valid rate fixture"),
        issue,
        maturity,
        BondConvention::UsTreasury,
        "USD-TREASURY",
    )
    .expect("Treasury fixture")
}

/// Flat continuously compounded ACT/365F curve given by its one-year and
/// thirty-year discount factors.
pub(super) fn flat_curve(id: &str, base: Date, df_1y: f64, df_30y: f64) -> DiscountCurve {
    DiscountCurve::builder(CurveId::new(id))
        .base_date(base)
        .knots(vec![(0.0, 1.0), (1.0, df_1y), (30.0, df_30y)])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat curve")
}

/// Helper to create a simple market context with a flat discount curve
pub(super) fn create_test_market(rate: f64) -> MarketContext {
    let base_date = date!(2025 - 01 - 15);
    let compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
    let df_1y = compounding
        .df_from_rate(rate, 1.0)
        .expect("1Y discount factor");
    let df_5y = compounding
        .df_from_rate(rate, 5.0)
        .expect("5Y discount factor");
    let df_10y = compounding
        .df_from_rate(rate, 10.0)
        .expect("10Y discount factor");

    let curve = DiscountCurve::builder(CurveId::new("USD-TREASURY"))
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),     // Today
            (1.0, df_1y),   // 1 year
            (5.0, df_5y),   // 5 years
            (10.0, df_10y), // 10 years
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Failed to build discount curve");

    // insert_discount consumes self and returns Self (builder pattern)
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Helper to create a test bond with fixed semi-annual coupons
pub(super) fn create_test_bond(
    notional: f64,
    coupon_rate: f64,
    issue: Date,
    maturity: Date,
) -> Bond {
    Bond::fixed(
        "TEST_BOND",
        Money::new(notional, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(coupon_rate).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-TREASURY",
    )
    .expect("Test bond creation should succeed")
}

/// March 2025 contract on `basket`, one-day-after-expiry delivery start.
pub(super) fn create_test_bond_future(
    contracts: f64,
    entry_price: f64,
    position: Position,
    basket: Vec<DeliverableBond>,
) -> BondFuture {
    BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                contracts,
                1_000.0,
                Currency::USD,
                entry_price,
                date!(2025 - 03 - 20),
                date!(2025 - 03 - 31),
                position,
            )
            .expect("terms"),
        )
        .delivery_start(date!(2025 - 03 - 21))
        .repo_day_count(DayCount::Act360)
        .deliverable_basket(basket)
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .repo_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("Failed to build test bond future")
}
