//! Overnight fixing cutoffs and term-reset accrual across schedule segments.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    ScheduleParams,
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
    let mut spec = custom_variable_term_float_spec(Tenor::quarterly(), DayCount::Act360, false);
    spec.schedule.set_stub(StubKind::ShortBack);
    spec.rate_spec.index_id = "TEST-ON".into();
    spec.rate_spec.forward_curve_id = Some("TEST-ON".into());
    spec.rate_spec.compounding = method;
    spec.rate_spec.overnight_index_constraints =
        Some(finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily);
    spec.rate_spec.overnight_basis = Some(DayCount::Act360);
    spec.rate_spec.overnight_basis = Some(DayCount::Act360);
    CashFlowSchedule::builder()
        .principal(
            Money::from_decimal(Decimal::from(1_000_000), Currency::USD),
            start,
            start,
            end,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf")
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
    day_count: DayCount,
    end_of_month: bool,
) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "CUSTOM-VAR-TERM".into(),
            forward_curve_id: Some("CUSTOM-FWD".into()),
            spread_bp: Decimal::ZERO,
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
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: pay_frequency,
            day_count,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: finstack_quant_core::dates::StubKind::None,
            grid: if end_of_month {
                finstack_quant_core::dates::GridMode::EndOfMonth
            } else {
                finstack_quant_core::dates::GridMode::Natural
            },
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    }
}

#[test]
fn common_coupon_rejects_product_reset_grid_and_tenor_hints() {
    let spec = custom_variable_term_float_spec(Tenor::quarterly(), DayCount::Act360, false);
    for field in ["reset_frequency", "index_tenor"] {
        let mut wire = serde_json::to_value(&spec.rate_spec).unwrap();
        wire[field] = serde_json::json!({"count":1,"unit":"months"});
        assert!(serde_json::from_value::<FloatingRateSpec>(wire).is_err());
    }
}

#[test]
fn a_split_coupon_uses_one_exact_cash_share() {
    use rust_decimal_macros::dec;

    let coupon = CouponType::split(dec!(0.6)).expect("valid share");
    assert_eq!(coupon.get_cash_fraction(), dec!(0.6));
    assert_eq!(coupon.get_pik_fraction(), dec!(0.4));
    for cash in [dec!(-0.25), dec!(1.25)] {
        let error = CouponType::split(cash).expect_err("invalid cash share");
        assert!(error.to_string().contains("must lie in [0, 1]"), "{error}");
    }
    assert_eq!(
        serde_json::to_value(coupon).expect("split"),
        serde_json::json!({"split":{"cash_fraction":"0.6"}})
    );
    for malformed in [
        r#"{"split":{"cash_fraction":"1.0000000000000000000000000001"}}"#,
        r#"{"split":{"cash_fraction":"0.5","pik_fraction":"0.5"}}"#,
        r#"{"split":{"cash_fraction":0.5}}"#,
    ] {
        assert!(serde_json::from_str::<CouponType>(malformed).is_err());
    }
}
