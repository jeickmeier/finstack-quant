use super::super::types::RevolvingCredit;
use super::schedule::*;
use finstack_quant_cashflows::builder::{FloatingLegCompounding, FloatingRateSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use rust_decimal::Decimal;
use time::Month;

fn create_test_facility(
    start: Date,
    end: Date,
    payment_frequency: Tenor,
    rate: RateSpec,
    calendar_id: Option<&str>,
) -> RevolvingCredit {
    use finstack_quant_core::dates::StubKind;

    RevolvingCredit {
        id: "TEST-RC".into(),
        commitment: Money::from((10_000_000_i64, Currency::USD)),
        drawn: Money::from((5_000_000_i64, Currency::USD)),
        issue_date: start,
        maturity: end,
        rate,
        day_count: DayCount::Act360,
        yield_basis: finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360,
        frequency: payment_frequency,
        reset_frequency: None,
        quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
        commitment_steps: Vec::new(),
        margin_steps: Vec::new(),
        lc: None,
        borrowing_base: None,
        overadvance_policy: Default::default(),
        term_out: None,
        scheduled_fees: Vec::new(),
        oid_eir: None,
        fees: crate::revolving_credit::types::RevolvingCreditFees::default(),
        draw_repay_spec: crate::revolving_credit::types::DrawRepaySpec::Deterministic(vec![]),
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        recovery_rate: 0.0,
        leq: 0.0,
        stub: StubKind::ShortFront,
        business_day_convention:
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        calendar_id: calendar_id.map(str::to_string).map(Into::into),
        payment_lag_days: 0,
        settlement_days: 0,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

#[test]
fn test_build_payment_dates_ends_on_or_before_maturity() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let facility = create_test_facility(
        start,
        end,
        Tenor::quarterly(),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        None,
    );

    let dates =
        build_payment_dates(&facility).expect("Payment dates building should succeed in test");
    assert!(dates.len() >= 2);
    // Verify no sentinel: last date should be at or before maturity
    assert!(*dates.last().expect("Dates should not be empty") <= end);
}

#[test]
fn payment_adjustment_does_not_move_accrual_boundaries() {
    let start = Date::from_calendar_date(2026, Month::January, 3).expect("date");
    let maturity = Date::from_calendar_date(2027, Month::January, 3).expect("date");
    let facility = create_test_facility(
        start,
        maturity,
        Tenor::annual(),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        None,
    );

    let periods = build_payment_periods(&facility).expect("periods");
    let final_period = periods.last().expect("period");
    assert_eq!(final_period.get_accrual_end(), maturity);
    assert_eq!(
        final_period.get_payment_date(),
        Date::from_calendar_date(2027, Month::January, 4).expect("date")
    );

    let observation_dates = build_observation_dates(&facility).expect("observations");
    assert_eq!(
        observation_dates,
        [
            start,
            maturity,
            Date::from_calendar_date(2027, Month::January, 4).expect("date")
        ]
    );
}

#[test]
fn test_build_reset_dates_fixed_returns_none() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let facility = create_test_facility(
        start,
        end,
        Tenor::quarterly(),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        None,
    );

    let reset_dates =
        build_reset_dates(&facility).expect("Reset dates building should succeed in test");
    assert!(reset_dates.is_none());
}

#[test]
fn test_build_reset_dates_floating_returns_some() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let facility = create_test_facility(
        start,
        end,
        Tenor::quarterly(),
        RateSpec::Floating(finstack_quant_cashflows::builder::FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"),
            gearing: rust_decimal::Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }),
        None,
    );

    let reset_dates =
        build_reset_dates(&facility).expect("Reset dates building should succeed in test");
    assert!(reset_dates.is_some());
    let dates = reset_dates.expect("Reset dates should exist for floating rate");
    assert!(dates.len() >= 2);
}

