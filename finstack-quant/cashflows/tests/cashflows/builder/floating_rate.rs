//! Floating coupon fixing, projection, compounding and settlement regressions.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_cashflows::builder::{
    CouponType, FloatingCouponSpec, FloatingRateSpec, OvernightIndexConstraintApplication,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

type Date = finstack_quant_core::dates::Date;

/// Build a quarterly floating coupon specification with a spread in basis points.
fn make_float_spec(spread_bp: Decimal) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    }
}

#[test]
fn term_coupon_uses_the_actual_reset_date_fixing() {
    use finstack_quant_core::market_data::context::MarketContext;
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

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            maturity,
        )
        .floating_cf(spec);
    let schedule = builder
        .build(Some(&market))
        .expect("floating schedule should build");
    let first_float = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("expected a floating coupon");
    let reset_date = first_float
        .get_reset_date()
        .expect("floating coupon should have a reset date");
    let fwd = market
        .get_forward("USD-SOFR-3M")
        .expect("forward curve should exist");
    let accrual = fwd
        .day_count()
        .year_fraction(issue, maturity, DayCountContext::default())
        .expect("valid accrual year fraction");
    let expected_rate = fwd
        .rate_between_dates(issue, maturity, accrual)
        .expect("factor projection over coupon period");
    let built_rate = first_float
        .get_rate()
        .expect("floating coupon should store its rate");

    assert_eq!(
        reset_date,
        Date::from_calendar_date(2025, Month::January, 13).expect("valid reset date")
    );
    assert!((built_rate - expected_rate).abs() < RATE_TOLERANCE);
}

#[test]
fn unresolved_multiple_resets_require_an_explicit_grid() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(0.0));
    spec.schedule.frequency = Tenor::semi_annual();
    spec.rate_spec.reset_frequency = Tenor::quarterly();

    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        issue,
        &[(0.0, 0.02), (0.25, 0.03), (0.5, 0.05), (1.0, 0.07)],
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
    let _ = b.principal(init, issue, maturity).floating_cf(spec);
    assert!(
        b.build(Some(&market)).is_err(),
        "multiple resets require explicit reset components"
    );
}

#[test]
fn test_unpublished_floating_rate_requires_projection_curve() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(200.0));

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let result = b.build(None);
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
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("available curve should project the coupon");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert!(
        !float_flows.is_empty(),
        "Should have Floating flows when curve is present"
    );

    for cf in &float_flows {
        let rate = cf.get_rate().expect("Floating should have a rate");
        let index_rate = cf
            .get_accrual()
            .as_ref()
            .and_then(|accrual| accrual.get_projected_index_rate())
            .expect("projected index rate should be stored on the flow");
        assert!(
            rate > 0.04 && rate < 0.06,
            "Rate should be ~5% (index + spread), got {}",
            rate
        );
        assert!((rate - index_rate - 0.02).abs() < 1e-10);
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
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&make_flat_forward_market(issue, 0.0)))
        .expect("zero index projection");

    let pik_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Pik)
        .collect();

    assert!(
        !pik_flows.is_empty(),
        "Should have at least one PIK flow for a 100% PIK coupon"
    );

    for cf in &pik_flows {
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

    let cont_rate = 4.0 * (flat_rate * 0.25).ln_1p();
    let fwd = ForwardCurve::flat("USD-SOFR-3M", base, cont_rate, DayCount::Act360)
        .expect("Flat ForwardCurve should succeed");
    MarketContext::new()
        .insert(fwd)
        .expect("insert market curve")
}

fn make_exact_quarterly_market(
    curve_base: Date,
    issue: Date,
    quarters: i32,
    simple_rate: f64,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::dates::{DateExt, DayCountContext};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    // Calibrate each T+2 spot-to-3M deposit to the requested simple quote,
    // independently of the unadjusted cash coupon that uses it.
    let mut nodes = std::collections::BTreeMap::from([(curve_base, 1.0)]);
    let calendar = finstack_quant_core::dates::calendar_by_id_strict("usny").unwrap();
    for q in 0..quarters {
        let fixing = issue.add_months(3 * q).unwrap();
        let spot = fixing.add_business_days(2, calendar).unwrap();
        let end = Tenor::quarterly()
            .add_to_date(
                spot,
                Some(calendar),
                BusinessDayConvention::ModifiedFollowing,
            )
            .unwrap();
        if spot < curve_base {
            continue;
        }
        let (previous_date, previous_df) = nodes
            .range(..=spot)
            .next_back()
            .map(|(&d, &v)| (d, v))
            .unwrap();
        let prior = (spot - previous_date).whole_days() as f64 / 360.0;
        let spot_df = previous_df / (1.0 + simple_rate * prior);
        nodes.insert(spot, spot_df);
        let alpha = DayCount::Act360
            .year_fraction(spot, end, DayCountContext::default())
            .unwrap();
        nodes.insert(end, spot_df / (1.0 + simple_rate * alpha));
    }
    let points: Vec<_> = nodes.into_iter().collect();
    let fwd = ForwardCurve::from_dates(
        "USD-SOFR-3M",
        curve_base,
        &points,
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
        None,
    )
    .expect("Exact quarterly ForwardCurve should succeed");
    MarketContext::new()
        .insert(fwd)
        .expect("insert market curve")
}

