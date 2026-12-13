//! Overnight fixing cutoffs and term-reset accrual across schedule segments.

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, LevelPaymentResetPolicy, OvernightObservationSchedule,
    OvernightRateConstraints, PrincipalEventSpec, RollRule, ScheduleParams,
    observed_published_fixing, project_index_rate, project_overnight_rate, rate_publication_date,
};
use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, calendar_by_id_strict};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use time::Month;

/// Resolve the exact released overnight quote, or project its full index value interval.
fn observed_overnight_rate(
    interval: (Date, Date),
    day_count_basis: f64,
    fwd: Option<&ForwardCurve>,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
    published_today: bool,
) -> finstack_quant_core::Result<f64> {
    let (value_date, maturity) = interval;
    let publication = rate_publication_date(index_id, value_date)?;
    if let Some(fixing) = observed_published_fixing(
        value_date,
        publication,
        fixings,
        index_id,
        as_of,
        published_today,
    )? {
        return Ok(fixing);
    }
    let curve = fwd.ok_or_else(|| InputError::NotFound {
        id: format!("forward curve for unpublished {index_id} observation on {value_date}"),
    })?;
    project_overnight_rate(curve, value_date, maturity, day_count_basis)
}

#[test]
fn overnight_fixing_policy_uses_valuation_cutoff_not_curve_base() {
    let base = Date::from_calendar_date(2025, Month::January, 2).expect("base");
    let past = Date::from_calendar_date(2025, Month::January, 3).expect("past");
    let as_of = Date::from_calendar_date(2025, Month::January, 6).expect("valuation");
    let future = Date::from_calendar_date(2025, Month::January, 7).expect("future");
    let cont_rate = 360.0 * (0.04_f64 / 360.0).ln_1p();
    let curve = ForwardCurve::flat("TEST-ON", base, cont_rate, DayCount::Act360).expect("curve");
    let complete = ScalarTimeSeries::new(
        "FIXING:TEST-ON",
        vec![(past, 0.051), (as_of, 0.052), (future, 0.99)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("series");
    for (date, expected) in [(past, 0.051), (as_of, 0.052), (future, 0.04)] {
        let actual = observed_overnight_rate(
            (date, date.next_day().expect("next day")),
            360.0,
            Some(&curve),
            Some(&complete),
            "TEST-ON",
            as_of,
            true,
        )
        .expect("realized or projected rate");
        assert!((actual - expected).abs() < 1e-12);
    }
    let unpublished = observed_overnight_rate(
        (as_of, future),
        360.0,
        Some(&curve),
        None,
        "TEST-ON",
        as_of,
        false,
    )
    .expect("unpublished valuation-day fixing projects");
    assert!((unpublished - 0.04).abs() < 1e-12);
}

#[test]
fn overnight_history_diagnostics_use_valuation_date_after_curve_base() {
    let base = Date::from_calendar_date(2025, Month::January, 2).expect("base");
    let observation = Date::from_calendar_date(2025, Month::January, 3).expect("observation");
    let as_of = Date::from_calendar_date(2025, Month::January, 6).expect("valuation");
    let curve = ForwardCurve::flat("TEST-ON", base, 0.04, DayCount::Act360).expect("curve");
    let incomplete = ScalarTimeSeries::new(
        "FIXING:TEST-ON",
        vec![(base, 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("incomplete history");
    for history in [None, Some(&incomplete)] {
        let error = observed_overnight_rate(
            (observation, as_of),
            360.0,
            Some(&curve),
            history,
            "TEST-ON",
            as_of,
            true,
        )
        .expect_err("past observations require exact history");
        assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        let message = error.to_string();
        assert!(message.contains("TEST-ON") && message.contains("2025-01-03"));
        assert!(message.contains("valuation date: 2025-01-06"));
        assert!(!message.contains("curve base"));
        if history.is_none() {
            assert!(message.contains("FIXING:TEST-ON"));
        } else {
            assert!(message.contains("no exact observation"));
        }
    }
}

#[test]
fn overnight_projection_converts_curve_basis_but_preserves_observed_fixings() {
    let past = Date::from_calendar_date(2025, Month::January, 3).expect("past fixing");
    let base = Date::from_calendar_date(2025, Month::January, 6).expect("curve base");
    let future = Date::from_calendar_date(2025, Month::January, 7).expect("future fixing");
    let cont_rate = 365.0 * (0.04_f64 / 365.0).ln_1p();
    let curve = ForwardCurve::flat("TEST-ON", base, cont_rate, DayCount::Act365F).expect("curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:TEST-ON",
        vec![(past, 0.041), (base, 0.042)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("observed ACT/360 fixings");
    for (date, expected) in [(past, 0.041), (base, 0.042)] {
        let actual = observed_overnight_rate(
            (date, date.next_day().expect("next date")),
            360.0,
            Some(&curve),
            Some(&fixings),
            "TEST-ON",
            curve.base_date(),
            true,
        )
        .expect("observed fixing");
        assert!((actual - expected).abs() < 1e-14);
    }
    let projected = observed_overnight_rate(
        (future, future.next_day().expect("next date")),
        360.0,
        Some(&curve),
        Some(&fixings),
        "TEST-ON",
        curve.base_date(),
        true,
    )
    .expect("projected ACT/360 fixing");
    assert!((projected - 0.04 * 360.0 / 365.0).abs() < 1e-12);
}

#[test]
fn overnight_replay_propagates_curve_range_errors() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::January, 3).expect("valid date");
    let curve = ForwardCurve::builder("TEST-ON")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0 / 360.0, (-0.05_f64 / 360.0).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("valid forward curve");
    let calendar = calendar_by_id_strict("weekends_only").expect("calendar registered");

    let observations = OvernightObservationSchedule::compile(
        base,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        calendar,
    )
    .expect("observation schedule");
    let err = observations
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| {
            observations.advance(&mut acc, end, |slice| {
                observed_overnight_rate(
                    (slice.observation_date, slice.observation_end),
                    360.0,
                    Some(&curve),
                    None,
                    "TEST-ON",
                    curve.base_date(),
                    false,
                )
            })
        })
        .expect_err("out-of-range observation must error");

    assert!(
        matches!(err, finstack_quant_core::Error::Input(_))
            || err.to_string().contains("exceeds")
            || err.to_string().contains("knot")
            || err.to_string().contains("range")
            || err.to_string().contains("extrapolat")
            || err.to_string().contains("Out"),
        "unexpected error: {err}"
    );
}

#[test]
fn overnight_lookback_replay_propagates_curve_range_errors() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let start = Date::from_calendar_date(2025, Month::January, 6).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::January, 7).expect("valid date");
    let curve = ForwardCurve::builder("TEST-ON")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (2.0 / 360.0, (-0.05_f64 / 180.0).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("valid forward curve");
    let calendar = calendar_by_id_strict("weekends_only").expect("calendar registered");

    let observations = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 1 },
        calendar,
    )
    .expect("observation schedule");
    let err = observations
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| {
            observations.advance(&mut acc, end, |slice| {
                observed_overnight_rate(
                    (slice.observation_date, slice.observation_end),
                    360.0,
                    Some(&curve),
                    None,
                    "TEST-ON",
                    curve.base_date(),
                    false,
                )
            })
        })
        .expect_err("out-of-range observation must error");

    assert!(
        matches!(err, finstack_quant_core::Error::Input(_))
            || err.to_string().contains("exceeds")
            || err.to_string().contains("knot")
            || err.to_string().contains("range")
            || err.to_string().contains("extrapolat")
            || err.to_string().contains("Out"),
        "unexpected error: {err}"
    );
}

