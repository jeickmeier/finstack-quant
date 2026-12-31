//! Floating coupon fixing, projection, compounding and settlement regressions.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_cashflows::builder::{
    CouponType, FloatingCouponSpec, FloatingRateSpec, OvernightIndexConstraintApplication,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;
use time::macros::date;

type Date = finstack_quant_core::dates::Date;

/// Build a quarterly floating coupon specification with a spread in basis points.
fn make_float_spec(spread_bp: Decimal) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    }
}

#[test]
fn term_coupon_uses_the_actual_reset_date_fixing() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::fixings::ProjectedFixing;
    use finstack_quant_core::market_data::scalars::{SeriesExtrapolation, SeriesInterpolation};
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let mut spec = make_float_spec(dec!(0.0));
    spec.rate_spec.reset_lag_days = 2;

    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base,
        &[(0.0, 0.01), (1.0, 0.08)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("ForwardCurve should succeed");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    // Monday's published fixing disagrees with both the 8% curve and
    // the issue-day observation. Only the lagged reset is contractual.
    let market = attach_fixings(market, &[(date!(2025 - 01 - 13), 0.042), (issue, 0.071)]);
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = builder
        .build(Some(&market), Some(date!(2025 - 01 - 16)))
        .expect("floating schedule should build");
    let first_float = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("expected a floating coupon");
    let reset_date = first_float
        .get_reset_date()
        .expect("floating coupon should have a reset date");
    assert_eq!(first_float.get_date(), maturity);
    assert!((first_float.get_amount().amount() - 10_500.0).abs() < 1e-8);
    let built_rate = first_float
        .get_rate()
        .expect("floating coupon should store its rate");

    assert_eq!(
        reset_date,
        Date::from_calendar_date(2025, Month::January, 13).expect("valid reset date")
    );
    assert!((built_rate - 0.042).abs() < RATE_TOLERANCE);
    let observed = schedule.get_meta().coupon_calculations[0]
        .term
        .as_ref()
        .expect("published term");
    assert!(observed.published);
    assert!(observed.model.is_none());

    // A scenario can supply the same reset via a previously frozen model.
    // It remains a model observation, without creating a fresh projection.
    let model = ProjectedFixing::new(
        "USD-SOFR-3M",
        date!(2025 - 01 - 13),
        0.039,
        base,
        "SOFR-MODEL",
    )
    .expect("retained model observation");
    let history = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(issue, 0.071)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("issue-date history")
    .with_model_fixings(vec![model.clone()])
    .expect("retained reset");
    let scenario = MarketContext::new().insert_series(history);
    let frozen = builder
        .build(Some(&scenario), Some(date!(2025 - 01 - 16)))
        .expect("frozen reset needs no curve");
    let retained = frozen.get_meta().coupon_calculations[0]
        .term
        .as_ref()
        .expect("retained term");
    assert!(!retained.published);
    assert_eq!(retained.model.as_ref(), Some(&model));
    assert_eq!(retained.rate, dec!(0.039));
    assert!(frozen.get_meta().projected_fixings.is_empty());
}

#[test]

fn a_term_rate_requires_one_explicit_method() {
    let spec = make_float_spec(dec!(0));
    let mut wire = serde_json::to_value(spec.rate_spec).unwrap();
    wire.as_object_mut().unwrap().remove("compounding");
    assert!(serde_json::from_value::<FloatingRateSpec>(wire).is_err());
}

#[test]
fn test_unpublished_floating_rate_requires_projection_curve() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(200.0));

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let result = b.build(None, None);
    assert!(
        result.is_err(),
        "an unpublished fixing requires a projection curve"
    );
}

#[test]
fn test_floating_rate_projects_index_and_spread() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(200.0));

    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        issue,
        &[(0.0, 0.03), (1.0, 0.035), (5.0, 0.04)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("ForwardCurve should succeed");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("available curve should project the coupon");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    // Independent SOFR T+2 deposits of 90, 91, 92 and 95 days. The
    // last interval spans both 3.5% and 4.125% continuous forward slopes.
    let reference = [
        (0.035153572593264924, 0.05515357259326492),
        (0.03515528399506617, 0.05515528399506617),
        (0.035156995507876945, 0.05515699550787695),
        (0.03582618762803303, 0.05582618762803303),
    ];
    assert_eq!(float_flows.len(), reference.len());
    for (cf, (expected_index, expected_rate)) in float_flows.iter().zip(reference) {
        let rate = cf.get_rate().expect("Floating should have a rate");
        let index_rate = cf
            .get_accrual()
            .as_ref()
            .and_then(|accrual| accrual.get_projected_index_rate())
            .expect("projected index rate should be stored on the flow");
        assert!((index_rate - expected_index).abs() < RATE_TOLERANCE);
        assert!((rate - expected_rate).abs() < RATE_TOLERANCE);
    }
}

/// PIK flows should carry rate and accrual_factor from the parent coupon.
#[test]
fn test_pik_flow_metadata() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // 200 bp spread => 0.02 rate with a zero index curve
    let mut spec = make_float_spec(dec!(200.0));
    spec.coupon_type = CouponType::Pik;

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&make_flat_forward_market(issue, 0.0)), Some(issue))
        .expect("zero index projection");

    let pik_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Pik)
        .collect();

    // 200 bp capitalized on each ACT/360 balance, including prior PIK.
    let reference = [
        (date!(2025 - 04 - 15), 0.25, 5000.0),
        (
            date!(2025 - 07 - 15),
            0.25277777777777777,
            5080.833333333333,
        ),
        (
            date!(2025 - 10 - 15),
            0.25555555555555554,
            5162.635370370371,
        ),
        (
            date!(2026 - 01 - 15),
            0.25555555555555554,
            5189.022173374486,
        ),
    ];
    assert_eq!(pik_flows.len(), reference.len());
    for (cf, (day, fraction, posting)) in pik_flows.iter().zip(reference) {
        assert_eq!(cf.get_date(), day);
        assert_eq!(cf.get_balance_date(), Some(day));
        assert!((cf.get_accrual_factor() - fraction).abs() < 1e-12);
        assert!((cf.get_principal_delta().expect("PIK delta").amount() - posting).abs() < 1e-8);
        let rate = cf
            .get_rate()
            .expect("PIK flow should carry rate from parent coupon");
        assert!(
            (rate - 0.02).abs() < 1e-10,
            "PIK flow rate should be 0.02 with a zero index curve, got {}",
            rate
        );
        assert!(
            cf.get_accrual_factor() > 0.0,
            "PIK flow accrual_factor should be > 0.0, got {}",
            cf.get_accrual_factor()
        );
        assert_eq!(
            cf.get_accrual()
                .as_ref()
                .and_then(|accrual| accrual.get_projected_index_rate()),
            Some(0.0)
        );
    }

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();
    assert!(
        float_flows.is_empty(),
        "100% PIK coupon should have no Floating (cash) flows"
    );
}

const RATE_TOLERANCE: f64 = 1e-10;

/// Helper: create a flat forward curve at `flat_rate` for "USD-SOFR-3M" with
/// base date `base` and Act/360.
fn make_flat_forward_market(
    base: Date,
    flat_rate: f64,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let fwd = ForwardCurve::flat("USD-SOFR-3M", base, flat_rate, DayCount::Act360)
        .expect("Flat ForwardCurve should succeed");
    MarketContext::new()
        .insert(fwd)
        .expect("insert market curve")
}

// QuantLib 1.44.1 UnitedStates::SOFR confirms open observation dates on
// 22 Jan, Apr, Jul and Oct 2024. T+2 deposits run from the 24th to the 24th
// for 91, 91, 92 and 92 days. Independent Decimal ACT/360 strips use those
// simple deposit rates and the same first-interval log slope back to Jan 22.
const TERM_450_BP: &[(Date, f64)] = &[
    (date!(2024 - 01 - 22), 1.0),
    (date!(2024 - 07 - 24), 0.9773893689151159),
    (date!(2025 - 01 - 24), 0.9552913310230577),
];
const TERM_MINUS_40_BP: &[(Date, f64)] = &[
    (date!(2024 - 01 - 22), 1.0),
    (date!(2024 - 07 - 24), 1.0020475721406352),
    (date!(2025 - 01 - 24), 1.0040993482530038),
];
const SEASONED_TERM_300_BP: &[(Date, f64)] = &[
    (date!(2025 - 06 - 15), 1.0),
    (date!(2025 - 07 - 17), 0.9973404255319149),
    (date!(2025 - 10 - 17), 0.9897523243783476),
    (date!(2026 - 01 - 20), 0.981978329271614),
];

fn deposit_market(
    curve_base: Date,
    points: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let fwd = ForwardCurve::from_dates(
        "USD-SOFR-3M",
        curve_base,
        points,
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
        None,
    )
    .expect("dated deposit curve");
    MarketContext::new()
        .insert(fwd)
        .expect("insert market curve")
}

fn attach_fixings(
    market: finstack_quant_core::market_data::context::MarketContext,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    attach_index_fixings(market, "FIXING:USD-SOFR-3M", fixings)
}

