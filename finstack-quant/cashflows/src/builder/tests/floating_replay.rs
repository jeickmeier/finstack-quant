//! Fixed independent Decimal ledger references. The overnight comparisons allow
//! binary rounding in the compounded model rate before monetary restoration.

use super::*;
use crate::builder::{
    BuildPeriodsParams, FloatingLegCompounding, OvernightIndexConstraintApplication,
    ScheduleParams, ScheduleParamsInput, build_single_period,
};
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, GridMode, StubKind, Tenor};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal_macros::dec;
use time::macros::date;

fn parent(
    start: Date,
    end: Date,
    frequency: Tenor,
    day_count: DayCount,
    stub: StubKind,
) -> SchedulePeriod {
    let schedule = ScheduleParams::new(ScheduleParamsInput {
        frequency,
        day_count,
        stub,
        grid: GridMode::Natural,
        business_day_convention: BusinessDayConvention::Preceding,
        calendar_id: Some("weekends_only".into()),
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .unwrap();
    build_single_period(BuildPeriodsParams::from_schedule(
        &schedule,
        start,
        end,
        None,
        None,
        Some(true),
    ))
    .unwrap()
}

fn term() -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: None,
        spread_bp: dec!(100),
        gearing: Decimal::ONE,
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        reset_lag_days: 2,
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: FloatingLegCompounding::Simple,
        overnight_index_constraints: None,
        overnight_basis: None,
        index_day_count: None,
    }
}

fn overnight() -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        spread_bp: Decimal::ZERO,
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
        ..term()
    }
}

fn weekly_coupon(rate: FloatingRateSpec) -> CompiledFloatingCoupon {
    let period = parent(
        date!(2025 - 01 - 06),
        date!(2025 - 01 - 13),
        Tenor::quarterly(),
        DayCount::Act360,
        StubKind::ShortBack,
    );
    CompiledFloatingCoupon::compile(period, rate, CouponType::Cash, Currency::USD, None).unwrap()
}

#[test]
fn term_fixing_precedes_capture_and_only_clones_share_the_owner() {
    let period = parent(
        date!(2025 - 01 - 15),
        date!(2025 - 04 - 15),
        Tenor::quarterly(),
        DayCount::Act360,
        StubKind::ShortBack,
    );
    let compile = || {
        CompiledFloatingCoupon::compile(
            period,
            term(),
            CouponType::split(dec!(0.4)).unwrap(),
            Currency::USD,
            None,
        )
        .unwrap()
    };
    let coupon = compile();
    let foreign = compile();
    let mut state = coupon.new_state();
    let observation =
        TermObservation::from_model(&term(), Currency::USD, &period, date!(2025 - 01 - 13), 0.03)
            .unwrap();
    assert_eq!(observation.fixing_date, date!(2025 - 01 - 13));
    let mut wrong = observation.clone();
    wrong.currency = Currency::EUR;
    assert!(coupon.observe_term(&mut state, wrong).is_err());
    assert!(
        foreign
            .observe_term(&mut state, observation.clone())
            .is_err()
    );
    assert!(state.get_term_observation().is_none());
    coupon
        .observe_term(&mut state, observation.clone())
        .unwrap();
    assert!(
        coupon
            .observe_term(&mut state, observation.clone())
            .is_err()
    );
    assert!(state.get_notional().is_none());
    assert!(coupon.get_settlement(&state).is_err());
    let mut copy = state.clone();
    assert!(
        coupon
            .capture_notional(&mut copy, Money::from((0_i64, Currency::EUR)))
            .is_err()
    );
    assert!(
        coupon
            .capture_notional(&mut copy, Money::from((-1_i64, Currency::USD)))
            .is_err()
    );
    coupon
        .capture_notional(&mut copy, Money::from((0_i64, Currency::USD)))
        .unwrap();
    assert_eq!(
        coupon
            .get_settlement(&copy)
            .unwrap()
            .total_amount
            .amount_decimal(),
        Decimal::ZERO
    );
    let principal = Money::from((108_i64, Currency::USD));
    assert!(foreign.capture_notional(&mut state, principal).is_err());
    coupon
        .clone()
        .capture_notional(&mut state, principal)
        .unwrap();
    assert!(coupon.capture_notional(&mut state, principal).is_err());
    assert!(foreign.get_settlement(&state).is_err());
    for _ in 0..2 {
        let settlement = coupon.get_settlement(&state).unwrap();
        assert_eq!(settlement.term_observation.as_ref(), Some(&observation));
        assert_eq!(settlement.all_in_rate, dec!(0.04));
        assert_eq!(settlement.total_amount.amount_decimal(), dec!(1.08));
        assert_eq!(settlement.cash_amount.amount_decimal(), dec!(0.432));
        assert_eq!(settlement.pik_delta.amount_decimal(), dec!(0.648));
    }
    assert_eq!(state.get_notional(), Some(principal));
}

