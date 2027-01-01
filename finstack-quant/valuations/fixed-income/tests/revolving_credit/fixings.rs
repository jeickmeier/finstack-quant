//! Tests for historical fixing support in the revolving credit cashflow engine.
//!
//! Verifies that seasoned floating-rate facilities use observed fixing rates
//! for past reset dates instead of projecting from the forward curve.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::revolving_credit::cashflow_engine::{
    CashflowEngine, ThreeFactorPathData,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use time::macros::date;

/// Build a flat discount curve for testing.
fn build_flat_discount_curve(
    rate: f64,
    base_date: finstack_quant_core::dates::Date,
    curve_id: &str,
) -> DiscountCurve {
    DiscountCurve::flat(curve_id, base_date, rate, DayCount::Act360).expect("discount curve")
}

/// Build a flat forward curve for testing.
fn build_flat_forward_curve(
    rate: f64,
    base_date: finstack_quant_core::dates::Date,
    curve_id: &str,
) -> ForwardCurve {
    ForwardCurve::flat(curve_id, base_date, rate, DayCount::Act360)
        .unwrap()
        .to_builder_with_id(curve_id)
        .index_tenor(Tenor::quarterly())
        .build()
        .unwrap()
}

/// Build a seasoned floating-rate facility.
///
/// issue_date is in the past relative to as_of, so some reset dates
/// will fall before the valuation date.
fn build_seasoned_floating_facility(
    issue_date: finstack_quant_core::dates::Date,
    maturity_date: finstack_quant_core::dates::Date,
) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RC-FIXING-TEST".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"), // +200 bp
            gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
            gearing_includes_spread: true,
            index_floor_bp: Some(rust_decimal::Decimal::try_from(0.0).expect("valid")), // 0% floor on index
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap()
}

/// When fixings are provided for past reset dates, the cashflow engine should
/// use the observed fixing rate (+ spread + floor) instead of the forward curve.
#[test]
fn test_seasoned_facility_uses_fixings_for_past_resets() {
    // Facility starts 2024-07-01, matures 2025-07-01.
    // Valuation date is 2025-01-15 (6+ months seasoned).
    // Quarterly resets: 2024-07-01, 2024-10-01, 2025-01-02, 2025-04-01
    // The January reset follows the New Year holiday and is published before valuation.
    let issue_date = date!(2024 - 07 - 01);
    let maturity_date = date!(2025 - 07 - 01);
    let as_of = date!(2025 - 01 - 15);

    let facility = build_seasoned_floating_facility(issue_date, maturity_date);

    // Forward curve: flat 4% (this is what would be used without fixings)
    let fwd_curve = build_flat_forward_curve(0.04, issue_date, "USD-SOFR-3M");
    let disc_curve = build_flat_discount_curve(0.03, as_of, "USD-OIS");

    // Fixings: provide historical rates significantly different from the forward curve
    // to verify fixings are actually being used.
    let fixing_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![
            (date!(2024 - 07 - 01), 0.053),
            (date!(2024 - 10 - 01), 0.051),
            (date!(2025 - 01 - 02), 0.049),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    // Build market with fixings
    let market_with_fixings = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(fixing_series);

    // Two payments remain. January's published 4.9% fixing sets
    // the first coupon, payable on April 1, at 6.9% including margin.
    let schedule = facility
        .raw_cashflow_schedule(&market_with_fixings, as_of)
        .expect("schedule");
    let floating: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
        .collect();
    assert_eq!(floating.len(), 2);
    assert_eq!(floating[0].get_date(), date!(2025 - 04 - 01));
    assert!((floating[0].get_rate().expect("January reset") - 0.069).abs() < 1e-12);
}

#[test]
fn a_fully_fixed_coupon_does_not_require_a_projection_curve() {
    let mut facility =
        build_seasoned_floating_facility(date!(2025 - 01 - 01), date!(2025 - 04 - 01));
    if let RateSpec::Floating(spec) = &mut facility.rate {
        spec.forward_curve_id = None;
    }
    let fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2025 - 01 - 02), 0.049)],
        Some(Currency::USD),
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("published fixing");
    let schedule = facility
        .raw_cashflow_schedule(
            &MarketContext::new().insert_series(fixing),
            date!(2025 - 01 - 15),
        )
        .expect("fixing alone sets the coupon");
    let coupon = schedule.coupons().next().expect("single coupon");
    assert_eq!(coupon.get_reset_date(), Some(date!(2025 - 01 - 02)));
    assert_eq!(coupon.get_rate(), Some(0.069));
    assert!(schedule.get_meta().projected_fixings.is_empty());
}

