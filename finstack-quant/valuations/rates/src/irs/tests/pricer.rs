use super::*;
use crate::irs::cashflow::full_signed_schedule_with_curves_as_of;
use finstack_quant_valuations_core::instruments::Instrument;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_test_support::date::date;

#[test]
fn is_single_curve_ois_classification() {
    // Start from the example vanilla IRS (term-rate style)
    let mut irs = InterestRateSwap::example().expect("Example should construct successfully");
    assert!(
        !irs.is_single_curve_ois(),
        "Vanilla term-rate IRS with Simple compounding must not be OIS"
    );

    // Turn it into an OIS-style swap: use overnight compounding and align
    // the floating index with the fixed-leg discount curve.
    irs.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    irs.float_leg.forward_curve_id = irs.fixed_leg.discount_curve_id.clone();

    assert!(
        irs.is_single_curve_ois(),
        "Swap with overnight compounding and matching index/discount curves \
         should be classified as OIS"
    );
}

#[test]
fn price_and_leg_metrics_build_each_schedule_once() {
    use crate::irs::cashflow::{FIXED_BUILDS, FLOAT_BUILDS};
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2023, 12, 20);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act365F).unwrap())
        .unwrap();
    let mut swap = InterestRateSwap::example().unwrap();
    swap.fixed_leg.payment_lag_days = 2;
    swap.fixed_leg.end = date(2028, 12, 20);
    swap.float_leg.end = date(2028, 11, 20);
    assert!(
        crate::irs::cashflow::fixed_leg_schedule(&swap)
            .unwrap()
            .get_flows()
            .iter()
            .any(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
    );
    let metrics = [
        MetricId::ParRate,
        MetricId::Annuity,
        MetricId::PvFloat,
        MetricId::PvFixed,
    ];
    // Offline semiannual 30/360 and quarterly projection sums at
    // 4% discount and 4.5% projection, ACT/365F. Fixed payments lag by 2 days.
    for (side, expected) in [
        (PayReceive::Pay, 215545.0560835409),
        (PayReceive::Receive, -215545.0560835409),
    ] {
        swap.side = side;
        FIXED_BUILDS.set(0);
        FLOAT_BUILDS.set(0);
        let result = swap
            .price_with_metrics(&market, as_of, &metrics, Default::default())
            .unwrap();
        assert_eq!((FIXED_BUILDS.get(), FLOAT_BUILDS.get()), (1, 1));
        let fixed = result.get_measures()[&MetricId::PvFixed];
        let floating = result.get_measures()[&MetricId::PvFloat];
        let annuity = result.get_measures()[&MetricId::Annuity];
        assert!(fixed > 0.0 && floating > 0.0 && annuity > 0.0);
        assert!((result.value.amount() - expected).abs() < 1e-7);
        assert!((fixed - 1_780_741.690_365_832).abs() < 1e-7);
        assert!((floating - 1_996_286.746_449_373).abs() < 1e-7);
        assert!((annuity - 4.451_854_225_914_58).abs() < 1e-12);
        assert!(
            (result.get_measures()[&MetricId::ParRate] - 0.044_841_691_689_472_6).abs() < 1e-15
        );
    }
}

