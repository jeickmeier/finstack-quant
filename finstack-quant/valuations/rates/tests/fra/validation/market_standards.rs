//! Market-standard FRA validation tests.
//!
//! Validates FRA implementation against market conventions:
//! - Advance settlement against an independent cashflow reference
//! - DV01 signs for pay and receive fixed
//! - Zero curves and notional currency independence

use crate::fra::common::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::{assert_finite, assert_positive};

#[test]
fn test_advance_settlement_amount() {
    // QuantLib 1.43 ForwardRateAgreement.amount(), 6% receiver, 5% quarterly term rate.
    let fra = TestFraBuilder::new().fixed_rate(0.06).build();
    let flows = fra
        .get_settlements(&standard_market(), BASE_DATE, BASE_DATE, true)
        .unwrap();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].0, fra.start_date);
    approx_eq(
        flows[0].1.amount(),
        2_496.228_226_58,
        1e-8,
        "advance settlement",
    );
}

#[test]
fn test_dv01_sign_convention() {
    // Direct curve risk is signed for a rise in rates.
    let market = standard_market();

    let receive_fixed = TestFraBuilder::new().receive_fixed(true).build(); // true = receive fixed
    let pay_fixed = TestFraBuilder::new().receive_fixed(false).build(); // false = pay fixed

    let result_receive = receive_fixed
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01_receive = *result_receive.get_measures().get("dv01").unwrap();

    let result_pay = pay_fixed
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01_pay = *result_pay.get_measures().get("dv01").unwrap();

    assert_finite(dv01_receive, "Receive-fixed FRA DV01 should be finite");
    in_range(
        dv01_receive.abs(),
        10.0,
        500.0,
        "3M × 6M receiver DV01 magnitude",
    );
    assert_negative(
        dv01_receive,
        "Receive fixed should have negative DV01 (direct curve shift)",
    );
    assert_positive(
        dv01_pay,
        "Pay fixed should have positive DV01 (direct curve shift)",
    );
}

#[test]
fn test_zero_curve_zero_pv() {
    let disc = build_flat_discount_curve(0.0, BASE_DATE, "USD_OIS");
    let fwd = build_flat_forward_curve(ZERO_PERCENT, BASE_DATE, "USD_LIBOR_3M");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let fra = TestFraBuilder::new().fixed_rate(0.0).build();
    let pv = fra.value(&market, BASE_DATE).unwrap();

    approx_eq(
        pv.amount(),
        0.0,
        1.0,
        "Zero curve should imply near-zero PV",
    );
}

#[test]
fn test_pv_independent_of_notional_currency() {
    // PV calculation should be independent of currency (same rate environment)
    let market = standard_market();

    let fra_usd = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::USD)
        .fixed_rate(0.06)
        .build();

    let fra_eur = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::EUR)
        .fixed_rate(0.06)
        .build();

    let pv_usd = fra_usd.value(&market, BASE_DATE).unwrap().amount();
    let pv_eur = fra_eur.value(&market, BASE_DATE).unwrap().amount();

    // Same calculation, same result (just different currency labels)
    approx_eq(
        pv_usd,
        pv_eur,
        0.01,
        "PV calculation should be independent of currency label",
    );
}