fn attach_index_fixings(
    mut market: finstack_quant_core::market_data::context::MarketContext,
    series_id: &str,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    if !fixings.is_empty() {
        let series = ScalarTimeSeries::new(
            series_id,
            fixings.to_vec(),
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixing series builds");
        market = market.insert_series(series);
    }
    market
}

// Signed coupon references are independently calculated on USD 1m,
// ACT/360, for 91, 91, 92 and 92 days. USD 1e-7 covers daily product
// and rate-conversion rounding, well below one cent.
fn assert_quarterly(schedule: &CashFlowSchedule, expected: [(f64, f64); 4]) {
    assert_quarterly_on_dates(
        schedule,
        expected,
        [
            (date!(2024 - 04 - 15), 0.25277777777777777),
            (date!(2024 - 07 - 15), 0.25277777777777777),
            (date!(2024 - 10 - 15), 0.25555555555555554),
            (date!(2025 - 01 - 15), 0.25555555555555554),
        ],
    );
}

fn assert_quarterly_22(schedule: &CashFlowSchedule, expected: [(f64, f64); 4]) {
    assert_quarterly_on_dates(
        schedule,
        expected,
        [
            (date!(2024 - 04 - 22), 0.25277777777777777),
            (date!(2024 - 07 - 22), 0.25277777777777777),
            (date!(2024 - 10 - 22), 0.25555555555555554),
            (date!(2025 - 01 - 22), 0.25555555555555554),
        ],
    );
}

fn assert_quarterly_on_dates(
    schedule: &CashFlowSchedule,
    expected: [(f64, f64); 4],
    dates: [(Date, f64); 4],
) {
    let coupons: Vec<_> = schedule.coupons().collect();
    assert_eq!(coupons.len(), expected.len());
    for ((coupon, (day, fraction)), (rate, cash)) in coupons.iter().zip(dates).zip(expected) {
        assert_eq!(coupon.get_kind(), CFKind::Floating);
        assert_eq!(coupon.get_date(), day);
        assert!((coupon.get_accrual_factor() - fraction).abs() < 1e-12);
        let actual = coupon.get_rate().expect("floating rate");
        assert!(
            (actual - rate).abs() < RATE_TOLERANCE,
            "{day} rate {actual} vs {rate}"
        );
        let amount = coupon.get_amount().amount();
        assert!(
            (amount - cash).abs() < 1e-7,
            "{day} cash {amount} vs {cash}"
        );
    }
}

/// Expected value: SOFR + 200bp, quarterly, Act/360, $1M notional.
/// Flat forward curve at 4.5%.
/// All-in rate = 4.5% + 2.0% = 6.5%
/// Each quarterly coupon ~ $1M x 0.065 x (days/360)
#[test]
fn test_floating_rate_value_sofr_200bp() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(200.0));
    let market = deposit_market(issue, TERM_450_BP);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("SOFR+200bp build should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.065, 16430.555555555555),
            (0.065, 16430.555555555555),
            (0.065, 16611.11111111111),
            (0.065, 16611.11111111111),
        ],
    );
}

/// Expected value: SOFR + 0bp. Rate should equal index rate (4.5%).
#[test]
fn test_floating_rate_value_zero_spread() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(0.0));
    let market = deposit_market(issue, TERM_450_BP);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("zero-spread build should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.045, 11375.0),
            (0.045, 11375.0),
            (0.045, 11500.0),
            (0.045, 11500.0),
        ],
    );
}

/// Expected value: gearing=1.5 on 4.5% SOFR + 200bp.
/// With gearing_includes_spread=true: rate = 1.5 * (4.5% + 2.0%) = 9.75%
#[test]
fn test_floating_rate_value_gearing_includes_spread() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0));
    spec.rate_spec.gearing = dec!(1.5);
    spec.rate_spec.gearing_includes_spread = true;

    let market = deposit_market(issue, TERM_450_BP);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("gearing (includes spread) build should succeed");

    assert_quarterly_22(
        &schedule,
        [
            (0.0975, 24645.833333333332),
            (0.0975, 24645.833333333332),
            (0.0975, 24916.666666666668),
            (0.0975, 24916.666666666668),
        ],
    );
}

/// Expected value: gearing=1.5 on 4.5% SOFR + 200bp.
/// With gearing_includes_spread=false: rate = (1.5 * 4.5%) + 2.0% = 6.75% + 2.0% = 8.75%
#[test]
fn test_floating_rate_value_gearing_excludes_spread() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0));
    spec.rate_spec.gearing = dec!(1.5);
    spec.rate_spec.gearing_includes_spread = false;

    let market = deposit_market(issue, TERM_450_BP);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("gearing (excludes spread) build should succeed");

    assert_quarterly_22(
        &schedule,
        [
            (0.0875, 22118.055555555555),
            (0.0875, 22118.055555555555),
            (0.0875, 22361.11111111111),
            (0.0875, 22361.11111111111),
        ],
    );
}

/// Index floor at 0%: negative index rates are clamped to 0.
/// Flat curve at -0.4% with floor at 0 -> all-in rate = 0% + spread.
#[test]
fn test_floating_rate_index_floor_zero() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(300.0)); // 3% spread
    spec.rate_spec.index_floor_bp = Some(dec!(0)); // index floored at 0%

    let market = make_flat_forward_market(issue, -0.004); // -0.4% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("Index floor test should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.03, 7583.333333333333),
            (0.03, 7583.333333333333),
            (0.03, 7666.666666666667),
            (0.03, 7666.666666666667),
        ],
    );
}

/// Index cap at 5%: index rate clamped to cap.
/// Flat curve at 6% with index_cap at 5% -> all-in = 5% + spread.
#[test]
fn test_floating_rate_index_cap() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0)); // 2% spread
    spec.rate_spec.index_cap_bp = Some(dec!(500)); // 5% cap on index

    let market = make_flat_forward_market(issue, 0.06); // 6% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("Index cap test should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.07, 17694.444444444445),
            (0.07, 17694.444444444445),
            (0.07, 17888.88888888889),
            (0.07, 17888.88888888889),
        ],
    );
}

/// All-in cap at 7%: total rate clamped after adding spread.
/// Flat curve at 6%, spread 200bp, cap at 7% -> uncapped = 8%, capped = 7%.
#[test]
fn test_floating_rate_all_in_cap() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0)); // 2% spread
    spec.rate_spec.all_in_cap_bp = Some(dec!(700)); // 7% all-in cap

    let market = make_flat_forward_market(issue, 0.06); // 6% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("All-in cap test should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.07, 17694.444444444445),
            (0.07, 17694.444444444445),
            (0.07, 17888.88888888889),
            (0.07, 17888.88888888889),
        ],
    );
}

/// Negative rate: USD Term SOFR at -0.40% + 300bp spread, no floor.
/// All-in rate = -0.004 + 0.03 = 0.026.
#[test]
fn test_floating_rate_negative_index_no_floor() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    // No floor, negative index rate
    let spec = make_float_spec(dec!(300.0)); // 3% spread, no floor
    let market = deposit_market(issue, TERM_MINUS_40_BP); // -0.4% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("Negative index no-floor test should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.026, 6572.222222222223),
            (0.026, 6572.222222222223),
            (0.026, 6644.444444444444),
            (0.026, 6644.444444444444),
        ],
    );
}

/// All-in floor at 1%: total rate floored after adding spread.
/// Flat curve at -2%, spread 200bp -> uncapped = -2% + 2% = 0%, but all-in floor at 1% -> rate = 1%.
#[test]
fn test_floating_rate_all_in_floor() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0)); // 2% spread
    spec.rate_spec.all_in_floor_bp = Some(dec!(100)); // 1% all-in floor

    let market = make_flat_forward_market(issue, -0.02); // -2% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("All-in floor test should succeed with flat curve");

    assert_quarterly_22(
        &schedule,
        [
            (0.01, 2527.777777777778),
            (0.01, 2527.777777777778),
            (0.01, 2555.5555555555557),
            (0.01, 2555.5555555555557),
        ],
    );
}

use finstack_quant_cashflows::builder::FloatingLegCompounding;

/// Helper: create a floating coupon spec with overnight compounding enabled.
fn make_overnight_float_spec(
    method: FloatingLegCompounding,
    spread_bp: Decimal,
) -> FloatingCouponSpec {
    let mut spec = make_float_spec(spread_bp);
    // The projection strip is shared with the term tests. Daily fixings
    // use their own index and publish on the observation date.
    spec.rate_spec.index_id = "USD-DAILY".into();
    spec.rate_spec.compounding = method;
    spec.rate_spec.overnight_index_constraints =
        Some(finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily);
    spec.rate_spec.overnight_basis = Some(DayCount::Act360);
    spec.rate_spec.fixing_calendar_id = Some("weekends_only".into());
    spec
}

// Independent Decimal controls for 4.5% continuous deposits with
// one-day and Friday three-day simple observations on ACT/360.
fn check_flat_overnight_schedule(method: FloatingLegCompounding, expected: [(f64, f64); 4]) {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");
    let spec = make_overnight_float_spec(method, dec!(200.0));
    let market = make_flat_forward_market(issue, 0.045);
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = builder
        .build(Some(&market), Some(issue))
        .expect("overnight schedule");
    assert_quarterly(&schedule, expected);
}

fn overnight_rate_from_varying_fixings(method: FloatingLegCompounding) -> f64 {
    // Monday through Friday with three days of interest on Friday's fixing.
    let issue = date!(2025 - 06 - 02);
    let maturity = date!(2025 - 06 - 09);
    let fixings = [
        (issue, 0.02),
        (date!(2025 - 06 - 03), 0.03),
        (date!(2025 - 06 - 04), 0.04),
        (date!(2025 - 06 - 05), 0.06),
        (date!(2025 - 06 - 06), 0.08),
    ];
    let market = make_market_with_fixings("FIXING:USD-DAILY", maturity, 0.09, &fixings);
    build_single_overnight_coupon(method, issue, maturity, &market, maturity)
        .expect("seasoned coupon")
}

#[test]
fn overnight_compounding_matches_daily_product() {
    let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    check_flat_overnight_schedule(
        method,
        [
            (0.06525691069563708, 16495.49687028604),
            (0.06525691069563708, 16495.49687028604),
            (0.06525974473321199, 16677.49032070973),
            (0.06525974473321199, 16677.49032070973),
        ],
    );
    let rate = overnight_rate_from_varying_fixings(method);
    let expected = 0.055731748346697536;
    assert!(
        (rate - expected).abs() < RATE_TOLERANCE,
        "{rate} vs {expected}"
    );
}

