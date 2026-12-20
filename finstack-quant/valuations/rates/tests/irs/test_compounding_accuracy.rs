//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::calendar_by_id_strict;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use time::Month;

#[test]
fn test_compounding_lookback_sensitivity() {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cal = calendar_by_id_strict("USNY").expect("USNY calendar");
    // Use a spot-starting swap (T+2) so SOFR lookback does not require historical fixings
    // at valuation date `base`.
    let start = base.add_business_days(2, cal).unwrap();

    // Flat 5% discount curve
    let disc = DiscountCurve::builder("DISC")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.951229)]) // exp(-0.05 * 1)
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Increasing forward curve: starts at 5%, ends at 10%
    let fwd = ForwardCurve::builder("FWD")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.993381375224844),
            (0.25, 0.986035915092277),
            (0.375, 0.977980424496391),
            (0.5, 0.969233234476344),
            (0.625, 0.95981413273481),
            (0.75, 0.949744289089124),
            (0.875, 0.939046176248012),
            (1.0, 0.927743486328553),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    // If lookback pushes observations before `as_of`, provide minimal fixings so the test
    // remains focused on the lookback sensitivity (not fixing-data availability).
    let earliest_obs = start
        .add_business_days(-2, cal)
        .expect("two-day business lookback");
    let ctx = if earliest_obs < base {
        let mut obs: Vec<(Date, f64)> = Vec::new();
        let mut d = earliest_obs;
        while d < base {
            obs.push((d, 0.05));
            d = d.add_business_days(1, cal).unwrap();
        }
        ctx.insert_series(
            ScalarTimeSeries::new(
                "FIXING:FWD",
                obs,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
    } else {
        ctx
    };

    let mut irs = InterestRateSwap::builder()
        .id("TEST-COMP".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(12).expect("valid date shift"),
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(12).expect("valid date shift"),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            fixing_calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    // NPV with zero lookback
    let npv_no_lookback = irs.value(&ctx, base).unwrap().amount();

    // NPV with 2 days lookback
    // Since the curve is increasing, looking back 2 days should use LOWER rates,
    // so the floating leg PV should DECREASE, and NPV (Rec Fixed) should INCREASE.
    irs.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 };
    let npv_lookback = irs.value(&ctx, base).unwrap().amount();

    assert!(
        npv_lookback > npv_no_lookback,
        "Lookback in increasing rate env should increase RecFixed NPV (lower float PV)"
    );
}

#[test]
fn test_rate_cutoff_uses_business_day_lockout_over_weekend() {
    let base = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let start = Date::from_calendar_date(2025, Month::January, 6).unwrap();
    let end = Date::from_calendar_date(2025, Month::January, 13).unwrap();

    let disc = DiscountCurve::builder("DISC")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = ForwardCurve::builder("FWD")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.996101369470118),
            (0.25, 0.989431245931904),
            (0.375, 0.980045529228744),
            (0.5, 0.968022449831306),
            (0.625, 0.953461483136346),
            (0.75, 0.936481979195658),
            (0.875, 0.917221534272911),
            (1.0, 0.895834135296528),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let mut irs = InterestRateSwap::builder()
        .id("TEST-RATE-CUTOFF-BUSINESS-DAY".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end,
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::ZERO,
            fixing_calendar_id: Some("USNY".into()),
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    let no_cutoff = irs.value(&ctx, base).unwrap().amount();
    irs.float_leg.compounding = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 };
    let cutoff = irs.value(&ctx, base).unwrap().amount();

    assert!(
        cutoff < no_cutoff,
        "one-business-day lockout ending after a weekend should reuse the prior business-day rate: cutoff={cutoff}, no_cutoff={no_cutoff}"
    );
}

#[test]
fn test_payment_delay_sensitivity() {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let disc = DiscountCurve::builder("DISC")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Flat forward curve based at the swap start (2024-01-01): seasoned resets
    // strictly before the curve base now error under the default fallback.
    let fwd = ForwardCurve::flat(
        "FWD",
        Date::from_calendar_date(2024, Month::January, 1).unwrap(),
        0.05,
        DayCount::Act360,
    )
    .unwrap();

    // Provide fixings for seasoned swap - example() creates a swap starting 2024-01-01
    // but we're pricing on 2025-01-01, so past resets need fixings
    let fixings = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:FWD",
        (0..400)
            .map(|day| {
                (
                    Date::from_calendar_date(2023, Month::December, 1).unwrap()
                        + time::Duration::days(day),
                    0.05,
                )
            })
            .collect(),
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

    let mut irs = InterestRateSwap::example().unwrap();
    irs.fixed_leg.discount_curve_id = "DISC".into();
    irs.float_leg.discount_curve_id = "DISC".into();
    irs.float_leg.index_id = "FWD".into();
    irs.float_leg.forward_curve_id = "FWD".into();
    irs.float_leg.compounding = FloatingLegCompounding::Simple; // Standard swap

    // NPV with 0 payment delay
    irs.fixed_leg.payment_lag_days = 0;
    irs.float_leg.payment_lag_days = 0;
    let npv0 = irs.value(&ctx, base).unwrap().amount();

    // NPV with 2 days payment delay
    // Delaying payments in a positive rate environment should lower the PV of both legs.
    irs.fixed_leg.payment_lag_days = 2;
    irs.float_leg.payment_lag_days = 2;
    let npv2 = irs.value(&ctx, base).unwrap().amount();

    // Since it's a par-like swap, the net effect depends on leg durations.
    // But the absolute leg PVs must change.
    assert!(npv2 != npv0, "Payment delay must change swap NPV");
}

