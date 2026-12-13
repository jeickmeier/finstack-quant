//! Volatility differences with comparable quote conventions and expiry clocks.
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_models::volatility::measure_vol_surface_shift;
use time::Month;

fn sample_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date")
}

fn market_with_surface(surface: VolSurface) -> MarketContext {
    MarketContext::new().insert_surface(surface)
}

// Volatility Surface Shift Tests

#[test]
fn test_vol_surface_point_shift() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let _base_date = sample_date();
    let surface_t0 = VolSurface::builder("EQ-VOL")
        .expiries(&[0.25, 1.0, 2.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.30, 0.25, 0.22])
        .row(&[0.28, 0.23, 0.20])
        .row(&[0.26, 0.21, 0.18])
        .build()
        .expect("Should build surface");

    let surface_t1 = VolSurface::builder("EQ-VOL")
        .expiries(&[0.25, 1.0, 2.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.32, 0.27, 0.24])
        .row(&[0.30, 0.25, 0.22])
        .row(&[0.28, 0.23, 0.20])
        .build()
        .expect("Should build surface");

    let market_t0 = market_with_surface(surface_t0);
    let market_t1 = market_with_surface(surface_t1);

    let shift = measure_vol_surface_shift("EQ-VOL", &market_t0, &market_t1, 1.0, 1.0, 1.0)
        .expect("Should measure shift");

    // At expiry=1.0 and strike=1.0 (ATM), the constructed surfaces have:
    // - surface_t0: 0.23
    // - surface_t1: 0.25
    // so the expected shift is +0.02 = +2 vol points (percentage points).

    assert!(
        (shift - 0.02).abs() < 1e-14,
        "Expected 0.02 native volatility shift"
    );
}

#[test]
fn normal_surface_differences_support_finite_strikes_across_an_overflowing_span() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    use finstack_quant_models::volatility::get_surface_vol;

    let make = |row: &[f64]| {
        VolSurface::builder("NORMAL")
            .expiries(&[1.0])
            .secondary_values(&[-f64::MAX, f64::MAX])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(row)
            .build()
            .unwrap()
    };
    let opening = make(&[0.125, 0.625]);
    assert!((get_surface_vol(&opening, 1.0, 0.0).unwrap() - 0.375).abs() < 1e-15);
    let strike = f64::MAX * 0.5;
    assert!((get_surface_vol(&opening, 1.0, strike).unwrap() - 0.5).abs() < 1e-15);
    let closing = make(&[0.25, 0.75]);
    let difference = measure_vol_surface_shift(
        "NORMAL",
        &market_with_surface(opening),
        &market_with_surface(closing),
        1.0,
        1.0,
        strike,
    )
    .unwrap();
    assert!((difference - 0.125).abs() < 1e-15);
}

#[test]
fn surface_shifts_preserve_native_normal_units_and_reject_incompatible_inputs() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let grid = |quote_type, secondary_axis, sigma, shift: Option<&[f64]>| {
        VolSurface::from_grid(
            "VOL",
            &[1.0],
            &[1.0],
            &[sigma],
            VolGridOpts {
                secondary_axis,
                quote_type,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            shift,
        )
        .unwrap()
    };
    let normal = grid(VolQuoteType::Normal, VolSurfaceAxis::Strike, 0.008, None);
    let t0 = market_with_surface(normal.clone());
    let t1 = market_with_surface(grid(
        VolQuoteType::Normal,
        VolSurfaceAxis::Strike,
        0.009,
        None,
    ));
    let measured = measure_vol_surface_shift("VOL", &t0, &t1, 1.0, 1.0, 1.0).unwrap();
    assert!((measured - 0.001).abs() < 1e-14);
    let clock = VolatilityClock::new(
        sample_date(),
        DayCount::Act365F,
        DayCountContextState::default(),
    )
    .unwrap();
    for changed in [
        grid(
            VolQuoteType::BlackLognormal,
            VolSurfaceAxis::Strike,
            0.20,
            None,
        ),
        grid(VolQuoteType::Normal, VolSurfaceAxis::Tenor, 0.008, None),
        normal.with_expiry_clock(clock),
    ] {
        assert!(
            measure_vol_surface_shift("VOL", &t0, &market_with_surface(changed), 1.0, 1.0, 1.0)
                .is_err()
        );
    }
    let shifted = |shift| {
        market_with_surface(grid(
            VolQuoteType::ShiftedBlackLognormal,
            VolSurfaceAxis::Strike,
            0.2,
            Some(&[shift]),
        ))
    };
    assert!(
        measure_vol_surface_shift("VOL", &shifted(0.02), &shifted(0.03), 1.0, 1.0, 1.0).is_err()
    );
}

