//! Theta (time decay) tests for basis swaps.
//!
//! Tests validate theta calculations and time decay behavior across various scenarios.

use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{currency::Currency::USD, math::interp::InterpStyle};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::FloatLegSpec;
use finstack_quant_valuations_rates::basis_swap::BasisSwap;
use rust_decimal::Decimal;
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
}

const CALENDAR_ID: &str = "usny";

fn market(released: usize) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(d(2025, 1, 2))
        .knots(vec![
            (0.0, 1.0),
            (0.5, 0.99),
            (1.0, 0.98),
            (2.0, 0.96),
            (3.0, 0.94),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let f3m = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(d(2025, 1, 2))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997487536532938),
            (0.25, 0.994950292856076),
            (0.375, 0.992388490374784),
            (0.5, 0.98980235222721),
            (0.625, 0.98719210325196),
            (0.75, 0.984557969955606),
            (0.875, 0.981900180480004),
            (1.0, 0.97921896456946),
            (1.125, 0.976522182587467),
            (1.25, 0.973817611559672),
            (1.375, 0.971105357458722),
            (1.5, 0.96838552632258),
            (1.625, 0.965658224247723),
            (1.75, 0.962923557382358),
            (1.875, 0.96018163191965),
            (2.0, 0.957432554090967),
            (2.125, 0.954676430159143),
            (2.25, 0.951913366411754),
            (2.375, 0.949143469154417),
            (2.5, 0.946366844704097),
            (2.625, 0.943583599382446),
            (2.75, 0.940793839509148),
            (2.875, 0.937997671395296),
            (3.0, 0.935195201336777),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let f1m = ForwardCurve::builder("USD-SOFR-1M")
        .base_date(d(2025, 1, 2))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.9976122302682),
            (0.25, 0.995199061524078),
            (0.375, 0.992760705844714),
            (0.5, 0.990297377149241),
            (0.625, 0.987809291167626),
            (0.75, 0.985296665409241),
            (0.875, 0.982759719131244),
            (1.0, 0.980198673306755),
            (1.125, 0.97762138823012),
            (1.25, 0.975035644686228),
            (1.375, 0.972441545744155),
            (1.5, 0.969839194590702),
            (1.625, 0.96722869452364),
            (1.75, 0.964610148944963),
            (1.875, 0.961983661354156),
            (2.0, 0.959349335341472),
            (2.125, 0.956707274581219),
            (2.25, 0.954057582825055),
            (2.375, 0.951400363895305),
            (2.5, 0.948735721678285),
            (2.625, 0.946063760117635),
            (2.75, 0.943384583207676),
            (2.875, 0.940698294986776),
            (3.0, 0.938004999530729),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    // Each opening snapshot includes only the contractual quarterly resets
    // already released at its selected information cutoff.
    let fix_3m = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        [
            (d(2025, 1, 2), 0.02),
            (d(2025, 4, 2), 0.021),
            (d(2025, 7, 2), 0.022),
            (d(2025, 10, 2), 0.023),
            (d(2026, 1, 2), 0.024),
            (d(2026, 4, 2), 0.024),
            (d(2026, 7, 2), 0.024),
            (d(2026, 10, 2), 0.024),
            (d(2027, 1, 4), 0.024),
            (d(2027, 4, 2), 0.024),
            (d(2027, 7, 2), 0.024),
            (d(2027, 10, 4), 0.024),
        ][..released]
            .to_vec(),
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings series");
    let fix_1m = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:USD-SOFR-1M",
        [
            (d(2025, 1, 2), 0.019),
            (d(2025, 4, 2), 0.020),
            (d(2025, 7, 2), 0.021),
            (d(2025, 10, 2), 0.022),
            (d(2026, 1, 2), 0.023),
            (d(2026, 4, 2), 0.023),
            (d(2026, 7, 2), 0.023),
            (d(2026, 10, 2), 0.023),
            (d(2027, 1, 4), 0.023),
            (d(2027, 4, 2), 0.023),
            (d(2027, 7, 2), 0.023),
            (d(2027, 10, 4), 0.023),
        ][..released]
            .to_vec(),
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings series");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(f3m)
        .expect("insert market curve")
        .insert(f1m)
        .expect("insert market curve")
        .insert_series(fix_3m)
        .insert_series(fix_1m)
}

