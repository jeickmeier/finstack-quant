//! Independent QuantLib 1.43 ForwardRateAgreement references.
//!
//! Evaluation on 1 January 2024, USD 1 million, unadjusted dates, null
//! calendar and zero fixing days. The projection DiscountCurve uses simple
//! quarterly ACT/360 deposits, and FlatForward discounts continuously on
//! ACT/360. References use the dated maturity overload with Position.Short
//! for receive fixed. Only the index day count changes in the ACT/365F case.

use super::common::*;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use time::macros::date;

#[test]
fn quantlib_parity_fra_at_market_valuation() {
    let fra = create_standard_fra();
    let value = fra.value(&standard_market(), BASE_DATE).unwrap();
    approx_eq(value.amount(), 0.0, 1e-8, "at-market PV");
}

#[test]
fn quantlib_parity_fra_off_market_valuation() {
    let fra = TestFraBuilder::new().fixed_rate(0.06).build();
    let pv = fra.npv_raw(&standard_market(), BASE_DATE).unwrap();
    approx_eq(pv, 2_464.877_213_705, 1e-8, "off-market PV");
}

#[test]
fn quantlib_parity_fra_implied_rate() {
    let result = create_standard_fra()
        .price_with_metrics(
            &standard_market(),
            BASE_DATE,
            &[MetricId::ParRate],
            PricingOptions::default(),
        )
        .unwrap();
    approx_eq(
        result.get_measures()["par_rate"],
        0.05,
        1e-14,
        "implied rate",
    );
}

#[test]
fn quantlib_parity_fra_settlement_adjustment() {
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.10, BASE_DATE, "USD_OIS"))
        .unwrap()
        .insert(build_flat_forward_curve(
            TEN_PERCENT,
            BASE_DATE,
            "USD_LIBOR_3M",
        ))
        .unwrap();
    let fra = TestFraBuilder::new().fixed_rate(0.11).build();
    let pv = fra.npv_raw(&market, BASE_DATE).unwrap();
    approx_eq(pv, 2_403.916_330_294, 1e-8, "high-rate advance settlement");
}

#[test]
fn quantlib_parity_fra_buy_sell_symmetry() {
    let market = standard_market();
    let trade = TestFraBuilder::new().fixed_rate(0.06);
    let receive = trade.clone().receive_fixed(true).build();
    let pay = trade.receive_fixed(false).build();
    let long = pay.value(&market, BASE_DATE).unwrap();
    let short = receive.value(&market, BASE_DATE).unwrap();
    assert_eq!(long.amount(), -short.amount());
}

#[test]
fn quantlib_parity_fra_standard_tenor_3x6() {
    let pv = create_standard_fra()
        .npv_raw(&standard_market(), BASE_DATE)
        .unwrap();
    approx_eq(pv, 0.0, 1e-8, "3x6 PV");
}

#[test]
fn quantlib_parity_fra_standard_tenor_6x9() {
    let start = date!(2024 - 07 - 01);
    let fra = TestFraBuilder::new()
        .dates(start, start, date!(2024 - 10 - 01))
        .build();
    let pv = fra.npv_raw(&standard_market(), BASE_DATE).unwrap();
    approx_eq(pv, 0.0, 1e-8, "6x9 PV");
}

#[test]
fn quantlib_parity_fra_standard_tenor_6x12() {
    let start = date!(2024 - 07 - 01);
    let fra = TestFraBuilder::new()
        .dates(start, start, date!(2025 - 01 - 01))
        .build();
    let pv = fra.npv_raw(&standard_market(), BASE_DATE).unwrap();
    approx_eq(pv, -155.204_509_392, 1e-8, "6x12 PV on a quarterly curve");
}

#[test]
fn quantlib_parity_fra_dv01_sign_convention() {
    let market = standard_market();
    let risk = |receive| {
        TestFraBuilder::new()
            .receive_fixed(receive)
            .build()
            .price_with_metrics(
                &market,
                BASE_DATE,
                &[MetricId::Dv01, MetricId::Gamma],
                PricingOptions::default(),
            )
            .unwrap()
    };
    let receive = risk(true);
    let pay = risk(false);
    assert!(receive.get_measures()["dv01"] < 0.0);
    assert!(receive.get_measures()["gamma"] > 0.0);
    for key in ["dv01", "gamma"] {
        assert_eq!(receive.get_measures()[key], -pay.get_measures()[key]);
    }
}

#[test]
fn quantlib_parity_fra_day_count_act360_vs_act365() {
    let market = standard_market();
    for (basis, expected) in [
        (DayCount::Act360, 2_464.877_213_705),
        (DayCount::Act365F, 2_262.284_566_003),
    ] {
        let fra = TestFraBuilder::new()
            .fixed_rate(0.06)
            .day_count(basis)
            .build();
        let pv = fra.npv_raw(&market, BASE_DATE).unwrap();
        approx_eq(pv, expected, 1e-8, "PV with contractual day count");
    }
}
