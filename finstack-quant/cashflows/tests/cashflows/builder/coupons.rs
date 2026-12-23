//! Overnight fixing cutoffs and term-reset accrual across schedule segments.

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, LevelPaymentResetPolicy, PrincipalEventSpec, RollRule, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use time::Month;

fn overnight_coupon(
    start: Date,
    end: Date,
    method: FloatingLegCompounding,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<CashFlowSchedule> {
    let mut spec = custom_variable_term_float_spec(
        Tenor::quarterly(),
        Tenor::quarterly(),
        DayCount::Act360,
        false,
    );
    spec.schedule.stub = StubKind::ShortBack;
    spec.rate_spec.index_id = "TEST-ON".into();
    spec.rate_spec.forward_curve_id = "TEST-ON".into();
    spec.rate_spec.compounding = Some(method);
    spec.rate_spec.overnight_basis = Some(DayCount::Act360);
    CashFlowSchedule::builder()
        .principal(
            Money::from_decimal(Decimal::from(1_000_000), Currency::USD),
            start,
            end,
        )
        .floating_cf(spec)
        .build(Some(market), Some(as_of))
}

fn overnight_rate(start: Date, market: &MarketContext, as_of: Date) -> f64 {
    let end = start.next_day().expect("next day");
    let schedule = overnight_coupon(
        start,
        end,
        FloatingLegCompounding::SimpleAverage,
        market,
        as_of,
    )
    .expect("one observation");
    let mut coupons = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Floating);
    let coupon = coupons.next().expect("daily coupon");
    assert!(coupons.next().is_none());
    assert_eq!(coupon.get_date(), end);
    coupon.get_rate().expect("coupon rate")
}