#[test]
fn test_seasoned_compounded_swap_requires_fixings() {
    let start = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let cal = calendar_by_id_strict("USNY").expect("USNY calendar");
    let as_of = start.add_business_days(5, cal).unwrap();

    let disc = DiscountCurve::builder("DISC")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::flat("FWD", as_of, 0.05, DayCount::Act360).unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let irs = InterestRateSwap::builder()
        .id("TEST-SEASONED-COMP".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(1).expect("valid date shift"),
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(1).expect("valid date shift"),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            fixing_calendar_id: Some("USNY".into()),
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    let err = irs
        .value(&ctx, as_of)
        .expect_err("seasoned compounded swap must require explicit fixings");
    let msg = format!("{err:?}");
    assert!(
        msg.contains("FIXING:FWD"),
        "error should explain expected fixings series id; got: {msg}"
    );
}

#[test]
fn test_seasoned_compounded_swap_with_fixings_prices() {
    let start = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let cal = calendar_by_id_strict("USNY").expect("USNY calendar");
    let as_of = start.add_business_days(5, cal).unwrap();

    let disc = DiscountCurve::builder("DISC")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::flat("FWD", as_of, 0.05, DayCount::Act360).unwrap();

    // Build minimal business-day fixings from start up to (but not including) as_of.
    let mut obs: Vec<(Date, f64)> = Vec::new();
    let mut d = start;
    while d < as_of {
        obs.push((d, 0.05));
        d = d.add_business_days(1, cal).unwrap();
    }
    let fixings = ScalarTimeSeries::new(
        "FIXING:FWD",
        obs,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings);

    let irs = InterestRateSwap::builder()
        .id("TEST-SEASONED-COMP-WITH-FIX".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(1).expect("valid date shift"),
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(1).expect("valid date shift"),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            fixing_calendar_id: Some("USNY".into()),
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    let pv = irs.value(&ctx, as_of).unwrap().amount();
    assert!(pv.is_finite(), "PV should be finite");
}

/// Test that compounded swap with spread in near-zero rate environment prices correctly.
///
/// Per ISDA 2021 Section 4.5, spread is applied as simple interest (not compounded),
/// so even with near-zero index rates, the spread contribution should be stable.
#[test]
fn test_compounded_swap_with_spread_near_zero_rates() {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cal = calendar_by_id_strict("USNY").expect("USNY calendar");
    let start = base.add_business_days(2, cal).unwrap();

    // Near-zero discount curve (0.1% rate)
    let disc = DiscountCurve::builder("DISC")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.999)])
        .interp(InterpStyle::LogLinear)
        // Allow for very flat curves
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Near-zero forward curve
    let fwd = ForwardCurve::flat("FWD", base, 0.001, DayCount::Act360).unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    // Create swap with significant spread (50bp) on near-zero rate
    let irs = InterestRateSwap::builder()
        .id("TEST-SPREAD-ZERO".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.005).expect("valid"), // 0.5% fixed
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(12).expect("valid date shift"),
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(12).expect("valid date shift"),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::try_from(50.0).expect("valid"), // 50bp spread
            fixing_calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    let pv = irs.value(&ctx, base);
    assert!(pv.is_ok(), "Near-zero rate swap should price: {:?}", pv);

    let pv_val = pv.unwrap().amount();
    assert!(pv_val.is_finite(), "PV should be finite");

    // Float leg has ~0.1% index + 0.5% spread = ~0.6% all-in rate
    // Fixed leg pays 0.5%
    // Pay NPV = Float - Fixed should be slightly positive
    // (receiving 0.6%, paying 0.5% on ~10MM for 1Y = ~10k profit)
    assert!(
        pv_val > 0.0,
        "Pay with higher float all-in rate should have positive NPV, got {}",
        pv_val
    );
}

