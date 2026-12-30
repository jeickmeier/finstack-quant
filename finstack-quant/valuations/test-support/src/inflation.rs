//! Shared test fixtures and helpers for inflation swap tests.

use std::num::NonZeroU32;

use crate::discount_forward_curves::flat_discount;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationObservation,
};
use finstack_quant_core::market_data::term_structures::InflationCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;

/// Synthetic first-release CPI series shared by USD instruments and their fixing and projection inputs.
pub fn usd_cpi_series() -> finstack_quant_core::market_data::scalars::InflationSeries {
    finstack_quant_core::market_data::scalars::InflationSeries::new(
        "US-CPI-U",
        "fixture=100",
        false,
        Currency::USD,
        "first",
    )
}

/// Build a flat inflation curve with constant CPI growth rate
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `base` - Curve base date; knot times (1, 5, 10, 30 years) are measured from it.
/// * `base_cpi` - Positive index level at `base`.
/// * `annual_inflation_rate` - Annually compounded CPI growth rate, as a decimal, applied to every knot.
///
/// # Errors
///
/// Returns an error if `base_cpi` or `annual_inflation_rate` is invalid or the curve knots fail validation.
pub fn flat_inflation_curve(
    id: &str,
    base: Date,
    base_cpi: f64,
    annual_inflation_rate: f64,
) -> finstack_quant_core::Result<InflationCurve> {
    if !base_cpi.is_finite() || base_cpi <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "base_cpi must be finite and strictly positive, got {base_cpi}"
        )));
    }
    let annual = Compounding::Periodic(NonZeroU32::MIN);
    let mut knots = Vec::with_capacity(5);
    for t in [0.0, 1.0, 5.0, 10.0, 30.0] {
        let df = annual.df_from_rate(annual_inflation_rate, t)?;
        knots.push((t, base_cpi / df));
    }

    InflationCurve::builder(id)
        .series(usd_cpi_series())
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(knots)
        .build()
}

/// Build a realistic inflation curve with term structure
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `base` - Curve base date.
pub fn realistic_inflation_curve(id: &str, base: Date) -> InflationCurve {
    // CPI 300. Front-end 2.5%, mid 2.0%, long 1.8% annual inflation.
    let knots = [
        (0.0, 300.0),
        (0.25, 301.875),
        (0.5, 303.75),
        (1.0, 307.5),
        (2.0, 314.1),
        (5.0, 331.5),
        (10.0, 359.1),
        (30.0, 510.9),
    ];
    InflationCurve::builder(id)
        .series(usd_cpi_series())
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(knots)
        .build()
        .unwrap()
}

/// Build a simple inflation index with historical observations
///
/// # Arguments
///
/// * `id` - Index identifier the market context is keyed by.
/// * `base` - Explicit knowledge cutoff. This synthetic fixture releases each
///   monthly print on its first day and declares that schedule for thirty years.
/// * `base_cpi` - Positive CPI level at `base`; 24 prior monthly observations are
///   generated backward at 0.2% per month via `Compounding::MONTHLY`.
/// * `ccy` - Currency the index is quoted in.
pub fn simple_index(id: &str, base: Date, base_cpi: f64, ccy: Currency) -> InflationIndex {
    assert!(
        base_cpi.is_finite() && base_cpi > 0.0,
        "base_cpi must be finite and positive, got {base_cpi}"
    );
    let observations = (0_u32..=24)
        .rev()
        .map(|months_back| {
            let date = base
                .replace_day(1)
                .expect("valid monthly anchor")
                .add_months(-i32::try_from(months_back).expect("monthly offset"))
                .expect("valid date shift");
            let factor = Compounding::MONTHLY
                .df_from_rate(0.024, f64::from(months_back) / 12.0)
                .expect("valid monthly growth factor");
            InflationObservation {
                reference_month: date,
                value: base_cpi * factor,
                available_on: date,
            }
        })
        .collect();
    let expected_releases = (1..=360)
        .map(|months| {
            let reference_month = base
                .replace_day(1)
                .expect("valid monthly anchor")
                .add_months(months)
                .expect("valid monthly shift");
            InflationExpectedRelease {
                reference_month,
                expected_release: reference_month,
                known_on: base,
            }
        })
        .collect();
    InflationIndex::new(
        id,
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            if ccy == Currency::GBP {
                "UK-RPI"
            } else {
                "US-CPI-U"
            },
            "fixture=100",
            false,
            ccy,
            "first",
        ),
        base,
    )
    .unwrap()
    .with_expected_releases(expected_releases)
    .unwrap()
}

/// Build a comprehensive market context for testing
///
/// # Arguments
///
/// * `as_of` - Valuation date and base date of every curve in the context.
/// * `inflation_rate` - Annually compounded CPI growth, as a decimal, of the flat `US-CPI-U` curve.
/// * `discount_rate` - Continuously compounded zero rate, as a decimal, of the flat `USD-OIS` curve.
pub fn standard_market(as_of: Date, inflation_rate: f64, discount_rate: f64) -> MarketContext {
    let disc = flat_discount("USD-OIS", as_of, discount_rate, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, inflation_rate)
        .expect("valid CPI curve fixture");
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index)
}

/// Build a market with realistic curves
///
/// # Arguments
///
/// * `as_of` - Valuation date and base date of every curve in the context.
pub fn realistic_market(as_of: Date) -> MarketContext {
    let disc = flat_discount("USD-OIS", as_of, 0.045, DayCount::Act365F); // 4.5% nominal rate
    let infl_curve = realistic_inflation_curve("US-CPI-U", as_of);
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index)
}

/// Standard notional for tests
pub fn standard_notional() -> Money {
    Money::new(1_000_000.0, Currency::USD).expect("valid money fixture")
}

/// Large notional for sensitivity tests
pub fn large_notional() -> Money {
    Money::new(100_000_000.0, Currency::USD).expect("valid money fixture")
}

/// Tolerance for PV checks (0.01 basis point of notional)
///
/// # Arguments
///
/// * `notional` - Trade notional the tolerance scales with.
pub fn pv_tolerance(notional: Money) -> f64 {
    notional.amount() * 1e-6
}
