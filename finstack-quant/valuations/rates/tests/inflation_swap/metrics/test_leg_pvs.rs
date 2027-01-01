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
            &[MetricId::custom("pv_fixed")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_fixed = *result.get_measures().get("pv_fixed").unwrap();

    // Fixed leg PV should be positive and reasonable
    // 2% compounded fixed coupon for 1826 ACT/365F days, discounted at 4%.
    assert!((pv_fixed - 85_253.854_737_329_75).abs() < 1e-6);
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
            &[MetricId::custom("pv_inflation")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_inflation = *result.get_measures().get("pv_inflation").unwrap();

    // Inflation leg PV should be positive and reasonable
    // October 2024 to October 2029 CPI, January 2030 payment.
    assert!((pv_inflation - 86_160.609_247_968_95).abs() < 1e-6);
}

#[test]
fn test_fixed_and_inflation_pvs_and_net_value_usd() {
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
            &[
                MetricId::custom("pv_fixed"),
                MetricId::custom("pv_inflation"),
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv_fixed = *result.get_measures().get("pv_fixed").unwrap();
    let pv_inflation = *result.get_measures().get("pv_inflation").unwrap();
    let npv = result.value.amount();

    // Independent USD amounts for the Jan 2030 payment. Five-year
    // ACT/365F term at 1.5% fixed, Oct 2024 to Oct 2029 lagged CPI
    // with 2% annual projections and 4% continuous discounting.
    assert!((pv_fixed - 63_303.831_289_043_21).abs() < 1e-6);
    assert!((pv_inflation - 86_160.609_247_968_95).abs() < 1e-6);
    assert!((npv - 22_856.777_958_925_74).abs() < 1e-6);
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
        .id("ZCINF-LEGS-N2".into())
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

    let fixed1 = *result1.get_measures().get("pv_fixed").unwrap();
    let fixed2 = *result2.get_measures().get("pv_fixed").unwrap();
    let infl1 = *result1.get_measures().get("pv_inflation").unwrap();
    let infl2 = *result2.get_measures().get("pv_inflation").unwrap();

    // As above, with a 2% fixed coupon and USD 1m and 100m notionals.
    assert!((fixed1 - 85_253.854_737_329_75).abs() < 1e-6);
    assert!((fixed2 - 8_525_385.473_732_974).abs() < 1e-4);
    assert!((infl1 - 86_160.609_247_968_95).abs() < 1e-6);
    assert!((infl2 - 8_616_060.924_796_894).abs() < 1e-4);
}
