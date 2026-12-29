//! QuantLib parity tests for vanilla interest rate swaps.
//!
//! Tests a 5Y USD IRS with:
//! - Fixed: 4.0%, Semi-Annual, 30/360
//! - Floating: SOFR 3M, Quarterly, Act/360
//! - Notional: $10M
//!
//! Validates:
//! 1. Par rate is self-consistent (PV ≈ 0 at par)
//! 2. DV01 ≈ notional × duration × 0.0001
//! 3. Par rate sensible range

use crate::support::rates as rates_support;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use time::Month;

/// Build a flat discount curve at a given rate.
fn flat_curve(id: &str, as_of: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        id,
        as_of,
        &[
            (0.25, rate),
            (0.5, rate),
            (1., rate),
            (2., rate),
            (3., rate),
            (5., rate),
            (7., rate),
            (10., rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        InterpStyle::Linear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("flat curve should build")
}

/// Build a flat forward curve at a given rate.
fn flat_forward(id: &str, as_of: Date, rate: f64) -> ForwardCurve {
    ForwardCurve::flat(
        id,
        as_of,
        rate,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("flat forward curve should build")
}

fn test_market(as_of: Date, rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of, rate))
        .expect("insert market curve")
        .insert(flat_forward("USD-SOFR-3M", as_of, rate))
        .expect("insert market curve")
}

/// Create a 5Y USD IRS.
fn create_5y_swap(
    as_of: Date,
    fixed_rate: f64,
    side: PayReceive,
) -> finstack_quant_core::Result<finstack_quant_valuations_rates::irs::InterestRateSwap> {
    let start = as_of;
    let end = Date::from_calendar_date(as_of.year() + 5, as_of.month(), as_of.day())
        .expect("valid end date");

    rates_support::usd_irs_swap(
        "IRS-QLPARITY-5Y",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        fixed_rate,
        start,
        end,
        side,
    )
}

// Independent 5Y USD 10m references using QuantLib's US settlement
// and SOFR calendars. Semiannual 30/360 fixed leg, quarterly ACT/360
// floating leg with 2-day spot and 3M tenor. Discount factors use
// linear interpolation and projection factors use log-linear.
#[test]
fn test_irs_flat_curve_pv() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market_rate = 0.04;
    let market = test_market(as_of, market_rate);

    // Price with a fixed rate equal to the flat market rate
    let swap = create_5y_swap(as_of, market_rate, PayReceive::Pay)
        .expect("swap construction should succeed");

    let pv = swap.value(&market, as_of).expect("pricing should succeed");

    assert!(
        (pv.amount() - 18_984.454_057_523_515).abs() < 1e-5,
        "{pv:?}"
    );
}

#[test]
fn test_irs_dv01_magnitude() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market_rate = 0.04;
    let market = test_market(as_of, market_rate);

    let swap = create_5y_swap(as_of, market_rate, PayReceive::Pay)
        .expect("swap construction should succeed");

    let metrics = vec![MetricId::Dv01];
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing with metrics should succeed");

    let dv01 = result
        .get_measures()
        .get(MetricId::Dv01.as_str())
        .expect("DV01 should be computed");

    // Signed USD/bp for simultaneous central 1 bp continuous shifts.
    assert!((dv01 - 4_575.060_589_964_385).abs() < 1e-5, "{dv01}");
}

/// Test: Par rate should be close to 4% for a flat 4% curve environment.
#[test]
fn test_irs_par_rate_flat_curve() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market_rate = 0.04;
    let market = test_market(as_of, market_rate);

    let swap = create_5y_swap(as_of, market_rate, PayReceive::Pay)
        .expect("swap construction should succeed");

    let metrics = vec![MetricId::ParRate];
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing with metrics should succeed");

    let par_rate = result.get_measures()[MetricId::ParRate.as_str()];
    assert!(
        (par_rate - 0.040_423_055_241_922_64).abs() < 1e-10,
        "{par_rate}"
    );
}

/// Test: Pay-fixed and receive-fixed should have opposite PVs.
#[test]
fn test_irs_pay_receive_symmetry() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let market_rate = 0.04;
    let market = test_market(as_of, market_rate);

    let pay_fixed =
        create_5y_swap(as_of, 0.035, PayReceive::Pay).expect("pay-fixed swap should build");
    let recv_fixed =
        create_5y_swap(as_of, 0.035, PayReceive::Receive).expect("recv-fixed swap should build");

    let pv_pay = pay_fixed.value(&market, as_of).expect("pricing").amount();
    let pv_recv = recv_fixed.value(&market, as_of).expect("pricing").amount();

    assert!((pv_pay - 243_357.682_140_524_03).abs() < 1e-5, "{pv_pay}");
    assert!(
        (pv_recv - (-243_357.682_140_524_03)).abs() < 1e-5,
        "{pv_recv}"
    );
}