fn attach_fixings(
    mut market: finstack_quant_core::market_data::context::MarketContext,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    if !fixings.is_empty() {
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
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

/// Golden value: SOFR + 200bp, quarterly, Act/360, $1M notional.
/// Flat forward curve at 4.5%.
/// All-in rate = 4.5% + 2.0% = 6.5%
/// Each quarterly coupon ~ $1M x 0.065 x (days/360)
#[test]
fn test_floating_rate_golden_sofr_200bp() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(200.0));
    let market = make_exact_quarterly_market(issue, issue, 4, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Golden SOFR+200bp build should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    let expected_rate = 0.065; // 4.5% index + 2.0% spread

    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (SOFR 4.5% + 200bp), got {}",
            i,
            expected_rate,
            rate
        );

        // Coupon amount = notional * rate * accrual_factor
        // For quarterly Act/360, accrual_factor ~ days_in_period / 360
        // Each quarter has ~90-92 days, so accrual ~ 0.25
        // Expected coupon ~ 1_000_000 * 0.065 * 0.25 ~ $16,250
        let amount = cf.get_amount().amount().abs();
        assert!(
            amount > 15_000.0 && amount < 18_500.0,
            "Flow {}: coupon amount should be ~$16,250 (within bounds), got {:.2}",
            i,
            amount
        );

        let expected_amount = notional * expected_rate * cf.get_accrual_factor();
        assert!(
            (amount - expected_amount).abs() < 1.0,
            "Flow {}: amount {:.2} should match rate * notional * accrual ({:.2})",
            i,
            amount,
            expected_amount
        );
    }
}

/// Golden value: SOFR + 0bp. Rate should equal index rate (4.5%).
#[test]
fn test_floating_rate_golden_zero_spread() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_float_spec(dec!(0.0));
    let market = make_exact_quarterly_market(issue, issue, 4, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Golden zero-spread build should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    let expected_rate = 0.045; // Index rate only, no spread

    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be exactly {} (index only, zero spread), got {}",
            i,
            expected_rate,
            rate
        );

        // Coupon amount = notional * 0.045 * accrual ~ $11,250 per quarter
        let amount = cf.get_amount().amount().abs();
        let expected_amount = notional * expected_rate * cf.get_accrual_factor();
        assert!(
            (amount - expected_amount).abs() < 1.0,
            "Flow {}: amount {:.2} should match rate * notional * accrual ({:.2})",
            i,
            amount,
            expected_amount
        );
    }
}

/// Golden value: gearing=1.5 on 4.5% SOFR + 200bp.
/// With gearing_includes_spread=true: rate = 1.5 * (4.5% + 2.0%) = 9.75%
#[test]
fn test_floating_rate_golden_gearing_includes_spread() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0));
    spec.rate_spec.gearing = dec!(1.5);
    spec.rate_spec.gearing_includes_spread = true;

    let market = make_exact_quarterly_market(issue, issue, 4, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Golden gearing (includes spread) build should succeed");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    // gearing_includes_spread=true: (index + spread) * gearing
    // = (0.045 + 0.02) * 1.5 = 0.065 * 1.5 = 0.0975
    let expected_rate = 0.0975;

    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (1.5 * (4.5% + 2%)), got {}",
            i,
            expected_rate,
            rate
        );

        let amount = cf.get_amount().amount().abs();
        let expected_amount = notional * expected_rate * cf.get_accrual_factor();
        assert!(
            (amount - expected_amount).abs() < 1.0,
            "Flow {}: amount {:.2} should match rate * notional * accrual ({:.2})",
            i,
            amount,
            expected_amount
        );
    }
}

/// Golden value: gearing=1.5 on 4.5% SOFR + 200bp.
/// With gearing_includes_spread=false: rate = (1.5 * 4.5%) + 2.0% = 6.75% + 2.0% = 8.75%
#[test]
fn test_floating_rate_golden_gearing_excludes_spread() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0));
    spec.rate_spec.gearing = dec!(1.5);
    spec.rate_spec.gearing_includes_spread = false;

    let market = make_exact_quarterly_market(issue, issue, 4, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Golden gearing (excludes spread) build should succeed");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    // gearing_includes_spread=false (affine): (index * gearing) + spread
    // = (0.045 * 1.5) + 0.02 = 0.0675 + 0.02 = 0.0875
    let expected_rate = 0.0875;

    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (1.5 * 4.5% + 2%), got {}",
            i,
            expected_rate,
            rate
        );

        let amount = cf.get_amount().amount().abs();
        let expected_amount = notional * expected_rate * cf.get_accrual_factor();
        assert!(
            (amount - expected_amount).abs() < 1.0,
            "Flow {}: amount {:.2} should match rate * notional * accrual ({:.2})",
            i,
            amount,
            expected_amount
        );
    }

    // Standard (includes spread): 0.0975
    // Affine (excludes spread): 0.0875
    // Difference = spread * (gearing - 1) = 0.02 * 0.5 = 0.01
    let standard_rate = 0.0975;
    let affine_rate = expected_rate;
    let expected_diff = 0.02 * (1.5 - 1.0); // spread * (gearing - 1) = 0.01
    assert!(
        ((standard_rate - affine_rate) - expected_diff).abs() < RATE_TOLERANCE,
        "Difference between standard and affine should be spread*(gearing-1) = {}, got {}",
        expected_diff,
        standard_rate - affine_rate
    );
}

/// Index floor at 0%: negative index rates are clamped to 0.
/// Flat curve at -0.4% with floor at 0 -> all-in rate = 0% + spread.
#[test]
fn test_floating_rate_index_floor_zero() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(300.0)); // 3% spread
    spec.rate_spec.index_floor_bp = Some(dec!(0)); // index floored at 0%

    let market = make_flat_forward_market(issue, -0.004); // -0.4% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Index floor test should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert!(
        !float_flows.is_empty(),
        "Should have at least one Floating flow"
    );

    // Index = -0.4%, floored at 0% -> eff_index = 0%
    // all-in = (0% + 3%) * 1.0 = 3% = 0.03
    let expected_rate = 0.03;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (index floored at 0% + 300bp spread), got {}",
            i,
            expected_rate,
            rate
        );
    }
}