#[test]
fn adjusted_payment_can_precede_unadjusted_accrual_end() {
    let period = parent(
        date!(2024 - 01 - 31),
        date!(2024 - 03 - 31),
        Tenor::quarterly(),
        DayCount::Act360,
        StubKind::ShortBack,
    );
    let coupon = CompiledFloatingCoupon::compile(
        period,
        term(),
        CouponType::split(dec!(0.4)).unwrap(),
        Currency::USD,
        None,
    )
    .unwrap();
    let mut state = coupon.new_state();
    coupon
        .observe_term(
            &mut state,
            TermObservation::from_model(
                &term(),
                Currency::USD,
                &period,
                date!(2024 - 01 - 29),
                0.03,
            )
            .unwrap(),
        )
        .unwrap();
    coupon
        .capture_notional(&mut state, Money::from((100_i64, Currency::USD)))
        .unwrap();
    let settled = coupon.get_settlement(&state).unwrap();
    assert_eq!(settled.period.get_payment_date(), date!(2024 - 03 - 29));
    assert!((settled.total_amount.amount() - 0.6666666666666666).abs() < 1e-12);
}

#[test]
fn overnight_progress_is_atomic_independent_and_parent_bound() {
    let spec = FloatingRateSpec {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        index_floor_bp: Some(dec!(100)),
        index_cap_bp: Some(dec!(600)),
        spread_bp: dec!(100),
        ..overnight()
    };
    let coupon = weekly_coupon(spec.clone());
    let foreign = weekly_coupon(spec);
    let mut state = coupon.new_state();
    let middle = date!(2025 - 01 - 09);
    let end = date!(2025 - 01 - 13);
    let fixings = std::collections::BTreeMap::from([
        (date!(2025 - 01 - 06), 0.026),
        (date!(2025 - 01 - 07), 0.027),
        (date!(2025 - 01 - 08), 0.028),
        (date!(2025 - 01 - 09), 0.029),
        (date!(2025 - 01 - 10), 0.030),
    ]);
    let observed = |slice: &OvernightObservationSlice| {
        Ok((
            fixings[&slice.observation_date],
            OvernightRateSource::Observed,
        ))
    };
    assert!(
        foreign
            .advance_overnight(&mut state, middle, observed)
            .is_err()
    );
    assert!(foreign.get_overnight_prefix(&state).is_err());
    assert!(
        coupon
            .advance_overnight(&mut state, middle, |slice| {
                if slice.observation_date == date!(2025 - 01 - 07) {
                    return Err(Error::Validation("missing fixing".into()));
                }
                Ok((0.026, OvernightRateSource::Scenario))
            })
            .is_err()
    );
    assert_eq!(state.get_accrued_through(), Some(date!(2025 - 01 - 06)));
    assert_eq!(state.get_overnight_source(), None);
    coupon
        .advance_overnight(&mut state, middle, observed)
        .unwrap();
    let mut copy = state.clone();
    coupon.advance_overnight(&mut copy, end, observed).unwrap();
    assert!(coupon.get_settlement(&copy).is_err());
    assert_eq!(state.get_accrued_through(), Some(middle));
    coupon
        .capture_notional(&mut state, Money::from((108_i64, Currency::USD)))
        .unwrap();
    assert!(coupon.get_settlement(&state).is_err());
    coupon.advance_overnight(&mut state, end, observed).unwrap();
    assert!(
        coupon
            .advance_overnight(&mut state, middle, observed)
            .is_err()
    );
    let settled = coupon.get_settlement(&state).unwrap();
    assert_eq!(
        settled.overnight_source,
        Some(OvernightRateSource::Observed)
    );
    assert!(settled.term_observation.is_none());
    let raw = coupon
        .get_overnight_prefix(&state)
        .unwrap()
        .get_raw_rate()
        .unwrap();
    assert!((raw - 0.02757682986664506).abs() < 1e-12);
    assert!((settled.total_amount.amount() - 0.07891134271995462).abs() < 1e-12);
}

