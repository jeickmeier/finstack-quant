//! Core pricing methodology tests for InflationSwap.
//!
//! Tests the mathematical correctness of:
//! - Fixed leg PV calculation
//! - Inflation leg PV calculation
//! - Par rate (breakeven) computation
//! - Net PV calculation with correct sign conventions

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use finstack_quant_valuations_test_support::inflation::*;
use rust_decimal::Decimal;
use time::Month;

#[test]
fn adjacent_cpi_levels_retain_signed_pv_and_stub_par_rate() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::{InflationIndex, InflationObservation};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::macros::date;

    let start = date!(2025 - 01 - 01);
    let as_of = date!(2025 - 01 - 31);
    let maturity = date!(2025 - 04 - 01);
    let known = InflationIndex::new(
        "US-CPI-U",
        vec![InflationObservation {
            reference_month: start,
            value: 100.0,
            available_on: as_of,
        }],
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        as_of,
    )?;
    let market = MarketContext::new()
        .insert(DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.0,
            DayCount::Act365F,
        )?)?
        .insert_inflation_index(known);
    // The April fixing uses January's published CPI. Base levels are the
    // immediate binary64 neighbors of 100. Independent 120-digit decimal
    // worksheet with a 90/365 term, no fixed coupon and unit discount.
    for (base, expected_pv, expected_rate) in [
        (
            100.000_000_000_000_01,
            -0.142_108_547_152_02,
            -5.763_291_078_943_033e-16,
        ),
        (
            99.999_999_999_999_99,
            0.142_108_547_152_020_06,
            5.763_291_078_943_036e-16,
        ),
    ] {
        let swap = InflationSwap::builder()
            .id("ZCINF-ADJACENT".into())
            .notional(Money::from((1_000_000_000_000_000_i64, Currency::USD)))
            .start_date(start)
            .maturity(maturity)
            .fixed_rate(Decimal::ZERO)
            .base_cpi(base)
            .inflation_index_id("US-CPI-U".into())
            .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .discount_curve_id("USD-OIS".into())
            .day_count(DayCount::Act365F)
            .side(PayReceive::Pay)
            .lag(InflationLag::months(3))
            .interpolation(SeriesInterpolation::Step)
            .attributes(Attributes::new())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("valid inflation swap");
        swap.validate()?;
        assert!((swap.par_rate(&market, as_of)? - expected_rate).abs() < 3e-31);
        assert!((swap.npv_raw(&market, as_of)? - expected_pv).abs() < 6e-17);
        assert!((swap.pv_inflation_leg(&market, as_of)?.amount() - expected_pv).abs() < 1.2e-16);
        let value = swap.value(&market, as_of)?;
        assert_eq!(value.currency(), Currency::USD);
        assert!((value.amount() - expected_pv).abs() < 1.2e-16);
        let mut revised_contract = swap;
        revised_contract.inflation_series.selection = "revised".into();
        assert!(revised_contract.npv_raw(&market, as_of).is_err());
    }
    Ok(())
}

#[test]
fn test_par_rate_gives_zero_pv() {
    // At-market swap (fixed rate = par rate) should have PV ≈ 0
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    // First, compute par rate
    let temp_swap = InflationSwap::builder()
        .id("ZCINF-PAR".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.0).expect("valid decimal")) // doesn't matter for par_rate calculation
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let par_rate = temp_swap.par_rate(&ctx, as_of).unwrap();
    assert!(
        par_rate > 0.0 && par_rate < 0.1,
        "Par rate should be reasonable"
    );

    // Now price swap with par rate
    let par_swap = InflationSwap::builder()
        .id("ZCINF-PAR2".into())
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv = par_swap.value(&ctx, as_of).unwrap();
    assert!(
        pv.amount().abs() < pv_tolerance(standard_notional()),
        "PV should be near zero for par swap, got: {}",
        pv.amount()
    );
}