/// Index cap at 5%: index rate clamped to cap.
/// Flat curve at 6% with index_cap at 5% -> all-in = 5% + spread.
#[test]
fn test_floating_rate_index_cap() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0)); // 2% spread
    spec.rate_spec.index_cap_bp = Some(dec!(500)); // 5% cap on index

    let market = make_flat_forward_market(issue, 0.06); // 6% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Index cap test should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert!(
        !float_flows.is_empty(),
        "Should have at least one Floating flow"
    );

    // Index = 6%, capped at 5% -> eff_index = 5%
    // all-in = (5% + 2%) * 1.0 = 7% = 0.07
    let expected_rate = 0.07;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (index capped at 5% + 200bp spread), got {}",
            i,
            expected_rate,
            rate
        );
    }
}

/// All-in cap at 7%: total rate clamped after adding spread.
/// Flat curve at 6%, spread 200bp, cap at 7% -> uncapped = 8%, capped = 7%.
#[test]
fn test_floating_rate_all_in_cap() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0)); // 2% spread
    spec.rate_spec.all_in_cap_bp = Some(dec!(700)); // 7% all-in cap

    let market = make_flat_forward_market(issue, 0.06); // 6% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("All-in cap test should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert!(
        !float_flows.is_empty(),
        "Should have at least one Floating flow"
    );

    // Uncapped = 6% + 2% = 8%, but all-in cap at 7% -> rate = 0.07
    let expected_rate = 0.07;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (all-in capped at 7%), got {}",
            i,
            expected_rate,
            rate
        );
    }
}

/// Negative rate: EUR EURIBOR at -0.40% + 300bp spread, no floor.
/// All-in rate = -0.004 + 0.03 = 0.026.
#[test]
fn test_floating_rate_negative_index_no_floor() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    // No floor, negative index rate
    let spec = make_float_spec(dec!(300.0)); // 3% spread, no floor
    let market = make_exact_quarterly_market(issue, issue, 4, -0.004); // -0.4% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Negative index no-floor test should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert!(
        !float_flows.is_empty(),
        "Should have at least one Floating flow"
    );

    // No floor: index = -0.4%, spread = 3%
    // all-in = (-0.004 + 0.03) * 1.0 = 0.026
    let expected_rate = 0.026;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (negative index -0.4% + 300bp spread, no floor), got {}",
            i,
            expected_rate,
            rate
        );
    }
}

/// All-in floor at 1%: total rate floored after adding spread.
/// Flat curve at -2%, spread 200bp -> uncapped = -2% + 2% = 0%, but all-in floor at 1% -> rate = 1%.
#[test]
fn test_floating_rate_all_in_floor() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let mut spec = make_float_spec(dec!(200.0)); // 2% spread
    spec.rate_spec.all_in_floor_bp = Some(dec!(100)); // 1% all-in floor

    let market = make_flat_forward_market(issue, -0.02); // -2% flat curve

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("All-in floor test should succeed with flat curve");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert!(
        !float_flows.is_empty(),
        "Should have at least one Floating flow"
    );

    // Unfloored = -2% + 2% = 0%, but all-in floor at 1% -> rate = 0.01
    let expected_rate = 0.01;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < RATE_TOLERANCE,
            "Flow {}: rate should be {} (all-in floored at 1%), got {}",
            i,
            expected_rate,
            rate
        );
    }
}

use finstack_quant_cashflows::builder::FloatingLegCompounding;

/// Helper: create a floating coupon spec with overnight compounding enabled.
fn make_overnight_float_spec(
    method: FloatingLegCompounding,
    spread_bp: Decimal,
) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: Some(method),
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    }
}

/// Overnight compounding (CompoundedInArrears) with a flat curve should produce
/// approximately the same rate as the flat forward rate.
///
/// With a flat curve at 4.5%, daily compounding produces a rate very close to 4.5%
/// (the compounding effect on such small daily increments is negligible).
/// All-in rate = ~4.5% + 2% spread = ~6.5%.
#[test]
fn test_overnight_compounding_flat_curve() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(200.0), // 200 bp spread
    );
    let market = make_flat_forward_market(issue, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Overnight compounding with flat curve should succeed");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    // Flat curve: compounded rate is very close to the flat rate (4.5%).
    // All-in = ~4.5% + 2% = ~6.5%.
    // Allow a small tolerance for compounding effects on flat curve.
    let expected_rate = 0.065;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < 0.001,
            "Flow {}: overnight compounded rate should be ~{} (flat 4.5% + 200bp), got {}",
            i,
            expected_rate,
            rate
        );

        let amount = cf.get_amount().amount().abs();
        let expected_amount = notional * rate * cf.get_accrual_factor();
        assert!(
            (amount - expected_amount).abs() < 1.0,
            "Flow {}: amount {:.2} should match rate * notional * accrual ({:.2})",
            i,
            amount,
            expected_amount
        );
    }
}

/// Simple average should produce an identical rate to the flat forward rate.
///
/// With a flat curve at 4.5%, the simple average of daily rates is exactly 4.5%.
/// All-in rate = 4.5% + 2% spread = 6.5%.
#[test]
fn test_overnight_simple_average_flat() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_overnight_float_spec(
        FloatingLegCompounding::SimpleAverage,
        dec!(200.0), // 200 bp spread
    );
    let market = make_flat_forward_market(issue, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Overnight simple average with flat curve should succeed");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    // Simple average of a flat rate == that flat rate.
    // All-in = 4.5% + 2% = 6.5%.
    let expected_rate = 0.065;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < 0.001,
            "Flow {}: simple average rate should be ~{} (flat 4.5% + 200bp), got {}",
            i,
            expected_rate,
            rate
        );
    }
}

