//! Par rate metric tests.
//!
//! Tests par swap rate calculation: the fixed rate that makes NPV = 0.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use rust_decimal_macros::dec;
use time::macros::date;

fn build_flat_curves(rate: f64, base_date: Date) -> MarketContext {
    let disc_curve = DiscountCurve::flat("USD_OIS", base_date, rate, DayCount::Act360).unwrap();

    let fwd_curve = ForwardCurve::flat("USD_LIBOR_3M", base_date, rate, DayCount::Act360).unwrap();

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
}

fn create_standard_swap(
    as_of: Date,
    end: Date,
    fixed_rate: rust_decimal::Decimal,
) -> InterestRateSwap {
    InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "IRS_PAR_TEST".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Receive,
        fixed_leg: finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: fixed_rate,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        float_leg: finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

#[test]
fn leg_metrics_use_the_released_fixing_through_the_final_payment_lag() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let reset = date!(2025 - 01 - 02);
    let end = date!(2025 - 04 - 02);
    let payment = date!(2025 - 04 - 04);
    let mut swap = create_standard_swap(reset, end, dec!(0.04));
    swap.fixed_leg.payment_lag_days = 2;
    swap.float_leg.payment_lag_days = 2;
    let observations = ScalarTimeSeries::new(
        "FIXING:USD_LIBOR_3M",
        vec![(reset, 0.065)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let curves = build_flat_curves(0.05, reset);
    let error = swap
        .value(&curves, date!(2025 - 01 - 03))
        .expect_err("a swap past its reset needs the fixing")
        .to_string();
    assert!(error.contains("FIXING:USD_LIBOR_3M"), "{error}");
    let before = curves.insert_series(observations);
    let after = before
        .clone()
        .with_published_fixings(reset, vec!["USD_LIBOR_3M".into()])
        .unwrap();
    let metrics = [
        MetricId::ParRate,
        MetricId::Annuity,
        MetricId::PvFixed,
        MetricId::PvFloat,
    ];
    let projected = swap
        .price_with_metrics(&before, reset, &metrics, Default::default())
        .unwrap();
    // 90 ACT/360 days of 5% continuous projection, annualized.
    let projected_rate = 0.050_313_806_162_537_51;
    assert!((projected.get_measures()[&MetricId::ParRate] - projected_rate).abs() < 1e-12);
    // Offline ACT/360 annuities and USD leg values, discounted 92 days
    // from reset and one day from the last unsettled valuation.
    for (as_of, annuity, fixed, floating, pv) in [
        (
            reset,
            0.24682587785613633,
            9873.035114245453,
            16043.682060648862,
            -6170.646946403408,
        ),
        (
            date!(2025 - 04 - 03),
            0.24996528018893158,
            9998.611207557264,
            16247.743212280553,
            -6249.132004723289,
        ),
    ] {
        let result = swap
            .price_with_metrics(&after, as_of, &metrics, Default::default())
            .unwrap();
        assert!((result.get_measures()[&MetricId::Annuity] - annuity).abs() < 1e-12);
        assert!((result.get_measures()[&MetricId::ParRate] - 0.065).abs() < 1e-12);
        assert!((result.get_measures()[&MetricId::PvFixed] - fixed).abs() < 1e-7);
        assert!((result.get_measures()[&MetricId::PvFloat] - floating).abs() < 1e-7);
        assert!((result.value.amount() - pv).abs() < 1e-7);
    }
    let settled = swap
        .price_with_metrics(&after, payment, &metrics[1..], Default::default())
        .unwrap();
    assert_eq!(settled.value.amount(), 0.0);
    for id in &metrics[1..] {
        assert_eq!(settled.get_measures()[id], 0.0);
    }
}

#[test]
fn par_rate_uses_the_floating_leg_in_either_request_order() {
    let as_of = date!(2024 - 01 - 01);
    let swap = create_standard_swap(as_of, date!(2029 - 01 - 01), dec!(0));
    let market = build_flat_curves(0.05, as_of);
    for menu in [
        [MetricId::ParRate, MetricId::PvFloat, MetricId::Annuity],
        [MetricId::PvFloat, MetricId::Annuity, MetricId::ParRate],
    ] {
        let result = swap
            .price_with_metrics(&market, as_of, &menu, Default::default())
            .expect("zero fixed coupon has a positive unit annuity");
        // Offline quarterly ACT/360 discount sums with 5% continuous
        // projection and discount. No replacement calculator in the registry.
        assert!((result.get_measures()[&MetricId::Annuity] - 4.453_713_316_809_76).abs() < 1e-12);
        assert!((result.get_measures()[&MetricId::PvFloat] - 224_104.272_098_529_04).abs() < 1e-7);
        assert!(
            (result.get_measures()[&MetricId::ParRate] - 0.050_318_522_131_338_53).abs() < 1e-12
        );
    }
}

#[test]
fn test_par_rate_makes_npv_zero() {
    // Swap at par rate should have NPV ≈ 0
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let swap = create_standard_swap(as_of, end, dec!(0.05));
    let market = build_flat_curves(0.05, as_of);

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let par_rate = *result.get_measures().get("par_rate").unwrap();

    // Allow 10 bp for the conversion from continuous to quarterly rates.
    assert!(
        (par_rate - 0.05).abs() < 0.001,
        "Unexpected par rate on a flat 5% continuous curve: {par_rate}"
    );

    // Create swap at par rate
    let swap_at_par = create_standard_swap(
        as_of,
        end,
        rust_decimal::Decimal::from_f64_retain(par_rate).expect("finite par rate"),
    );
    let npv = swap_at_par.value(&market, as_of).unwrap();

    assert!(
        npv.amount().abs() < 2000.0,
        "Swap at par rate should have NPV ≈ 0, got {}",
        npv.amount()
    );
}

#[test]
fn test_par_rate_independent_of_fixed_rate() {
    // Par rate shouldn't depend on the swap's fixed rate
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_flat_curves(0.05, as_of);

    let swap_3pct = create_standard_swap(as_of, end, dec!(0.03));
    let swap_7pct = create_standard_swap(as_of, end, dec!(0.07));

    let par_rate_3pct = *swap_3pct
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    let par_rate_7pct = *swap_7pct
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    assert!(
        (par_rate_3pct - par_rate_7pct).abs() < 0.001,
        "Par rate should be independent of swap fixed rate: {par_rate_3pct} vs {par_rate_7pct}"
    );
}

#[test]
fn test_par_rate_independent_of_side() {
    // Par rate shouldn't depend on receive vs pay
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_flat_curves(0.05, as_of);

    let mut swap_receive = create_standard_swap(as_of, end, dec!(0.05));
    swap_receive.side = PayReceive::Receive;

    let mut swap_pay = create_standard_swap(as_of, end, dec!(0.05));
    swap_pay.side = PayReceive::Pay;

    let par_rate_receive = *swap_receive
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    let par_rate_pay = *swap_pay
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    assert!(
        (par_rate_receive - par_rate_pay).abs() < 0.001,
        "Par rate should be independent of side"
    );
}

#[test]
fn test_par_rate_increases_with_forward_curve() {
    // Higher forward rates → higher par rate
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let swap = create_standard_swap(as_of, end, dec!(0.05));

    let market_3pct = build_flat_curves(0.03, as_of);
    let market_7pct = build_flat_curves(0.07, as_of);

    let par_rate_3pct = *swap
        .price_with_metrics(
            &market_3pct,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    let par_rate_7pct = *swap
        .price_with_metrics(
            &market_7pct,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    assert!(
        par_rate_7pct > par_rate_3pct,
        "Higher forward curve should give higher par rate: 7%={}, 3%={}",
        par_rate_7pct,
        par_rate_3pct
    );
}

#[test]
fn test_par_rate_with_spread() {
    // Spread on float leg affects par rate
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_flat_curves(0.05, as_of);

    let swap_no_spread = create_standard_swap(as_of, end, dec!(0.05));

    let mut swap_with_spread = create_standard_swap(as_of, end, dec!(0.05));
    swap_with_spread.float_leg.spread_bp = dec!(50.0);

    let par_rate_no_spread = *swap_no_spread
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    let par_rate_with_spread = *swap_with_spread
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    assert!(
        par_rate_with_spread > par_rate_no_spread,
        "Spread should increase par rate: with={par_rate_with_spread}, without={par_rate_no_spread}"
    );
}

#[test]
fn test_par_rate_short_vs_long() {
    // Par rate should be similar across maturities in flat curve
    let as_of = date!(2024 - 01 - 01);
    let market = build_flat_curves(0.05, as_of);

    let swap_2y = create_standard_swap(as_of, date!(2026 - 01 - 01), dec!(0.05));
    let swap_10y = create_standard_swap(as_of, date!(2034 - 01 - 01), dec!(0.05));

    let par_rate_2y = *swap_2y
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    let par_rate_10y = *swap_10y
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("par_rate")
        .unwrap();

    // In flat curve, par rates should be similar
    assert!(
        (par_rate_2y - par_rate_10y).abs() < 0.01,
        "Par rates should be similar in flat curve: 2Y={}, 10Y={}",
        par_rate_2y,
        par_rate_10y
    );
}

#[test]
fn mismatched_leg_maturities_par_rate_zeroes_actual_swap_value() {
    let as_of = date!(2024 - 01 - 01);
    let mut swap = create_standard_swap(as_of, date!(2029 - 01 - 01), dec!(0.05));
    swap.float_leg.end = date!(2025 - 01 - 01);
    let market = build_flat_curves(0.05, as_of);
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParRate, MetricId::PvFloat, MetricId::Annuity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("par rate");
    let rate = result.get_measures()["par_rate"];
    // One year of quarterly ACT/360 growth against five fixed years.
    let expected = 0.011_128_452_364_240_923;
    assert!((rate - expected).abs() < 1e-12);
    assert!(rate < 0.015);
    swap.fixed_leg.rate = rust_decimal::Decimal::try_from(rate).expect("rate");
    assert!(
        swap.value(&market, as_of)
            .expect("par value")
            .amount()
            .abs()
            < 1e-7
    );
}
