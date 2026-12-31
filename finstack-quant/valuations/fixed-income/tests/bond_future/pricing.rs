//! Model futures prices, position values and pricer dispatch.

use super::fixtures::{create_test_bond, create_test_bond_future, create_test_market};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::{Instrument, Position};
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::{
    BondFuture, BondFuturePricer, DeliverableBond,
};
use time::Date;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 15);

/// USD 100,000 from January 2020 to January 2030, 30/360 semiannual.
fn note(coupon: f64) -> Bond {
    create_test_bond(
        100_000.0,
        coupon,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    )
}

fn single(bond: Bond, conversion_factor: f64, entry_price: f64) -> BondFuture {
    create_test_bond_future(
        10.0,
        entry_price,
        Position::Long,
        vec![DeliverableBond {
            bond,
            conversion_factor,
        }],
    )
}

fn delivered_on(mut future: BondFuture, delivery: Date) -> BondFuture {
    future.delivery_start = delivery;
    future.terms.settlement_date = delivery;
    future
}

#[test]
fn test_bond_cashflows_include_today_and_redeem_at_maturity() {
    let face = 100_000.0;
    let coupon_rate = 0.06;
    let maturity = date!(2030 - 01 - 15);
    let bond = create_test_bond(face, coupon_rate, date!(2020 - 01 - 15), maturity);
    let market = create_test_market(0.06);
    let as_of = date!(2025 - 01 - 15);

    let cashflows = bond
        .get_settlements(&market, as_of, as_of, true)
        .expect("Failed to build cashflow schedule");

    // The public schedule includes the coupon due today. In 2028 and 2029
    // weekends and the January US holiday shift payments on the USNY calendar.
    let coupon_dates = [
        as_of,
        date!(2025 - 07 - 15),
        date!(2026 - 01 - 15),
        date!(2026 - 07 - 15),
        date!(2027 - 01 - 15),
        date!(2027 - 07 - 15),
        date!(2028 - 01 - 18),
        date!(2028 - 07 - 17),
        date!(2029 - 01 - 16),
        date!(2029 - 07 - 16),
        maturity,
    ];
    let (redemption, coupons) = cashflows.split_last().expect("principal at maturity");
    assert_eq!(coupons.len(), coupon_dates.len());
    // Each full semiannual period accrues 180 days on a 30/360 basis.
    let coupon = 3_000.0;
    for ((date, amount), expected) in coupons.iter().zip(coupon_dates) {
        assert_eq!(*date, expected);
        assert_eq!(amount.currency(), Currency::USD);
        assert!(
            (amount.amount() - coupon).abs() < 1e-8,
            "expected {coupon} on {expected}, got {amount:?}"
        );
    }
    assert_eq!(redemption.0, maturity);
    assert_eq!(redemption.1.currency(), Currency::USD);
    assert_eq!(redemption.1.amount(), face);
}

// The worksheets below are in points per 100, computed outside the test with
// QuantLib 1.43 US banking dates, 30/360 coupons and discount factors linear
// between the ACT/365F knots at 1, 5 and 10 years.

#[test]
fn model_price_without_an_interim_coupon() {
    // Curve: knots 1, 1.025^-2, 1.025^-10 and 1.025^-20 at 0, 1, 5 and 10
    // years. Bond: 5% on the unadjusted 15 January / 15 July dates, so every
    // coupon is 2.5 and the last flow is 102.5. Payments are Modified
    // Following: 2025-07-15, 2026-01-15, 2026-07-15, 2027-01-15, 2027-07-15,
    // 2028-01-18, 2028-07-17, 2029-01-16, 2029-07-16 and 2030-01-15. The
    // coupon dated the valuation date is already paid.
    //   spot dirty             = sum(flow x DF)       = 100.045728563906883
    //   DF(2025-04-15, 90 days)                       = 0.988118618239306349
    //   forward dirty          = spot dirty / DF      = 101.248703057710654
    //   accrued at delivery    = 5 x 90 / 360         = 1.25
    //   forward clean                                 = 99.998703057710654
    //   model = forward clean / 0.9573                = 104.459106923337151
    let future = delivered_on(single(note(0.05), 0.9573, 104.0), date!(2025 - 04 - 15));
    let price = future
        .fair_price(&create_test_market(0.05), AS_OF)
        .expect("model price");
    assert!((price - 104.459_106_923_337_15).abs() < 1e-9, "{price}");
}

/// The July coupon belongs to the bond holder through delivery.
#[test]
fn model_price_is_carry_adjusted_forward() {
    let future = delivered_on(single(note(0.04), 0.8234, 110.0), date!(2025 - 07 - 15));
    let price = future
        .fair_price(&create_test_market(0.06), AS_OF)
        .expect("model price");
    assert!((price - 111.977_798_558_677_97).abs() < 1e-9, "{price}");
}

/// 5% bond financed to March 21 at 2% continuous on the special repo curve.
#[test]
fn model_price_and_npv_use_the_special_repo_curve() {
    let mut future = single(note(0.05), 0.8234, 120.0);
    future.repo_curve_id = Some(CurveId::new("USD-SPECIAL-REPO"));
    let market = create_test_market(0.06)
        .insert(
            DiscountCurve::builder("USD-SPECIAL-REPO")
                .base_date(AS_OF)
                .knots(vec![(0.0, 1.0), (1.0, 0.980_198_673_306_755_3)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("repo curve"),
        )
        .expect("insert market curve");
    let price = future.fair_price(&market, AS_OF).expect("model price");
    // Bond settles T+1 (2025-01-16); forward is carried from settlement on the repo curve.
    assert!((price - 115.662_422_610_055_67).abs() < 1e-10, "{price}");
    // Ten contracts at USD 1,000 per point.
    let npv = future.value(&market, AS_OF).expect("npv");
    assert!(
        (npv.amount() + 43_375.773_899_443_3).abs() < 1e-6,
        "npv={npv:?}"
    );
}

#[test]
fn npv_marks_contracts_from_the_entry_price_in_either_direction() {
    let market = create_test_market(0.06);
    let mut future = single(note(0.06), 1.0, 125.0);
    let price = future.fair_price(&market, AS_OF).expect("model price");
    assert!((price - 100.015_596_266_166_24).abs() < 1e-9, "{price}");
    // (100.015596266166 - 125) x 10 x USD 1,000 per point.
    let long = future.value(&market, AS_OF).expect("long");
    assert_eq!(long.currency(), Currency::USD);
    assert!((long.amount() + 249_844.037_338_337_6).abs() < 1e-5);
    future.terms.position = Position::Short;
    let short = future.value(&market, AS_OF).expect("short");
    assert!((short.amount() - 249_844.037_338_337_6).abs() < 1e-5);
}

#[test]
fn pricer_is_registered_for_the_clean_price_proxy() {
    use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, Pricer, PricerKey};

    let key = PricerKey::new(
        InstrumentType::BondFuture,
        ModelKey::BondFutureCleanPriceProxy,
    );
    assert_eq!(BondFuturePricer.key(), key);
    assert!(
        finstack_quant_valuations_fixed_income::FIXED_INCOME
            .pricers()
            .get_pricer(key)
            .is_some()
    );
    let result = BondFuturePricer
        .price_dyn(
            &single(note(0.06), 1.0, 125.0),
            &create_test_market(0.06),
            AS_OF,
        )
        .expect("registry price");
    assert!((result.value.amount() + 249_844.037_338_337_6).abs() < 1e-5);
}
