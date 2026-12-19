//! Money formatting, discount curves, volatility surface lookups and basis-point inputs.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::{FormatOpts, Money};
use finstack_quant_core::types::Bps;
use time::Month;

fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

// Money formatting parity

#[test]
fn format_with_default_matches_display() {
    let amt = Money::new(1_042_315.67, Currency::USD).expect("valid money fixture");
    assert_eq!(amt.format_with(FormatOpts::default()), "USD 1042315.67");
    assert_eq!(amt.format_with(FormatOpts::default()), amt.to_string());
}

#[test]
fn format_with_controls_grouping_and_currency() {
    let amt = Money::new(1_042_315.67, Currency::USD).expect("valid money fixture");
    let via_opts = amt.format_with(
        FormatOpts::new(Some(2), Some(true), None, None).expect("valid format options"),
    );
    assert_eq!(via_opts, "USD 1042315.67");

    let no_currency = amt.format_with(
        FormatOpts::new(Some(2), Some(false), None, None).expect("valid format options"),
    );
    assert_eq!(no_currency, "1042315.67");
}

#[test]
fn format_with_handles_negative_amounts() {
    let amt = Money::new(-1_234.5, Currency::USD).expect("valid money fixture");
    let grouped = FormatOpts::new(None, None, Some(","), None).expect("valid format options");
    assert_eq!(amt.format_with(grouped), "USD -1,234.50");
}

#[test]
fn validation_market_standard_builds_monotonic_curve() {
    let base = d(2025, 1, 1);
    let knots = [(0.0, 1.0), (1.0, 0.95), (5.0, 0.80)];

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("market-standard validation build");

    // Independent log-linear discount factors at the two interior dates.
    assert!((curve.df(0.25).unwrap() - 0.9872585449014338).abs() < 1e-14);
    assert!((curve.df(4.5).unwrap() - 0.8173709326722783).abs() < 1e-14);
}

#[test]
fn validation_negative_rate_friendly_builds_increasing_discount_factors() {
    let base = d(2025, 1, 1);
    let knots = [(0.0, 1.0), (1.0, 1.002), (5.0, 0.99)];

    let curve = DiscountCurve::builder("EUR-OIS")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("negative-rate validation build");

    // Independent log-linear discount factors at the two interior dates.
    assert!((curve.df(0.5).unwrap() - 1.000999500499376).abs() < 1e-14);
    assert!((curve.df(4.5).unwrap() - 0.99149210519613).abs() < 1e-14);
}

#[test]
fn validation_raw_allows_non_monotonic_without_forward_floor() {
    let base = d(2025, 1, 1);
    let knots = [(0.0, 1.0), (1.0, 1.001), (5.0, 0.98)];

    let curve = DiscountCurve::builder("RAW")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("raw validation build");

    // Independent log-linear discount factors at the two interior dates.
    assert!((curve.df(0.5).unwrap() - 1.000499875062461).abs() < 1e-14);
    assert!((curve.df(4.5).unwrap() - 0.9826007152214321).abs() < 1e-14);
}

// VolSurface construction parity

fn sample_grid() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let expiries = vec![0.25, 0.5, 1.0, 2.0];
    let strikes = vec![80.0, 90.0, 100.0, 110.0, 120.0];
    let vols = vec![
        0.180, 0.181, 0.182, 0.183, 0.184, 0.185, 0.186, 0.187, 0.188, 0.189, 0.190, 0.191, 0.192,
        0.193, 0.194, 0.195, 0.196, 0.197, 0.198, 0.199,
    ];
    (expiries, strikes, vols)
}

#[test]
fn vol_surface_explicit_grid_opts_construct_consistently() {
    let (exp, strikes, vols) = sample_grid();
    let opts = VolGridOpts {
        secondary_axis: VolSurfaceAxis::Strike,
        quote_type: VolQuoteType::BlackLognormal,
        interpolation_mode: VolInterpolationMode::Vol,
    };
    let surface = VolSurface::from_grid("S", &exp, &strikes, &vols, opts, None).unwrap();

    for (i, &e) in exp.iter().enumerate() {
        for (j, &k) in strikes.iter().enumerate() {
            let expected = vols[i * strikes.len() + j];
            let actual =
                finstack_quant_models::volatility::get_surface_vol(&surface, e, k).unwrap();
            assert!(
                (actual - expected).abs() < 1e-15,
                "expiry {e}, strike {k}: expected {expected}, got {actual}"
            );
        }
    }
}