#[test]
fn overnight_fixing_policy_uses_valuation_cutoff_not_curve_base() {
    let base = Date::from_calendar_date(2025, Month::January, 2).expect("base");
    let past = Date::from_calendar_date(2025, Month::January, 3).expect("past");
    let as_of = Date::from_calendar_date(2025, Month::January, 6).expect("valuation");
    let future = Date::from_calendar_date(2025, Month::January, 7).expect("future");
    let curve = ForwardCurve::flat("TEST-ON", base, 0.04, DayCount::Act360).expect("curve");
    let complete = ScalarTimeSeries::new(
        "FIXING:TEST-ON",
        vec![(past, 0.051), (as_of, 0.052), (future, 0.99)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("series");
    let market = MarketContext::new()
        .insert(curve)
        .unwrap()
        .insert_series(complete);
    let published = market
        .clone()
        .with_published_fixings(as_of, vec!["TEST-ON".into()])
        .unwrap();
    // One-day ACT/360 simple return on a 4% continuous deposit, tabulated
    // offline. Allow 1e-12 for extracting the small return from unit factors.
    for (date, expected) in [(past, 0.051), (as_of, 0.052), (future, 0.04000222230452904)] {
        assert!((overnight_rate(date, &published, as_of) - expected).abs() < 1e-12);
    }
    assert!((overnight_rate(as_of, &market, as_of) - 0.04000222230452904).abs() < 1e-12);

    let missing = overnight_coupon(
        as_of,
        future,
        FloatingLegCompounding::SimpleAverage,
        &MarketContext::new(),
        as_of,
    )
    .expect_err("unpublished rate requires a projection curve");
    assert!(
        missing
            .to_string()
            .contains("forward curve for unpublished TEST-ON observation on 2025-01-06"),
        "{missing}"
    );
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
    let market = MarketContext::new().insert(curve).unwrap();
    for (history, diagnostic) in [
        (market.clone(), "FIXING:TEST-ON"),
        (market.insert_series(incomplete), "no exact observation"),
    ] {
        let error = overnight_coupon(
            observation,
            as_of,
            FloatingLegCompounding::SimpleAverage,
            &history,
            as_of,
        )
        .expect_err("past observations require exact history");
        assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        let message = error.to_string();
        assert!(message.contains("TEST-ON") && message.contains("2025-01-03"));
        assert!(message.contains("valuation date: 2025-01-06"));
        assert!(!message.contains("curve base"));
        assert!(message.contains(diagnostic));
    }
}

#[test]
fn overnight_projection_converts_curve_basis_but_preserves_observed_fixings() {
    let past = Date::from_calendar_date(2025, Month::January, 3).expect("past fixing");
    let base = Date::from_calendar_date(2025, Month::January, 6).expect("curve base");
    let future = Date::from_calendar_date(2025, Month::January, 7).expect("future fixing");
    let curve = ForwardCurve::flat("TEST-ON", base, 0.04, DayCount::Act365F).expect("curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:TEST-ON",
        vec![(past, 0.041), (base, 0.042)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("observed ACT/360 fixings");
    let market = MarketContext::new()
        .insert(curve)
        .unwrap()
        .insert_series(fixings)
        .with_published_fixings(base, vec!["TEST-ON".into()])
        .unwrap();
    for (date, expected) in [(past, 0.041), (base, 0.042)] {
        assert!((overnight_rate(date, &market, base) - expected).abs() < 1e-14);
    }
    // Same continuous deposit as above, quoted ACT/365F and paid ACT/360.
    assert!((overnight_rate(future, &market, base) - 0.03945421662991808).abs() < 1e-12);
}

#[test]
fn overnight_replay_propagates_curve_range_errors() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let end = Date::from_calendar_date(2025, Month::January, 3).expect("valid date");
    let curve = ForwardCurve::builder("TEST-ON")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (0.002777777777777778, 0.9998611207557263)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("valid forward curve");
    let market = MarketContext::new().insert(curve).unwrap();
    let err = overnight_coupon(
        base,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &market,
        base,
    )
    .expect_err("out-of-range observation must error");

    assert!(
        matches!(&err, finstack_quant_core::Error::Validation(message)
            if message.contains("exceeds maximum knot")),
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
        .knots([(0.0, 1.0), (0.005555555555555556, 0.9997222607988971)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("valid forward curve");
    let market = MarketContext::new().insert(curve).unwrap();
    let err = overnight_coupon(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 1 },
        &market,
        base,
    )
    .expect_err("out-of-range observation must error");

    assert!(
        matches!(&err, finstack_quant_core::Error::Validation(message)
            if message.contains("exceeds maximum knot")),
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
    builder
        .build(Some(market), Some(issue))
        .expect("build schedule")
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
        .insert(curve)
        .expect("market");
    let spec = custom_variable_term_float_spec(
        finstack_quant_core::dates::Tenor::quarterly(),
        finstack_quant_core::dates::Tenor::monthly(),
        DayCount::Thirty360,
        true,
    );
    let reset_starts = vec![issue, feb28, mar31, apr30, may31, jun30];

    // Independent continuous deposit return for 31 days at 5% ACT/360, 30/360 quoted component.
    let reference = 0.051778053321621734;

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
        // Allow factor-ratio roundoff, but require exact agreement across segments.
        assert!((one_seg_rates[0] - reference).abs() < 1e-14);
        assert_eq!(two_seg_rates[0].to_bits(), one_seg_rates[0].to_bits());
        assert_eq!(two_seg_rates[1].to_bits(), one_seg_rates[0].to_bits());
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
        .insert(curve)
        .expect("market");
    let spec = custom_variable_term_float_spec(
        finstack_quant_core::dates::Tenor::annual(),
        finstack_quant_core::dates::Tenor::quarterly(),
        DayCount::Act365L,
        false,
    );
    let reset_starts = vec![issue, oct01, jan01, apr01];

    // Independent continuous deposit return for 92 days at 5% ACT/365F, ACT/365L non-leap quarter.
    let reference = 0.05031639624925801;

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
    // Allow factor-ratio roundoff, but require exact agreement across segments.
    assert!((one_seg_rates[0] - reference).abs() < 1e-14);
    assert_eq!(two_seg_rates[0].to_bits(), one_seg_rates[0].to_bits());
    assert_eq!(two_seg_rates[1].to_bits(), one_seg_rates[0].to_bits());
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
        .insert(curve)
        .expect("market");
    let spec = custom_variable_term_float_spec(
        finstack_quant_core::dates::Tenor::quarterly(),
        finstack_quant_core::dates::Tenor::monthly(),
        DayCount::OneOne,
        false,
    );
    let reset_starts = vec![issue, feb01, mar01];

    // Independent continuous deposit return for 31 days at 5% ACT/360, unit contractual accrual.
    let reference = 0.004314837776801811;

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
    // Allow factor-ratio roundoff, but require exact agreement across segments.
    assert!((one_seg_rates[0] - reference).abs() < 1e-14);
    assert_eq!(two_seg_rates[0].to_bits(), one_seg_rates[0].to_bits());
    assert_eq!(two_seg_rates[1].to_bits(), one_seg_rates[0].to_bits());
}

#[test]
fn a_split_coupon_needs_shares_that_sum_to_one() {
    use rust_decimal_macros::dec;

    let coupon = CouponType::split(dec!(0.6), dec!(0.4)).expect("valid shares");
    assert_eq!(coupon.get_cash_fraction(), dec!(0.6));
    assert_eq!(coupon.get_pik_fraction(), dec!(0.4));
    for (cash, pik, message) in [
        (dec!(0.6), dec!(0.5), "must sum to one"),
        (dec!(1.25), dec!(-0.25), "must lie in [0, 1]"),
        (
            dec!(0.5),
            dec!(0.4999999999999999999999999999),
            "must sum to one",
        ),
    ] {
        let error = CouponType::split(cash, pik).expect_err("invalid shares");
        assert!(error.to_string().contains(message), "{error}");
    }
}
