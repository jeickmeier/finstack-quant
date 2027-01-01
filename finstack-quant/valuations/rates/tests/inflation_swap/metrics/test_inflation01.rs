//! Inflation01 (inflation rate sensitivity) metric tests for InflationSwap.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_valuations_test_support::inflation::*;
use rust_decimal::Decimal;

use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use time::Month;

#[test]
fn test_inflation01_lagged_cpi_reference() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-INFL01-FD".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Request inflation01
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let infl01_analytic = *result.get_measures().get("inflation01").unwrap();

    // Offline USD/bp for a ±1bp shift of projected annual inflation, holding published CPI fixed.
    // October 2024 fixing, October 2029 projection, January 2030 payment.
    // Sub-cent tolerance distinguishes day-count and scaling errors.
    assert!(
        (infl01_analytic - (421.414_470_978_725_83)).abs() < 1e-6,
        "reported {infl01_analytic} USD/bp"
    );
}

#[test]
fn test_inflation01_sign_pay_fixed() {
    // Pay: receive inflation, pay fixed
    // Higher inflation => more positive PV => positive inflation01
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-INFL01-SIGN1".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let infl01 = *result.get_measures().get("inflation01").unwrap();

    // Pay should benefit from higher inflation
    assert!(
        infl01 > 0.0,
        "Pay inflation01 should be positive: {}",
        infl01
    );
}

#[test]
fn test_inflation01_sign_receive_fixed() {
    // Receive: pay inflation, receive fixed
    // Higher inflation => more negative PV => negative inflation01
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-INFL01-SIGN2".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Receive)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let infl01 = *result.get_measures().get("inflation01").unwrap();

    // Receive should lose from higher inflation
    assert!(
        infl01 < 0.0,
        "Receive inflation01 should be negative: {}",
        infl01
    );
}

#[test]
fn test_inflation01_scales_with_maturity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let ctx = standard_market(as_of, 0.02, 0.04);

    let mut infl01s = Vec::new();
    for years in &[1, 2, 5, 10] {
        let maturity = Date::from_calendar_date(2025 + years, Month::January, 1).unwrap();
        let swap = InflationSwap::builder()
            .id("ZCINF-INFL01-MAT".into())
            .notional(standard_notional())
            .start_date(as_of)
            .maturity(maturity)
            .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
            .inflation_index_id("US-CPI-U".into())
            .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .discount_curve_id("USD-OIS".into())
            .day_count(DayCount::Act365F)
            .side(PayReceive::Pay)
            .lag(InflationLag::months(3))
            .interpolation(SeriesInterpolation::Linear)
            .attributes(Default::default())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();

        let result = swap
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::Inflation01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let infl01 = result.get_measures().get("inflation01").unwrap().abs();
        infl01s.push(infl01);
    }

    // Inflation01 should increase with maturity
    for i in 1..infl01s.len() {
        assert!(
            infl01s[i] > infl01s[i - 1],
            "Inflation01 should increase with maturity"
        );
    }
}

#[test]
fn test_inflation01_scales_with_notional() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap1 = InflationSwap::builder()
        .id("ZCINF-INFL01-N1".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let swap2 = InflationSwap::builder()
        .id("ZCINF-INFL01-N2".into())
        .notional(large_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let result1 = swap1
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result2 = swap2
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Same lagged CPI reference as above, for USD 1m and USD 100m.
    assert!((result1.get_measures()["inflation01"] - 421.414_470_978_725_83).abs() < 1e-6);
    assert!((result2.get_measures()["inflation01"] - 42_141.447_097_872_58).abs() < 1e-4);
}
