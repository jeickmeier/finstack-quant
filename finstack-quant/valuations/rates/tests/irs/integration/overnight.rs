//! Compounded OIS pricing with historical fixings, lookback and fixing calendars.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use finstack_quant_valuations_test_support::date::date;

#[test]
fn compounded_ois_seasoned_uses_fixings_and_projection() {
    use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

    // August 1–30 has no intervening New York holidays.
    let as_of = date(2024, 8, 14);
    let start = date(2024, 8, 1);
    let end = date(2024, 8, 30);

    let disc_id = CurveId::new("USD-OIS");
    let fwd_id = CurveId::new("USD-OIS-FWD");
    let df_1y = 0.980_198_673_306_755_3; // continuous 2%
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

    // Offline USD PV with seven one-day and two weekend fixings at
    // 5%, 16 days of 3% ACT/360 projection and 2% ACT/365F discount.
    let expected = 3_140.823_722_816_149_3;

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

/// SOFR swaps pay on the New York calendar and fix on the SOFR calendar, which also
/// closes on Good Friday. Both legs accrue to the same New York dates; a fixing that
/// runs past a coupon end counts only for the coupon's own days.
///
/// Expected values were worked outside the engine in exact decimals: QuantLib's
/// calendars and schedule, and each fixing quoted over its whole interval from a
/// flat 4% continuous curve. QuantLib 1.44.1 pays the same first coupon, 4,081,079.29436.
#[test]
fn sofr_swaps_accrue_both_legs_over_the_same_days_across_good_friday() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
    use finstack_quant_valuations_core::instruments::{PayReceive, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_rates::irs::ConventionSwapParams;

    struct Case {
        as_of: Date,
        start: Date,
        end: Date,
        par_rate: f64,
        payer_value: f64,
        /// Payment date, accrual days and floating amount of each coupon.
        coupons: &'static [(Date, f64, f64)],
    }
    let cases = [
        // Ends on Good Friday 2027.
        Case {
            as_of: date(2026, 3, 24),
            start: date(2026, 3, 26),
            end: date(2027, 3, 26),
            par_rate: 0.040_251_740_985_455_06,
            payer_value: 24_506.819_317_769,
            coupons: &[(
                time::macros::date!(2027 - 03 - 30),
                365.0,
                4_081_079.294_358_638,
            )],
        },
        // One day shorter: no boundary falls on a SOFR holiday.
        Case {
            as_of: date(2026, 3, 24),
            start: date(2026, 3, 25),
            end: date(2027, 3, 25),
            par_rate: 0.040_251_722_491_122_63,
            payer_value: 24_507.704_535_354,
            coupons: &[(
                time::macros::date!(2027 - 03 - 29),
                365.0,
                4_081_077.419_238_823,
            )],
        },
        // Second coupon ends on Good Friday 2028.
        Case {
            as_of: date(2026, 4, 7),
            start: date(2026, 4, 14),
            end: date(2028, 4, 14),
            par_rate: 0.040_252_820_855_109_806,
            payer_value: 48_299.949_341_658,
            coupons: &[
                (
                    time::macros::date!(2027 - 04 - 16),
                    365.0,
                    4_081_077.419_238_823,
                ),
                (
                    time::macros::date!(2028 - 04 - 18),
                    366.0,
                    4_092_486.065_051_847,
                ),
            ],
        },
    ];
    for case in cases {
        let swap = InterestRateSwap::from_conventions(ConventionSwapParams {
            id: InstrumentId::new("SOFR-GOOD-FRIDAY"),
            notional: Money::from((100_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            fixed_rate: 0.04,
            start_date: case.start,
            maturity: case.end,
            index_id: "USD-SOFR-OIS".into(),
            discount_curve_id: CurveId::new("USD-OIS"),
            forward_curve_id: CurveId::new("USD-OIS"),
        })
        .expect("convention swap");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", case.as_of, 0.04, DayCount::Act365F).expect("curve"),
            )
            .expect("insert market curve");

        let schedule = swap
            .cashflow_schedule(&market, case.as_of)
            .expect("projected schedule");
        for kind in [CFKind::Fixed, CFKind::Floating] {
            let flows: Vec<_> = schedule
                .get_flows()
                .iter()
                .filter(|flow| flow.get_kind() == kind)
                .collect();
            assert_eq!(flows.len(), case.coupons.len(), "{} {kind:?}", case.end);
            for (flow, &(payment, days, floating)) in flows.iter().zip(case.coupons) {
                assert_eq!(flow.get_date(), payment, "{} {kind:?}", case.end);
                assert!(
                    (flow.get_accrual_factor() * 360.0 - days).abs() < 1e-9,
                    "{} {kind:?}: {} days",
                    case.end,
                    flow.get_accrual_factor() * 360.0
                );
                if kind == CFKind::Floating {
                    let amount = flow.get_amount().amount();
                    assert!(
                        (amount - floating).abs() < 1e-5,
                        "{}: {amount} vs {floating}",
                        case.end
                    );
                }
            }
        }

        let result = swap
            .price_with_metrics(
                &market,
                case.as_of,
                &[MetricId::ParRate],
                PricingOptions::default(),
            )
            .expect("priced swap");
        let value = result.value.amount();
        assert!(
            (value - case.payer_value).abs() < 1e-5,
            "{}: {value} vs {}",
            case.end,
            case.payer_value
        );
        let par_rate = result.get_measures()["par_rate"];
        assert!(
            (par_rate - case.par_rate).abs() < 1e-14,
            "{}: {par_rate} vs {}",
            case.end,
            case.par_rate
        );
        let report = instrument_cashflows(&swap, &market, &case.as_of.to_string(), "discounting")
            .expect("cashflow report");
        assert!(report.reconciles_with_base_value, "{}", case.end);
    }
}

/// A leg that names no payment calendar rolls on weekends only, so a New Year's Day
/// start accrues from that day on both legs and compounds the fixing of the last
/// business day before it. An index with no publication lag must supply it.
#[test]
fn ois_without_a_calendar_starting_on_a_holiday_needs_the_previous_fixing() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::{SeriesExtrapolation, SeriesInterpolation};
    use finstack_quant_valuations_core::instruments::PayReceive;
    use finstack_quant_valuations_rates::irs::ConventionSwapParams;

    let as_of = date(2025, 1, 1);
    let mut swap = InterestRateSwap::from_conventions(ConventionSwapParams {
        id: InstrumentId::new("SOFR-NO-CALENDAR"),
        notional: Money::from((100_000_000_i64, Currency::USD)),
        side: PayReceive::Pay,
        fixed_rate: 0.04,
        start_date: as_of,
        maturity: date(2026, 1, 1),
        index_id: "USD-SOFR-OIS".into(),
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-OIS"),
    })
    .expect("convention swap");
    swap.float_leg.index_id = "USD-OIS".into();
    swap.fixed_leg.calendar_id = None;
    swap.float_leg.calendar_id = None;
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("curve"))
        .expect("insert market curve");

    let error = swap
        .value(&market, as_of)
        .expect_err("the fixing of December 31 is not in the market")
        .to_string();
    assert!(error.contains("2024-12-31"), "{error}");

    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-OIS",
        vec![(date(2024, 12, 31), 0.0449)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixings series");
    let schedule = swap
        .cashflow_schedule(&market.insert_series(fixings), as_of)
        .expect("projected schedule");
    for kind in [CFKind::Fixed, CFKind::Floating] {
        let flow = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == kind)
            .expect("one coupon per leg");
        assert!(
            (flow.get_accrual_factor() * 360.0 - 365.0).abs() < 1e-9,
            "{kind:?}: {} days",
            flow.get_accrual_factor() * 360.0
        );
    }
}