#[test]
fn floating_projection_applies_full_coupon_economics() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let reset = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let spec = finstack_quant_cashflows::builder::FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: Decimal::from(100),
        gearing: Decimal::new(5, 1),
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: Some(Decimal::from(200)),
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };
    let forward = ForwardCurve::flat(
        "USD-SOFR-3M",
        reset,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");

    let index_rate = finstack_quant_cashflows::builder::project_index_rate(
        &forward,
        reset,
        Date::from_calendar_date(2025, Month::April, 2).expect("date"),
        0.25,
    )
    .expect("projected index");
    let rate = finstack_quant_cashflows::builder::calculate_floating_rate(
        index_rate,
        &finstack_quant_cashflows::builder::RateControls::try_from(&spec).expect("rate params"),
    )
    .expect("all-in rate");
    assert_eq!(rate, Decimal::new(2, 2));
}

#[test]
fn overnight_index_uses_shared_compounding_engine() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let start = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let end = Date::from_calendar_date(2025, Month::April, 2).expect("date");
    let spec = finstack_quant_cashflows::builder::FloatingRateSpec {
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: Some("USD-SOFR-OIS".into()),
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("usny".into()),
        compounding:
            finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                lookback_days: 0,
            },
        overnight_basis: None,
        index_day_count: None,
    };
    let forward = ForwardCurve::flat(
        "USD-SOFR-OIS",
        start,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");
    let revolver_rate = project_revolver_overnight_rate(
        RevolverOvernightProjection {
            compounding: resolved_overnight_compounding(&spec)
                .expect("index resolution")
                .expect("registered overnight index"),
            published_today: false,
            accrual_start: start,
            accrual_end: end,
            as_of: start,
            spec: &spec,
            fwd: &forward,
            margin_delta_bp: 0.0,
            fixings: None,
        },
        None,
    )
    .expect("overnight revolver coupon");

    // Offline 90-day ACT/365F continuous growth, quoted ACT/360.
    assert!((revolver_rate - 0.039_647_254_096_275_11).abs() < 1e-12);
}

#[test]
fn overnight_index_rate_is_quoted_on_the_index_day_count() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

    let coupon_start = date!(2023 - 03 - 01);
    let coupon_end = date!(2024 - 03 - 01);
    let split = date!(2023 - 06 - 01);
    let spec = finstack_quant_cashflows::builder::FloatingRateSpec {
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: Some("USD-SOFR-OIS".into()),
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: None,
        index_day_count: None,
    };
    let forward = ForwardCurve::flat("USD-SOFR-OIS", coupon_start, 0.05, DayCount::Act365F)
        .expect("flat overnight curve");
    // Offline daily compounding over 92 and 274 days at 5% continuous
    // ACT/365F, quoted on SOFR's ACT/360 whatever the facility day count.
    for (start, end, margin_delta_bp, expected) in [
        (coupon_start, split, 0.0, 0.049_627_130_547_213_15),
        (split, coupon_end, 100.0, 0.060_252_259_279_460_13),
    ] {
        let projected = project_revolver_overnight_rate(
            RevolverOvernightProjection {
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                published_today: false,
                accrual_start: start,
                accrual_end: end,
                as_of: coupon_start,
                spec: &spec,
                fwd: &forward,
                margin_delta_bp,
                fixings: None,
            },
            None,
        )
        .expect("overnight coupon slice");
        assert!((projected - expected).abs() < 1e-13, "{start} -> {end}");
    }
}

