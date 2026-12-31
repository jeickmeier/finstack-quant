//! Criterion benchmark for SABR slice calibration.

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::schema::{StepParams, VolSurfaceParams};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::QuoteId;
use finstack_quant_calibration::quotes::VolQuote;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/support/calibration.rs"]
mod calibration_support;
use calibration_support::execute_step;
use std::hint::black_box;
use time::Month;

fn bench_sabr_slice(c: &mut Criterion) {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    // Two complete slices let the production calendar-spread check
    // evaluate the forward-moneyness overlap across expiries.
    let quotes = [
        ("SPY-1Y-90", time::macros::date!(2026 - 01 - 01), 90.0),
        ("SPY-1Y-100", time::macros::date!(2026 - 01 - 01), 100.0),
        ("SPY-1Y-110", time::macros::date!(2026 - 01 - 01), 110.0),
        ("SPY-2Y-90", time::macros::date!(2027 - 01 - 01), 90.0),
        ("SPY-2Y-100", time::macros::date!(2027 - 01 - 01), 100.0),
        ("SPY-2Y-110", time::macros::date!(2027 - 01 - 01), 110.0),
    ]
    .map(|(id, expiry, strike)| VolQuote::OptionVol {
        id: QuoteId::new(id),
        underlying: "SPY".into(),
        expiry,
        strike,
        vol: 0.20,
    });
    let settings = CalibrationConfig::default();
    let params = VolSurfaceParams {
        sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        },
        sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
        vol_surface_id: "SPY-VOL".to_string(),
        base_date,
        underlying_ticker: "SPY".to_string(),
        discount_curve_id: Some("USD-OIS".into()),
        beta: 0.5,
        target_expiries: vec![1.0, 2.0],
        target_strikes: vec![90.0, 100.0, 110.0],
        spot_override: None,
        dividend_yield_override: None,
        expiry_extrapolation:
            finstack_quant_calibration::api::schema::FittedExpiryExtrapolation::Error,
    };
    let step = StepParams::VolSurface(params);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_price(
            "SPY",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert_price(
            "SPY-DIVYIELD",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(0.0)
                .expect("valid scalar"),
        );
    let market_quotes: Vec<MarketQuote> = quotes.iter().cloned().map(MarketQuote::Vol).collect();
    let (fitted, report) =
        execute_step(&step, &market_quotes, &market, &settings).expect("SABR slice");
    assert!(report.success);
    let surface = fitted.get_surface("SPY-VOL").expect("delivered SPY smile");
    assert_eq!(surface.expiries(), &[1.0, 2.0]);
    assert_eq!(surface.secondary_values(), &[90., 100., 110.]);
    // All six independent annual quotes are 20%. Use the standard
    // market fit budget of 0.1 volatility points at each strike.
    for &vol in surface.vols() {
        assert!((vol - 0.2).abs() <= 1e-3, "SPY vol {vol}");
    }
    c.bench_function("sabr_slice_calibration", |b| {
        b.iter(|| {
            let result = execute_step(
                black_box(&step),
                black_box(&market_quotes),
                black_box(&market),
                black_box(&settings),
            )
            .expect("SABR slice must calibrate");
            assert!(result.1.success, "SABR slice must pass quote validation");
            result
        })
    });
}

criterion_group!(benches, bench_sabr_slice);
criterion_main!(benches);
