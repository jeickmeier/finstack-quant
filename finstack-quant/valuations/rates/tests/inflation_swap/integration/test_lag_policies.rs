//! Tests for inflation index lag policies.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::inflation::*;
use rust_decimal::Decimal;
use time::Month;

#[test]
fn test_missing_lag_is_not_inherited_from_sources() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    // Index with 3M lag
    let disc = flat_discount("USD-OIS", as_of, 0.04, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.02).unwrap();
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index);

    // Swap with no lag override (uses index 3M lag)
    let swap_idx_lag = InflationSwap::builder()
        .id("ZCINF-LAG-IDX".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.0).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    // Swap with 0 lag override
    let swap_no_lag = InflationSwap::builder()
        .id("ZCINF-LAG-0".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.0).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::None)
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    assert!(swap_idx_lag.value(&ctx, as_of).is_err());
    assert!(swap_no_lag.value(&ctx, as_of).unwrap().amount().is_finite());
}

#[test]
fn test_different_lag_durations() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let disc = flat_discount("USD-OIS", as_of, 0.04, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.03).unwrap();
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index);

    let mut pvs = Vec::new();
    for lag_months in &[0, 1, 2, 3, 6] {
        let swap = InflationSwap::builder()
            .id("ZCINF-LAG-VAR".into())
            .notional(standard_notional())
            .start_date(as_of)
            .maturity(maturity)
            .fixed_rate(Decimal::try_from(0.0).expect("valid decimal"))
            .inflation_index_id("US-CPI-U".into())
            .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .discount_curve_id("USD-OIS".into())
            .day_count(DayCount::Act365F)
            .side(PayReceive::Pay)
            .lag(if *lag_months == 0 {
                InflationLag::None
            } else {
                InflationLag::months(*lag_months)
            })
            .interpolation(SeriesInterpolation::Linear)
            .attributes(Default::default())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();

        let pv = swap.value(&ctx, as_of).unwrap().amount();
        pvs.push(pv);
    }

    // With positive inflation, PV should decrease as lag increases
    for i in 1..pvs.len() {
        assert!(
            pvs[i] <= pvs[i - 1],
            "PV should decrease with longer lag (positive inflation)"
        );
    }
}

#[test]
fn test_lag_in_days_vs_months() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let disc = flat_discount("USD-OIS", as_of, 0.04, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.02).unwrap();
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index);

    // 3 months ≈ 90 days
    let swap_3m = InflationSwap::builder()
        .id("ZCINF-LAG-3M".into())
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

    let swap_90d = InflationSwap::builder()
        .id("ZCINF-LAG-90D".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.0).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::days(90))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_3m = swap_3m.value(&ctx, as_of).unwrap().amount();
    let pv_90d = swap_90d.value(&ctx, as_of).unwrap().amount();

    // Should be close but not necessarily identical
    let rel_diff = (pv_3m - pv_90d).abs() / pv_3m.abs().max(1.0);
    assert!(
        rel_diff < 0.05,
        "3M and 90D lag should give similar PV: {} vs {}",
        pv_3m,
        pv_90d
    );
}

#[test]
fn test_historical_observation_requires_fixing_or_explicit_contract_base() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let disc = flat_discount("USD-OIS", as_of, 0.04, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.02).unwrap();

    // Context without inflation index
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve");

    let swap = InflationSwap::builder()
        .id("ZCINF-NO-IDX".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::None)
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Default::default())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    assert!(
        swap.value(&ctx, as_of).is_err(),
        "missing historical CPI must not be projected"
    );
    let mut explicitly_fixed = swap;
    explicitly_fixed.base_cpi = Some(300.0);
    assert!(
        explicitly_fixed.value(&ctx, as_of).is_err(),
        "an explicit denominator does not replace the required projection snapshot"
    );
}
