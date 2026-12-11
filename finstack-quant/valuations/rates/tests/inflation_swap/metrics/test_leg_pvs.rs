//! Fixed and inflation leg PV metric tests.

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
fn test_fixed_leg_pv_metric() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-FLG-1".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .build()
        .unwrap();

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::custom("pv_fixed")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_fixed = *result.measures.get("pv_fixed").unwrap();

    // Fixed leg PV should be positive and reasonable
    assert!(pv_fixed > 0.0, "Fixed leg PV should be positive");
    assert!(
        pv_fixed < standard_notional().amount() * 0.5,
        "Fixed leg PV should be reasonable"
    );
}

#[test]
fn test_inflation_leg_pv_metric() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-ILG-1".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .build()
        .unwrap();

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::custom("pv_inflation")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_inflation = *result.measures.get("pv_inflation").unwrap();

    // Inflation leg PV should be positive and reasonable
    assert!(pv_inflation > 0.0, "Inflation leg PV should be positive");
    assert!(
        pv_inflation < standard_notional().amount() * 0.5,
        "Inflation leg PV should be reasonable"
    );
}

#[test]
fn test_leg_pvs_sum_to_npv() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-LEGS-SUM".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.015).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .build()
        .unwrap();

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[
                MetricId::custom("pv_fixed"),
                MetricId::custom("pv_inflation"),
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_fixed = *result.measures.get("pv_fixed").unwrap();
    let pv_inflation = *result.measures.get("pv_inflation").unwrap();
    let npv = result.value.amount();

    // Pay: NPV = inflation_leg - fixed_leg
    let expected_npv = pv_inflation - pv_fixed;

    assert!(
        (npv - expected_npv).abs() < 1e-6,
        "Leg PVs should sum to NPV: {} vs {}",
        npv,
        expected_npv
    );
}

#[test]
fn test_leg_pvs_scale_with_notional() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap1 = InflationSwap::builder()
        .id("ZCINF-LEGS-N1".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .build()
        .unwrap();

    let swap2 = InflationSwap::builder()
        .id("ZCINF-LEGS-N2".into())
        .notional(large_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .build()
        .unwrap();

    let result1 = swap1
        .price_with_metrics(
            &ctx,
            as_of,
            &[
                MetricId::custom("pv_fixed"),
                MetricId::custom("pv_inflation"),
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let result2 = swap2
        .price_with_metrics(
            &ctx,
            as_of,
            &[
                MetricId::custom("pv_fixed"),
                MetricId::custom("pv_inflation"),
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let fixed1 = *result1.measures.get("pv_fixed").unwrap();
    let fixed2 = *result2.measures.get("pv_fixed").unwrap();
    let infl1 = *result1.measures.get("pv_inflation").unwrap();
    let infl2 = *result2.measures.get("pv_inflation").unwrap();

    let expected_ratio = large_notional().amount() / standard_notional().amount();

    let fixed_ratio = fixed2 / fixed1;
    let infl_ratio = infl2 / infl1;

    assert!(
        (fixed_ratio - expected_ratio).abs() / expected_ratio < 0.01,
        "Fixed leg should scale with notional"
    );
    assert!(
        (infl_ratio - expected_ratio).abs() / expected_ratio < 0.01,
        "Inflation leg should scale with notional"
    );
}