#[test]
fn test_fixed_leg_pv_scales_with_notional() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap1 = InflationSwap::builder()
        .id("ZCINF-FL1".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let swap2 = InflationSwap::builder()
        .id("ZCINF-FL2".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_fixed1 = swap1.pv_fixed_leg(&ctx, as_of).unwrap().amount();
    let pv_fixed2 = swap2.pv_fixed_leg(&ctx, as_of).unwrap().amount();

    // ACT/365F at 2% annual fixed, 4% continuous discount.
    assert!((pv_fixed1 - 85_253.854_737_329_75).abs() < 1e-6);
    assert!((pv_fixed2 - 852_538.547_373_297_5).abs() < 1e-5);
}

#[test]
fn test_inflation_leg_pv_scales_with_notional() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap1 = InflationSwap::builder()
        .id("ZCINF-IL1".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let swap2 = InflationSwap::builder()
        .id("ZCINF-IL2".into())
        .notional(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_infl1 = swap1.pv_inflation_leg(&ctx, as_of).unwrap().amount();
    let pv_infl2 = swap2.pv_inflation_leg(&ctx, as_of).unwrap().amount();

    // Oct 2024 to Oct 2029 CPI, paid Jan 2030 at 4% continuous.
    assert!((pv_infl1 - 86_160.609_247_968_95).abs() < 1e-6);
    assert!((pv_infl2 - 430_803.046_239_844_8).abs() < 1e-5);
}

#[test]
fn test_pv_sign_convention_pay_fixed() {
    // Pay: receive inflation leg, pay fixed leg
    // If inflation > fixed: PV should be positive
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.03, 0.04); // 3% inflation

    let swap = InflationSwap::builder()
        .id("ZCINF-SIGN".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.01).expect("valid decimal")) // 1% real rate, below 3% inflation
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Pay)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv = swap.value(&ctx, as_of).unwrap().amount();
    assert!(pv > 0.0, "Pay with low fixed rate should have positive PV");
}

#[test]
fn test_pv_sign_convention_receive_fixed() {
    // Receive: pay inflation leg, receive fixed leg
    // If fixed > inflation: PV should be positive
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.01, 0.04); // 1% inflation

    let swap = InflationSwap::builder()
        .id("ZCINF-SIGN2".into())
        .notional(standard_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.03).expect("valid decimal")) // 3% real rate, above 1% inflation
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Receive)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv = swap.value(&ctx, as_of).unwrap().amount();
    assert!(
        pv > 0.0,
        "Receive with high fixed rate should have positive PV"
    );
}

#[test]
fn test_par_rate_increases_with_inflation_expectations() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx_low_infl = standard_market(as_of, 0.01, 0.04);
    let ctx_high_infl = standard_market(as_of, 0.03, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-PAR3".into())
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let par_low = swap.par_rate(&ctx_low_infl, as_of).unwrap();
    let par_high = swap.par_rate(&ctx_high_infl, as_of).unwrap();

    assert!(
        par_high > par_low,
        "Par rate should increase with inflation expectations: {} vs {}",
        par_high,
        par_low
    );
}

#[test]
fn test_fixed_leg_increases_with_maturity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let ctx = standard_market(as_of, 0.02, 0.04);

    let mut pvs = Vec::new();
    for years in &[1, 2, 5, 10] {
        let maturity = Date::from_calendar_date(2025 + years, Month::January, 1).unwrap();
        let swap = InflationSwap::builder()
            .id("ZCINF-MAT".into())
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
            .attributes(Attributes::new())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();

        let pv_fixed = swap.pv_fixed_leg(&ctx, as_of).unwrap().amount();
        pvs.push(pv_fixed);
    }

    // Fixed leg PV should increase with maturity (compounding effect)
    for i in 1..pvs.len() {
        assert!(
            pvs[i] > pvs[i - 1],
            "Fixed leg PV should increase with maturity"
        );
    }
}

#[test]
fn test_inflation_leg_increases_with_maturity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let ctx = standard_market(as_of, 0.02, 0.04);

    let mut pvs = Vec::new();
    for years in &[1, 2, 5, 10] {
        let maturity = Date::from_calendar_date(2025 + years, Month::January, 1).unwrap();
        let swap = InflationSwap::builder()
            .id("ZCINF-MAT2".into())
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
            .attributes(Attributes::new())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();

        let pv_infl = swap.pv_inflation_leg(&ctx, as_of).unwrap().amount();
        pvs.push(pv_infl);
    }

    // Inflation leg PV should increase with maturity
    for i in 1..pvs.len() {
        assert!(
            pvs[i] > pvs[i - 1],
            "Inflation leg PV should increase with maturity"
        );
    }
}