/// Overnight compounding with lockout on a flat curve should produce
/// approximately the same rate as the flat forward rate.
#[test]
fn test_overnight_lockout_flat_curve() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");

    let spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        dec!(200.0),
    );
    let market = make_flat_forward_market(issue, 0.045);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let schedule = b
        .build(Some(&market))
        .expect("Overnight lockout with flat curve should succeed");

    let float_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .collect();

    assert_eq!(
        float_flows.len(),
        4,
        "Expected 4 quarterly Floating flows, got {}",
        float_flows.len()
    );

    // Lockout on a flat curve has no effect — rate is still ~4.5% + 2% = 6.5%.
    let expected_rate = 0.065;
    for (i, cf) in float_flows.iter().enumerate() {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - expected_rate).abs() < 0.001,
            "Flow {}: lockout rate should be ~{} (flat 4.5% + 200bp), got {}",
            i,
            expected_rate,
            rate
        );
    }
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
        let _ = b.principal(init, issue, maturity).floating_cf(arrears_spec);
        b.build(Some(&market)).expect("in-arrears schedule builds")
    };
    let shifted_schedule = {
        let mut b = CashFlowSchedule::builder();
        let _ = b.principal(init, issue, maturity).floating_cf(shifted_spec);
        b.build(Some(&market))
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

    assert_eq!(
        arrears_rates.len(),
        shifted_rates.len(),
        "both schedules produce the same number of Floating flows"
    );
    assert!(
        !arrears_rates.is_empty(),
        "schedule emits at least one coupon"
    );

    // On a rising curve, every shifted coupon must be strictly below the
    // in-arrears coupon for the same period. A non-trivial gap (> 1 bp)
    // proves the observation window actually moved — not just a floating
    // point rounding difference.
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
        let _ = b.principal(init, issue, maturity).floating_cf(arrears_spec);
        b.build(Some(&market)).expect("in-arrears schedule builds")
    };
    let lookback_schedule = {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(init, issue, maturity)
            .floating_cf(lookback_spec);
        b.build(Some(&market)).expect("lookback schedule builds")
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

    assert_eq!(arrears_rates.len(), lookback_rates.len(), "same schedule");
    assert!(
        !arrears_rates.is_empty(),
        "schedule emits at least one coupon"
    );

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
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let result = b.build(None);
    assert!(
        result.is_err(),
        "Unpublished overnight observations require a projection curve"
    );
}

/// Overnight compounding should produce the same result as the term rate path
/// when the curve is flat (verifying both paths converge for simple cases).
#[test]
fn test_overnight_vs_term_rate_flat_curve_equivalence() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");
    let market = make_flat_forward_market(issue, 0.045);

    let overnight_spec =
        make_overnight_float_spec(FloatingLegCompounding::SimpleAverage, dec!(200.0));
    let mut b1 = CashFlowSchedule::builder();
    let _ = b1
        .principal(init, issue, maturity)
        .floating_cf(overnight_spec);
    let overnight_schedule = b1
        .build(Some(&market))
        .expect("Overnight build should succeed");

    let term_spec = make_float_spec(dec!(200.0));
    let mut b2 = CashFlowSchedule::builder();
    let _ = b2.principal(init, issue, maturity).floating_cf(term_spec);
    let term_schedule = b2
        .build(Some(&market))
        .expect("Term rate build should succeed");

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