/// Missing fixings for a seasoned facility are a hard market-data error.
#[test]
fn test_seasoned_facility_without_fixings_errors() {
    let issue_date = date!(2024 - 07 - 01);
    let maturity_date = date!(2025 - 07 - 01);
    let as_of = date!(2025 - 01 - 15);

    let facility = build_seasoned_floating_facility(issue_date, maturity_date);

    let fwd_curve = build_flat_forward_curve(0.04, issue_date, "USD-SOFR-3M");
    let disc_curve = build_flat_discount_curve(0.03, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    // No fixings provided: a past reset is already economically locked.
    let err = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect_err("seasoned facility must require historical fixings");
    assert!(err.to_string().contains("FIXING:USD-SOFR-3M"));
}

/// Fixings with a floor: when the fixing rate is below the floor, the floor
/// should be applied to the index rate before adding spread.
#[test]
fn test_fixings_respect_floor() {
    let issue_date = date!(2024 - 07 - 01);
    let maturity_date = date!(2025 - 07 - 01);
    let as_of = date!(2025 - 01 - 15);

    // Build a facility with a 3% floor on the index rate
    let facility = RevolvingCredit::builder()
        .id("RC-FIXING-FLOOR".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue_date)
        .maturity(maturity_date)
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: rust_decimal::Decimal::try_from(200.0).expect("valid"), // +200 bp
            gearing: rust_decimal::Decimal::try_from(1.0).expect("valid"),
            gearing_includes_spread: true,
            index_floor_bp: Some(rust_decimal::Decimal::try_from(300.0).expect("valid")), // 3% floor
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let fwd_curve = build_flat_forward_curve(0.04, as_of, "USD-SOFR-3M");
    let disc_curve = build_flat_discount_curve(0.03, as_of, "USD-OIS");

    // Fixing at 1% (below the 3% floor)
    let fixing_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![
            (date!(2024 - 07 - 01), 0.01), // 1% (below 3% floor)
            (date!(2024 - 10 - 01), 0.01), // 1% (below 3% floor)
            (date!(2025 - 01 - 02), 0.01), // 1% (below 3% floor)
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(fixing_series);

    let schedule = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let coupon = schedule
        .get_flows()
        .iter()
        .find(|cf| {
            cf.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && cf.get_date() == date!(2025 - 04 - 01)
        })
        .expect("April coupon");
    // A 3% index floor binds on the January fixing. Margin is 200 bp.
    assert!((coupon.get_rate().expect("floored rate") - 0.05).abs() < 1e-12);
}

/// Non-seasoned facilities (all resets in the future) should behave
/// identically with or without fixings.
#[test]
fn test_non_seasoned_facility_ignores_fixings() {
    let issue_date = date!(2025 - 01 - 15); // Same as as_of
    let maturity_date = date!(2026 - 01 - 15);
    let as_of = date!(2025 - 01 - 15);

    let facility = build_seasoned_floating_facility(issue_date, maturity_date);

    let fwd_curve = build_flat_forward_curve(0.04, as_of, "USD-SOFR-3M");
    let disc_curve = build_flat_discount_curve(0.03, as_of, "USD-OIS");

    // Provide fixings even though none should be used (all resets are >= as_of)
    let fixing_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2025 - 01 - 15), 0.10)], // 10% fixing (very different from forward)
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    let market_with = MarketContext::new()
        .insert(disc_curve.clone())
        .expect("insert market curve")
        .insert(fwd_curve.clone())
        .expect("insert market curve")
        .insert_series(fixing_series);

    let market_without = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let with = facility
        .raw_cashflow_schedule(&market_with, as_of)
        .expect("with fixing");
    let without = facility
        .raw_cashflow_schedule(&market_without, as_of)
        .expect("without fixing");
    let floating = |schedule: &finstack_quant_cashflows::builder::CashFlowSchedule| {
        schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
            .map(|cf| {
                (
                    cf.get_date(),
                    cf.get_rate().expect("floating rate"),
                    cf.get_amount(),
                )
            })
            .collect::<Vec<_>>()
    };
    let rows = floating(&with);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows, floating(&without));
    // ACT/360 term projection over the 90-day first period, plus 2%.
    assert!(
        (rows[0].1 - 0.060_200_668_336_672_23).abs() < 1e-12,
        "first rate {}",
        rows[0].1
    );
}

