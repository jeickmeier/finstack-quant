//! SOFR fixing-calendar regression tests against New York Fed closure notices.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightRateConstraints,
    RollRule, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;

fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: "USD-SOFR".into(),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::default(),
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

#[test]
fn sofr_calendar_carries_thursday_fixing_across_repo_market_holidays() {
    for (start, end) in [
        (date!(2025 - 04 - 17), date!(2025 - 04 - 21)),
        (date!(2026 - 04 - 02), date!(2026 - 04 - 06)),
        (date!(2026 - 07 - 02), date!(2026 - 07 - 06)),
    ] {
        let spec = sofr_rate(dec!(0));
        let calendar = calendar_by_id_strict("sofr").unwrap();
        let schedule = OvernightObservationSchedule::compile(
            start,
            end,
            spec.compounding.expect("daily compounding"),
            calendar,
        )
        .unwrap();
        assert_eq!(schedule.observations().len(), 1);
        assert_eq!(schedule.observations()[0].observation_date, start);
        assert_eq!(schedule.observations()[0].weight_days, 4);
        let replay = schedule
            .accumulator(360.0, OvernightRateConstraints::default())
            .and_then(|mut acc| {
                schedule.advance(&mut acc, end, |slice| {
                    assert_eq!(slice.observation_date, start);
                    Ok(0.05)
                })
            })
            .unwrap();
        assert!((replay.projected_rate - 0.05).abs() < 1e-12);

        let coupon = historical_sofr_coupon(start, end);
        // Four ACT/360 days at the Thursday 5% fixing on USD 1m.
        // The 1e-8 dollar budget covers floating point compounding.
        assert!((coupon - 555.5555555555555).abs() < 1e-8);
    }
}

fn historical_sofr_coupon(start: Date, end: Date) -> f64 {
    // Only the Thursday fixing exists. The base date after the entire coupon
    // ensures every required observation must resolve from supplied history.
    let forward = ForwardCurve::flat("USD-SOFR", end, 0.07, DayCount::Act360).unwrap();
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(start, 0.05)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();
    let market = MarketContext::new()
        .insert(forward)
        .expect("insert market curve")
        .insert_series(fixings)
        .with_published_fixings(end, vec!["USD-SOFR".into()])
        .expect("Monday SOFR release");
    let spec = FloatingCouponSpec {
        rate_spec: sofr_rate(dec!(0)),
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortFront,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
    };
    let mut builder = CashFlowSchedule::builder();
    builder
        .principal(Money::new(1_000_000.0, Currency::USD).unwrap(), start, end)
        .floating_cf(spec)
        .build(Some(&market), Some(end))
        .expect("SOFR coupon requires no nonexistent Friday fixing")
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Floating)
        .expect("one floating coupon")
        .get_amount()
        .amount()
}