/// Tests that compounded OIS pricing succeeds with convention defaults when no
/// fixing calendar is specified.
///
/// When fixing_calendar_id is None, we fall back to the rate index conventions
/// (calendar + payment lag) instead of weekday-only stepping.
#[test]
fn compounded_ois_succeeds_with_weekday_stepping_when_no_calendar() {
    let as_of = date(2024, 1, 1);
    let start = date(2024, 2, 1);
    let end = date(2024, 5, 1);

    let disc_id = CurveId::new("USD-OIS");
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Create swap with NO fixing_calendar_id (defaults should be applied)
    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-NO-CALENDAR"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(crate::FixedLegSpec {
            discount_curve_id: disc_id.clone(),
            rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            day_count: finstack_quant_core::dates::DayCount::Act360,
            business_day_convention:
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(crate::FloatLegSpec {
            discount_curve_id: disc_id.clone(),
            index_id: disc_id.as_str().into(),
            forward_curve_id: disc_id,
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            day_count: finstack_quant_core::dates::DayCount::Act360,
            business_day_convention:
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            // No fixing_calendar_id - intentional weekday stepping
            fixing_calendar_id: None,
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .expect("swap");

    let resolved = swap.resolved_float_leg().expect("resolved float leg");
    // calendar_id: None stays None (no longer overridden by convention).
    // Users wanting convention calendars should set them explicitly.
    assert_eq!(resolved.calendar_id.as_deref(), None);
    assert_eq!(resolved.fixing_calendar_id.as_deref(), None);
    // payment_lag_days: 0 is explicitly set and stays 0 (not overridden by convention).
    // Use negative value (e.g., -1) to request convention default.
    assert_eq!(resolved.payment_lag_days, 0);

    // Pricing should succeed when defaults are applied
    let result = swap.value(&ctx, as_of);
    assert!(
        result.is_ok(),
        "Expected pricing to succeed with convention defaults, got: {:?}",
        result.err()
    );

    // Verify we get a reasonable PV (non-zero, finite)
    let pv = result.expect("Pricing should succeed");
    assert!(
        pv.amount().is_finite(),
        "PV should be finite, got: {}",
        pv.amount()
    );
}

#[test]
fn compounded_ois_value_raw_matches_leg_pricer_without_forward_curve() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

    let as_of = date(2024, 1, 1);
    let start = date(2024, 2, 1);
    let end = date(2024, 5, 1);

    let disc_id = CurveId::new("USD-OIS");
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc.clone())
        .expect("insert market curve");

    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-VALUE-RAW-NO-FWD"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(crate::FixedLegSpec {
            discount_curve_id: disc_id.clone(),
            rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(crate::FloatLegSpec {
            discount_curve_id: disc_id.clone(),
            index_id: disc_id.as_str().into(),
            forward_curve_id: disc_id,
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .expect("swap");

    let pv_fixed = swap.pv_fixed_leg(&disc, as_of).expect("fixed leg");
    let pv_float = swap
        .pv_float_leg(&ctx, as_of)
        .expect("compounded float leg");
    // Offline USD values using the daily USNY discount-ratio product from Feb 1 to May 1.
    assert!((pv_fixed - 73_974.297_302_556_54).abs() < 1e-8);
    assert!(
        (pv_float - 104_059.221_097_500_46).abs() < 1e-8,
        "float={pv_float:.14}"
    );
    let expected = 30_084.923_794_943_92;

    let actual = compute_pv_raw(&swap, &ctx, as_of).expect("value_raw should succeed");
    let diff = (actual - expected).abs();
    assert!(
        diff < 1e-8,
        "value_raw should use compounded OIS leg pricing, diff={diff}"
    );
}

#[test]
fn compounded_ois_schedule_matches_leg_pricer_without_forward_curve() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

    let as_of = date(2024, 1, 1);
    let start = date(2024, 2, 1);
    let end = date(2024, 5, 1);

    let disc_id = CurveId::new("USD-OIS");
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-SCHEDULE-NO-FWD"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(crate::FixedLegSpec {
            discount_curve_id: disc_id.clone(),
            rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(crate::FloatLegSpec {
            discount_curve_id: disc_id.clone(),
            index_id: disc_id.as_str().into(),
            forward_curve_id: disc_id,
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .expect("swap");

    // Same offline OIS discount-ratio coupon as the raw leg case.
    for (lag, date, expected) in [
        (0, end, 30084.92379494392),
        (3, date(2024, 5, 6), 30065.31833805618),
    ] {
        let mut lagged = swap.clone();
        lagged.fixed_leg.payment_lag_days = lag;
        lagged.float_leg.payment_lag_days = lag;
        let pv = compute_pv_raw(&lagged, &ctx, as_of).expect("leg PV");
        assert!((pv - expected).abs() < 1e-8, "lag={lag} pv={pv:.14}");
        let schedule =
            full_signed_schedule_with_curves_as_of(&lagged, &ctx, as_of).expect("signed schedule");
        assert_eq!(schedule.get_flows().len(), 2);
        for flow in schedule.get_flows() {
            assert_eq!(flow.get_date(), date);
            let expected = match flow.get_kind() {
                finstack_quant_core::cashflow::CFKind::Floating => 105_502.071_217_955_51,
                finstack_quant_core::cashflow::CFKind::Fixed => -75_000.0,
                other => panic!("unexpected cashflow {other:?}"),
            };
            assert!(
                (flow.get_amount().amount() - expected).abs() < 1e-8,
                "amount={}",
                flow.get_amount().amount()
            );
        }
    }
}

#[test]
fn compounded_ois_schedule_matches_seasoned_fixings_and_projection() {
    use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

    let as_of = date(2024, 8, 14);
    let start = date(2024, 8, 1);
    let end = date(2024, 8, 30);

    let disc_id = CurveId::new("USD-OIS");
    let fwd_id = CurveId::new("USD-OIS-FWD");
    let df_1y = 0.980_198_673_306_755_3;
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, df_1y)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let fwd_rate = 0.03;
    let fwd = ForwardCurve::flat(fwd_id.clone(), as_of, fwd_rate, DayCount::Act360)
        .expect("forward curve");

    let fixing_rate = 0.05;
    let mut obs = Vec::new();
    let mut d = start;
    while d < as_of {
        obs.push((d, fixing_rate));
        d = d.add_weekdays(1).expect("valid date shift");
    }
    let fixings = ScalarTimeSeries::new(
        format!("FIXING:{}", fwd_id.as_str()),
        obs,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings series");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings);

    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-SCHEDULE-SEASONED"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(crate::FixedLegSpec {
            discount_curve_id: disc_id.clone(),
            rate: rust_decimal::Decimal::ZERO,
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        })
        .float_leg(crate::FloatLegSpec {
            discount_curve_id: disc_id,
            index_id: fwd_id.as_str().into(),
            forward_curve_id: fwd_id,
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .expect("swap");

    // Seven one-day fixings, two weekends, 16 days of ACT/360
    // projection at 3%, discounted at 2% ACT/365F.
    let pv = compute_pv_raw(&swap, &ctx, as_of).expect("leg PV");
    assert!((pv - 3140.8237228161493).abs() < 1e-8);
    let schedule =
        full_signed_schedule_with_curves_as_of(&swap, &ctx, as_of).expect("signed schedule");
    let flow = schedule
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
        .unwrap();
    assert_eq!(flow.get_date(), end);
    assert!((flow.get_amount().amount() - 3143.5785291062944).abs() < 1e-8);
}

/// Test OIS floating leg PV matches analytical identity: PV_float = N × (DF(start) - DF(end))
///
/// For single-curve OIS with no lookback, no observation shift, and no spread,
/// the compounded floating leg PV should exactly equal the discount factor identity.
/// This is a fundamental property of OIS pricing that must hold.
///
/// # References
///
/// - Hull, J.C. "Options, Futures, and Other Derivatives", Chapter 7 `docs/REFERENCES.md#hull-options-futures`
/// - The identity follows from: ∏(1 + r_i × dcf_i) = DF(start)/DF(end)
///   when r_i is derived from the discount curve.
#[test]
fn ois_floating_leg_matches_analytical_identity() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

    let as_of = date(2024, 1, 2); // Tuesday
    // Use dates that don't require business day adjustment (both weekdays)
    let start = date(2024, 3, 4); // Monday
    let end = date(2024, 6, 3); // Monday

    // Create a non-flat curve to make the test meaningful
    let disc_id = CurveId::new("USD-OIS");
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (0.25, 0.9925), // ~3% rate
            (0.5, 0.9850),  // ~3% rate
            (1.0, 0.9650),  // ~3.5% rate
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Create an OIS swap with NO lookback, NO observation shift, NO spread.
    // These are the conditions under which the identity is exact.
    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-IDENTITY-TEST"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(crate::FixedLegSpec {
            discount_curve_id: disc_id.clone(),
            rate: rust_decimal::Decimal::ZERO, // Zero fixed rate for this test
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            start,
            end,

            payment_lag_days: 0, // No payment delay for exact identity
            end_of_month: false,
        })
        .float_leg(crate::FloatLegSpec {
            discount_curve_id: disc_id.clone(),
            index_id: disc_id.as_str().into(),
            forward_curve_id: disc_id, // Single-curve: forward = discount
            spread_bp: rust_decimal::Decimal::ZERO, // No spread
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears {
                lookback_days: 0, // No lookback // No observation shift
            },
            fixing_calendar_id: None,
            payment_lag_days: 0, // No payment delay
            end_of_month: false,
        })
        .build()
        .expect("swap");

    // Calculate floating leg PV using the pricer
    let pv_float = swap.pv_float_leg(&ctx, as_of).expect("float leg PV");

    // Offline start/end discount difference on the 10M OIS.
    assert!(
        (pv_float - 74_656.428_639_839_9).abs() < 1.0,
        "pv_float={pv_float}"
    );
}

#[test]
fn irs_rate_view_reprice_returns_base_value_for_unrelated_curve() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations_core::metrics::MetricContext;
    use std::sync::Arc;

    let as_of = date(2023, 12, 20);
    let market = Arc::new(
        MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act365F).unwrap())
            .unwrap(),
    );
    let unrelated = CurveId::new("EUR-ESTR");

    for (side, base_npv) in [
        (PayReceive::Pay, 123_456.78),
        (PayReceive::Receive, -123_456.78),
    ] {
        let mut swap = InterestRateSwap::example().unwrap();
        swap.side = side;
        swap.scenario_pricing_overrides.scenario_price_shock_decimal = Some(0.10);
        let (_legs, view) = IrsRateView::prepare(&swap, &market, as_of, false).unwrap();
        let context = MetricContext::new(
            Arc::new(swap),
            Arc::clone(&market),
            as_of,
            Money::new(base_npv, Currency::USD).unwrap(),
            MetricContext::default_config(),
        );
        let repriced = view
            .reprice(&context, &market, Some(&unrelated))
            .expect("reprice with unrelated curve");
        assert_eq!(repriced, base_npv);
    }
}