#[test]
fn valuation_date_reset_uses_contractual_t_minus_two_fixing() {
    let as_of = date!(2025 - 01 - 15);
    let mut facility = build_seasoned_floating_facility(as_of, date!(2026 - 01 - 15));
    let RateSpec::Floating(spec) = &mut facility.rate else {
        panic!("test facility must be floating");
    };
    spec.reset_lag_days = 2;

    let fixing_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2025 - 01 - 13), 0.10)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD-OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(0.04, as_of, "USD-SOFR-3M"))
        .expect("insert market curve")
        .insert_series(fixing_series);
    let schedule = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let first_rate = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
        .and_then(|flow| flow.get_rate())
        .expect("floating coupon rate");

    assert!((first_rate - 0.12).abs() < 1e-12);
}

/// Integration test: pricing a seasoned facility through the full pricer
/// with fixings in the market context.
#[test]
fn test_pricer_integration_with_fixings() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let issue_date = date!(2024 - 07 - 01);
    let maturity_date = date!(2025 - 07 - 01);
    let as_of = date!(2025 - 01 - 15);

    let facility = build_seasoned_floating_facility(issue_date, maturity_date);

    let fwd_curve = build_flat_forward_curve(0.04, issue_date, "USD-SOFR-3M");
    let disc_curve = build_flat_discount_curve(0.03, as_of, "USD-OIS");

    // Fixings with higher rates than the forward curve
    let fixing_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![
            (date!(2024 - 07 - 01), 0.053),
            (date!(2024 - 10 - 01), 0.051),
            (date!(2025 - 01 - 02), 0.049),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    let market_with = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_series(fixing_series);

    // Price with fixings (higher past rates)
    let pv_with = facility.value(&market_with, as_of).unwrap();

    // Complete historical fixings produce a valid PV.
    assert!(pv_with.amount().is_finite());
}

#[test]
fn stochastic_cashflow_engine_uses_current_period_contractual_fixing() {
    let issue_date = date!(2025 - 01 - 01);
    let maturity_date = date!(2025 - 07 - 01);
    let as_of = date!(2025 - 01 - 15);
    let mut facility = build_seasoned_floating_facility(issue_date, maturity_date);
    facility.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(
        finstack_quant_valuations_fixed_income::revolving_credit::StochasticUtilizationSpec {
            utilization_process:
                finstack_quant_valuations_fixed_income::revolving_credit::UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 1.0,
                    sigma: 0.0,
                    spread_sensitivity: 0.0,
                },
            mc_config: Some(finstack_quant_valuations_fixed_income::revolving_credit::McConfig {
                credit_spread_process:
                    finstack_quant_valuations_fixed_income::revolving_credit::CreditSpreadProcessSpec::Constant(0.0),
                interest_rate_process: Some(
                    finstack_quant_valuations_fixed_income::revolving_credit::InterestRateProcessSpec::HullWhite1F {
                        hw1f_mean_reversion: 0.1,
                        hw1f_sigma: 0.01,
                    },
                ),
                correlation_matrix: None,
                util_credit_corr: None,
            }),
        },
    ));

    let coupon_rate = |fixing: f64| {
        let payment_dates = vec![issue_date, date!(2025 - 04 - 01), maturity_date];
        let path = ThreeFactorPathData {
            utilization_path: vec![0.5; 3],
            short_rate_path: vec![0.01; 3],
            credit_spread_path: vec![0.0; 3],
            time_points: vec![0.0, 0.25, 0.5],
            payment_dates,
            bank_discounts: Some(vec![(as_of, 1.0)]),
        };
        // A stochastic-rates path projects unfixed resets as the index
        // forward plus the short rate's deviation from the OIS forward, so
        // the market must carry both curves; the first coupon below still
        // comes from the contractual fixing.
        let market = MarketContext::new()
            .insert(build_flat_discount_curve(0.03, issue_date, "USD-OIS"))
            .expect("insert market curve")
            .insert(build_flat_forward_curve(0.04, issue_date, "USD-SOFR-3M"))
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    vec![(date!(2025 - 01 - 02), fixing)],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .expect("fixing series"),
            );
        let fixings =
            finstack_quant_core::market_data::fixings::get_fixing_series(&market, "USD-SOFR-3M")
                .expect("published fixing series");
        CashflowEngine::new(&facility, Some(&market), as_of, Some(fixings))
            .expect("stochastic engine")
            .generate_stochastic_path(path)
            .expect("stochastic cashflows")
            .schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating)
            .and_then(|flow| flow.get_rate())
            .expect("current-period coupon")
    };

    assert!((coupon_rate(0.01) - 0.03).abs() < 1e-12);
    assert!((coupon_rate(0.08) - 0.10).abs() < 1e-12);
}