/// Verifies that overnight compounding correctly accounts for non-business days
/// at the start of an accrual period (e.g., accrual_start on a Saturday).
///
/// Jan 4, 2025 is a Saturday. Using Unadjusted BDC preserves this as the raw
/// accrual start. The fix ensures the Saturday and Sunday (2 days) before the
/// first business day (Monday Jan 6) are assigned to Monday's fixing weight,
/// so no accrual days are lost.
///
/// We build two schedules — one starting Saturday (Unadjusted), one starting
/// Monday (Following) — and verify they produce approximately equal coupons.
/// Without the fix, the Saturday-start schedule would lose 2 days of accrual.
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
            forward_curve_id: "USD-SOFR-ON".into(),
            spread_bp: dec!(0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortBack,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    };

    // Schedule 1: Saturday start with Unadjusted BDC (accrual_start = Saturday)
    let sat_schedule = CashFlowSchedule::builder()
        .principal(init, saturday, maturity)
        .floating_cf(make_spec(BusinessDayConvention::Unadjusted))
        .build(Some(&market))
        .expect("Unadjusted Saturday start should build");

    // Schedule 2: Monday start with Following BDC (baseline)
    let mon_schedule = CashFlowSchedule::builder()
        .principal(init, monday, maturity)
        .floating_cf(make_spec(BusinessDayConvention::Following))
        .build(Some(&market))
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

    assert!(
        !sat_floats.is_empty(),
        "Saturday schedule should have float flows"
    );
    assert!(
        !mon_floats.is_empty(),
        "Monday schedule should have float flows"
    );

    // Both should produce ~5% rate on a flat curve
    for cf in &sat_floats {
        let rate = cf.get_rate().expect("Floating should have a rate");
        assert!(
            (rate - 0.05).abs() < 0.002,
            "Saturday-start overnight rate should be ~5%, got {:.6}",
            rate
        );
    }

    // The Saturday schedule covers 2 extra calendar days (Sat+Sun) at the start.
    // With the fix, these days are assigned to Monday's fixing, so the total
    // coupon for the Saturday schedule should be >= the Monday schedule.
    let sat_total: f64 = sat_floats.iter().map(|cf| cf.get_amount().amount()).sum();
    let mon_total: f64 = mon_floats.iter().map(|cf| cf.get_amount().amount()).sum();

    assert!(
        sat_total >= mon_total * 0.99,
        "Saturday-start total ({:.2}) should not be materially less than Monday-start ({:.2}); \
         lost weekend days would cause a shortfall",
        sat_total,
        mon_total,
    );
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

    let cont_rate = 360.0 * (0.05_f64 / 360.0).ln_1p();
    let fwd = ForwardCurve::flat("USD-SOFR-ON", issue, cont_rate, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve");

    let spec = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-ON".into(),
            forward_curve_id: "USD-SOFR-ON".into(),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortFront,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);
    let err = b
        .build(Some(&market))
        .expect_err("preceding historical fixing must be supplied");
    assert!(
        err.to_string().contains("2025-01-03") && err.to_string().contains("FIXING:USD-SOFR-ON"),
        "error should identify the required Friday fixing: {err}"
    );

    let friday = Date::from_calendar_date(2025, Month::January, 3).unwrap();
    let fwd = ForwardCurve::flat("USD-SOFR-ON", friday, cont_rate, DayCount::Act360).unwrap();
    let projected = b
        .build(Some(
            &MarketContext::new()
                .insert(fwd)
                .expect("insert market curve"),
        ))
        .expect("Friday fixing can be projected from its base date");
    let coupon = projected
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Floating)
        .expect("one weekend coupon");
    let fri_quote = (cont_rate * 3.0 / 360.0).exp_m1() * 360.0 / 3.0;
    assert!((coupon.get_amount().amount() - 1_000_000.0 * (fri_quote + 0.01) / 360.0).abs() < 1e-7);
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
    let market = make_exact_quarterly_market(curve_base, issue, 4, 0.03);

    let spec = make_float_spec(dec!(0.0));
    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);

    let err = b
        .build(Some(&market))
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
        spec.rate_spec.fixing_calendar_id = fixing_calendar_id.map(Into::into);
        let mut b = CashFlowSchedule::builder();
        let _ = b.principal(init, issue, maturity).floating_cf(spec);
        b.build(Some(&market)).expect("schedule builds")
    };

    let weekends_only = build_with_fixing_cal(None);
    let usny = build_with_fixing_cal(Some("usny".to_string()));

    let first_rate = |s: &CashFlowSchedule| {
        s.get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Floating)
            .and_then(|cf| cf.get_rate())
            .expect("first floating coupon rate")
    };

    let july_fourth = Date::from_calendar_date(2025, Month::July, 4).unwrap();
    let expects_fixing = |schedule: &CashFlowSchedule| {
        schedule
            .get_meta()
            .projected_fixings
            .iter()
            .any(|fixing| fixing.date == july_fourth)
    };
    assert!(expects_fixing(&weekends_only));
    assert!(!expects_fixing(&usny));
    assert!((first_rate(&weekends_only) - first_rate(&usny)).abs() < 1e-12);
}

use finstack_quant_core::market_data::scalars::ScalarTimeSeries;

/// Helper: flat "USD-SOFR-3M" forward market plus an optional
/// `FIXING:USD-SOFR-3M` historical fixing series.
fn make_market_with_fixings(
    curve_base: Date,
    flat_rate: f64,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    attach_fixings(make_flat_forward_market(curve_base, flat_rate), fixings)
}

fn make_exact_overnight_market_with_fixings(
    curve_base: Date,
    end: Date,
    flat_rate: f64,
    fixings: &[(Date, f64)],
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    use finstack_quant_core::dates::{DateExt, WEEKENDS_ONLY};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let mut next = curve_base;
    let mut factor = 1.0;
    let mut points = vec![(next, factor)];
    while next <= end {
        let following = next.add_business_days(1, &WEEKENDS_ONLY).unwrap();
        factor /= 1.0 + flat_rate * (following - next).whole_days() as f64 / 360.0;
        points.push((following, factor));
        next = following;
    }
    let fwd = ForwardCurve::from_dates(
        "USD-SOFR-3M",
        curve_base,
        &points,
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
        None,
    )
    .unwrap();
    attach_fixings(
        MarketContext::new()
            .insert(fwd)
            .expect("insert market curve"),
        fixings,
    )
}

/// Helper: ISDA 2021 compounded-in-arrears expectation over `(rate, days)`
/// pairs with an Act/360 compounding basis.
fn expected_compounded(rates_weights: &[(f64, u32)], total_days: u32) -> f64 {
    let mut product = 1.0;
    for &(rate, days) in rates_weights {
        product *= 1.0 + rate * f64::from(days) / 360.0;
    }
    (product - 1.0) * 360.0 / f64::from(total_days)
}

/// Helper: single-period overnight schedule [issue, maturity) and the emitted
/// Floating rate.
fn build_single_overnight_coupon(
    method: FloatingLegCompounding,
    issue: Date,
    maturity: Date,
    market: &finstack_quant_core::market_data::context::MarketContext,
) -> finstack_quant_core::Result<f64> {
    let mut spec = make_overnight_float_spec(method, dec!(0.0));
    spec.schedule.stub = StubKind::ShortFront;

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            maturity,
        )
        .floating_cf(spec);
    let schedule = b.build(Some(market))?;
    Ok(schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .and_then(|cf| cf.get_rate())
        .expect("single overnight Floating coupon with a rate"))
}

