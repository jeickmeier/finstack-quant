//! Integration tests for `YoYInflationSwap`.
//!
//! The rest of the inflation_swap slice covers only the zero-coupon
//! `InflationSwap`; the year-on-year swap previously had no integration
//! coverage. These tests exercise end-to-end pricing, the pay/receive sign
//! mirror, notional linearity, the par-rate roundtrip (par fixed rate ⇒ zero
//! PV), and the Inflation01 sensitivity.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::inflation_swap::YoYInflationSwap;
use finstack_quant_valuations_test_support::inflation::*;
use rust_decimal::Decimal;
use time::Month;

fn build_yoy(side: PayReceive, fixed_rate: f64, notional: f64) -> YoYInflationSwap {
    let start = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 15).unwrap();
    YoYInflationSwap::builder()
        .id(InstrumentId::new("YOY-TEST"))
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .start_date(start)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(fixed_rate).expect("valid decimal"))
        .frequency(Tenor::annual())
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .side(side)
        .lag(InflationLag::months(3))
        .interpolation(finstack_quant_core::market_data::scalars::SeriesInterpolation::Linear)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .attributes(Attributes::new())
        .build()
        .expect("valid YoY swap")
}

fn market(as_of: Date) -> MarketContext {
    // 2.5% inflation, 2% nominal discount.
    standard_market(as_of, 0.025, 0.02)
}

#[test]
fn test_yoy_prices_to_finite_value() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let swap = build_yoy(PayReceive::Pay, 0.025, 1_000_000.0);
    let pv = swap
        .value(&market(as_of), as_of)
        .expect("YoY swap should price");

    assert_eq!(pv.currency(), Currency::USD);
    assert!(
        pv.amount().is_finite(),
        "YoY PV should be finite, got {}",
        pv.amount()
    );
}

#[test]
fn test_yoy_pay_receive_sign_symmetry() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let market = market(as_of);

    let pay = build_yoy(PayReceive::Pay, 0.02, 1_000_000.0)
        .value(&market, as_of)
        .unwrap()
        .amount();
    let receive = build_yoy(PayReceive::Receive, 0.02, 1_000_000.0)
        .value(&market, as_of)
        .unwrap()
        .amount();

    // Offline annual cashflows, October/November monthly anchors at a
    // 14/31 weight and ACT/365F payment discounting. USD, sub-cent tolerance.
    assert!((pay - 22_429.107_456_131_613).abs() < 1e-6, "payer {pay}");
    assert!(
        (receive - (-22_429.107_456_131_613)).abs() < 1e-6,
        "receiver {receive}"
    );

    let pay_2m = build_yoy(PayReceive::Pay, 0.02, 2_000_000.0)
        .value(&market, as_of)
        .unwrap()
        .amount();
    assert!(
        (pay_2m - 44_858.214_912_263_23).abs() < 1e-6,
        "payer {pay_2m}"
    );
}

#[test]
fn test_yoy_par_rate_zeros_the_pv() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let market = market(as_of);

    // Offline discounted annual CPI growth and fixed-leg annuity,
    // using the same lagged references as the payer case above.
    let trade = build_yoy(PayReceive::Pay, 0.01, 1_000_000.0);
    let par_rate = trade.par_rate(&market, as_of).expect("par quote");
    assert!(
        (par_rate - 0.024_758_955_056_794_24).abs() < 1e-12,
        "par {par_rate}"
    );
    for (rate, expected) in [
        (0.01, 69_559.427_428_601_51),
        (0.04, -71_831.532_488_808_17),
    ] {
        let pv = build_yoy(PayReceive::Pay, rate, 1_000_000.0)
            .value(&market, as_of)
            .unwrap()
            .amount();
        assert!(
            (pv - expected).abs() < 1e-6,
            "rate {rate}: {pv} vs {expected}"
        );
    }
    let pv_at_par = build_yoy(PayReceive::Pay, par_rate, 1_000_000.0)
        .value(&market, as_of)
        .unwrap()
        .amount();
    assert!(
        pv_at_par.abs() < 1.0,
        "YoY swap struck at its par rate ({par_rate}) should have ~zero PV, got {pv_at_par}"
    );
}

#[test]
fn test_yoy_inflation01_is_finite_and_nonzero() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let swap = build_yoy(PayReceive::Pay, 0.02, 1_000_000.0);

    let inflation01 = *swap
        .price_with_metrics(
            &market(as_of),
            as_of,
            &[MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Inflation01 should compute")
        .get_measures()
        .get("inflation01")
        .expect("inflation01 measure");

    // USD/bp for a parallel inflation shift, excluding known fixings.
    assert!(
        (inflation01 - 446.524_448_201_143_97).abs() < 1e-6,
        "Inflation01 {inflation01}"
    );
}