#[test]
fn overnight_simple_average_weights_calendar_days() {
    let method = FloatingLegCompounding::SimpleAverage;
    check_flat_overnight_schedule(
        method,
        [
            (0.0650052237333034, 16431.875999251693),
            (0.0650052237333034, 16431.875999251693),
            (0.06500519752551957, 16612.439367632778),
            (0.06500519752551957, 16612.439367632778),
        ],
    );
    let rate = overnight_rate_from_varying_fixings(method);
    let expected = 0.055714285714285716;
    assert!(
        (rate - expected).abs() < RATE_TOLERANCE,
        "{rate} vs {expected}"
    );
}

#[test]
fn overnight_lockout_repeats_the_preceding_fixing() {
    let method = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 };
    check_flat_overnight_schedule(
        method,
        [
            (0.0652567231737295, 16495.449468914958),
            (0.0652567231737295, 16495.449468914958),
            (0.06525955922639913, 16677.44291341311),
            (0.0652598684353432, 16677.521933476597),
        ],
    );
    let rate = overnight_rate_from_varying_fixings(method);
    // Thursday and Friday take Wednesday's rate, retaining their own weights.
    let expected = 0.03572293746918578;
    assert!(
        (rate - expected).abs() < RATE_TOLERANCE,
        "{rate} vs {expected}"
    );
}

/// ISDA 2021 observation-shift must move the observation window *before*
/// the accrual period, so rates sampled under a SONIA-style 5 BD shift
/// must differ from in-arrears rates on any non-flat forward curve.
///
/// On a steeply-rising forward curve `shifted < arrears` for every coupon
/// because the compiled observations genuinely come from `shift_days`
/// business days earlier in time.
#[test]
fn test_overnight_observation_shift_samples_pre_accrual_window() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    // Base the forward curve well before issue so both the accrual and the
    // shifted observation windows fall strictly after base_date (otherwise the
    // sampler clamps t=0 and the two windows collapse to the same rate).
    let base = Date::from_calendar_date(2023, Month::January, 15).unwrap();
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2024, Month::July, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    // Steeply rising curve: 3% at base, rising to 13% at 2Y. Any calendar-day shift
    // earlier yields a strictly lower projected rate.
    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base,
        &[
            (0.0, 0.02),
            (0.25, 0.03),
            (0.5, 0.05),
            (0.75, 0.075),
            (1.0, 0.105),
            (1.25, 0.14),
            (1.5, 0.18),
            (2.0, 0.25),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("rising forward curve builds");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    // Zero spread so the emitted rate is exactly the compounded index rate.
    let arrears_spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(0.0),
    );
    let shifted_spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 },
        dec!(0.0),
    );

    let arrears_schedule = {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(arrears_spec)
            .expect("valid floating cf");
        b.build(Some(&market), Some(base))
            .expect("in-arrears schedule builds")
    };
    let shifted_schedule = {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(shifted_spec)
            .expect("valid floating cf");
        b.build(Some(&market), Some(base))
            .expect("observation-shifted schedule builds")
    };

    let arrears_rates: Vec<f64> = arrears_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_rate().expect("Floating has a rate"))
        .collect();
    let shifted_rates: Vec<f64> = shifted_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_rate().expect("Floating has a rate"))
        .collect();

    // Both boundaries fall on Mondays. Five business days move the
    // entire strip back seven calendar days. Independent Hagan-West
    // Region I integration uses cubic Hermite log discount factors.
    let expected = [
        (
            date!(2024 - 04 - 15),
            0.2964190216218768,
            0.28853624611667644,
        ),
        (
            date!(2024 - 07 - 15),
            0.40465296516949284,
            0.39823669733460737,
        ),
    ];
    assert_eq!(arrears_rates.len(), expected.len());
    assert_eq!(shifted_rates.len(), expected.len());
    for ((day, plain, shifted), (unshifted, moved)) in expected
        .into_iter()
        .zip(arrears_schedule.coupons().zip(shifted_schedule.coupons()))
    {
        assert_eq!(unshifted.get_date(), day);
        assert_eq!(moved.get_date(), day);
        assert!((unshifted.get_rate().unwrap() - plain).abs() < RATE_TOLERANCE);
        assert!((moved.get_rate().unwrap() - shifted).abs() < RATE_TOLERANCE);
    }
    for (i, (arr, sh)) in arrears_rates
        .iter()
        .copied()
        .zip(shifted_rates.iter().copied())
        .enumerate()
    {
        assert!(
            sh < arr,
            "flow {i}: shifted rate {sh:.6} must be < in-arrears rate {arr:.6} on a rising curve"
        );
        assert!(
            (arr - sh) > 1e-4,
            "flow {i}: shift gap {gap:.6} should exceed 1 bp (arrears {arr:.6}, shifted {sh:.6})",
            gap = arr - sh
        );
    }
}

/// ARRC 2020 §2 "Lookback" must sample rates from N business days before
/// each accrual date — the rate observation is shifted but the
/// accrual-period weight is preserved.
///
/// `OvernightObservationSchedule` compiles every lookback date before rate
/// replay, so on a rising forward curve every accrual-business-day observation
/// is strictly earlier in time than its in-arrears counterpart.
#[test]
fn test_overnight_lookback_samples_pre_accrual_rates() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let base = Date::from_calendar_date(2023, Month::January, 15).unwrap();
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2024, Month::July, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base,
        &[
            (0.0, 0.02),
            (0.25, 0.03),
            (0.5, 0.05),
            (0.75, 0.075),
            (1.0, 0.105),
            (1.25, 0.14),
            (1.5, 0.18),
            (2.0, 0.25),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("rising forward curve builds");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    let arrears_spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(0.0),
    );
    let lookback_spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 5 },
        dec!(0.0),
    );

    let arrears_schedule = {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(arrears_spec)
            .expect("valid floating cf");
        b.build(Some(&market), Some(base))
            .expect("in-arrears schedule builds")
    };
    let lookback_schedule = {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(lookback_spec)
            .expect("valid floating cf");
        b.build(Some(&market), Some(base))
            .expect("lookback schedule builds")
    };

    let arrears_rates: Vec<f64> = arrears_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_rate().expect("Floating has a rate"))
        .collect();
    let lookback_rates: Vec<f64> = lookback_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_rate().expect("Floating has a rate"))
        .collect();

    // Both boundaries fall on Mondays. Five business days move the
    // entire strip back seven calendar days. Independent Hagan-West
    // Region I integration uses cubic Hermite log discount factors.
    let expected = [
        (
            date!(2024 - 04 - 15),
            0.2964190216218768,
            0.28853624611667644,
        ),
        (
            date!(2024 - 07 - 15),
            0.40465296516949284,
            0.39823669733460737,
        ),
    ];
    assert_eq!(arrears_rates.len(), expected.len());
    assert_eq!(lookback_rates.len(), expected.len());
    for ((day, plain, shifted), (unshifted, moved)) in expected
        .into_iter()
        .zip(arrears_schedule.coupons().zip(lookback_schedule.coupons()))
    {
        assert_eq!(unshifted.get_date(), day);
        assert_eq!(moved.get_date(), day);
        assert!((unshifted.get_rate().unwrap() - plain).abs() < RATE_TOLERANCE);
        assert!((moved.get_rate().unwrap() - shifted).abs() < RATE_TOLERANCE);
    }
    for (i, (arr, lb)) in arrears_rates
        .iter()
        .copied()
        .zip(lookback_rates.iter().copied())
        .enumerate()
    {
        assert!(
            lb < arr,
            "flow {i}: lookback rate {lb:.6} must be < in-arrears rate {arr:.6} on a rising curve"
        );
        assert!(
            (arr - lb) > 1e-4,
            "flow {i}: lookback gap {gap:.6} should exceed 1 bp (arrears {arr:.6}, lookback {lb:.6})",
            gap = arr - lb
        );
    }
}

/// Unpublished overnight observations require a projection curve.
#[test]
fn test_unpublished_overnight_compounding_requires_curve() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(200.0),
    );

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let result = b.build(None, None);
    assert!(
        result.is_err(),
        "Unpublished overnight observations require a projection curve"
    );
}

/// The same continuous slope implies different simple daily and quarterly quotes.
/// The Jan 22 cycle starts each deposit on a valid term publication day.
#[test]
fn daily_and_term_quotes_use_their_own_tenors_on_a_flat_curve() {
    let issue = Date::from_calendar_date(2024, Month::January, 22).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 22).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");
    let market = make_flat_forward_market(issue, 0.045);

    let mut overnight_spec =
        make_overnight_float_spec(FloatingLegCompounding::SimpleAverage, dec!(200.0));
    overnight_spec.rate_spec.index_id = "USD-SOFR".into();
    let mut b1 = CashFlowSchedule::builder();
    let _ = b1
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(overnight_spec)
        .expect("valid floating cf");
    let overnight_schedule = b1
        .build(Some(&market), Some(issue))
        .expect("Overnight build should succeed");

    let term_spec = make_float_spec(dec!(200.0));
    let mut b2 = CashFlowSchedule::builder();
    let _ = b2
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(term_spec)
        .expect("valid floating cf");
    let term_schedule = b2
        .build(Some(&market), Some(issue))
        .expect("Term rate build should succeed");

    // Simple daily averaging and a full term deposit have different
    // returns even at one continuous slope.
    assert_quarterly_22(
        &overnight_schedule,
        [
            (0.0650052237333034, 16431.875999251693),
            (0.0650052237333034, 16431.875999251693),
            (0.06500519752551957, 16612.439367632778),
            (0.06500519752551957, 16612.439367632778),
        ],
    );
    assert_quarterly_22(
        &term_schedule,
        [
            (0.06525691069563708, 16495.49687028604),
            (0.06525691069563708, 16495.49687028604),
            (0.06525974473321199, 16677.49032070973),
            (0.06525974473321199, 16677.49032070973),
        ],
    );
    let overnight_flows: Vec<_> = overnight_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();
    let term_flows: Vec<_> = term_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        overnight_flows.len(),
        term_flows.len(),
        "Both paths should produce the same number of flows"
    );

    for (i, (on, term)) in overnight_flows.iter().zip(term_flows.iter()).enumerate() {
        let on_rate = on.get_rate().expect("Overnight flow should have a rate");
        let term_rate = term.get_rate().expect("Term flow should have a rate");
        assert!(
            (on_rate - term_rate).abs() < 0.001,
            "Flow {}: overnight rate ({}) and term rate ({}) should be approximately equal for flat curve",
            i,
            on_rate,
            term_rate
        );
    }
}