fn custom_variable_term_float_spec(
    pay_frequency: finstack_quant_core::dates::Tenor,
    reset_frequency: finstack_quant_core::dates::Tenor,
    day_count: DayCount,
    end_of_month: bool,
) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "CUSTOM-VAR-TERM".into(),
            forward_curve_id: "CUSTOM-FWD".into(),
            spread_bp: Decimal::ZERO,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency,
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams {
            frequency: pay_frequency,
            day_count,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: finstack_quant_core::dates::StubKind::None,
            end_of_month,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
    }
}

fn build_term_reset_schedule(
    issue: Date,
    maturity: Date,
    spec: FloatingCouponSpec,
    reset_starts: Vec<Date>,
    market: &finstack_quant_core::market_data::context::MarketContext,
    mid_draw: Option<Date>,
    level_payment: bool,
) -> CashFlowSchedule {
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from_decimal(Decimal::from(1_000_000), Currency::USD),
            issue,
            maturity,
        )
        .term_reset_starts(reset_starts)
        .floating_cf(spec);
    if let Some(draw_date) = mid_draw {
        let _ = builder.add_principal_event(PrincipalEventSpec::new(
            draw_date,
            draw_date,
            Money::from_decimal(Decimal::from(100_000), Currency::USD),
            CFKind::Notional,
        ));
    }
    if level_payment {
        let _ = builder.amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        });
    }
    builder.build(Some(market)).expect("build schedule")
}