#[test]
fn test_par_rate_formula_consistency() {
    // Verify: K_par = (E[I(T)/I(0)])^(1/τ) - 1
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.025, 0.04); // 2.5% inflation

    let swap = InflationSwap::builder()
        .id("ZCINF-FORM".into())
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let par_rate = swap.par_rate(&ctx, as_of).unwrap();

    // For flat 2.5% inflation, par should be close to 2.5%
    // (exact match depends on lag and interpolation)
    assert!(
        (par_rate - 0.025).abs() < 0.01,
        "Par rate should be close to inflation rate: {}",
        par_rate
    );
}

#[test]
fn test_fixed_and_inflation_pvs_and_net_value_usd() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-NPV".into())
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let npv = swap.value(&ctx, as_of).unwrap().amount();
    let pv_fixed = swap.pv_fixed_leg(&ctx, as_of).unwrap().amount();
    let pv_infl = swap.pv_inflation_leg(&ctx, as_of).unwrap().amount();

    // Independent USD amounts for the Jan 2030 payment. Five-year
    // ACT/365F term at 1.5% fixed, Oct 2024 to Oct 2029 lagged CPI
    // with 2% annual projections and 4% continuous discounting.
    assert!((pv_fixed - 63_303.831_289_043_21).abs() < 1e-6);
    assert!((pv_infl - 86_160.609_247_968_95).abs() < 1e-6);
    assert!((npv - 22_856.777_958_925_74).abs() < 1e-6);
}

#[test]
fn test_realistic_market_pricing() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2035, Month::January, 1).unwrap();

    let ctx = realistic_market(as_of);

    let swap = InflationSwap::builder()
        .id("ZCINF-REAL".into())
        .notional(large_notional())
        .start_date(as_of)
        .maturity(maturity)
        .fixed_rate(Decimal::try_from(0.02).expect("valid decimal")) // 2% real rate
        .inflation_index_id("US-CPI-U".into())
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id("USD-OIS".into())
        .day_count(DayCount::Act365F)
        .side(PayReceive::Receive)
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv = swap.value(&ctx, as_of).unwrap();

    // Should produce finite, reasonable PV
    assert!(pv.amount().is_finite());
    assert!(pv.amount().abs() < large_notional().amount());
}

#[test]
fn test_day_count_impact_on_fixed_leg() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let mut pvs = Vec::new();
    for day_count in &[DayCount::Act360, DayCount::Act365F, DayCount::Thirty360] {
        let swap = InflationSwap::builder()
            .id("ZCINF-DC".into())
            .notional(standard_notional())
            .start_date(as_of)
            .maturity(maturity)
            .fixed_rate(Decimal::try_from(0.02).expect("valid decimal"))
            .inflation_index_id("US-CPI-U".into())
            .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .discount_curve_id("USD-OIS".into())
            .day_count(*day_count)
            .side(PayReceive::Pay)
            .lag(InflationLag::months(3))
            .interpolation(SeriesInterpolation::Linear)
            .attributes(Attributes::new())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();

        let pv_fixed = swap.pv_fixed_leg(&ctx, as_of).unwrap().amount();
        pvs.push((*day_count, pv_fixed));
    }

    // Different day count conventions should yield different PVs
    let get = |target| {
        pvs.iter()
            .find_map(|(day_count, pv)| (*day_count == target).then_some(pv))
            .expect("tested day count should have a PV")
    };
    let pv_360 = get(DayCount::Act360);
    let pv_365 = get(DayCount::Act365F);
    let pv_30360 = get(DayCount::Thirty360);

    assert_ne!(pv_360, pv_365, "Act360 and Act365F should differ");
    assert_ne!(pv_365, pv_30360, "Act365F and 30/360 should differ");
}

#[test]
fn test_zero_fixed_rate() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let ctx = standard_market(as_of, 0.02, 0.04);

    let swap = InflationSwap::builder()
        .id("ZCINF-ZERO".into())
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
        .attributes(Attributes::new())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pv_fixed = swap.pv_fixed_leg(&ctx, as_of).unwrap().amount();

    // With 0% fixed rate: (1 + 0)^τ - 1 = 0, so PV(fixed) should be ~0
    assert!(
        pv_fixed.abs() < 1e-6,
        "Zero fixed rate should give zero fixed leg PV"
    );
}