/// Friday's fixing carries through Saturday and Sunday. The first period
/// keeps the two days before Monday even when the coupon starts on Saturday.
#[test]
fn test_overnight_compounding_weekend_start_no_lost_days() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    // Jan 4 2025 = Saturday, Jan 6 2025 = Monday.
    // Maturity is a Tuesday so the Monday-start schedule's quarterly anchor
    // (Sun Apr 6, rolled to Mon Apr 7 by Following) does not collide with the
    // stub period's payment date — duplicate adjusted payment dates are now a
    // hard validation error instead of silently dropping a period.
    let saturday = Date::from_calendar_date(2025, Month::January, 4).unwrap();
    let monday = Date::from_calendar_date(2025, Month::January, 6).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::April, 8).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let friday = Date::from_calendar_date(2025, Month::January, 3).unwrap();
    let fwd = ForwardCurve::flat("USD-SOFR-ON", friday, 0.05, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    let make_spec = |business_day_convention| FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-ON".into(),
            forward_curve_id: Some("USD-SOFR-ON".into()),
            spread_bp: dec!(0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            overnight_basis: Some(DayCount::Act360),
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortBack,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    // Schedule 1: Saturday start with Unadjusted BDC (accrual_start = Saturday)
    let sat_schedule = CashFlowSchedule::builder()
        .principal(init, saturday, saturday, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(make_spec(BusinessDayConvention::Unadjusted))
        .expect("valid floating cf")
        .build(Some(&market), Some(friday))
        .expect("Unadjusted Saturday start should build");

    // Schedule 2: Monday start with Following BDC (baseline)
    let mon_schedule = CashFlowSchedule::builder()
        .principal(init, monday, monday, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(make_spec(BusinessDayConvention::Following))
        .expect("valid floating cf")
        .build(Some(&market), Some(friday))
        .expect("Following Monday start should build");

    let sat_floats: Vec<_> = sat_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();
    let mon_floats: Vec<_> = mon_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    // Tabulated 5% ACT/360 deposits. Saturday carries Friday's fixing
    // for two days. The Monday leg cuts the final Friday interval at
    // Sunday and carries the remaining day in its stub.
    for (rows, expected) in [
        (
            sat_floats,
            [
                (
                    date!(2025 - 04 - 04),
                    0.05031388428997406,
                    12578.471072493516,
                ),
                (
                    date!(2025 - 04 - 08),
                    0.050013891461262616,
                    555.7099051251402,
                ),
            ],
        ),
        (
            mon_floats,
            [
                (
                    date!(2025 - 04 - 07),
                    0.05031388428997406,
                    12578.471072493516,
                ),
                (
                    date!(2025 - 04 - 08),
                    0.05001041843516802,
                    277.83565797315566,
                ),
            ],
        ),
    ] {
        assert_eq!(rows.len(), expected.len());
        for (row, (date, rate, cash)) in rows.iter().zip(expected) {
            assert_eq!(row.get_date(), date);
            assert!((row.get_rate().expect("rate") - rate).abs() < RATE_TOLERANCE);
            let actual = row.get_amount().amount();
            assert!((actual - cash).abs() < 1e-7, "{date}: {actual} vs {cash}");
        }
    }
}

/// A weekend-only stub requires the preceding business-day fixing and carries
/// that rate over its calendar weight instead of accruing at a zero index.
#[test]
fn test_weekend_only_stub_requires_and_carries_preceding_fixing() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    // [Sat 2025-01-04, Sun 2025-01-05): single stub period with no business days.
    let issue = Date::from_calendar_date(2025, Month::January, 4).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 5).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let cont_rate = 0.049996528099246346;
    let fwd = ForwardCurve::flat("USD-SOFR-ON", issue, cont_rate, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    let spec = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-ON".into(),
            forward_curve_id: Some("USD-SOFR-ON".into()),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            overnight_basis: Some(DayCount::Act360),
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let err = b
        .build(Some(&market), Some(issue))
        .expect_err("preceding historical fixing must be supplied");
    assert!(
        err.to_string().contains("2025-01-03") && err.to_string().contains("FIXING:USD-SOFR-ON"),
        "error should identify the required Friday fixing: {err}"
    );

    let friday = Date::from_calendar_date(2025, Month::January, 3).unwrap();
    let fwd = ForwardCurve::flat("USD-SOFR-ON", friday, cont_rate, DayCount::Act360).unwrap();
    let projected = b
        .build(
            Some(
                &MarketContext::new()
                    .insert(fwd)
                    .expect("insert market curve"),
            ),
            Some(friday),
        )
        .expect("Friday fixing can be projected from its base date");
    let coupon = projected
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Floating)
        .expect("one weekend coupon");
    // Saturday uses one day's weight of the Friday three-day quote.
    assert!((coupon.get_amount().amount() - 166.6859576831847).abs() < 1e-7);
}

/// A coupon whose required observation date is
/// strictly before the curve base date fails with a descriptive error naming
/// the date and index requiring historical fixings.
#[test]
fn test_seasoned_coupon_before_curve_base_errors_by_default() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Curve based mid-life: the first accrual periods start strictly before it.
    let curve_base = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let market = deposit_market(curve_base, SEASONED_TERM_300_BP);

    let spec = make_float_spec(dec!(0.0));
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");

    let err = b
        .build(Some(&market), Some(curve_base))
        .expect_err("prior publication without history must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("USD-SOFR-3M") && msg.contains("requires fixings"),
        "error should name the index and require its historical fixing: {msg}"
    );
    assert!(
        msg.contains("ScalarTimeSeries"),
        "error should identify the required fixing series: {msg}"
    );
}

/// The fixing calendar controls publication keys. With no shift, constraints or
/// spread, a fully projected coupon telescopes to the same endpoint factor.
#[test]
fn test_overnight_sampling_uses_fixing_calendar() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let base = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let issue = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::October, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base,
        &[
            (0.0, 0.02),
            (0.25, 0.03),
            (0.5, 0.05),
            (0.75, 0.075),
            (1.0, 0.105),
            (1.25, 0.14),
            (1.5, 0.18),
            (2.0, 0.25),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("rising forward curve builds");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    let build_with_fixing_cal = |fixing_calendar_id: Option<String>| {
        let mut spec = make_overnight_float_spec(
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            dec!(0.0),
        );
        spec.rate_spec.index_id = "USD-SOFR".into();
        spec.rate_spec.fixing_calendar_id = fixing_calendar_id.map(Into::into);
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(spec)
            .expect("valid floating cf");
        b.build(Some(&market), Some(base)).expect("schedule builds")
    };

    let weekends_only = build_with_fixing_cal(Some("weekends_only".to_string()));
    let usny = build_with_fixing_cal(Some("usny".to_string()));
    // The registered SOFR calendar also closes for Good Friday.
    let omitted = build_with_fixing_cal(None);
    let sofr = build_with_fixing_cal(Some("sofr".to_string()));

    let first_rate = |s: &CashFlowSchedule| {
        s.get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Floating)
            .and_then(|cf| cf.get_rate())
            .expect("first floating coupon rate")
    };

    let july_fourth = Date::from_calendar_date(2025, Month::July, 4).unwrap();
    let expects_fixing = |schedule: &CashFlowSchedule, day: Date| {
        schedule
            .get_meta()
            .projected_fixings
            .iter()
            .any(|fixing| fixing.date() == day)
    };
    assert!(expects_fixing(&weekends_only, july_fourth));
    assert!(!expects_fixing(&usny, july_fourth));
    assert!(!expects_fixing(&omitted, july_fourth));
    let good_friday = date!(2025 - 04 - 18);
    assert!(expects_fixing(&weekends_only, good_friday));
    assert!(!expects_fixing(&omitted, good_friday));
    assert_eq!(
        omitted.get_meta().projected_fixings,
        sofr.get_meta().projected_fixings
    );
    // Apr 15 to Jul 15 is a full 91-day deposit in either calendar.
    // Cubic Hermite integration of the Hagan-West forward strip.
    for schedule in [&weekends_only, &usny, &omitted, &sofr] {
        assert!((first_rate(schedule) - 0.40465296516949284).abs() < RATE_TOLERANCE);
    }
    assert!((first_rate(&weekends_only) - first_rate(&usny)).abs() < 1e-12);
}