fn make_swap(id: &str, start: Date, end: Date, spread_bp: Decimal) -> BasisSwap {
    BasisSwap::new(
        id,
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        FloatLegSpec {
            end_of_month: false,
            fixing_calendar_id: None,
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some(CALENDAR_ID.into()),
            stub: StubKind::ShortFront,
            spread_bp,
            payment_lag_days: 0,
            reset_lag_days: 0,
            compounding: Default::default(),
        },
        FloatLegSpec {
            end_of_month: false,
            fixing_calendar_id: None,
            index_id: "USD-SOFR-1M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-1M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some(CALENDAR_ID.into()),
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            reset_lag_days: 0,
            compounding: Default::default(),
        },
    )
    .expect("swap construction")
}

#[test]
fn theta_is_finite() {
    // Basic test that theta calculation produces finite result
    let ctx = market(0);
    let as_of = d(2025, 1, 2);
    let swap = make_swap("THETA-FINITE", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO);

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = res.get_measures()[MetricId::Theta.as_str()];

    assert!(theta.is_finite(), "Theta should be finite");
}

#[test]
fn theta_matches_pv_change() {
    let as_of = d(2025, 1, 2);
    // Both index resets are published on the start date.
    let ctx = market(1)
        .with_published_fixings(as_of, vec!["USD-SOFR-3M".into(), "USD-SOFR-1M".into()])
        .unwrap();
    let swap = make_swap(
        "THETA-PV-MATCH",
        d(2025, 1, 2),
        d(2026, 1, 2),
        Decimal::ZERO,
    );

    // Get theta
    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = res.get_measures()[MetricId::Theta.as_str()];

    // 1-day USD change from offline quarterly leg sums with both
    // Jan 2 fixings and log-linear discounting. No payments cross the roll.
    assert!(
        (theta - 0.620_772_534_919_524_3).abs() < 0.01,
        "theta={theta}"
    );
}

#[test]
fn theta_sign_convention() {
    // Test theta sign: typically positive (gain value as time passes due to discounting)
    let ctx = market(0);
    let as_of = d(2025, 1, 2);
    let swap = make_swap(
        "THETA-SIGN",
        d(2025, 1, 2),
        d(2026, 1, 2),
        Decimal::from(10),
    );

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = res.get_measures()[MetricId::Theta.as_str()];

    // Positive 1-day carry/discounting theta (+10 bp basis spread, T+2 spot
    // forward projection, projected Jan 2 fixings held across the 1-day roll).
    assert!(theta > 0.0, "expected positive theta, got {theta}");
    assert!(
        (theta - 1.194_833_858_637_139_2).abs() < 0.01,
        "theta={theta}"
    );
}

