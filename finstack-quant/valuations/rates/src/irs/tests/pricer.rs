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
    for side in [PayReceive::Pay, PayReceive::Receive] {
        swap.side = side;
        let expected = discount_irs_schedule(&swap, &market, as_of).unwrap();
        FIXED_BUILDS.set(0);
        FLOAT_BUILDS.set(0);
        let result = swap
            .price_with_metrics(&market, as_of, &metrics, Default::default())
            .unwrap();
        assert_eq!((FIXED_BUILDS.get(), FLOAT_BUILDS.get()), (1, 1));
        let fixed = result.measures[&MetricId::PvFixed];
        let floating = result.measures[&MetricId::PvFloat];
        let annuity = result.measures[&MetricId::Annuity];
        assert!(fixed > 0.0 && floating > 0.0 && annuity > 0.0);
        assert!((result.value.amount() - expected).abs() < 1e-7);
        assert!((fixed - swap.notional.amount() * 0.04 * annuity).abs() < 1e-7);
        assert_eq!(
            result.measures[&MetricId::ParRate],
            floating / (swap.notional.amount() * annuity)
        );
    }
}

fn discount_irs_schedule(swap: &InterestRateSwap, ctx: &MarketContext, as_of: Date) -> Result<f64> {
    let disc = ctx.get_discount(swap.fixed_leg.discount_curve_id.as_ref())?;
    let schedule = full_signed_schedule_with_curves_as_of(swap, Some(ctx), None)?;
    schedule.get_flows().iter().try_fold(0.0, |acc, flow| {
        let payment_date = flow.get_date();
        let df = disc.df_between_dates(as_of, payment_date)?;
        Ok(acc + flow.get_amount().amount() * df)
    })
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
    let expected = pv_float - pv_fixed;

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

    let expected = compute_pv_raw(&swap, &ctx, as_of).expect("leg-pricer pv");
    let actual = discount_irs_schedule(&swap, &ctx, as_of).expect("schedule pv");
    let diff = (actual - expected).abs();
    assert!(
        diff < 1e-8,
        "canonical IRS schedule should support single-curve compounded OIS, diff={diff}"
    );
    let mut lagged = swap;
    lagged.fixed_leg.payment_lag_days = 3;
    lagged.float_leg.payment_lag_days = 3;
    let lagged_pv = compute_pv_raw(&lagged, &ctx, as_of).expect("lagged leg-pricer pv");
    let schedule_pv = discount_irs_schedule(&lagged, &ctx, as_of).expect("lagged schedule pv");
    assert!(
        (lagged_pv - schedule_pv).abs() < 1e-8,
        "payment lag must be applied once and fixed coupons must retain contractual accrual"
    );
}

#[test]
fn compounded_ois_schedule_matches_seasoned_fixings_and_projection() {
    use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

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

    let expected = compute_pv_raw(&swap, &ctx, as_of).expect("leg-pricer pv");
    let actual = discount_irs_schedule(&swap, &ctx, as_of).expect("schedule pv");
    let diff = (actual - expected).abs();
    assert!(
        diff < 1e-8,
        "canonical IRS schedule should preserve seasoned compounded OIS economics, diff={diff}"
    );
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
        .insert(disc.clone())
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

    // Calculate analytical identity: N × (DF(start) - DF(end))
    // Note: This is the PV of receiving the floating leg payments
    let df_start = disc.df_between_dates(as_of, start).expect("df_start");
    let df_end = disc.df_between_dates(as_of, end).expect("df_end");
    let expected_pv = swap.notional.amount() * (df_start - df_end);

    // The identity should hold to high precision (< 1 currency unit on 10MM)
    let error = (pv_float - expected_pv).abs();
    assert!(
        error < 1.0,
        "OIS floating leg identity violated!\n\
         Computed PV:  {:.6}\n\
         Expected PV:  {:.6}\n\
         Error:        {:.6}\n\
         DF(start):    {:.6}\n\
         DF(end):      {:.6}",
        pv_float,
        expected_pv,
        error,
        df_start,
        df_end
    );

    // Additional check: error should be < 0.01% of notional
    let relative_error = error / swap.notional.amount();
    assert!(
        relative_error < 1e-6,
        "OIS identity relative error too large: {:.2e}",
        relative_error
    );
}