/// An omitted fixing calendar is the index's own, never the coupon calendar.
///
/// SOFR is not published on Good Friday, 18 April 2025, although weekends-only
/// and Federal Reserve calendars are open. Thursday's fixing covers four days:
/// `(1 + 4.3%/360)(1 + 4.4%/360)(1 + 4.5%/360)(1 + 4 x 4.6%/360)`, annualized
/// over seven days on ACT/360.
#[test]
fn an_omitted_fixing_calendar_observes_the_index_on_its_own_days() {
    let (issue, maturity) = (date!(2025 - 04 - 14), date!(2025 - 04 - 21));
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (issue, 0.043),
            (date!(2025 - 04 - 15), 0.044),
            (date!(2025 - 04 - 16), 0.045),
            (date!(2025 - 04 - 17), 0.046),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = make_flat_forward_market(date!(2025 - 04 - 22), 0.09).insert_series(series);
    for coupon_calendar in ["weekends_only", "usny"] {
        let mut spec = make_overnight_float_spec(
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            dec!(0.0),
        );
        spec.rate_spec.index_id = "USD-SOFR".into();
        spec.rate_spec.fixing_calendar_id = None;
        spec.schedule
            .update(|input| input.calendar_id = Some(coupon_calendar.into()))
            .expect("valid schedule update");
        spec.schedule.set_stub(StubKind::ShortFront);
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::from((1_000_000_i64, Currency::USD)),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(spec)
            .expect("valid floating cf");
        let schedule = builder
            .build(Some(&market), Some(date!(2025 - 04 - 22)))
            .expect("published coupon");
        let rate = schedule
            .coupons()
            .next()
            .and_then(|flow| flow.get_rate())
            .expect("coupon rate");
        assert!(
            (rate - 0.045_154_800_874_858_37).abs() < RATE_TOLERANCE,
            "{coupon_calendar}: {rate}"
        );
    }
}

/// The builder and a period-by-period rate read an omitted calendar alike.
///
/// EURIBOR for a coupon starting Monday 7 July 2025 fixes two TARGET days
/// earlier, on Thursday 3 July. The coupon pays on a calendar closed on 4 July,
/// which would move the fixing to 2 July.
#[test]
fn builder_and_rate_spec_reset_on_the_same_default_calendar() {
    use finstack_quant_cashflows::builder::RateSpec;
    let (start, end) = (date!(2025 - 07 - 07), date!(2025 - 10 - 07));
    let series = ScalarTimeSeries::new(
        "FIXING:EUR-EURIBOR-3M",
        vec![
            (date!(2025 - 07 - 02), 0.020),
            (date!(2025 - 07 - 03), 0.021),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let as_of = date!(2025 - 07 - 08);
    let market = make_flat_forward_market(as_of, 0.09).insert_series(series);
    let mut spec = make_float_spec(dec!(0.0));
    spec.rate_spec.index_id = "EUR-EURIBOR-3M".into();
    spec.rate_spec.reset_lag_days = 2;
    spec.schedule
        .update(|input| input.calendar_id = Some("usny".into()))
        .expect("valid schedule update");
    let rate_spec = RateSpec::Floating(spec.rate_spec.clone());

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((1_000_000_i64, Currency::EUR)),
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
        .expect("valid floating cf");
    let schedule = builder
        .build(Some(&market), Some(as_of))
        .expect("published coupon");
    let coupon = schedule.coupons().next().expect("coupon");
    assert_eq!(coupon.get_reset_date(), Some(date!(2025 - 07 - 03)));
    assert_eq!(coupon.get_rate(), Some(0.021));
    assert_eq!(
        rate_spec
            .get_rate(Some(finstack_quant_cashflows::builder::TermRequest {
                fixing_convention: None,
                currency: finstack_quant_core::currency::Currency::EUR,
                start,
                end,
                as_of,
                market: &market
            }))
            .expect("period rate"),
        dec!(0.021)
    );
}

use finstack_quant_core::market_data::scalars::ScalarTimeSeries;

/// Helper: flat "USD-SOFR-3M" forward market plus an optional
/// historical series belonging to the contractual index.
fn make_market_with_fixings(
    series_id: &str,
    curve_base: Date,
    flat_rate: f64,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    attach_index_fixings(
        make_flat_forward_market(curve_base, flat_rate),
        series_id,
        fixings,
    )
}

// Offline daily deposit strips. Monday through Thursday settle on
// the next day and Friday settles on Monday, all quoted ACT/360.
const JUNE_9_500_BP: &[(Date, f64)] = &[
    (date!(2025 - 06 - 09), 1.0),
    (date!(2025 - 06 - 10), 0.9998611303985557),
    (date!(2025 - 06 - 11), 0.9997222800818777),
    (date!(2025 - 06 - 12), 0.9995834490472878),
    (date!(2025 - 06 - 13), 0.9994446372921083),
    (date!(2025 - 06 - 16), 0.9990283754689963),
];
const JUNE_9_400_BP: &[(Date, f64)] = &[
    (date!(2025 - 06 - 09), 1.0),
    (date!(2025 - 06 - 10), 0.9998889012331963),
    (date!(2025 - 06 - 11), 0.9997778148093286),
    (date!(2025 - 06 - 12), 0.9996667407270257),
    (date!(2025 - 06 - 13), 0.9995556789849162),
    (date!(2025 - 06 - 16), 0.9992226047833217),
];
const JUNE_2_400_BP: &[(Date, f64)] = &[
    (date!(2025 - 06 - 02), 1.0),
    (date!(2025 - 06 - 03), 0.9998889012331963),
    (date!(2025 - 06 - 04), 0.9997778148093286),
    (date!(2025 - 06 - 05), 0.9996667407270257),
    (date!(2025 - 06 - 06), 0.9995556789849162),
    (date!(2025 - 06 - 09), 0.9992226047833217),
    (date!(2025 - 06 - 10), 0.9991115923841679),
    (date!(2025 - 06 - 11), 0.9990005923183548),
    (date!(2025 - 06 - 12), 0.998889604584512),
    (date!(2025 - 06 - 13), 0.9987786291812697),
    (date!(2025 - 06 - 16), 0.9984458139099663),
];
const MAY_29_400_BP: &[(Date, f64)] = &[
    (date!(2025 - 05 - 29), 1.0),
    (date!(2025 - 05 - 30), 0.9998889012331963),
    (date!(2025 - 06 - 02), 0.9995557159945314),
    (date!(2025 - 06 - 03), 0.9994446665871329),
    (date!(2025 - 06 - 04), 0.9993336295171865),
    (date!(2025 - 06 - 05), 0.9992226047833217),
    (date!(2025 - 06 - 06), 0.9991115923841679),
    (date!(2025 - 06 - 09), 0.9987786661621139),
    (date!(2025 - 06 - 10), 0.9986677030839934),
    (date!(2025 - 06 - 11), 0.9985567523337342),
    (date!(2025 - 06 - 12), 0.9984458139099663),
    (date!(2025 - 06 - 13), 0.9983348878113206),
    (date!(2025 - 06 - 16), 0.9980022204045191),
];

fn build_single_overnight_coupon(
    method: FloatingLegCompounding,
    issue: Date,
    maturity: Date,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    let mut spec = make_overnight_float_spec(method, dec!(0.0));
    spec.schedule.set_stub(StubKind::ShortFront);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = b.build(Some(market), Some(as_of))?;
    Ok(schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .and_then(|cf| cf.get_rate())
        .expect("single overnight Floating coupon with a rate"))
}

/// Partially seasoned compounded-in-arrears coupon: the curve is based
/// mid-accrual-period and the realized stretch resolves from the
/// `FIXING:USD-DAILY` series. The expected value mixes hand-compounded realized
/// fixings (distinct from the curve rate so mixing errors are detectable)
/// with curve-projected forwards under identical `(rate, days)` weighting.
#[test]
fn test_seasoned_overnight_coupon_mixes_fixings_and_curve() {
    // Accrual [Mon 2025-06-02, Mon 2025-06-16); curve based Mon 2025-06-09.
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let curve_base = Date::from_calendar_date(2025, Month::June, 9).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 16).unwrap();

    let fixings = [
        (
            Date::from_calendar_date(2025, Month::June, 2).unwrap(),
            0.020,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 3).unwrap(),
            0.021,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 4).unwrap(),
            0.022,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 5).unwrap(),
            0.023,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 6).unwrap(),
            0.024,
        ),
    ];
    let market = attach_index_fixings(
        deposit_market(curve_base, JUNE_9_500_BP),
        "FIXING:USD-DAILY",
        &fixings,
    );

    let rate = build_single_overnight_coupon(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        issue,
        maturity,
        &market,
        curve_base,
    )
    .expect("partially seasoned compounded coupon builds from fixings + curve");

    // Realized: Mon-Thu weight 1, Fri weight 3 (weekend). Projected: curve
    // base Mon 06-09 onwards at the flat 5% (06-09 has no published fixing,
    // so t = 0 projection applies).
    let expected = 0.03630740074900928;
    assert!(
        (rate - expected).abs() < RATE_TOLERANCE,
        "seasoned compounded rate should mix realized fixings with projected forwards: \
         got {rate:.12}, expected {expected:.12}"
    );
}

/// Fully seasoned coupon: every observation precedes the curve base, so the
/// entire compounding window resolves from the fixing series.
#[test]
fn test_fully_seasoned_overnight_coupon_from_fixings_only() {
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 16).unwrap();
    // Curve based on maturity: all observations are realized history.
    let curve_base = maturity;

    let fixings = [
        (
            Date::from_calendar_date(2025, Month::June, 2).unwrap(),
            0.020,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 3).unwrap(),
            0.021,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 4).unwrap(),
            0.022,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 5).unwrap(),
            0.023,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 6).unwrap(),
            0.024,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 9).unwrap(),
            0.025,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 10).unwrap(),
            0.026,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 11).unwrap(),
            0.027,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 12).unwrap(),
            0.028,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 13).unwrap(),
            0.029,
        ),
    ];
    // Curve flat at 9% — far from every fixing, so any curve leakage is loud.
    let market = make_market_with_fixings("FIXING:USD-DAILY", curve_base, 0.09, &fixings);

    let rate = build_single_overnight_coupon(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        issue,
        maturity,
        &market,
        curve_base,
    )
    .expect("fully seasoned compounded coupon builds from fixings only");

    let expected = 0.025081925117271812;
    assert!(
        (rate - expected).abs() < RATE_TOLERANCE,
        "fully seasoned compounded rate should come from fixings only: \
         got {rate:.12}, expected {expected:.12}"
    );
}