#[test]
fn daily_index_bounds_preserve_growth_before_final_controls() {
    use OvernightIndexConstraintApplication::{Daily, Period};
    for (application, cap, expected) in [
        (Daily, None, 0.050017860174411045),
        (Period, None, 0.05),
        (Daily, Some(dec!(500)), 0.05),
    ] {
        let coupon = weekly_coupon(FloatingRateSpec {
            index_cap_bp: Some(dec!(500)),
            all_in_cap_bp: cap,
            overnight_index_constraints: Some(application),
            ..overnight()
        });
        let mut state = coupon.new_state();
        coupon
            .capture_notional(&mut state, Money::from((100_000_000_i64, Currency::USD)))
            .unwrap();
        coupon
            .advance_overnight(&mut state, date!(2025 - 01 - 13), |_| {
                Ok((0.06, OvernightRateSource::Scenario))
            })
            .unwrap();
        let settlement = coupon.get_settlement(&state).unwrap();
        assert!((settlement.all_in_rate.to_f64().unwrap() - expected).abs() < 1e-12);
        if application == Daily && cap.is_none() {
            assert!((settlement.total_amount.amount() - 97256.95033913259).abs() < 1e-7);
        }
    }
}

#[test]
fn negative_cash_is_allowed_but_negative_capitalization_is_rejected() {
    let spec = FloatingRateSpec {
        index_floor_bp: Some(dec!(-100)),
        ..overnight()
    };
    let cash = weekly_coupon(spec.clone());
    let pik = CompiledFloatingCoupon::compile(
        *cash.get_period(),
        spec.clone(),
        CouponType::Pik,
        Currency::USD,
        None,
    )
    .unwrap();
    let bounded = weekly_coupon(FloatingRateSpec {
        all_in_floor_bp: Some(Decimal::ZERO),
        ..spec
    });
    let settle = |coupon: &CompiledFloatingCoupon| {
        let mut state = coupon.new_state();
        coupon
            .capture_notional(&mut state, Money::from((100_i64, Currency::USD)))
            .unwrap();
        coupon
            .advance_overnight(&mut state, date!(2025 - 01 - 13), |_| {
                Ok((-0.02, OvernightRateSource::Projected))
            })
            .unwrap();
        coupon.get_settlement(&state)
    };
    let result = settle(&cash).unwrap();
    assert!((result.total_amount.amount() - (-0.019443055602708415)).abs() < 1e-12);
    assert!((result.all_in_rate.to_f64().unwrap() - (-0.009999285738535757)).abs() < 1e-12);
    assert!(settle(&pik).is_err());
    assert_eq!(
        settle(&bounded).unwrap().total_amount.amount_decimal(),
        Decimal::ZERO
    );
}

#[test]
fn original_parent_prefix_retains_frequency_calendar_and_reference_dates() {
    let start = date!(2024 - 03 - 01);
    let end = date!(2024 - 06 - 01);
    let cutoff = date!(2024 - 04 - 01);
    for (basis, fraction, expected) in [
        (DayCount::Act365L, 0.25136612021857924, 423497.2677595628),
        (DayCount::ActActIsma, 0.25, 421195.652173913),
        (DayCount::Bus252, 0.2619047619047619, 416666.6666666667),
    ] {
        let period = parent(start, end, Tenor::quarterly(), basis, StubKind::ShortBack);
        let coupon =
            CompiledFloatingCoupon::compile(period, term(), CouponType::Cash, Currency::USD, None)
                .unwrap();
        assert!((coupon.get_period().get_accrual_year_fraction() - fraction).abs() < 1e-12);
        let prefix = coupon.get_period().slice(start, cutoff).unwrap();
        assert!(
            CompiledFloatingCoupon::compile(prefix, term(), CouponType::Cash, Currency::USD, None)
                .is_err()
        );
        let (total, _, _) = coupon_amount(
            Money::from((100_000_000_i64, Currency::USD)),
            dec!(0.05),
            &prefix,
            CouponType::Cash,
        )
        .unwrap();
        assert!((total.amount() - expected).abs() < 1e-7);
    }
}