/// SOFR is closed on Good Friday, March 26, 2027. A balance change can still cut
/// a segment there or on a weekend, and each segment earns its own days.
#[test]
fn segments_cut_on_closed_days_average_the_fixings_of_their_own_days() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

    let as_of = date!(2027 - 04 - 02);
    let forward = ForwardCurve::flat("USD-SOFR", as_of, 0.09, DayCount::Act360).expect("forward");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (date!(2027 - 03 - 23), 0.02),
            (date!(2027 - 03 - 24), 0.03),
            (date!(2027 - 03 - 25), 0.04),
            (date!(2027 - 03 - 29), 0.05),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let spec = FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp: 0.into(),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    };
    let rate = |compounding, accrual_start, accrual_end| {
        project_revolver_overnight_rate(
            RevolverOvernightProjection {
                compounding,
                published_today: false,
                accrual_start,
                accrual_end,
                as_of,
                spec: &spec,
                fwd: &forward,
                margin_delta_bp: 0.0,
                fixings: Some(&fixings),
            },
            None,
        )
    };
    let arrears = |lookback_days| FloatingLegCompounding::CompoundedInArrears { lookback_days };
    let cutoff = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 };
    // Offline ACT/360 products over the SOFR calendar.
    for (compounding, start, end, expected) in [
        // One day at 3%, then one of the four days at 4%.
        (
            arrears(0),
            date!(2027 - 03 - 24),
            date!(2027 - 03 - 26),
            0.035_001_666_666_666_67,
        ),
        // The other three days at Thursday's 4%.
        (
            arrears(0),
            date!(2027 - 03 - 26),
            date!(2027 - 03 - 29),
            0.04,
        ),
        // Saturday and Sunday at Thursday's 4%, then Monday at 5%.
        (
            arrears(0),
            date!(2027 - 03 - 27),
            date!(2027 - 03 - 30),
            0.043_337_037_037_037_04,
        ),
        // One business day back from Thursday.
        (
            arrears(1),
            date!(2027 - 03 - 26),
            date!(2027 - 03 - 29),
            0.03,
        ),
    ] {
        let projected = rate(compounding, start, end).expect("overnight segment");
        assert!(
            (projected - expected).abs() < 1e-13,
            "{compounding:?} {start} -> {end}: {projected}"
        );
    }
    // Cutoff k=1 on a single compiled block violates `0 <= k < block_count` (Record 04 Cl. 3).
    let cutoff_err = rate(cutoff, date!(2027 - 03 - 26), date!(2027 - 03 - 29))
        .expect_err("cutoff >= block_count must fail");
    assert!(
        cutoff_err.to_string().contains("0 <= k < block_count"),
        "{cutoff_err}"
    );
    // A shifted window over one closure observes nothing, so it has no rate.
    let error = rate(
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 1 },
        date!(2027 - 03 - 26),
        date!(2027 - 03 - 29),
    )
    .expect_err("empty observation window")
    .to_string();
    assert!(error.contains("empty observation window"), "{error}");
}