/// A missing historical business-day fixing is rejected. Weekend and holiday
/// carry is encoded by observation weights, not by carrying across publication
/// gaps on dates where the benchmark should have fixed. An explicitly
/// projection must not replace required historical data.
#[test]
fn test_seasoned_overnight_coupon_rejects_missing_business_day_fixing() {
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 16).unwrap();
    let curve_base = maturity;

    // 2025-06-11 is intentionally absent.
    let fixings = [
        (
            Date::from_calendar_date(2025, Month::June, 2).unwrap(),
            0.020,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 3).unwrap(),
            0.021,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 4).unwrap(),
            0.022,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 5).unwrap(),
            0.023,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 6).unwrap(),
            0.024,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 9).unwrap(),
            0.025,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 10).unwrap(),
            0.026,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 12).unwrap(),
            0.028,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 13).unwrap(),
            0.029,
        ),
    ];
    let market = make_market_with_fixings("FIXING:USD-DAILY", curve_base, 0.09, &fixings);

    {
        let mut spec = make_overnight_float_spec(
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            dec!(0.0),
        );
        spec.schedule.set_stub(StubKind::ShortBack);
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(spec)
            .expect("valid floating cf");
        let err = builder
            .build(Some(&market), Some(maturity))
            .expect_err("history must contain the exact required fixing");
        assert!(
            err.to_string().contains("2025-06-11"),
            "error should identify the missing fixing date: {err}"
        );
    }
}

/// An observation exactly on the curve base date prefers a published fixing
/// over the curve's t = 0 projection.
#[test]
fn test_seasoned_overnight_coupon_prefers_fixing_on_curve_base_date() {
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let curve_base = Date::from_calendar_date(2025, Month::June, 9).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 16).unwrap();

    // The 06-09 fixing (3%) is published and differs from the curve (5%).
    let fixings = [
        (
            Date::from_calendar_date(2025, Month::June, 2).unwrap(),
            0.020,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 3).unwrap(),
            0.021,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 4).unwrap(),
            0.022,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 5).unwrap(),
            0.023,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 6).unwrap(),
            0.024,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 9).unwrap(),
            0.030,
        ),
    ];
    let market = attach_index_fixings(
        deposit_market(curve_base, JUNE_9_500_BP),
        "FIXING:USD-DAILY",
        &fixings,
    )
    .with_published_fixings(curve_base, vec!["USD-DAILY".into()])
    .unwrap();

    let rate = build_single_overnight_coupon(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        issue,
        maturity,
        &market,
        curve_base,
    )
    .expect("published same-day fixing is preferred over the curve");

    let expected = 0.03487701090787417;
    assert!(
        (rate - expected).abs() < RATE_TOLERANCE,
        "the published base-date fixing should beat the t=0 projection: \
         got {rate:.12}, expected {expected:.12}"
    );
}

/// Lockout (ARRC preceding-fixing convention) over a fully seasoned window: the cut-off
/// observation dates resolve from fixings. With constant fixings equal to a
/// flat curve, the seasoned build must match an unseasoned build of the same
/// instrument.
#[test]
fn test_seasoned_overnight_lockout_resolves_from_fixings() {
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 16).unwrap();
    let method = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 };

    // All ten business-day fixings at the constant 4%.
    let fixings: Vec<(Date, f64)> = [2, 3, 4, 5, 6, 9, 10, 11, 12, 13]
        .into_iter()
        .map(|day| {
            (
                Date::from_calendar_date(2025, Month::June, day).unwrap(),
                0.04,
            )
        })
        .collect();

    // Seasoned: curve based on maturity, whole window realized from fixings.
    let seasoned_market = make_market_with_fixings("FIXING:USD-DAILY", maturity, 0.04, &fixings);
    let seasoned =
        build_single_overnight_coupon(method, issue, maturity, &seasoned_market, maturity)
            .expect("seasoned lockout coupon resolves from fixings");

    // Unseasoned reference: same flat 4% curve based at issue, no fixings.
    let reference_market = deposit_market(issue, JUNE_2_400_BP);
    let reference =
        build_single_overnight_coupon(method, issue, maturity, &reference_market, issue)
            .expect("unseasoned lockout coupon projects from the curve");

    // Eight one-day and two three-day simple deposits at 4%.
    let expected = 0.040026994570480534;
    assert!((seasoned - expected).abs() < RATE_TOLERANCE);
    assert!((reference - expected).abs() < RATE_TOLERANCE);
    assert!(
        (seasoned - reference).abs() < RATE_TOLERANCE,
        "seasoned lockout rate {seasoned:.12} should equal the unseasoned reference \
         {reference:.12} when fixings equal the flat curve"
    );
}

/// Lookback (ARRC 2020 §2) with a seasoned window: shifted observation dates
/// before the curve base resolve from fixings. With constant fixings equal to
/// a flat curve, the seasoned build must match an unseasoned build whose
/// curve covers the full shifted window.
#[test]
fn test_seasoned_overnight_lookback_resolves_from_fixings() {
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let curve_base = Date::from_calendar_date(2025, Month::June, 9).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 16).unwrap();
    let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 };

    // 2 BD lookback shifts observations back to [Thu 2025-05-29, Wed 2025-06-11];
    // pre-base dates (05-29 .. 06-06) must resolve from fixings.
    let fixings: Vec<(Date, f64)> = [
        Date::from_calendar_date(2025, Month::May, 29).unwrap(),
        Date::from_calendar_date(2025, Month::May, 30).unwrap(),
        Date::from_calendar_date(2025, Month::June, 2).unwrap(),
        Date::from_calendar_date(2025, Month::June, 3).unwrap(),
        Date::from_calendar_date(2025, Month::June, 4).unwrap(),
        Date::from_calendar_date(2025, Month::June, 5).unwrap(),
        Date::from_calendar_date(2025, Month::June, 6).unwrap(),
    ]
    .into_iter()
    .map(|d| (d, 0.04))
    .collect();

    let seasoned_market = attach_index_fixings(
        deposit_market(curve_base, JUNE_9_400_BP),
        "FIXING:USD-DAILY",
        &fixings,
    );
    let seasoned =
        build_single_overnight_coupon(method, issue, maturity, &seasoned_market, curve_base)
            .expect("seasoned lookback coupon resolves shifted observations from fixings");

    // Unseasoned reference: flat 4% curve based before the first shifted
    // observation, no fixings required.
    let early_base = date!(2025 - 05 - 29);
    let reference_market = deposit_market(early_base, MAY_29_400_BP);
    let reference =
        build_single_overnight_coupon(method, issue, maturity, &reference_market, early_base)
            .expect("unseasoned lookback coupon projects from the curve");

    // Eight one-day and two three-day simple deposits at 4%.
    let expected = 0.040026994570480534;
    assert!((seasoned - expected).abs() < RATE_TOLERANCE);
    assert!((reference - expected).abs() < RATE_TOLERANCE);
    assert!(
        (seasoned - reference).abs() < RATE_TOLERANCE,
        "seasoned lookback rate {seasoned:.12} should equal the unseasoned reference \
         {reference:.12} when fixings equal the flat curve"
    );
}

/// A seasoned term-rate reset resolves from the exact-date fixing, and
/// gearing/spread are applied on top of the historical index rate exactly as
/// for projected rates.
#[test]
fn test_seasoned_term_reset_resolves_from_exact_fixing_with_spread_and_gearing() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Curve based mid-life: the Jan-15 and Apr-15 resets are realized history.
    let curve_base = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    let fixings = [
        (
            Date::from_calendar_date(2025, Month::January, 15).unwrap(),
            0.040,
        ),
        (
            Date::from_calendar_date(2025, Month::April, 15).unwrap(),
            0.042,
        ),
    ];
    let market = attach_fixings(deposit_market(curve_base, SEASONED_TERM_300_BP), &fixings);

    // SOFR + 100 bp, 2x gearing including spread: rate = (index + 1%) * 2.
    let mut spec = make_float_spec(dec!(100.0));
    spec.rate_spec.gearing = dec!(2.0);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = b
        .build(Some(&market), Some(curve_base))
        .expect("seasoned term resets should resolve from exact-date fixings");

    let rates: Vec<f64> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_rate().expect("rate"))
        .collect();
    assert_eq!(rates.len(), 4, "quarterly coupons over one year");

    // Historical resets: (fixing + spread) * gearing.
    assert!(
        (rates[0] - 0.10).abs() < RATE_TOLERANCE,
        "Jan-15 reset should be (4.0% fixing + 100bp) * 2: {}",
        rates[0]
    );
    assert!(
        (rates[1] - 0.104).abs() < RATE_TOLERANCE,
        "Apr-15 reset should be (4.2% fixing + 100bp) * 2: {}",
        rates[1]
    );
    // Post-base resets: projected from the flat 3% curve with the same
    // spread/gearing treatment.
    assert!((rates[2] - 0.08).abs() < RATE_TOLERANCE);
    assert!(
        (rates[3] - 0.08).abs() < RATE_TOLERANCE,
        "post-base reset should project from the curve: {}",
        rates[3]
    );
}

#[test]
fn test_term_reset_before_curve_base_uses_fixing_when_accrual_starts_on_base() {
    let issue = Date::from_calendar_date(2025, Month::June, 16).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::September, 16).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let curve_base = issue;
    let reset_date = Date::from_calendar_date(2025, Month::June, 12).unwrap();
    let market = make_market_with_fixings(
        "FIXING:USD-SOFR-3M",
        curve_base,
        0.03,
        &[(reset_date, 0.0475)],
    );

    let mut spec = make_float_spec(dec!(125.0));
    spec.rate_spec.reset_lag_days = 2;

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = b
        .build(Some(&market), Some(issue))
        .expect("reset before curve base should use exact fixing");

    let first_float = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("floating coupon");
    assert_eq!(first_float.get_reset_date(), Some(reset_date));
    let rate = first_float.get_rate().expect("rate");
    assert!(
        (rate - 0.0600).abs() < RATE_TOLERANCE,
        "expected fixed index 4.75% + 125bp spread, got {rate}"
    );
}

