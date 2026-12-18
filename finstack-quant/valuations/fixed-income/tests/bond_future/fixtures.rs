//! Bond and contract fixtures shared by public pricing and private carry tests.

use crate::fi::bond::Bond;
use crate::fi::bond_future::{BondFuture, BondFutureSpecs, DeliverableBond};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, ListedFutureTerms, Position};
use time::macros::date;

/// NPV of `future` through the live `Instrument::value` path, with
/// `ctd_bond` embedded as the sole deliverable at conversion factor `cf`.
pub(super) fn npv_with_ctd(
    future: &BondFuture,
    ctd_bond: &Bond,
    cf: f64,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let mut future = future.clone();
    future.deliverable_basket = vec![DeliverableBond {
        bond_id: ctd_bond.id.clone(),
        conversion_factor: cf,
    }];
    future.ctd_bond_id = Some(ctd_bond.id.clone());
    future.ctd_bond = Some(ctd_bond.clone());
    future.value(market, as_of)
}

/// CME U.S. Treasury contract spec (6% notional coupon) with the given
/// standard maturity, which selects the conversion-factor rounding rules.
pub(super) fn cme_specs(standard_maturity_years: f64) -> BondFutureSpecs {
    BondFutureSpecs {
        standard_maturity_years,
        ..BondFutureSpecs::ust_10y()
    }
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

/// Helper to create a test BondFuture
pub(super) fn create_test_bond_future(
    contracts: f64,
    entry_price: f64,
    position: Position,
    expiry: Date,
) -> BondFuture {
    BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                contracts,
                1_000.0,
                Currency::USD,
                entry_price,
                expiry,
                expiry + time::Duration::days(10),
                position,
            )
            .expect("terms"),
        )
        .delivery_start(expiry + time::Duration::days(1))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![DeliverableBond {
            bond_id: InstrumentId::new("TEST_BOND"),
            conversion_factor: 0.8234,
        }])
        .ctd_bond_id(InstrumentId::new("TEST_BOND"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("Failed to build test bond future")
}