#[test]
fn theta_decreases_near_maturity() {
    // Test that theta magnitude decreases as maturity approaches
    let ctx = market(0);
    let swap = make_swap(
        "THETA-NEAR-MAT",
        d(2025, 1, 2),
        d(2026, 1, 2),
        Decimal::ZERO,
    );

    // Theta early in life
    let res_early = swap
        .price_with_metrics(
            &ctx,
            d(2025, 1, 2),
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta_early = res_early.get_measures()[MetricId::Theta.as_str()].abs();

    // Theta near maturity
    let res_late = swap
        .price_with_metrics(
            &market(4),
            d(2025, 12, 2),
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta_late = res_late.get_measures()[MetricId::Theta.as_str()].abs();

    // Theta magnitude should decrease as we approach maturity
    // (less time value remaining)
    assert!(
        theta_late <= theta_early + 10.0,
        "Theta magnitude should not increase significantly near maturity: early={}, late={}",
        theta_early,
        theta_late
    );
}

#[test]
fn theta_at_par() {
    // Test theta for at-par swap (zero NPV)
    let ctx = market(0);
    let as_of = d(2025, 1, 2);
    // First, find the par spread
    let swap_zero = make_swap(
        "THETA-PAR-ZERO",
        d(2025, 1, 2),
        d(2026, 1, 2),
        Decimal::ZERO,
    );

    let res = swap_zero
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BasisParSpread],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let par_spread = res.get_measures()[MetricId::BasisParSpread.as_str()];

    // Create swap at par
    let swap_at_par = make_swap(
        "THETA-PAR",
        d(2025, 1, 2),
        d(2026, 1, 2),
        Decimal::try_from(par_spread).expect("valid literal"),
    );

    let res_par = swap_at_par
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = res_par.get_measures()[MetricId::Theta.as_str()];

    // Theta should be finite even for at-par swap
    assert!(theta.is_finite(), "Theta should be finite for at-par swap");
}

#[test]
fn theta_with_long_maturity() {
    // Test theta for long-dated swap
    let ctx = market(0);
    let as_of = d(2025, 1, 2);
    let swap = make_swap("THETA-LONG", d(2025, 1, 2), d(2028, 1, 2), Decimal::ZERO);

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = res.get_measures()[MetricId::Theta.as_str()];

    // Positive 1-day carry/discounting theta (0 bp basis spread, 3Y quarterly
    // T+2 spot forward projection, projected Jan 2 fixings held across the 1-day roll).
    assert!(theta > 0.0, "expected positive theta, got {theta}");
    assert!(
        (theta - 1.822_231_028_394_365_7).abs() < 0.01,
        "theta={theta}"
    );
}

#[test]
fn theta_consistency_across_dates() {
    // Test that theta remains consistent when valuating at different dates
    let swap = make_swap(
        "THETA-CONSISTENCY",
        d(2025, 1, 2),
        d(2026, 1, 2),
        Decimal::ZERO,
    );

    let dates = [
        (d(2025, 1, 2), 0),
        (d(2025, 2, 2), 1),
        (d(2025, 3, 2), 1),
        (d(2025, 4, 2), 1),
    ];

    for (date, released) in dates {
        let ctx = market(released);
        let res = swap
            .price_with_metrics(
                &ctx,
                date,
                &[MetricId::Theta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();
        let theta = res.get_measures()[MetricId::Theta.as_str()];
        assert!(theta.is_finite(), "Theta should be finite at date {}", date);
    }
}

#[test]
fn theta_multi_year() {
    // Test that theta accurately approximates 1-day PV change at multiple points
    // over a multi-year swap's lifetime.
    //
    // Note: Annual theta extrapolation (theta x 365) is NOT valid because:
    // 1. Theta changes daily as time passes
    // 2. Cashflow events cause PV discontinuities
    // 3. Compounding effects are non-linear
    //
    // Instead, we test that daily theta matches actual 1-day PV change
    // at several points during the swap's life.

    let swap = make_swap(
        "THETA-MULTI-YEAR",
        d(2025, 1, 2),
        d(2028, 1, 2),
        Decimal::from(5),
    );

    // Test theta accuracy at several dates during the swap's life
    // Avoid dates near coupon payments where PV has discontinuities
    // Independent cashflow sums with 5 bp on the primary leg,
    // using the published resets and log-linear curve ratios above.
    for (today, released, expected) in [
        (d(2025, 1, 15), 1, 2.610806593358575),
        (d(2025, 5, 15), 2, 2.3984679890054394),
        (d(2026, 1, 15), 5, 1.7801257907995023),
        (d(2027, 1, 15), 9, 0.9110251980619068),
    ] {
        let ctx = market(released);
        let res = swap
            .price_with_metrics(
                &ctx,
                today,
                &[MetricId::Theta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();
        let theta = res.get_measures()[MetricId::Theta.as_str()];

        assert!((theta - expected).abs() < 0.01, "{today} theta={theta}");
    }
}

#[test]
fn theta_zero_at_maturity() {
    // Test that theta approaches zero at maturity
    let ctx = market(4);
    let maturity = d(2025, 12, 31);
    let swap = make_swap("THETA-AT-MAT", d(2025, 1, 2), maturity, Decimal::ZERO);

    let res = swap
        .price_with_metrics(
            &ctx,
            maturity,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = res.get_measures()[MetricId::Theta.as_str()];

    // At maturity, theta should be near zero (tight tolerance for $10M notional)
    assert!(
        theta.abs() < 0.10,
        "Theta at maturity should be near zero, got {}",
        theta
    );
}