#[test]
fn test_overnight_index_floor_applies_to_each_daily_fixing() {
    let issue = Date::from_calendar_date(2025, Month::June, 2).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::June, 5).unwrap();
    let curve_base = maturity;
    let fixings = [
        (
            Date::from_calendar_date(2025, Month::June, 2).unwrap(),
            -0.010,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 3).unwrap(),
            0.020,
        ),
        (
            Date::from_calendar_date(2025, Month::June, 4).unwrap(),
            -0.010,
        ),
    ];
    let market = make_market_with_fixings("FIXING:USD-DAILY", curve_base, 0.00, &fixings);

    let mut spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(0.0),
    );
    spec.rate_spec.index_floor_bp = Some(dec!(0.0));
    spec.schedule.set_stub(StubKind::ShortFront);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = b
        .build(Some(&market), Some(maturity))
        .expect("overnight coupon");
    let rate = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .and_then(|cf| cf.get_rate())
        .expect("rate");

    let expected_daily_floor = 0.006666666666666667;
    assert!(
        (rate - expected_daily_floor).abs() < RATE_TOLERANCE,
        "daily index floor expected {expected_daily_floor}, got {rate}"
    );
    assert!(
        rate > 0.0,
        "period-level floor would collapse this fixture to zero"
    );
}

#[test]
fn test_term_reset_on_curve_base_projects_without_same_day_fixing() {
    let issue = Date::from_calendar_date(2025, Month::June, 16).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::September, 16).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let prior_date = Date::from_calendar_date(2025, Month::June, 13).unwrap();
    let market = attach_fixings(
        deposit_market(
            issue,
            &[
                (date!(2025 - 06 - 16), 1.0),
                (date!(2025 - 06 - 18), 0.9998333611064822),
                (date!(2025 - 09 - 18), 0.992226292861213),
            ],
        ),
        &[(prior_date, 0.0475)],
    );

    let spec = make_float_spec(dec!(0.0));
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = builder
        .build(Some(&market), Some(issue))
        .expect("a reset on the curve base should remain projectable");

    let rate = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .and_then(|cf| cf.get_rate())
        .expect("floating rate");
    assert!(
        (rate - 0.03).abs() < RATE_TOLERANCE,
        "same-day reset should project at 3%, got {rate}"
    );
}

/// A seasoned term-rate reset with a fixing series that lacks the exact reset
/// date fails even when other observations are present.
#[test]
fn test_seasoned_term_reset_missing_exact_fixing_errors() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let curve_base = Date::from_calendar_date(2025, Month::June, 15).unwrap();
    // Only the Jan-15 fixing is present; the Apr-15 reset has no observation.
    let fixings = [(
        Date::from_calendar_date(2025, Month::January, 15).unwrap(),
        0.040,
    )];
    let market = make_market_with_fixings("FIXING:USD-SOFR-3M", curve_base, 0.03, &fixings);

    {
        let spec = make_float_spec(dec!(0.0));
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(spec)
            .expect("valid floating cf");

        let err = b
            .build(Some(&market), Some(curve_base))
            .expect_err("history must contain the exact required fixing");
        let msg = err.to_string();
        assert!(
            msg.contains("USD-SOFR-3M") && msg.contains("2025-04-15"),
            "error should name the index and the missing fixing date: {msg}"
        );
    }
}

/// Equivalent curve-clock representations preserve a dated overnight quote,
/// the coupon rate, and cash paid on the index's separate ACT/360 basis.
/// Raw curve rates and knot times must both change to preserve dated growth.
#[test]
fn overnight_projection_is_invariant_to_the_curve_day_count_clock() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let issue = Date::from_calendar_date(2025, Month::January, 6).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 7).unwrap();
    for curve_day_count in [DayCount::Act360, DayCount::Act365F] {
        let curve = ForwardCurve::from_dates(
            "USD-SOFR-3M",
            issue,
            &[(issue, 1.0), (maturity, 0.9998750156230471)],
            curve_day_count,
            finstack_quant_core::math::interp::InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            None,
        )
        .expect("same dated curve in either clock");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut spec = make_overnight_float_spec(
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            dec!(0.0),
        );
        spec.rate_spec.overnight_basis = Some(DayCount::Act360);
        spec.schedule.set_stub(StubKind::ShortBack);
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(spec)
            .expect("valid floating cf");
        let schedule = builder
            .build(Some(&market), Some(issue))
            .expect("overnight coupon");
        let coupon = schedule
            .get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Floating)
            .expect("one floating coupon");
        assert!(
            (coupon.get_rate().expect("coupon rate") - 0.045).abs() < RATE_TOLERANCE,
            "curve clock {curve_day_count:?} changed the calendar-day projection"
        );
        assert!(
            (coupon.get_amount().amount() - 12_500.0).abs() < 1e-7,
            "curve clock {curve_day_count:?} changed the ACT/360 coupon cash amount"
        );
    }
}

fn make_overnight_spec_with_day_count(
    day_count: DayCount,
    overnight_basis: Option<DayCount>,
) -> FloatingCouponSpec {
    let mut spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(0.0),
    );
    spec.schedule
        .update(|input| input.day_count = day_count)
        .expect("valid schedule update");
    spec.rate_spec.overnight_basis = overnight_basis;
    spec
}

/// The basis scales the daily factors. It is not the coupon's day count.
#[test]
fn an_explicit_overnight_basis_sets_the_daily_factors() {
    let issue = date!(2024 - 01 - 15);
    let maturity = date!(2025 - 01 - 15);
    let market = make_flat_forward_market(issue, 0.05);
    // First 91 days at a continuous 5% on the ACT/360 curve.
    // Discount growth is unchanged by quote basis. A 360
    // basis with 365 accrual pays the lower contractual amount.
    for (basis, rate, amount) in [
        (DayCount::Act365F, 0.05101615911300181, 12719.09720351552),
        (DayCount::Act360, 0.05031730761830315, 12544.862995248182),
    ] {
        let schedule = CashFlowSchedule::builder()
            .principal(
                Money::from((1_000_000_i64, Currency::USD)),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(make_overnight_spec_with_day_count(
                DayCount::Act365F,
                Some(basis),
            ))
            .expect("valid floating cf")
            .build(Some(&market), Some(issue))
            .expect("overnight schedule should build");
        let coupon = schedule
            .get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Floating)
            .expect("float coupon");
        assert!((coupon.get_rate().unwrap() - rate).abs() < RATE_TOLERANCE);
        assert!((coupon.get_amount().amount() - amount).abs() < 1e-7);
    }
}

/// An index outside the registry has no quoting basis to fall back on.
#[test]
fn an_unregistered_overnight_index_needs_an_explicit_basis() {
    for day_count in [DayCount::Act360, DayCount::Act365F, DayCount::Thirty360] {
        let error = make_overnight_spec_with_day_count(day_count, None)
            .rate_spec
            .validate()
            .expect_err("the coupon day count is not the index basis")
            .to_string();
        assert!(error.contains("overnight_basis"), "{day_count:?}: {error}");
    }
}

#[test]
fn sizing_and_cash_use_the_same_published_fixing_with_and_without_payment_lag() {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::sculpting::{SculptingRequest, TargetDscrSpec, sculpt_debt};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let issue = date!(2025 - 01 - 15);
    let maturity = date!(2025 - 04 - 15);
    let rate = make_float_spec(Decimal::ZERO);
    let mut request = SculptingRequest {
        issue_date: issue,
        maturity,
        currency: Currency::USD,
        cfads: vec![(maturity, Money::from((40_000_i64, Currency::USD)))],
        cfads_alignment: Default::default(),
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Floating(rate.rate_spec),
        schedule: rate.schedule,
        periodic_fee_bp: dec!(35),
        constraints: Default::default(),
        as_of: Some(issue),
    };
    let history = attach_fixings(MarketContext::new(), &[(issue, 0.06)]);
    let known = history
        .clone()
        .with_fixings_known_through(date!(2025 - 01 - 16));
    let released = history
        .clone()
        .with_published_fixings(issue, vec!["USD-SOFR-3M".into()])
        .expect("same-day release");
    let market = known
        .clone()
        .insert(ForwardCurve::flat("USD-SOFR-3M", issue, 0.03, DayCount::Act360).expect("curve"))
        .expect("market");

    for (lag, payment) in [(0, maturity), (2, date!(2025 - 04 - 17))] {
        request
            .schedule
            .update(|input| input.payment_lag_days = lag)
            .expect("valid schedule update");
        for snapshot in [&market, &known, &released] {
            let result = sculpt_debt(&request, Some(snapshot)).expect("observed reset");
            // One USD 32,000 service discounted at 6% plus a 35 bp
            // fee for 90 ACT/360 days. Payment lag affects settlement only.
            let expected = 31499.93847668266;
            assert_eq!(result.periods.len(), 1);
            assert!((result.periods[0].fees.amount() - 27.562446167097328).abs() < 1e-8);
            assert!((result.sized_principal.amount() - expected).abs() < 1e-8);
            assert!((result.periods[0].effective_rate - 0.06).abs() < RATE_TOLERANCE);
            let coupon = result.schedule.coupons().next().expect("one term coupon");
            assert_eq!(coupon.get_date(), payment);
            assert!((coupon.get_amount().amount() - 472.4990771502399).abs() < 1e-8);
        }
    }

    // On the reset date itself an unreleased fixing leaves the forward in use.
    let unreleased = history
        .insert(ForwardCurve::flat("USD-SOFR-3M", issue, 0.03, DayCount::Act360).expect("curve"))
        .expect("market");
    let projected = sculpt_debt(&request, Some(&unreleased)).expect("projected reset");
    let simple_forward = 0.030112781778135755;
    assert!((projected.periods[0].effective_rate - simple_forward).abs() < RATE_TOLERANCE);

    request.as_of = None;
    let error = sculpt_debt(&request, Some(&unreleased)).expect_err("no valuation date");
    assert!(
        error
            .to_string()
            .contains("floating coupon on USD-SOFR-3M needs a market and an as_of date"),
        "{error}"
    );
}

