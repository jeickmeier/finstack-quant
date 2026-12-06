//! Shared market-context and date helpers for TRS tests across `fixed-income`,
//! `equity`, and the umbrella cross-family TRS suite.

use finstack_quant_core::{
    dates::Date,
    market_data::{
        context::MarketContext,
        scalars::{MarketScalar, ScalarTimeSeries},
        term_structures::{DiscountCurve, ForwardCurve},
    },
    math::interp::InterpStyle,
    money::Money,
};
pub use finstack_quant_test_utils::assert::approx_eq;
use time::Month;

/// Creates a standard test date.
pub fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
}

/// Standard valuation date for tests.
pub fn as_of_date() -> Date {
    d(2025, 1, 2)
}

/// Creates a fully populated market context for TRS testing.
///
/// Includes:
/// - USD-OIS discount curve (flat to 5Y)
/// - USD-SOFR-3M forward curve
/// - SPX spot and dividend yield
/// - HY index yield and duration
/// - EUR curves for multi-currency tests
pub fn create_market_context() -> MarketContext {
    let mut context = MarketContext::new();

    // USD discount curve (OIS)
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_date())
        .knots(vec![
            (0.0, 1.0),
            (0.25, 0.995),
            (0.5, 0.990),
            (1.0, 0.980),
            (2.0, 0.960),
            (5.0, 0.900),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    context = context.insert(disc_curve).expect("insert market curve");

    // USD forward curve (SOFR 3M)
    let fwd_curve = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997471950911942),
            (0.25, 0.994888110405994),
            (0.375, 0.992248945555301),
            (0.5, 0.989554932567899),
            (0.625, 0.98682197561651),
            (0.75, 0.984065814019865),
            (0.875, 0.981286684604636),
            (1.0, 0.978484825682528),
            (1.125, 0.975668099393593),
            (1.25, 0.972844280694656),
            (1.375, 0.970013478228807),
            (1.5, 0.967175800650738),
            (1.625, 0.964331356619928),
            (1.75, 0.961480254793845),
            (1.875, 0.958622603821178),
            (2.0, 0.955758512335073),
            (2.1875, 0.951461686598083),
            (2.375, 0.947173078450782),
            (2.5625, 0.942892751140432),
            (2.75, 0.938620767338384),
            (2.9375, 0.934357189139748),
            (3.125, 0.9301020780631),
            (3.3125, 0.925855495050225),
            (3.5, 0.921617500465892),
            (3.6875, 0.917388154097666),
            (3.875, 0.913167515155755),
            (4.0625, 0.908955642272887),
            (4.25, 0.904752593504231),
            (4.4375, 0.900558426327339),
            (4.625, 0.896373197642133),
            (4.8125, 0.892196963770921),
            (5.0, 0.888029780458446),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    context = context.insert(fwd_curve).expect("insert market curve");
    context = context.insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            // Term SOFR fixes two business days before each financing period.
            vec![
                (d(2024, 12, 26), 0.02),
                (d(2024, 12, 27), 0.02),
                (d(2024, 12, 30), 0.02),
                (d(2024, 12, 31), 0.02),
                (d(2025, 1, 1), 0.02),
                (d(2025, 1, 2), 0.02),
            ],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("valid SOFR fixing series"),
    );

    // EUR curves for multi-currency testing
    let eur_disc = DiscountCurve::builder("EUR-ESTR")
        .base_date(as_of_date())
        .knots(vec![
            (0.0, 1.0),
            (0.25, 0.9975),
            (0.5, 0.995),
            (1.0, 0.990),
            (2.0, 0.980),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    context = context.insert(eur_disc).expect("insert market curve");

    let eur_fwd = ForwardCurve::builder("EUR-EURIBOR-3M")
        .base_date(as_of_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.998095565740596),
            (0.25, 0.996132498124296),
            (0.375, 0.994111157606445),
            (0.5, 0.992031914837061),
            (0.625, 0.989910617780149),
            (0.75, 0.987762988692325),
            (0.875, 0.985589218780527),
            (1.0, 0.983389501281869),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    context = context.insert(eur_fwd).expect("insert market curve");

    // Equity market data
    context = context.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(5000.0).expect("valid scalar"),
    );
    context = context.insert_price(
        "SPX-DIV-YIELD",
        MarketScalar::unitless(0.015).expect("valid scalar"),
    ); // 1.5%
    context = context.insert_price(
        "NDX-SPOT",
        MarketScalar::unitless(18000.0).expect("valid scalar"),
    );
    context = context.insert_price(
        "NDX-DIV-YIELD",
        MarketScalar::unitless(0.005).expect("valid scalar"),
    ); // 0.5%

    // Fixed income index market data
    context = context.insert_price(
        "HY-INDEX-YIELD",
        MarketScalar::unitless(0.055).expect("valid scalar"),
    ); // 5.5%
    context = context.insert_price(
        "HY-INDEX-DURATION",
        MarketScalar::unitless(4.5).expect("valid scalar"),
    ); // 4.5 years
    context = context.insert_price(
        "IG-INDEX-YIELD",
        MarketScalar::unitless(0.035).expect("valid scalar"),
    ); // 3.5%
    context = context.insert_price(
        "IG-INDEX-DURATION",
        MarketScalar::unitless(7.0).expect("valid scalar"),
    ); // 7 years

    context
}

/// Tolerance for floating point comparisons (1 cent).
pub const TOLERANCE_CENTS: f64 = 0.01;

/// Helper to assert two Money values are approximately equal.
pub fn assert_money_approx_eq(actual: Money, expected: Money, tolerance: f64, msg: &str) {
    assert_eq!(
        actual.currency(),
        expected.currency(),
        "{}: currency mismatch",
        msg
    );
    approx_eq(actual.amount(), expected.amount(), tolerance, msg);
}