#[test]
fn term_reset_starts_thirty360_eom_uses_component_accrual_across_segments_and_level_payment() {
    let issue = Date::from_calendar_date(2025, Month::January, 31).expect("issue");
    let feb28 = Date::from_calendar_date(2025, Month::February, 28).expect("feb28");
    let mar15 = Date::from_calendar_date(2025, Month::March, 15).expect("mar15");
    let mar31 = Date::from_calendar_date(2025, Month::March, 31).expect("mar31");
    let apr30 = Date::from_calendar_date(2025, Month::April, 30).expect("apr30");
    let may31 = Date::from_calendar_date(2025, Month::May, 31).expect("may31");
    let jun30 = Date::from_calendar_date(2025, Month::June, 30).expect("jun30");
    let maturity = Date::from_calendar_date(2025, Month::July, 31).expect("maturity");

    let curve = ForwardCurve::flat("CUSTOM-FWD", issue, 0.05, DayCount::Act360).expect("curve");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve.clone())
        .expect("market");
    let spec = custom_variable_term_float_spec(
        finstack_quant_core::dates::Tenor::quarterly(),
        finstack_quant_core::dates::Tenor::monthly(),
        DayCount::Thirty360,
        true,
    );
    let reset_starts = vec![issue, feb28, mar31, apr30, may31, jun30];

    let expected_component = project_index_rate(&curve, feb28, mar31, 30.0 / 360.0)
        .expect("component-scoped 30/360 rate");
    let wrong_parent_scoped =
        project_index_rate(&curve, feb28, mar31, 32.0 / 360.0).expect("parent-scoped 32/360 rate");
    assert!((expected_component - wrong_parent_scoped).abs() > 3e-3);

    for level_payment in [false, true] {
        let one_seg = build_term_reset_schedule(
            issue,
            maturity,
            spec.clone(),
            reset_starts.clone(),
            &market,
            None,
            level_payment,
        );
        let two_seg = build_term_reset_schedule(
            issue,
            maturity,
            spec.clone(),
            reset_starts.clone(),
            &market,
            Some(mar15),
            level_payment,
        );
        let one_seg_rates: Vec<f64> = one_seg
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(feb28))
            .map(|f| f.get_rate().expect("floating rate"))
            .collect();
        let two_seg_rates: Vec<f64> = two_seg
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(feb28))
            .map(|f| f.get_rate().expect("floating rate"))
            .collect();

        assert_eq!(one_seg_rates.len(), 1);
        assert_eq!(two_seg_rates.len(), 2);
        assert_eq!(one_seg_rates[0].to_bits(), expected_component.to_bits());
        assert_eq!(two_seg_rates[0].to_bits(), expected_component.to_bits());
        assert_eq!(two_seg_rates[1].to_bits(), expected_component.to_bits());
    }
}

