//! Compounded OIS pricing with historical fixings, lookback and fixing calendars.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCountContext;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec, add_payment_delay};
use finstack_quant_valuations_test_support::date::date;

#[test]
fn compounded_ois_seasoned_uses_fixings_and_projection() {
    use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

    // Use August 2024 dates: no NYSE holidays between Aug 1 and Aug 30, so
    // weekday stepping (used by the hand-computed expected value) and NYSE
    // business-day stepping (used by the pricer after M-10 calendar defaulting)
    // produce identical daily schedules and the two valuations agree.
    let as_of = date(2024, 8, 14);
    let start = date(2024, 8, 1);
    let end = date(2024, 8, 30);

    let disc_id = CurveId::new("USD-OIS");
    let fwd_id = CurveId::new("USD-OIS-FWD");
    let disc_rate: f64 = 0.02;
    let df_1y = (-disc_rate).exp();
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
        .insert(disc.clone())
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings);

    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-SEASONED"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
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
        .float_leg(FloatLegSpec {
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

    let pv = swap.value(&ctx, as_of).expect("seasoned OIS PV");

    let mut acc = 1.0;
    let mut day = start;
    while day < end {
        let next = day.add_weekdays(1).expect("valid date shift");
        let step_end = if next > end { end } else { next };
        let dcf = DayCount::Act360
            .year_fraction(day, step_end, DayCountContext::default())
            .expect("dcf");
        if day < as_of {
            acc *= 1.0 + fixing_rate * dcf;
        } else {
            // ForwardCurve::flat models continuous growth exp(fwd_rate * dcf).
            acc *= (fwd_rate * dcf).exp();
        }
        day = step_end;
    }

    let payment_date = add_payment_delay(end, 0, None).expect("payment delay");
    let df = disc.df_between_dates(as_of, payment_date).expect("df");
    let expected = 1_000_000.0 * (acc - 1.0) * df;

    let diff = (pv.amount() - expected).abs();
    // Allow small tolerance for day count/business day handling differences
    assert!(
        diff < 0.01,
        "Seasoned OIS PV should match fixing/projection compounding, diff={}",
        diff
    );
}

#[test]
fn compounded_ois_with_lookback_uses_discount_only_projection_when_forward_missing() {
    // Single-curve OIS setups often only load the discount curve. We still want
    // lookback/shift to take effect (i.e., not be silently ignored).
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

    let swap_no_lookback = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-NO-LOOKBACK"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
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
        .float_leg(FloatLegSpec {
            discount_curve_id: disc_id.clone(),
            index_id: disc_id.as_str().into(),
            forward_curve_id: disc_id, // single-curve: same id as discount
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
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }, // lookback=0
            fixing_calendar_id: None,
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .expect("swap");

    let mut swap_lookback = swap_no_lookback.clone();
    swap_lookback.id = InstrumentId::new("OIS-LOOKBACK-2D");
    // Cleared-OIS presets (sofr/sonia/...) are plain in-arrears with no
    // lookback; use an explicit FRN-style 2-day lookback to exercise the
    // lookback path without a forward curve.
    swap_lookback.float_leg.compounding =
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 };

    // Both should price without a forward curve present.
    let pv0 = swap_no_lookback.value(&ctx, as_of).expect("pv no lookback");
    let pv2 = swap_lookback.value(&ctx, as_of).expect("pv lookback");

    // The lookback should have a non-zero effect under a non-flat curve.
    assert!(
        (pv0.amount() - pv2.amount()).abs() > 1e-8,
        "Expected PV to differ with lookback; pv0={}, pv2={}",
        pv0.amount(),
        pv2.amount()
    );
}

/// Tests that compounded OIS pricing fails when fixing_calendar_id is specified but not
/// found in the calendar_by_id.
///
/// This validates the fix for the silent fallback to weekday stepping issue identified
/// in the quant code review. For RFR compounding (SOFR, ESTR), incorrect calendar
/// handling produces material accrual errors.
#[test]
fn compounded_ois_fails_when_calendar_missing() {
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

    // Create swap with an explicitly specified but non-existent fixing calendar
    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("OIS-MISSING-CAL"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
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
        .float_leg(FloatLegSpec {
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
            // This calendar ID does not exist in the registry
            fixing_calendar_id: Some("NONEXISTENT-CALENDAR-XYZ".into()),
            payment_lag_days: 0,
            end_of_month: false,
        })
        .build()
        .expect("swap");

    // Pricing should fail with a validation error about the missing calendar
    let result = swap.value(&ctx, as_of);
    assert!(
        result.is_err(),
        "Expected pricing to fail when fixing_calendar_id is specified but not found"
    );

    let err = result.expect_err("Expected pricing to fail");
    let err_msg = err.to_string();
    assert!(
        err_msg.contains("NONEXISTENT-CALENDAR-XYZ") || err_msg.contains("calendar"),
        "Error message should mention the missing calendar ID, got: {}",
        err_msg
    );
}