#[test]
fn long_stub_uses_each_explicit_nominal_denominator() {
    let start = date!(2025 - 01 - 15);
    let period = parent(
        start,
        date!(2025 - 10 - 15),
        Tenor::semi_annual(),
        DayCount::ActActIsma,
        StubKind::LongBack,
    );
    let coupon =
        CompiledFloatingCoupon::compile(period, term(), CouponType::Cash, Currency::USD, None)
            .unwrap();
    for (day, expected) in [
        (date!(2025 - 07 - 15), 50.),
        (date!(2025 - 09 - 15), 66.84782608695652),
    ] {
        let prefix = coupon.get_period().slice(start, day).unwrap();
        let (total, _, _) = coupon_amount(
            Money::from((1000_i64, Currency::USD)),
            dec!(0.1),
            &prefix,
            CouponType::Cash,
        )
        .unwrap();
        assert!((total.amount() - expected).abs() < 1e-12);
    }
}

#[test]
fn known_zero_weekend_accrual_still_requires_an_observation() {
    // The payment on Friday precedes both weekend boundaries on a
    // weekends-only calendar. No business day contributes to this parent.
    let period = parent(
        date!(2025 - 01 - 11),
        date!(2025 - 01 - 12),
        Tenor::quarterly(),
        DayCount::Bus252,
        StubKind::ShortBack,
    );
    assert_eq!(period.get_payment_date(), date!(2025 - 01 - 10));
    assert_eq!(period.get_accrual_year_fraction(), 0.);
    let coupon =
        CompiledFloatingCoupon::compile(period, term(), CouponType::Cash, Currency::USD, None)
            .unwrap();
    let mut state = coupon.new_state();
    coupon
        .capture_notional(&mut state, Money::from((108_i64, Currency::USD)))
        .unwrap();
    assert!(coupon.get_settlement(&state).is_err());
    let obs =
        TermObservation::from_model(&term(), Currency::USD, &period, date!(2025 - 01 - 10), 0.03)
            .unwrap();
    coupon.observe_term(&mut state, obs).unwrap();
    let settled = coupon.get_settlement(&state).unwrap();
    assert_eq!(settled.all_in_rate, dec!(0.04));
    assert_eq!(settled.total_amount, Money::zero(Currency::USD));
}

#[test]
fn decimal_admission_and_amount_overflow_preserve_the_capture() {
    let period = parent(
        date!(2025 - 01 - 10),
        date!(2025 - 01 - 12),
        Tenor::quarterly(),
        DayCount::Act360,
        StubKind::ShortBack,
    );
    assert_eq!(period.get_payment_date(), period.get_accrual_start());
    let coupon =
        CompiledFloatingCoupon::compile(period, term(), CouponType::Cash, Currency::USD, None)
            .unwrap();
    let mut state = coupon.new_state();
    let stock = Money::from_decimal(Decimal::MAX, Currency::USD);
    coupon.capture_notional(&mut state, stock).unwrap();
    let as_of = date!(2025 - 01 - 10);
    for rate in [1e-80, 1e80, f64::NAN] {
        assert!(TermObservation::from_model(&term(), Currency::USD, &period, as_of, rate).is_err());
    }
    let obs = TermObservation::from_model(&term(), Currency::USD, &period, as_of, 300.).unwrap();
    coupon.observe_term(&mut state, obs.clone()).unwrap();
    assert!(coupon.get_settlement(&state).is_err());
    assert_eq!(state.get_notional(), Some(stock));
    assert_eq!(state.get_term_observation(), Some(&obs));
}

