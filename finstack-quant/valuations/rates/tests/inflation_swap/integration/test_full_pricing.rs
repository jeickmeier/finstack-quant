//! Full pricing workflow integration tests.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use finstack_quant_valuations_test_support::inflation::*;
use rust_decimal::Decimal;
use time::Month;

#[test]
fn test_complete_pricing_workflow() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = realistic_market(as_of);

    let swap = InflationSwap::builder()
        .id("ZCINF-FULL-1".into())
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

    // Price with all metrics
    let metrics = vec![
        MetricId::Dv01,
        MetricId::ParRate,
        MetricId::Theta,
        MetricId::BucketedDv01,
        MetricId::Inflation01,
        MetricId::custom("pv_fixed"),
        MetricId::custom("pv_inflation"),
    ];

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Verify all metrics are present
    assert!(result.get_measures().contains_key("dv01"));
    assert!(result.get_measures().contains_key("par_rate"));
    assert!(result.get_measures().contains_key("theta"));
    assert!(result.get_measures().contains_key("bucketed_dv01"));
    assert!(result.get_measures().contains_key("inflation01"));
    assert!(result.get_measures().contains_key("pv_fixed"));
    assert!(result.get_measures().contains_key("pv_inflation"));

    // Verify all metrics are finite
    for (name, value) in result.get_measures() {
        assert!(
            value.is_finite(),
            "Metric {} should be finite: {}",
            name,
            value
        );
    }

    // Verify PV is reasonable
    assert!(result.value.amount().is_finite());
    assert!(result.value.amount().abs() < large_notional().amount());
}

#[test]
fn test_pricing_over_time() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-TIME".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.025).expect("valid decimal"))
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

    // Price at multiple points in time
    let mut pvs = Vec::new();
    for days in &[0, 30, 90, 180, 365] {
        let pricing_date = as_of + time::Duration::days(*days);
        if pricing_date < maturity {
            let pv = swap.value(&ctx, pricing_date).unwrap().amount();
            pvs.push((pricing_date, pv));
        }
    }

    // All PVs should be finite
    for (date, pv) in &pvs {
        assert!(pv.is_finite(), "PV should be finite at {:?}: {}", date, pv);
    }

    // PV should change over time (due to time decay and discounting)
    assert!(pvs.len() > 1, "Should have multiple pricing points");
}

#[test]
fn test_swap_values_and_discount_dv01_by_maturity_and_side() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let ctx = standard_market(as_of, 0.02, 0.04);

    // Independent zero-coupon cashflow references. October 2024 CPI
    // anchors each trade. Project each final October at 2% annual,
    // discount at 4% continuous and quote discount DV01 in USD per bp.
    for (year, side, expected_pv, expected_dv01) in [
        (
            2027,
            PayReceive::Pay,
            963.448_664_341_592_8,
            -0.192_689_734_152_916_8,
        ),
        (
            2030,
            PayReceive::Receive,
            -906.754_510_639_217_2,
            0.453_625_700_134_723_9,
        ),
        (
            2035,
            PayReceive::Pay,
            819.610_767_575_309_2,
            -0.820_060_006_192_236_8,
        ),
    ] {
        let maturity = Date::from_calendar_date(year, Month::January, 1).unwrap();
        let swap = InflationSwap::builder()
            .id(format!("ZCINF-PORT-{year}").into())
            .notional(standard_notional())
            .start_date(as_of)
            .maturity(maturity)
            .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
            .inflation_index_id("US-CPI-U".into())
            .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .discount_curve_id("USD-OIS".into())
            .day_count(DayCount::Act365F)
            .side(side)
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
                &[MetricId::Dv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        assert!(
            (result.value.amount() - expected_pv).abs() < 1e-7,
            "{year}: {result:?}"
        );
        assert!(
            (result.get_measures()["dv01"] - expected_dv01).abs() < 1e-7,
            "{year}: {result:?}"
        );
    }
}

#[test]
fn test_stress_scenarios() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let swap = InflationSwap::builder()
        .id("ZCINF-STRESS".into())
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

    // Test various stress scenarios
    let scenarios = vec![
        ("normal", 0.02, 0.04),
        ("high_inflation", 0.05, 0.06),
        ("low_inflation", 0.001, 0.02),
        ("negative_rates", 0.015, -0.005),
        ("high_rates", 0.02, 0.10),
    ];

    for (name, infl_rate, disc_rate) in scenarios {
        let ctx = standard_market(as_of, infl_rate, disc_rate);
        let pv = swap
            .value(&ctx, as_of)
            .unwrap_or_else(|_| panic!("Failed to value swap in {} scenario", name));

        assert!(
            pv.amount().is_finite(),
            "PV should be finite in {} scenario: {}",
            name,
            pv.amount()
        );
    }
}

#[test]
fn test_side_symmetry() {
    // Pay and receive sides should be opposite in PV
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap_pay = InflationSwap::builder()
        .id("ZCINF-SYM-PAY".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.015).expect("valid decimal"))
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

    let swap_receive = InflationSwap::builder()
        .id("ZCINF-SYM-RCV".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.015).expect("valid decimal"))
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

    let pv_pay = swap_pay.value(&ctx, as_of).unwrap().amount();
    let pv_receive = swap_receive.value(&ctx, as_of).unwrap().amount();

    // PVs should be opposite in sign and equal in magnitude
    // 1.5% fixed, three-month CPI lag and the Jan 2030 cash date.
    assert!((pv_pay - 22_856.777_958_925_74).abs() < 1e-6);
    assert!((pv_receive - (-22_856.777_958_925_74)).abs() < 1e-6);
}

#[test]
fn test_realistic_market_workflow() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2035, Month::January, 1).unwrap();

    let ctx = realistic_market(as_of);

    // 10Y inflation swap at market
    let swap = InflationSwap::builder()
        .id("ZCINF-REAL-MKT".into())
        .notional(large_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.0).expect("valid decimal"))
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

    // Get par rate
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let par_rate = *result.get_measures().get("par_rate").unwrap();

    // Create swap at par
    let swap_at_par = InflationSwap::builder()
        .id("ZCINF-REAL-PAR".into())
        .notional(large_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(par_rate).expect("valid decimal"))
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

    // Price with full metrics
    let full_result = swap_at_par
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01, MetricId::Theta, MetricId::Inflation01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Verify at-market characteristics
    assert!(
        full_result.value.amount().abs() < pv_tolerance(large_notional()),
        "At-market swap should have near-zero PV"
    );

    // All greeks should be reasonable
    let dv01 = full_result.get_measures().get("dv01").unwrap().abs();
    let theta = full_result.get_measures().get("theta").unwrap().abs();
    let infl01 = full_result.get_measures().get("inflation01").unwrap().abs();

    // DV01 for at-market swaps is typically small (near-zero PV * duration)
    // For a 5-year swap with ~100M notional, DV01 could be in range 0 to several million
    assert!(
        dv01.is_finite() && dv01 >= 0.0 && dv01 < large_notional().amount(),
        "DV01 should be finite, non-negative, and less than notional, got: {}",
        dv01
    );
    assert!(
        theta < large_notional().amount() * 0.01,
        "Theta should be reasonable"
    );
    assert!(infl01 > 0.0, "Inflation01 should be positive for Pay");
}
