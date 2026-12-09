//! Linear methods measure rate moves against the forward-rolled opening curve
//! (audit 2026-12-06, Q1; decision D3).
//!
//! Theta rolls the market by conditioning it to T1, which realizes the
//! forwards. A closing market equal to that rolled opening market therefore
//! has no rate move: every P&L is carry. Measuring constant-maturity moves
//! `z1(t) − z0(t)` instead books ≈ DV01 × 2·slope·Δt of rates P&L on a sloped
//! curve and the negative of it in residual.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use std::sync::Arc;
use time::macros::date;

/// Zero curve z(t) = 3% + 10bp·t, sampled every half year to 15y.
fn sloped_curve(base: Date) -> DiscountCurve {
    let knots: Vec<(f64, f64)> = (0..=30)
        .map(|i| {
            let t = f64::from(i) * 0.5;
            (t, (-(0.03 + 0.001 * t) * t).exp())
        })
        .collect();
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("sloped curve")
}

#[test]
fn linear_methods_book_no_rates_pnl_when_the_curve_rolls_down_its_forwards() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 02 - 14);
    let bond = Bond::fixed(
        "SLOPE-BOND",
        Money::new(10_000_000.0, Currency::USD).unwrap(),
        Rate::from_decimal(0.045).unwrap(),
        date!(2025 - 01 - 01),
        date!(2035 - 01 - 01),
        StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new().insert(sloped_curve(as_of_t0)).unwrap();
    // The closing market is the opening one with its forwards realized.
    let market_t1 = market_t0.condition(as_of_t1).unwrap();
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    for method in [
        AttributionMethod::MetricsBased,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        // Constant-maturity measurement would book ≈ −DV01 × 2·10bp·30/365
        // ≈ −$13k here. The forward-rolled move is exactly zero.
        assert!(
            pnl.rates_curves_pnl.amount().abs() < 1.0,
            "{method:?}: rates {} on an unchanged (forward-realized) market; notes {:?}",
            pnl.rates_curves_pnl.amount(),
            pnl.meta.notes
        );
    }
}

/// Taylor measures DV01 at the horizon (the opening curves rolled to T1,
/// valued at T1), so over a long window it sees the bond's shortened
/// duration. With a T0 DV01 a one-year bond's rates P&L over three months
/// overstates the move's effect by about a quarter and leaves it in residual.
/// What remains without gamma is the convexity term, about 0.2% here.
#[test]
fn taylor_dv01_is_measured_at_the_horizon() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
    use finstack_quant_core::types::CurveId;
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 04 - 15);
    let bond = Bond::fixed(
        "SHORT-BOND",
        Money::new(10_000_000.0, Currency::USD).unwrap(),
        Rate::from_decimal(0.045).unwrap(),
        date!(2025 - 01 - 01),
        date!(2026 - 01 - 15),
        StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new().insert(sloped_curve(as_of_t0)).unwrap();
    let rolled = market_t0.condition(as_of_t1).unwrap();
    let market_t1 = rolled
        .bump([MarketBump::DiscountCurve {
            id: CurveId::new("USD-OIS"),
            spec: BumpSpec::parallel_bp(50.0),
        }])
        .unwrap();
    let exact = instrument.value(&market_t1, as_of_t1).unwrap().amount()
        - instrument.value(&rolled, as_of_t1).unwrap().amount();
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(
        ((pnl.rates_curves_pnl.amount() - exact) / exact).abs() < 0.01,
        "rates {} vs horizon reprice {exact}; notes {:?}",
        pnl.rates_curves_pnl.amount(),
        pnl.meta.notes
    );
    assert!(
        pnl.residual.amount().abs() < 0.01 * exact.abs(),
        "residual {}",
        pnl.residual.amount()
    );
}