/// A 0% SOFR index floor applied daily floors every negative fixing
/// before compounding; applied per period it floors only the compounded
/// rate. Fixings are -1% before 2025-02-14 and +2% from it, all realized.
/// The expected rates are compounded by hand over the usny business days.
#[test]
fn overnight_index_floor_applies_daily_or_per_period() {
    use finstack_quant_cashflows::builder::{
        FloatingLegCompounding, OvernightIndexConstraintApplication,
    };
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

    let start = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let end = Date::from_calendar_date(2025, Month::April, 2).expect("date");
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-OIS",
        vec![
            (date!(2025 - 01 - 02), -0.01),
            (date!(2025 - 01 - 03), -0.01),
            (date!(2025 - 01 - 06), -0.01),
            (date!(2025 - 01 - 07), -0.01),
            (date!(2025 - 01 - 08), -0.01),
            (date!(2025 - 01 - 09), -0.01),
            (date!(2025 - 01 - 10), -0.01),
            (date!(2025 - 01 - 13), -0.01),
            (date!(2025 - 01 - 14), -0.01),
            (date!(2025 - 01 - 15), -0.01),
            (date!(2025 - 01 - 16), -0.01),
            (date!(2025 - 01 - 17), -0.01),
            (date!(2025 - 01 - 21), -0.01),
            (date!(2025 - 01 - 22), -0.01),
            (date!(2025 - 01 - 23), -0.01),
            (date!(2025 - 01 - 24), -0.01),
            (date!(2025 - 01 - 27), -0.01),
            (date!(2025 - 01 - 28), -0.01),
            (date!(2025 - 01 - 29), -0.01),
            (date!(2025 - 01 - 30), -0.01),
            (date!(2025 - 01 - 31), -0.01),
            (date!(2025 - 02 - 03), -0.01),
            (date!(2025 - 02 - 04), -0.01),
            (date!(2025 - 02 - 05), -0.01),
            (date!(2025 - 02 - 06), -0.01),
            (date!(2025 - 02 - 07), -0.01),
            (date!(2025 - 02 - 10), -0.01),
            (date!(2025 - 02 - 11), -0.01),
            (date!(2025 - 02 - 12), -0.01),
            (date!(2025 - 02 - 13), -0.01),
            (date!(2025 - 02 - 14), 0.02),
            (date!(2025 - 02 - 18), 0.02),
            (date!(2025 - 02 - 19), 0.02),
            (date!(2025 - 02 - 20), 0.02),
            (date!(2025 - 02 - 21), 0.02),
            (date!(2025 - 02 - 24), 0.02),
            (date!(2025 - 02 - 25), 0.02),
            (date!(2025 - 02 - 26), 0.02),
            (date!(2025 - 02 - 27), 0.02),
            (date!(2025 - 02 - 28), 0.02),
            (date!(2025 - 03 - 03), 0.02),
            (date!(2025 - 03 - 04), 0.02),
            (date!(2025 - 03 - 05), 0.02),
            (date!(2025 - 03 - 06), 0.02),
            (date!(2025 - 03 - 07), 0.02),
            (date!(2025 - 03 - 10), 0.02),
            (date!(2025 - 03 - 11), 0.02),
            (date!(2025 - 03 - 12), 0.02),
            (date!(2025 - 03 - 13), 0.02),
            (date!(2025 - 03 - 14), 0.02),
            (date!(2025 - 03 - 17), 0.02),
            (date!(2025 - 03 - 18), 0.02),
            (date!(2025 - 03 - 19), 0.02),
            (date!(2025 - 03 - 20), 0.02),
            (date!(2025 - 03 - 21), 0.02),
            (date!(2025 - 03 - 24), 0.02),
            (date!(2025 - 03 - 25), 0.02),
            (date!(2025 - 03 - 26), 0.02),
            (date!(2025 - 03 - 27), 0.02),
            (date!(2025 - 03 - 28), 0.02),
            (date!(2025 - 03 - 31), 0.02),
            (date!(2025 - 04 - 01), 0.02),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");

    // Offline ACT/360 products over the 62 observed business days.
    let daily_expected = 0.010_457_504_227_466_607;
    let period_expected = 0.005_669_963_892_907_859;

    let forward = ForwardCurve::flat(
        "USD-SOFR-OIS",
        start,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");
    let rate = |application: OvernightIndexConstraintApplication| -> f64 {
        let spec = finstack_quant_cashflows::builder::FloatingRateSpec {
            index_id: "USD-SOFR-OIS".into(),
            forward_curve_id: Some("USD-SOFR-OIS".into()),
            spread_bp: Decimal::ZERO,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: Some(application),
            reset_lag_days: 0,
            fixing_calendar_id: Some("usny".into()),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            overnight_basis: Some(DayCount::Act360),
            index_day_count: None,
        };
        project_revolver_overnight_rate(
            RevolverOvernightProjection {
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                published_today: true,
                accrual_start: start,
                accrual_end: end,
                as_of: end,
                spec: &spec,
                fwd: &forward,
                margin_delta_bp: 0.0,
                fixings: Some(&series),
            },
            None,
        )
        .expect("overnight coupon")
    };
    let daily = rate(OvernightIndexConstraintApplication::Daily);
    let period = rate(OvernightIndexConstraintApplication::Period);
    assert!(
        (daily - daily_expected).abs() < 1e-12,
        "daily floor {daily} vs hand {daily_expected}"
    );
    assert!(
        (period - period_expected).abs() < 1e-12,
        "period floor {period} vs hand {period_expected}"
    );
}

#[test]
fn test_calendar_adjustment_applied() {
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let end = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");

    // Without calendar
    let facility_no_cal = create_test_facility(
        start,
        end,
        Tenor::quarterly(),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        None,
    );
    let dates_no_cal = build_payment_dates(&facility_no_cal)
        .expect("Payment dates building should succeed in test");

    // With NYSE calendar
    let facility_with_cal = create_test_facility(
        start,
        end,
        Tenor::quarterly(),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        Some("nyse"),
    );
    let dates_with_cal = build_payment_dates(&facility_with_cal)
        .expect("Payment dates building should succeed in test");

    // Both should have same length (quarterly over 1 year)
    assert_eq!(dates_no_cal.len(), dates_with_cal.len());
}

#[test]
fn test_apply_draw_repay_event_draw() {
    use crate::revolving_credit::types::DrawRepayEvent;

    let balance = Money::from((5_000_000_i64, Currency::USD));
    let commitment = Money::from((10_000_000_i64, Currency::USD));
    let draw_date = Date::from_calendar_date(2025, Month::March, 1).expect("Valid test date");

    let event = DrawRepayEvent {
        date: draw_date,
        amount: Money::from((2_000_000_i64, Currency::USD)),
        is_draw: true,
    };

    let zero_lc = Money::from((0_i64, Currency::USD));
    let new_balance = apply_draw_repay_event(balance, &event, commitment, zero_lc)
        .expect("Draw/repay event application should succeed");
    assert_eq!(new_balance.amount(), 7_000_000.0);
}

#[test]
fn test_apply_draw_repay_event_repay() {
    use crate::revolving_credit::types::DrawRepayEvent;

    let balance = Money::from((5_000_000_i64, Currency::USD));
    let commitment = Money::from((10_000_000_i64, Currency::USD));
    let repay_date = Date::from_calendar_date(2025, Month::March, 1).expect("Valid test date");

    let event = DrawRepayEvent {
        date: repay_date,
        amount: Money::from((1_000_000_i64, Currency::USD)),
        is_draw: false,
    };

    let zero_lc = Money::from((0_i64, Currency::USD));
    let new_balance = apply_draw_repay_event(balance, &event, commitment, zero_lc)
        .expect("Draw/repay event application should succeed");
    assert_eq!(new_balance.amount(), 4_000_000.0);
}

#[test]
fn exact_repayments_preserve_one_trillionth_and_retire_the_final_balance() {
    use crate::revolving_credit::types::DrawRepayEvent;
    // USD 100,000.000000000001 and 100,000 are indistinguishable in binary64.
    let drawn = Money::from_decimal(Decimal::new(100_000_000_000_000_001, 12), Currency::USD);
    let whole = Money::from((100_000_i64, Currency::USD));
    let commitment = Money::from((500_000_i64, Currency::USD));
    let zero = Money::zero(Currency::USD);
    let event = DrawRepayEvent {
        date: time::macros::date!(2025 - 10 - 01),
        amount: whole,
        is_draw: false,
    };
    assert_eq!(
        apply_draw_repay_event(drawn, &event, commitment, zero).expect("partial repayment"),
        Money::from_decimal(Decimal::new(1, 12), Currency::USD)
    );
    let full = DrawRepayEvent {
        amount: drawn,
        ..event
    };
    assert_eq!(
        apply_draw_repay_event(drawn, &full, commitment, zero).expect("repayment in full"),
        zero
    );
    assert!(apply_draw_repay_event(whole, &full, commitment, zero).is_err());
}

#[test]
fn test_apply_draw_repay_event_exceeds_commitment() {
    use crate::revolving_credit::types::DrawRepayEvent;

    let balance = Money::from((8_000_000_i64, Currency::USD));
    let commitment = Money::from((10_000_000_i64, Currency::USD));
    let draw_date = Date::from_calendar_date(2025, Month::March, 1).expect("Valid test date");

    let event = DrawRepayEvent {
        date: draw_date,
        amount: Money::from((3_000_000_i64, Currency::USD)), // Would exceed commitment
        is_draw: true,
    };

    let zero_lc = Money::from((0_i64, Currency::USD));
    let result = apply_draw_repay_event(balance, &event, commitment, zero_lc);
    assert!(result.is_err());
    assert!(
        result
            .expect_err("should fail")
            .to_string()
            .contains("exceed commitment")
    );
}

#[test]
fn resolve_fixings_propagates_invalid_index_id_and_allows_missing_valid_series() {
    use crate::revolving_credit::cashflow_engine::CashflowEngine;
    use finstack_quant_core::ErrorKind;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use time::macros::date;

    let start = date!(2025 - 01 - 02);
    let end = date!(2026 - 01 - 02);
    let make_floating = |index_id: &str| {
        create_test_facility(
            start,
            end,
            Tenor::quarterly(),
            RateSpec::Floating(finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: index_id.into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: Decimal::from(200),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                index_cap_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            }),
            None,
        )
    };

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.92)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let fwd =
        ForwardCurve::flat("USD-SOFR-3M", start, 0.04, DayCount::Act365F).expect("forward curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert discount curve")
        .insert(fwd)
        .expect("insert forward curve");

    // Valid missing fixing series on an unseasoned facility resolves cleanly to Ok(None).
    let valid_facility = make_floating("USD-SOFR-3M");
    assert!(
        resolve_fixings(&valid_facility, &market)
            .expect("missing valid fixing series should return Ok(None)")
            .is_none()
    );
    assert!(
        CashflowEngine::deterministic(
            &valid_facility,
            &market,
            start,
            &crate::loan_terms::LoanScheduleAdjustments::default(),
        )
        .is_ok()
    );

    // Invalid index_id must propagate a Validation error rather than silently returning None.
    for invalid_id in ["FIXING:USD-SOFR-3M", "", "  ", " USD-SOFR-3M"] {
        let invalid_facility = make_floating(invalid_id);
        let err = resolve_fixings(&invalid_facility, &market)
            .expect_err("invalid fixing index_id must fail validation");
        assert_eq!(
            err.kind(),
            ErrorKind::Validation,
            "expected Validation error for '{invalid_id}', got: {err}"
        );

        let engine_err = CashflowEngine::deterministic(
            &invalid_facility,
            &market,
            start,
            &crate::loan_terms::LoanScheduleAdjustments::default(),
        )
        .expect_err("unseasoned deterministic schedule must propagate invalid index_id");
        assert_eq!(engine_err.kind(), ErrorKind::Validation);
    }

    // Fixed-rate facility returns Ok(None).
    let fixed_facility = create_test_facility(
        start,
        end,
        Tenor::quarterly(),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        None,
    );
    assert!(
        resolve_fixings(&fixed_facility, &market)
            .expect("fixed facility should return Ok(None)")
            .is_none()
    );

    // Present valid fixing series is returned.
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(start, 0.045)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series");
    let market_with_fixings = market.insert_series(series);
    let resolved = resolve_fixings(&valid_facility, &market_with_fixings)
        .expect("present fixing series should succeed")
        .expect("present fixing series should be Some");
    assert_eq!(resolved.id().as_str(), "FIXING:USD-SOFR-3M");
}

#[test]
fn requires_an_explicit_observation_method() {
    let input = serde_json::json!({
        "index_id":"USD-SOFR", "forward_curve_id":"USD-SOFR",
        "spread_bp":"0", "gearing":"1", "gearing_includes_spread":true,
        "reset_lag_days":0, "overnight_index_constraints":"daily"
    });
    assert!(
        serde_json::from_value::<finstack_quant_cashflows::builder::FloatingRateSpec>(input)
            .is_err()
    );
}