/// Partially seasoned compounded-in-arrears coupon: the curve is based
/// mid-accrual-period and the realized stretch resolves from the
/// `FIXING:USD-SOFR-3M` series. Golden value mixes hand-compounded realized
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
    let market = make_exact_overnight_market_with_fixings(curve_base, maturity, 0.05, &fixings);

    let rate = build_single_overnight_coupon(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        issue,
        maturity,
        &market,
    )
    .expect("partially seasoned compounded coupon builds from fixings + curve");

    // Realized: Mon-Thu weight 1, Fri weight 3 (weekend). Projected: curve
    // base Mon 06-09 onwards at the flat 5% (06-09 has no published fixing,
    // so t = 0 projection applies).
    let expected = expected_compounded(
        &[
            (0.020, 1),
            (0.021, 1),
            (0.022, 1),
            (0.023, 1),
            (0.024, 3),
            (0.05, 1),
            (0.05, 1),
            (0.05, 1),
            (0.05, 1),
            (0.05, 3),
        ],
        14,
    );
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
    let market = make_market_with_fixings(curve_base, 0.09, &fixings);

    let rate = build_single_overnight_coupon(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        issue,
        maturity,
        &market,
    )
    .expect("fully seasoned compounded coupon builds from fixings only");

    let expected = expected_compounded(
        &[
            (0.020, 1),
            (0.021, 1),
            (0.022, 1),
            (0.023, 1),
            (0.024, 3),
            (0.025, 1),
            (0.026, 1),
            (0.027, 1),
            (0.028, 1),
            (0.029, 3),
        ],
        14,
    );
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
    let market = make_market_with_fixings(curve_base, 0.09, &fixings);

    {
        let mut spec = make_overnight_float_spec(
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            dec!(0.0),
        );
        spec.schedule.stub = StubKind::ShortBack;
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                issue,
                maturity,
            )
            .floating_cf(spec);
        let err = builder
            .build(Some(&market))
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
    let market = make_exact_overnight_market_with_fixings(curve_base, maturity, 0.05, &fixings)
        .with_published_fixings(curve_base, vec!["USD-SOFR-3M".into()])
        .unwrap();

    let rate = build_single_overnight_coupon(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        issue,
        maturity,
        &market,
    )
    .expect("published same-day fixing is preferred over the curve");

    let expected = expected_compounded(
        &[
            (0.020, 1),
            (0.021, 1),
            (0.022, 1),
            (0.023, 1),
            (0.024, 3),
            (0.030, 1), // published fixing on the curve base date
            (0.05, 1),
            (0.05, 1),
            (0.05, 1),
            (0.05, 3),
        ],
        14,
    );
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
    let seasoned_market = make_market_with_fixings(maturity, 0.04, &fixings);
    let seasoned = build_single_overnight_coupon(method, issue, maturity, &seasoned_market)
        .expect("seasoned lockout coupon resolves from fixings");

    // Unseasoned reference: same flat 4% curve based at issue, no fixings.
    let reference_market = make_exact_overnight_market_with_fixings(issue, maturity, 0.04, &[]);
    let reference = build_single_overnight_coupon(method, issue, maturity, &reference_market)
        .expect("unseasoned lockout coupon projects from the curve");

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

    let seasoned_market =
        make_exact_overnight_market_with_fixings(curve_base, maturity, 0.04, &fixings);
    let seasoned = build_single_overnight_coupon(method, issue, maturity, &seasoned_market)
        .expect("seasoned lookback coupon resolves shifted observations from fixings");

    // Unseasoned reference: flat 4% curve based before the first shifted
    // observation, no fixings required.
    let reference_market = make_exact_overnight_market_with_fixings(
        Date::from_calendar_date(2025, Month::May, 29).unwrap(),
        maturity,
        0.04,
        &[],
    );
    let reference = build_single_overnight_coupon(method, issue, maturity, &reference_market)
        .expect("unseasoned lookback coupon projects from the curve");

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
    let market = attach_fixings(
        make_exact_quarterly_market(curve_base, issue, 4, 0.03),
        &fixings,
    );

    // SOFR + 100 bp, 2x gearing including spread: rate = (index + 1%) * 2.
    let mut spec = make_float_spec(dec!(100.0));
    spec.rate_spec.gearing = dec!(2.0);

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);
    let schedule = b
        .build(Some(&market))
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
        (rates[0] - (0.040 + 0.01) * 2.0).abs() < RATE_TOLERANCE,
        "Jan-15 reset should be (4.0% fixing + 100bp) * 2: {}",
        rates[0]
    );
    assert!(
        (rates[1] - (0.042 + 0.01) * 2.0).abs() < RATE_TOLERANCE,
        "Apr-15 reset should be (4.2% fixing + 100bp) * 2: {}",
        rates[1]
    );
    // Post-base resets: projected from the flat 3% curve with the same
    // spread/gearing treatment.
    assert!(
        (rates[3] - (0.03 + 0.01) * 2.0).abs() < 1e-6,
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
    let market = make_market_with_fixings(curve_base, 0.03, &[(reset_date, 0.0475)]);

    let mut spec = make_float_spec(dec!(125.0));
    spec.rate_spec.reset_lag_days = 2;

    let mut b = CashFlowSchedule::builder();
    let _ = b.principal(init, issue, maturity).floating_cf(spec);
    let schedule = b
        .build(Some(&market))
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
fn test_overnight_index_floor_defaults_to_daily_fixing_application() {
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
    let market = make_market_with_fixings(curve_base, 0.00, &fixings);

    let mut spec = make_overnight_float_spec(
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(0.0),
    );
    spec.rate_spec.index_floor_bp = Some(dec!(0.0));
    spec.schedule.stub = StubKind::ShortFront;

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            maturity,
        )
        .floating_cf(spec);
    let schedule = b.build(Some(&market)).expect("overnight coupon");
    let rate = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .and_then(|cf| cf.get_rate())
        .expect("rate");

    let expected_daily_floor = expected_compounded(&[(0.0, 1), (0.020, 1), (0.0, 1)], 3);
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
        make_exact_quarterly_market(issue, issue, 1, 0.03),
        &[(prior_date, 0.0475)],
    );

    let spec = make_float_spec(dec!(0.0));
    let mut builder = CashFlowSchedule::builder();
    let _ = builder.principal(init, issue, maturity).floating_cf(spec);
    let schedule = builder
        .build(Some(&market))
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
    let market = make_market_with_fixings(curve_base, 0.03, &fixings);

    {
        let spec = make_float_spec(dec!(0.0));
        let mut b = CashFlowSchedule::builder();
        let _ = b.principal(init, issue, maturity).floating_cf(spec);

        let err = b
            .build(Some(&market))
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
            &[(issue, 1.0), (maturity, 1.0 / (1.0 + 0.045 / 360.0))],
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
        spec.schedule.stub = StubKind::ShortBack;
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"),
                issue,
                maturity,
            )
            .floating_cf(spec);
        let schedule = builder.build(Some(&market)).expect("overnight coupon");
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
    spec.schedule.day_count = day_count;
    spec.rate_spec.overnight_basis = overnight_basis;
    spec
}

