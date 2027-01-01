//! Par rate metric tests for InflationSwap.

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
fn test_par_rate_gives_zero_pv() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-PR-1".into())
        .notional(standard_notional())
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

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let par_rate = *result.get_measures().get("par_rate").unwrap();

    // Use par rate to create new swap
    let par_swap = InflationSwap::builder()
        .id("ZCINF-PR-2".into())
        .notional(standard_notional())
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

    let pv = par_swap.value(&ctx, as_of).unwrap().amount();

    assert!(
        pv.abs() < pv_tolerance(standard_notional()),
        "Par rate should give zero PV: pv={}, par_rate={}",
        pv,
        par_rate
    );
}

#[test]
fn test_par_rate_increases_with_inflation() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx_low = standard_market(as_of, 0.015, 0.04);
    let ctx_high = standard_market(as_of, 0.025, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-PR-INFL".into())
        .notional(standard_notional())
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

    let result_low = swap
        .price_with_metrics(
            &ctx_low,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_high = swap
        .price_with_metrics(
            &ctx_high,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let par_low = *result_low.get_measures().get("par_rate").unwrap();
    let par_high = *result_high.get_measures().get("par_rate").unwrap();

    assert!(
        par_high > par_low,
        "Par rate should increase with inflation: {} vs {}",
        par_high,
        par_low
    );
}

#[test]
fn test_par_rate_reasonable_range() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-PR-RANGE".into())
        .notional(standard_notional())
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

    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let par_rate = *result.get_measures().get("par_rate").unwrap();

    // For reasonable market, par rate should be positive and < 10%
    assert!(
        par_rate > 0.0 && par_rate < 0.10,
        "Par rate should be reasonable: {}",
        par_rate
    );
}

#[test]
fn test_par_rate_independent_of_side() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap_pay = InflationSwap::builder()
        .id("ZCINF-PR-PAY".into())
        .notional(standard_notional())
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

    let swap_receive = InflationSwap::builder()
        .id("ZCINF-PR-RCV".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.0).expect("valid decimal"))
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

    let result_pay = swap_pay
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_receive = swap_receive
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let par_pay = *result_pay.get_measures().get("par_rate").unwrap();
    let par_receive = *result_receive.get_measures().get("par_rate").unwrap();

    assert!(
        (par_pay - par_receive).abs()
            < finstack_quant_valuations_test_support::tolerances::ANALYTICAL,
        "Par rate should be independent of side: {} vs {}",
        par_pay,
        par_receive
    );
}