#[test]
fn published_term_replay_agrees_exactly_with_builder_cash_and_principal_rows() {
    use crate::builder::{
        AmortizationSpec, CashFlowSchedule, FloatingCouponSpec, PrincipalExchange,
    };
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::market_data::{
        context::MarketContext,
        scalars::{ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation},
    };
    let start = date!(2025 - 01 - 15);
    let end = date!(2025 - 04 - 15);
    let market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2025 - 01 - 13), 0.03)],
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    let schedule = ScheduleParams::new(ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        grid: GridMode::Natural,
        calendar_id: Some("weekends_only".into()),
        business_day_convention: BusinessDayConvention::Unadjusted,
        payment_lag_days: 2,
        adjust_accrual_dates: false,
    })
    .unwrap();
    let period = build_single_period(BuildPeriodsParams::from_schedule(
        &schedule,
        start,
        end,
        None,
        None,
        Some(true),
    ))
    .unwrap();
    let principal = Money::from((108_i64, Currency::USD));
    let kind = CouponType::split(dec!(0.4)).unwrap();
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(principal, start, start, end)
        .unwrap()
        .principal_exchange(PrincipalExchange::InitialAndFinal)
        .unwrap()
        .amortization(AmortizationSpec::None)
        .unwrap()
        .floating_cf(FloatingCouponSpec {
            rate_spec: term(),
            coupon_type: kind,
            schedule,
        })
        .unwrap();
    let generated = builder.build(Some(&market), Some(start)).unwrap();
    let coupon =
        CompiledFloatingCoupon::compile(period, term(), kind, Currency::USD, None).unwrap();
    let mut state = coupon.new_state();
    let observation =
        TermObservation::resolve(&term(), Currency::USD, &period, start, &market).unwrap();
    assert!(observation.published);
    assert!(observation.source.is_none());
    coupon.observe_term(&mut state, observation).unwrap();
    coupon.capture_notional(&mut state, principal).unwrap();
    let result = coupon.get_settlement(&state).unwrap();
    let cash = generated
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Floating)
        .unwrap();
    let pik = generated
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Pik)
        .unwrap();
    let owners = generated.get_coupon_parent_indices().unwrap();
    let owned: Vec<_> = generated
        .get_flows()
        .iter()
        .zip(owners)
        .filter_map(|(flow, parent)| parent.map(|index| (flow.get_kind(), index)))
        .collect();
    assert_eq!(owned, [(CFKind::Pik, 0), (CFKind::Floating, 0)]);
    assert_eq!(cash.get_date(), date!(2025 - 04 - 17));
    assert_eq!(pik.get_balance_date(), Some(end));
    assert_eq!(result.cash_amount.amount_decimal(), dec!(0.432));
    assert_eq!(result.pik_delta.amount_decimal(), dec!(0.648));
    assert_eq!(cash.get_amount(), result.cash_amount);
    assert_eq!(pik.get_amount(), Money::zero(Currency::USD));
    assert_eq!(pik.get_principal_delta(), Some(result.pik_delta));
}

#[test]
fn term_replay_uses_the_products_publication_adjustment_without_moving_accrual() {
    // January 1 is a SOFR holiday. The FRN's zero-lag observation is
    // adjusted to January 2. Its deposit begins two business days later.
    let start = date!(2025 - 01 - 01);
    let period = parent(
        start,
        date!(2025 - 04 - 01),
        Tenor::quarterly(),
        DayCount::Act360,
        StubKind::ShortBack,
    );
    let spec = FloatingRateSpec {
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        ..term()
    };
    assert!(
        CompiledFloatingCoupon::compile(
            period,
            spec.clone(),
            CouponType::Cash,
            Currency::USD,
            None
        )
        .is_err()
    );
    let convention = spec.get_term_market_convention().unwrap();
    let coupon =
        CompiledFloatingCoupon::compile(period, spec, CouponType::Cash, Currency::USD, convention)
            .unwrap();
    let observation = coupon
        .get_model_observation(date!(2025 - 01 - 02), 0.04)
        .unwrap();
    assert_eq!(observation.fixing_date, date!(2025 - 01 - 02));
    assert_eq!(observation.start, date!(2025 - 01 - 06));
    assert_eq!(coupon.get_period().get_accrual_start(), start);
    let mut state = coupon.new_state();
    let mut wrong = observation.clone();
    wrong.fixing_date = start;
    assert!(coupon.observe_term(&mut state, wrong).is_err());
    coupon.observe_term(&mut state, observation).unwrap();
    coupon
        .capture_notional(&mut state, Money::from((100_i64, Currency::USD)))
        .unwrap();
    assert_eq!(
        coupon
            .get_settlement(&state)
            .unwrap()
            .total_amount
            .amount_decimal(),
        dec!(1.25)
    );
}