#[test]
fn published_term_fixing_prices_with_no_projection_curve() {
    use finstack_quant_core::market_data::context::MarketContext;
    let (issue, maturity) = (date!(2025 - 01 - 15), date!(2025 - 04 - 15));
    let spec = make_float_spec(dec!(100));
    let market = attach_fixings(MarketContext::new(), &[(issue, 0.05)]);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).unwrap(),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let schedule = b.build(Some(&market), Some(date!(2025 - 01 - 16))).unwrap();
    let cash = schedule
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Floating)
        .unwrap()
        .get_amount()
        .amount();
    assert!((cash - 15_000.0).abs() < 1e-8);
}

#[test]
fn euribor_fixing_before_curve_origin_projects_its_spot_quarter_not_the_coupon_stub() {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    // Friday fixing is two TARGET settlement days before Tuesday spot. The
    // contractual stub ends a month later, while 3M EURIBOR matures in April.
    let spot = date!(2025 - 01 - 14);
    let maturity = date!(2025 - 04 - 14);
    let stub_end = date!(2025 - 02 - 14);
    let fixing = date!(2025 - 01 - 10);
    let curve = ForwardCurve::from_dates(
        "PROXY",
        spot,
        &[
            (spot, 1.0),
            (stub_end, 0.999),
            (maturity, 0.9852216748768474),
        ],
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Error,
        None,
    )
    .unwrap();
    let m = MarketContext::new().insert(curve).unwrap();
    let mut spec = FloatingRateSpec {
        index_id: "EUR-EURIBOR-3M".into(),
        forward_curve_id: Some("EUR-EURIBOR-3M".into()),
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: Some("target2".into()),
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };
    spec.forward_curve_id = Some("PROXY".into());
    let rate = RateSpec::Floating(spec)
        .get_rate(Some(finstack_quant_cashflows::builder::TermRequest {
            fixing_convention: None,
            currency: finstack_quant_core::currency::Currency::EUR,
            start: spot,
            end: stub_end,
            as_of: fixing,
            market: &m,
        }))
        .unwrap();
    assert!((rate.as_f64() - 0.06).abs() < 1e-13);
}

#[test]
fn friday_sofr_quotes_the_weekend_and_obeys_monday_publication() {
    use finstack_quant_cashflows::fixings::roll_fixings;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::{SeriesExtrapolation, SeriesInterpolation};
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let (fri, sat, mon) = (
        date!(2025 - 01 - 10),
        date!(2025 - 01 - 11),
        date!(2025 - 01 - 13),
    );
    let fwd = ForwardCurve::from_dates(
        "USD-SOFR",
        fri,
        &[
            (fri, 1.0),
            (sat, 0.9999444475306928),
            (mon, 0.9995002498750625),
        ],
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
        None,
    )
    .unwrap();
    let market = MarketContext::new().insert(fwd).unwrap();
    let mut spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        Decimal::ZERO,
    );
    spec.rate_spec.index_id = "USD-SOFR".into();
    spec.rate_spec.forward_curve_id = Some("USD-SOFR".into());
    spec.rate_spec.fixing_calendar_id = Some("sofr".into());
    spec.schedule.set_stub(StubKind::ShortBack);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(100_000_000.0, Currency::USD).unwrap(),
            fri,
            fri,
            sat,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    let fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(fri, 0.03)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let with_history = market.clone().insert_series(fixing);
    let cash = |s: &CashFlowSchedule| {
        s.get_flows()
            .iter()
            .find(|f| f.get_kind() == CFKind::Floating)
            .unwrap()
            .get_amount()
            .amount()
    };
    // Even an already-loaded value is unseen before Monday's publication.
    let pre = b.build(Some(&with_history), Some(mon)).unwrap();
    assert!((cash(&pre) - 16666.666666666668).abs() < 1e-6);
    let after = with_history
        .with_published_fixings(mon, vec!["USD-SOFR".into()])
        .unwrap();
    assert!((cash(&b.build(Some(&after), Some(mon)).unwrap()) - 8333.333333333334).abs() < 1e-6);
    let missing = market
        .clone()
        .with_published_fixings(mon, vec!["USD-SOFR".into()])
        .unwrap();
    assert!(b.build(Some(&missing), Some(mon)).is_err());
    let projected = b.build(Some(&market), Some(fri)).unwrap();
    assert!(
        roll_fixings(&market, &projected.get_meta().projected_fixings, fri, mon)
            .unwrap()
            .get_series("FIXING:USD-SOFR")
            .is_err()
    );
    let post_session = market
        .insert_series(
            finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .with_published_fixings(fri, vec!["USD-SOFR".into()])
        .unwrap();
    let rolled = roll_fixings(
        &post_session,
        &projected.get_meta().projected_fixings,
        fri,
        mon,
    )
    .unwrap();
    assert!(
        (rolled
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .get_value_exact(fri)
            .unwrap()
            - 0.06)
            .abs()
            < 1e-13
    );
}

#[test]
fn zero_lag_term_sofr_requires_a_publication_date_or_explicit_adjustment() {
    use finstack_quant_cashflows::builder::{RateSpec, term_reset_date};
    use finstack_quant_core::market_data::context::MarketContext;
    let holiday = date!(2024 - 01 - 15);
    let following = date!(2024 - 01 - 16);
    let maturity = date!(2024 - 04 - 15);
    let as_of = date!(2024 - 01 - 17);
    let mut spec = make_float_spec(Decimal::ZERO);
    spec.rate_spec.fixing_calendar_id = Some("usny".into());
    let market = attach_fixings(MarketContext::new(), &[(holiday, 0.99), (following, 0.05)]);
    let wednesday = date!(2025 - 04 - 16);
    let bank_calendar = finstack_quant_core::dates::calendar_by_id_strict("usny").unwrap();
    // T+2 for the Wednesday fixing skips Good Friday on the securities calendar.
    let (spot, index_maturity, _) = finstack_quant_cashflows::builder::term_index_interval(
        spec.rate_spec.index_id.as_str(),
        None,
        spec.rate_spec.index_day_count,
        wednesday,
        (
            date!(2025 - 04 - 21),
            date!(2025 - 05 - 21),
            0.08333333333333333,
        ),
        bank_calendar,
    )
    .unwrap();
    assert_eq!(
        (spot, index_maturity),
        (date!(2025 - 04 - 21), date!(2025 - 07 - 21))
    );
    let rate = RateSpec::Floating(spec.rate_spec.clone());
    let request = |start| finstack_quant_cashflows::builder::TermRequest {
        fixing_convention: None,
        currency: Currency::USD,
        start,
        end: maturity,
        as_of,
        market: &market,
    };
    assert!(
        rate.get_rate(Some(request(holiday)))
            .unwrap_err()
            .to_string()
            .contains("no publication")
    );
    assert_eq!(rate.get_rate(Some(request(following))).unwrap(), dec!(0.05));
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            holiday,
            holiday,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(spec)
        .expect("valid floating cf");
    assert!(
        builder
            .build(Some(&market), Some(as_of))
            .unwrap_err()
            .to_string()
            .contains("no publication")
    );

    // An explicit product convention moves only the fixing. The original
    // 91-day ACT/360 accrual remains unchanged through restoration.
    let schedule = builder
        .compile_plan()
        .unwrap()
        .with_term_fixing_convention(BusinessDayConvention::ModifiedFollowing)
        .unwrap()
        .project_as_of(&market, as_of)
        .expect("explicit publication adjustment");
    let wire = serde_json::to_string(&schedule).unwrap();
    let restored: CashFlowSchedule =
        serde_json::from_str(&wire).expect("retained fixing authority");
    let coupon = restored.coupons().next().expect("one term coupon");
    assert_eq!(coupon.get_reset_date(), Some(following));
    assert_eq!(
        coupon.get_accrual().as_ref().expect("coupon").get_start(),
        holiday
    );
    assert!((coupon.get_amount().amount() - 12638.888888888889).abs() < 1e-8);

    // Good Friday is a US banking business day and a CME Term SOFR nonpublication day.
    let good_friday = date!(2025 - 04 - 18);
    let reset = |convention| {
        term_reset_date(
            "USD-SOFR-3M",
            good_friday,
            0,
            Some(convention),
            Some("usny"),
        )
    };
    assert_eq!(
        reset(BusinessDayConvention::Following).unwrap(),
        date!(2025 - 04 - 21)
    );
    assert_eq!(
        reset(BusinessDayConvention::Preceding).unwrap(),
        date!(2025 - 04 - 17)
    );
    assert!(reset(BusinessDayConvention::Unadjusted).is_err());
    assert_eq!(
        term_reset_date(
            "CUSTOM",
            good_friday,
            0,
            Some(BusinessDayConvention::Unadjusted),
            Some("usny"),
        )
        .unwrap(),
        good_friday
    );
    assert_eq!(
        term_reset_date(
            "USD-SOFR-3M",
            date!(2024 - 03 - 31),
            0,
            Some(BusinessDayConvention::ModifiedFollowing),
            Some("usny")
        )
        .unwrap(),
        date!(2024 - 03 - 28)
    );
}