/// When `overnight_basis` is omitted, a SONIA-style Act/365F coupon must
/// compound and annualize on 365 so the coupon equals `N * (product - 1)`.
#[test]
fn overnight_basis_none_inherits_act365f() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");
    let market = make_flat_forward_market(issue, 0.05);

    let inferred = make_overnight_spec_with_day_count(DayCount::Act365F, None);
    let explicit_365 =
        make_overnight_spec_with_day_count(DayCount::Act365F, Some(DayCount::Act365F));
    let explicit_360 =
        make_overnight_spec_with_day_count(DayCount::Act365F, Some(DayCount::Act360));

    let build = |spec: FloatingCouponSpec| {
        let mut builder = CashFlowSchedule::builder();
        let _ = builder.principal(init, issue, maturity).floating_cf(spec);
        builder
            .build(Some(&market))
            .expect("overnight schedule should build")
    };
    let inferred_sched = build(inferred);
    let act365_sched = build(explicit_365);
    let act360_sched = build(explicit_360);

    let inferred_cf = inferred_sched
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("float coupon");
    let act365_cf = act365_sched
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("float coupon");
    let act360_cf = act360_sched
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("float coupon");

    assert!(
        (inferred_cf.get_amount().amount() - act365_cf.get_amount().amount()).abs() < 1e-6,
        "None overnight_basis must compound on the Act/365F coupon day count"
    );
    assert!(
        (inferred_cf.get_amount().amount() - act360_cf.get_amount().amount()).abs() > 1.0,
        "Act/365F compounding must not match a 360-basis product scaled by 360/365"
    );

    let product_minus_one =
        inferred_cf.get_rate().expect("rate") * inferred_cf.get_accrual_factor();
    assert!(
        (inferred_cf.get_amount().amount() - notional * product_minus_one).abs() < 1.0,
        "coupon must equal N * (product - 1) when compounding and accrual share 365"
    );
}

/// Act/360 coupon schedules still compound on 360 when `overnight_basis` is omitted.
#[test]
fn overnight_basis_none_inherits_act360() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let notional = 1_000_000.0;
    let init = Money::new(notional, Currency::USD).expect("valid money fixture");
    let market = make_flat_forward_market(issue, 0.05);

    let inferred = make_overnight_spec_with_day_count(DayCount::Act360, None);
    let explicit = make_overnight_spec_with_day_count(DayCount::Act360, Some(DayCount::Act360));

    let build = |spec: FloatingCouponSpec| {
        let mut builder = CashFlowSchedule::builder();
        let _ = builder.principal(init, issue, maturity).floating_cf(spec);
        builder
            .build(Some(&market))
            .expect("overnight schedule should build")
    };
    let inferred_cf = build(inferred)
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("float coupon")
        .get_amount()
        .amount();
    let explicit_cf = build(explicit)
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("float coupon")
        .get_amount()
        .amount();
    assert!(
        (inferred_cf - explicit_cf).abs() < 1e-6,
        "None overnight_basis on Act/360 must keep the 360 compounding basis"
    );
}

/// Overnight compounding cannot infer a basis from Thirty/360.
#[test]
fn overnight_basis_none_rejects_thirty360() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let market = make_flat_forward_market(issue, 0.05);
    let spec = make_overnight_spec_with_day_count(DayCount::Thirty360, None);

    let mut builder = CashFlowSchedule::builder();
    let _ = builder.principal(init, issue, maturity).floating_cf(spec);
    let err = builder
        .build(Some(&market))
        .expect_err("Thirty/360 overnight compounding without an explicit basis must error");
    let msg = err.to_string();
    assert!(
        msg.contains("Act/360") || msg.contains("overnight"),
        "error should require Act/360 or Act/365F: {msg}"
    );
}