#[test]
fn surface_shifts_compare_only_active_displacements_and_use_each_expiry_clock() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let build = |anchor, shifts: &[f64]| {
        let surface = VolSurface::from_grid(
            "VOL",
            &[0.5, 1.0],
            &[1.0],
            &[0.12, 0.13],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::ShiftedBlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            Some(shifts),
        )
        .unwrap();
        let clock =
            VolatilityClock::new(anchor, DayCount::Act365F, DayCountContextState::default())
                .unwrap();
        market_with_surface(surface.with_expiry_clock(clock))
    };
    let opening = build(sample_date(), &[0.01, 0.02]);
    let closing = build(sample_date().next_day().unwrap(), &[0.02, 0.03]);
    let matched = measure_vol_surface_shift("VOL", &opening, &closing, 1.0, 0.5, 1.0).unwrap();
    assert!((matched + 0.01).abs() < 1e-14);
    assert!(measure_vol_surface_shift("VOL", &opening, &closing, 0.75, 0.5, 1.0).is_err());
}

#[test]
fn test_vol_surface_shift_across_expiry_coordinates() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface_t0 = VolSurface::builder("EQ-VOL")
        .expiries(&[0.25, 1.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.25, 0.24, 0.23])
        .row(&[0.22, 0.21, 0.20])
        .build()
        .expect("Should build surface");

    let surface_t1 = VolSurface::builder("EQ-VOL")
        .expiries(&[0.25, 1.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.27, 0.26, 0.25])
        .row(&[0.24, 0.23, 0.22])
        .build()
        .expect("Should build surface");

    let market_t0 = market_with_surface(surface_t0);
    let market_t1 = market_with_surface(surface_t1);

    let shift = measure_vol_surface_shift("EQ-VOL", &market_t0, &market_t1, 0.25, 1.0, 1.0)
        .expect("Should measure the two requested expiries");

    assert!((shift + 0.01).abs() < 1e-14);
}

#[test]
fn test_vol_surface_missing_error() {
    let market_t0 = MarketContext::new();
    let market_t1 = MarketContext::new();

    let result = measure_vol_surface_shift("MISSING", &market_t0, &market_t1, 1.0, 1.0, 1.0);

    assert!(result.is_err(), "Should error on missing surface");
}

#[test]
fn test_vol_surface_zero_shift() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface = VolSurface::builder("EQ-VOL")
        .expiries(&[0.25, 1.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.25, 0.24, 0.23])
        .row(&[0.22, 0.21, 0.20])
        .build()
        .expect("Should build surface");

    let market = market_with_surface(surface);

    let shift = measure_vol_surface_shift("EQ-VOL", &market, &market, 1.0, 1.0, 1.0)
        .expect("Should measure shift");

    assert_eq!(shift, 0.0, "Same surface should produce zero shift");
}

#[test]
fn test_vol_surface_single_expiry() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface_t0 = VolSurface::builder("TEST-VOL")
        .expiries(&[1.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.25, 0.24, 0.23])
        .build()
        .expect("Should build surface");

    let surface_t1 = VolSurface::builder("TEST-VOL")
        .expiries(&[1.0])
        .secondary_values(&[0.9, 1.0, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.27, 0.26, 0.25])
        .build()
        .expect("Should build surface");

    let market_t0 = market_with_surface(surface_t0);
    let market_t1 = market_with_surface(surface_t1);

    let shift = measure_vol_surface_shift("TEST-VOL", &market_t0, &market_t1, 1.0, 1.0, 1.0)
        .expect("Should measure shift");

    assert!(shift > 0.0, "Should detect positive shift");
}