#[test]
fn vol_surface_builder_matches_grid_constructor() {
    let (expiries, strikes, vols) = sample_grid();
    let mut builder = VolSurface::builder("S")
        .expiries(&expiries)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Tenor)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::TotalVariance);
    for row in vols.chunks(strikes.len()) {
        builder = builder.row(row);
    }
    let built = builder.build().expect("builder surface");
    let direct = VolSurface::from_grid(
        "S",
        &expiries,
        &strikes,
        &vols,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Tenor,
            quote_type: VolQuoteType::Normal,
            interpolation_mode: VolInterpolationMode::TotalVariance,
        },
        None,
    )
    .expect("direct surface");

    assert_eq!(built.vols(), vols);
    assert_eq!(direct.vols(), vols);
    assert_eq!(built.expiries(), direct.expiries());
    assert_eq!(built.secondary_values(), direct.secondary_values());
    assert_eq!(built.secondary_axis(), direct.secondary_axis());
    assert_eq!(built.quote_type(), direct.quote_type());
    assert_eq!(built.interpolation_mode(), direct.interpolation_mode());
    for &expiry in &expiries {
        for &strike in &strikes {
            assert_eq!(
                finstack_quant_models::volatility::get_surface_vol(&built, expiry, strike)
                    .expect("builder value"),
                finstack_quant_models::volatility::get_surface_vol(&direct, expiry, strike)
                    .expect("direct value")
            );
        }
    }
}

#[test]
fn from_grid_preserves_axis_and_interpolation_mode() {
    let (exp, strikes, vols) = sample_grid();
    let surface = VolSurface::from_grid(
        "S",
        &exp,
        &strikes,
        &vols,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Tenor,
            quote_type: VolQuoteType::Normal,
            interpolation_mode: VolInterpolationMode::TotalVariance,
        },
        None,
    )
    .unwrap();

    assert_eq!(surface.secondary_axis(), VolSurfaceAxis::Tenor);
    assert_eq!(surface.quote_type(), VolQuoteType::Normal);
    assert_eq!(
        surface.interpolation_mode(),
        VolInterpolationMode::TotalVariance
    );
    for (&e, row) in exp.iter().zip(vols.as_chunks::<5>().0) {
        for (&k, &expected) in strikes.iter().zip(row) {
            let actual =
                finstack_quant_models::volatility::get_surface_vol(&surface, e, k).unwrap();
            assert!((actual - expected).abs() < 1e-15);
        }
    }
}

// VolSurface bilinear evaluation parity (value_checked vs value_clamped)

#[test]
fn value_checked_matches_value_clamped_on_interior() {
    let (exp, strikes, vols) = sample_grid();
    let surface = VolSurface::from_grid(
        "S",
        &exp,
        &strikes,
        &vols,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap();
    // Strictly interior samples (not on grid edges) exercise the
    // shared bilinear kernel used by both evaluators.
    // Independent bilinear samples on the supplied decimal quote grid.
    let test_pts = [
        (0.35, 85.0, 0.1825),
        (0.75, 95.0, 0.189),
        (1.5, 100.5, 0.19455),
        (1.75, 115.0, 0.19725),
    ];
    for (e, k, expected) in test_pts {
        let a = finstack_quant_models::volatility::get_surface_vol(&surface, e, k).unwrap();
        let b = finstack_quant_models::volatility::get_surface_vol_clamped(&surface, e, k)
            .expect("valid volatility lookup");
        assert!((a - expected).abs() < 1e-15);
        assert!((b - expected).abs() < 1e-15);
        assert!(
            (a - b).abs() < 1e-15,
            "interior bilinear mismatch at (e={e}, k={k}): checked={a}, clamped={b}",
        );
    }
}

#[test]
fn bp_try_new_rejects_non_finite() {
    assert_eq!(Bps::try_new(25.0).unwrap().as_bp(), 25);
    assert!(Bps::try_new(f64::NAN).is_err());
    assert!(Bps::try_new(f64::INFINITY).is_err());
}