/// Test that compounded swap with spread in negative rate environment prices correctly.
///
/// Negative rates are realistic in EUR/JPY/CHF markets. The spread contribution
/// should still be stable per ISDA 2021 convention.
#[test]
fn test_compounded_swap_with_spread_negative_rates() {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cal = calendar_by_id_strict("USNY").expect("USNY calendar");
    let start = base.add_business_days(2, cal).unwrap();

    // Negative rate discount curve (-0.5%)
    // DF > 1 for future dates when rates are negative
    let disc = DiscountCurve::builder("DISC")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 1.005)]) // exp(-(-0.005)*1) ≈ 1.005
        .interp(InterpStyle::LogLinear)
        // Negative rates cause DF > 1
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Negative forward curve
    let fwd = ForwardCurve::flat("FWD", base, -0.005, DayCount::Act360).unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    // Create swap with spread (100bp) on negative rate
    let irs = InterestRateSwap::builder()
        .id("TEST-SPREAD-NEG".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.005).expect("valid"), // 0.5% fixed
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(12).expect("valid date shift"),
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(12).expect("valid date shift"),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::try_from(100.0).expect("valid"), // 100bp spread
            fixing_calendar_id: None,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    let pv = irs.value(&ctx, base);
    assert!(
        pv.is_ok(),
        "Negative rate swap should price: {:?}",
        pv.err()
    );

    let pv_val = pv.unwrap().amount();
    assert!(pv_val.is_finite(), "PV should be finite");

    // Float leg has -0.5% index + 1% spread = 0.5% all-in rate
    // Fixed leg pays 0.5%
    // Pay NPV = Float - Fixed should be approximately zero
    assert!(
        pv_val.abs() < 1000.0, // Within ~1bp on 10MM notional
        "Pay with matching float all-in rate should have near-zero NPV, got {}",
        pv_val
    );
}

/// Test that observation shift pushing dates before curve base date uses fixings correctly.
///
/// When observation shift is large enough to push observation dates before the curve
/// base date, the pricer should require and use historical fixings for those dates.
#[test]
fn test_observation_shift_before_curve_base_date() {
    // Curve base date is 2025-01-10, but swap starts 2025-01-03
    // With a large observation shift, observations could be pushed to the curve base date
    let base = Date::from_calendar_date(2025, Month::January, 10).unwrap();
    let start = Date::from_calendar_date(2025, Month::January, 3).unwrap();
    let cal = calendar_by_id_strict("USNY").expect("USNY calendar");

    let disc = DiscountCurve::builder("DISC")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::flat("FWD", base, 0.05, DayCount::Act360).unwrap();

    // Build fixings from swap start up to curve base date
    let mut obs: Vec<(Date, f64)> = Vec::new();
    let mut d = start;
    while d < base {
        obs.push((d, 0.05));
        d = d.add_business_days(1, cal).unwrap();
    }
    let fixings = ScalarTimeSeries::new(
        "FIXING:FWD",
        obs,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings);

    // Create a swap that's already partially into its first period
    let irs = InterestRateSwap::builder()
        .id("TEST-OBS-SHIFT".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "DISC".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(1).expect("valid date shift"),
            payment_lag_days: 0,
            end_of_month: false,
            stub: finstack_quant_core::dates::StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "DISC".into(),
            index_id: "FWD".into(),
            forward_curve_id: "FWD".into(),
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("USNY".into()),
            start,
            end: start.add_months(1).expect("valid date shift"),
            compounding: FloatingLegCompounding::CompoundedInArrears {
                lookback_days: 0, // No shift needed, as_of is after start
            },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::ZERO,
            fixing_calendar_id: Some("USNY".into()),
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .unwrap();

    // Should price successfully using fixings for dates before base
    let pv = irs.value(&ctx, base);
    assert!(
        pv.is_ok(),
        "Swap with observations before curve base should price with fixings: {:?}",
        pv.err()
    );

    let pv_val = pv.unwrap().amount();
    assert!(pv_val.is_finite(), "PV should be finite");
}

#[test]
fn projected_overnight_coupon_preserves_adjacent_daily_factor_differences() {
    use finstack_quant_core::math::interp::ExtrapolationPolicy;
    use finstack_quant_valuations_core::instruments::pricing::overnight::{
        OvernightCouponProjectionInput, OvernightProjectionCurve, project_overnight_coupon_daily,
    };
    use time::macros::date;

    let start = date!(2025 - 02 - 03);
    let end = date!(2025 - 02 - 07);
    let curve = ForwardCurve::from_dates(
        "USD-SOFR-ON",
        start,
        &[
            (start, 1.0),
            (date!(2025 - 02 - 04), 0.9999999999999999),
            (date!(2025 - 02 - 05), 0.9999999999999998),
            (date!(2025 - 02 - 06), 0.9999999999999997),
            (end, 0.9999999999999996),
        ],
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Error,
        None,
    )
    .unwrap();
    let input = OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&curve),
        fixings: None,
        fixing_id: "USD-SOFR",
        as_of: start,
        accrual_start: start,
        accrual_end: end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (start, end),
        compounding: &FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        fixing_calendar: calendar_by_id_strict("usny").unwrap(),
        compounded_spread: 0.0,
        need_observation_exposures: true,
    };
    let mut fixings = Vec::new();
    let projection = project_overnight_coupon_daily(input, Some(&mut fixings)).unwrap();
    assert_eq!(fixings.len(), 4);
    assert_eq!(projection.observation_exposures.len(), 4);
    assert_eq!(projection.fixing_date, date!(2025 - 02 - 06));
    // Four adjacent ACT/360 overnight intervals telescope exactly to
    // 2^51 / (2^51 - 1). The rounded gross factor is 1 + 2^-51.
    assert_eq!(projection.compound_factor.to_bits(), 0x3ff0_0000_0000_0002);
    assert!((projection.coupon_amount(1_000_000.0, 0.0) - 4.440892098500626e-10).abs() < 1e-24);
}