#[test]
fn term_reset_starts_act365l_across_leap_year_uses_component_denominator() {
    let issue = Date::from_calendar_date(2023, Month::July, 1).expect("issue");
    let aug15 = Date::from_calendar_date(2023, Month::August, 15).expect("aug15");
    let oct01 = Date::from_calendar_date(2023, Month::October, 1).expect("oct01");
    let jan01 = Date::from_calendar_date(2024, Month::January, 1).expect("jan01");
    let apr01 = Date::from_calendar_date(2024, Month::April, 1).expect("apr01");
    let maturity = Date::from_calendar_date(2024, Month::July, 1).expect("maturity");

    let curve = ForwardCurve::flat("CUSTOM-FWD", issue, 0.05, DayCount::Act365F).expect("curve");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve.clone())
        .expect("market");
    let spec = custom_variable_term_float_spec(
        finstack_quant_core::dates::Tenor::annual(),
        finstack_quant_core::dates::Tenor::quarterly(),
        DayCount::Act365L,
        false,
    );
    let reset_starts = vec![issue, oct01, jan01, apr01];

    let expected_component = project_index_rate(&curve, issue, oct01, 92.0 / 365.0)
        .expect("component-scoped 92/365 rate");
    let wrong_parent_scoped =
        project_index_rate(&curve, issue, oct01, 92.0 / 366.0).expect("parent-scoped 92/366 rate");
    assert!((expected_component - wrong_parent_scoped).abs() > 1e-4);

    let one_seg = build_term_reset_schedule(
        issue,
        maturity,
        spec.clone(),
        reset_starts.clone(),
        &market,
        None,
        false,
    );
    let two_seg = build_term_reset_schedule(
        issue,
        maturity,
        spec,
        reset_starts,
        &market,
        Some(aug15),
        false,
    );
    let one_seg_rates: Vec<f64> = one_seg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
        .map(|f| f.get_rate().expect("floating rate"))
        .collect();
    let two_seg_rates: Vec<f64> = two_seg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
        .map(|f| f.get_rate().expect("floating rate"))
        .collect();

    assert_eq!(one_seg_rates.len(), 1);
    assert_eq!(two_seg_rates.len(), 2);
    assert_eq!(one_seg_rates[0].to_bits(), expected_component.to_bits());
    assert_eq!(two_seg_rates[0].to_bits(), expected_component.to_bits());
    assert_eq!(two_seg_rates[1].to_bits(), expected_component.to_bits());
}

#[test]
fn term_reset_starts_one_one_uses_unit_component_accrual() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("issue");
    let jan15 = Date::from_calendar_date(2025, Month::January, 15).expect("jan15");
    let feb01 = Date::from_calendar_date(2025, Month::February, 1).expect("feb01");
    let mar01 = Date::from_calendar_date(2025, Month::March, 1).expect("mar01");
    let maturity = Date::from_calendar_date(2025, Month::April, 1).expect("maturity");

    let curve = ForwardCurve::flat("CUSTOM-FWD", issue, 0.05, DayCount::Act360).expect("curve");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve.clone())
        .expect("market");
    let spec = custom_variable_term_float_spec(
        finstack_quant_core::dates::Tenor::quarterly(),
        finstack_quant_core::dates::Tenor::monthly(),
        DayCount::OneOne,
        false,
    );
    let reset_starts = vec![issue, feb01, mar01];

    let expected_component =
        project_index_rate(&curve, issue, feb01, 1.0).expect("component-scoped 1.0 rate");
    let wrong_parent_scoped =
        project_index_rate(&curve, issue, feb01, 31.0 / 90.0).expect("parent-prorated 31/90 rate");
    assert!((expected_component - wrong_parent_scoped).abs() > 8e-3);

    let one_seg = build_term_reset_schedule(
        issue,
        maturity,
        spec.clone(),
        reset_starts.clone(),
        &market,
        None,
        false,
    );
    let two_seg = build_term_reset_schedule(
        issue,
        maturity,
        spec,
        reset_starts,
        &market,
        Some(jan15),
        false,
    );
    let one_seg_rates: Vec<f64> = one_seg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
        .map(|f| f.get_rate().expect("floating rate"))
        .collect();
    let two_seg_rates: Vec<f64> = two_seg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Floating && f.get_reset_date() == Some(issue))
        .map(|f| f.get_rate().expect("floating rate"))
        .collect();

    assert_eq!(one_seg_rates.len(), 1);
    assert_eq!(two_seg_rates.len(), 2);
    assert_eq!(one_seg_rates[0].to_bits(), expected_component.to_bits());
    assert_eq!(two_seg_rates[0].to_bits(), expected_component.to_bits());
    assert_eq!(two_seg_rates[1].to_bits(), expected_component.to_bits());
}
