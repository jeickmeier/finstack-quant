//! Theta metric tests - Time decay.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use rust_decimal_macros::dec;
use time::macros::date;

fn build_curves(rate: f64, base_date: Date) -> MarketContext {
    let disc_curve = DiscountCurve::from_zero_rates(
        "USD_OIS",
        base_date,
        &[(1.0, rate), (5.0, rate), (10.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let fwd_curve = ForwardCurve::flat("USD_LIBOR_3M", base_date, rate, DayCount::Act360).unwrap();

    // No historical observations are due at the opening cut. Production
    // theta must project the January 1 fixing for the rolled valuation.
    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(
            finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
                "FIXING:USD_LIBOR_3M",
                vec![],
                Some(Currency::USD),
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
}

fn create_swap(
    as_of: Date,
    end: Date,
    fixed_rate: rust_decimal::Decimal,
    side: PayReceive,
) -> InterestRateSwap {
    InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "IRS_THETA_TEST".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side,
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
            reset_lag_days: 0,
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

// Independent 48-digit Decimal DCF of the twenty unadjusted ACT/360
// quarters, with weekend Modified Following payments. The flat continuous
// projection quotes imply simple forwards, including the January 1 reset.
// USD tolerances cover summing and differencing the two legs.
#[test]
fn test_theta_with_equal_fixed_and_continuous_projection_rates() {
    let as_of = date!(2024 - 01 - 01);
    let swap = create_swap(
        as_of,
        date!(2029 - 01 - 01),
        dec!(0.05),
        PayReceive::Receive,
    );
    let market = build_curves(0.05, as_of);
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("five percent fixed");
    assert!((result.value.amount() - (-1_418.606_258_040_982)).abs() < 1e-8);
    assert!((result.get_measures()["theta"] - (-0.197_042_330_128_536_63)).abs() < 1e-8);
}

#[test]
fn test_theta_direction_for_underwater_swap() {
    let as_of = date!(2024 - 01 - 01);
    let swap = create_swap(
        as_of,
        date!(2029 - 01 - 01),
        dec!(0.03),
        PayReceive::Receive,
    );
    let market = build_curves(0.05, as_of);
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("three percent fixed");
    assert!((result.value.amount() - (-90_492.872_594_236_19)).abs() < 1e-8);
    assert!((result.get_measures()["theta"] - (-12.569_327_376_728_643)).abs() < 1e-8);
}

#[test]
fn test_theta_opposite_sides() {
    let as_of = date!(2024 - 01 - 01);
    let market = build_curves(0.06, as_of);
    for (side, expected) in [
        (PayReceive::Receive, -7.568_950_228_358_57),
        (PayReceive::Pay, 7.568_950_228_358_57),
    ] {
        let swap = create_swap(as_of, date!(2029 - 01 - 01), dec!(0.05), side);
        let result = swap
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("six percent projection");
        assert!((result.get_measures()["theta"] - expected).abs() < 1e-8);
    }
}