#[test]
fn sizing_and_cash_use_the_same_published_fixing_with_and_without_payment_lag() {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::sculpting::{SculptingRequest, TargetDscrSpec, sculpt_debt};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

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
        .with_published_fixings(issue, vec!["USD-SOFR-3M".into()])
        .expect("same-day release");
    let market = known
        .clone()
        .insert(ForwardCurve::flat("USD-SOFR-3M", issue, 0.03, DayCount::Act360).expect("curve"))
        .expect("market");

    for lag in [0, 2] {
        request.schedule.payment_lag_days = lag;
        for snapshot in [&market, &known, &released] {
            let result = sculpt_debt(&request, Some(snapshot)).expect("observed reset");
            let expected = (40_000.0 / 1.25) / (1.0 + (0.06 + 0.0035) * 90.0 / 360.0);
            assert!((result.sized_principal.amount() - expected).abs() < 1e-8);
            assert!((result.periods[0].effective_rate - 0.06).abs() < RATE_TOLERANCE);
            let coupon = result.schedule.coupons().next().expect("one term coupon");
            assert!((coupon.get_amount().amount() - expected * 0.06 * 0.25).abs() < 1e-8);
        }
    }

    // Without an explicit cutoff, the forward base date governs publication.
    request.as_of = None;
    let projected = sculpt_debt(&request, Some(&market)).expect("curve-base projection");
    let simple_forward = (0.03_f64 * 0.25).exp_m1() / 0.25;
    assert!((projected.periods[0].effective_rate - simple_forward).abs() < RATE_TOLERANCE);
}

#[test]
fn published_term_fixing_prices_with_no_projection_curve() {
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;
    let (issue, maturity) = (date!(2025 - 01 - 15), date!(2025 - 04 - 15));
    let spec = make_float_spec(dec!(100));
    let market = attach_fixings(MarketContext::new(), &[(issue, 0.05)]);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).unwrap(),
            issue,
            maturity,
        )
        .floating_cf(spec);
    let schedule = b.build_as_of(&market, date!(2025 - 01 - 16)).unwrap();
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
    use time::macros::date;
    // Friday fixing is two TARGET settlement days before Tuesday spot. The
    // contractual stub ends a month later, while 3M EURIBOR matures in April.
    let spot = date!(2025 - 01 - 14);
    let maturity = date!(2025 - 04 - 14);
    let stub_end = date!(2025 - 02 - 14);
    let fixing = date!(2025 - 01 - 10);
    let alpha = (maturity - spot).whole_days() as f64 / 360.0;
    let curve = ForwardCurve::from_dates(
        "PROXY",
        spot,
        &[
            (spot, 1.0),
            (stub_end, 0.999),
            (maturity, 1.0 / (1.0 + 0.06 * alpha)),
        ],
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Error,
        None,
    )
    .unwrap();
    let m = MarketContext::new().insert(curve).unwrap();
    let mut spec = FloatingRateSpec::euribor_3m(Decimal::ZERO);
    spec.forward_curve_id = "PROXY".into();
    let rate = RateSpec::Floating(spec)
        .rate_for_period(spot, stub_end, 31.0 / 365.0, fixing, &m)
        .unwrap();
    assert!((rate - 0.06).abs() < 1e-13);
}

#[test]
fn friday_sofr_quotes_the_weekend_and_obeys_monday_publication() {
    use finstack_quant_cashflows::fixings::materialize_fixings;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::{SeriesExtrapolation, SeriesInterpolation};
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;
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
            (sat, 1.0 / (1.0 + 0.02 / 360.0)),
            (mon, 1.0 / (1.0 + 0.06 * 3.0 / 360.0)),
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
    spec.rate_spec.forward_curve_id = "USD-SOFR".into();
    spec.rate_spec.fixing_calendar_id = Some("sofr".into());
    spec.schedule.stub = StubKind::ShortBack;
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(Money::new(100_000_000.0, Currency::USD).unwrap(), fri, sat)
        .floating_cf(spec);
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
    let pre = b.build_as_of(&with_history, mon).unwrap();
    assert!((cash(&pre) - 100_000_000.0 * 0.06 / 360.0).abs() < 1e-6);
    let after = with_history
        .with_published_fixings(mon, vec!["USD-SOFR".into()])
        .unwrap();
    assert!(
        (cash(&b.build_as_of(&after, mon).unwrap()) - 100_000_000.0 * 0.03 / 360.0).abs() < 1e-6
    );
    let missing = market
        .clone()
        .with_published_fixings(mon, vec!["USD-SOFR".into()])
        .unwrap();
    assert!(b.build_as_of(&missing, mon).is_err());
    let projected = b.build_as_of(&market, fri).unwrap();
    assert!(
        materialize_fixings(&market, [&projected], fri, mon)
            .unwrap()
            .get_series("FIXING:USD-SOFR")
            .is_err()
    );
    let post_session = market
        .with_published_fixings(fri, vec!["USD-SOFR".into()])
        .unwrap();
    let rolled = materialize_fixings(&post_session, [&projected], fri, mon).unwrap();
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
fn zero_lag_term_sofr_selects_the_published_business_date() {
    use finstack_quant_cashflows::builder::{RateSpec, term_reset_date};
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;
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
        spec.rate_spec.index_tenor,
        spec.rate_spec.index_day_count,
        wednesday,
        (date!(2025 - 04 - 21), date!(2025 - 05 - 21), 30.0 / 360.0),
        bank_calendar,
    )
    .unwrap();
    assert_eq!(
        (spot, index_maturity),
        (date!(2025 - 04 - 21), date!(2025 - 07 - 21))
    );
    let rate = RateSpec::Floating(spec.rate_spec.clone())
        .rate_for_period(holiday, maturity, 91.0 / 360.0, as_of, &market)
        .unwrap();
    assert_eq!(rate, 0.05);
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            holiday,
            maturity,
        )
        .floating_cf(spec);
    let schedule = builder.build_as_of(&market, as_of).unwrap();
    let coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Floating)
        .unwrap();
    assert_eq!(coupon.get_reset_date(), Some(following));
    assert_eq!(coupon.get_rate(), Some(0.05));
    let only_holiday = attach_fixings(MarketContext::new(), &[(holiday, 0.99)]);
    assert!(
        builder
            .build_as_of(&only_holiday, as_of)
            .unwrap_err()
            .to_string()
            .contains("2024-01-16")
    );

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
