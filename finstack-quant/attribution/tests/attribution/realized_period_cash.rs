//! Period cash at the realized fixing (audit 2026-12-06, Q9).
//!
//! A floating coupon that resets AND pays inside the attribution window is
//! cash the holder actually received at the fixing published by T1. The
//! total-return P&L must add that realized amount, not the coupon projected
//! from the T0 forward curve. Carry keeps the projected coupon; the
//! difference is a rate-fixing move and lands in rates.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::{
    Bond, CashflowSpec, FloatingBondParams,
};
use std::sync::Arc;
use time::macros::date;

const INDEX: &str = "USD-SOFR-3M";

fn market(base: time::Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.04_f64).exp()),
            (5.0, (-0.2_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert(ForwardCurve::flat(INDEX, base, 0.03, DayCount::Act360).unwrap())
        .unwrap()
}

#[test]
fn coupon_resetting_and_paying_inside_the_window_uses_the_realized_fixing() {
    let as_of_t0 = date!(2024 - 09 - 30);
    let reset = date!(2024 - 10 - 02);
    let as_of_t1 = date!(2025 - 01 - 03);
    let mut bond = Bond::floating(FloatingBondParams {
        id: "FRN-IN-WINDOW".into(),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        forward_curve_id: INDEX.into(),
        spread_bp: 0.into(),
        issue_date: reset,
        maturity: date!(2026 - 01 - 02),
        frequency: Tenor::quarterly(),
        quote_compounding: Compounding::QUARTERLY,
        day_count: DayCount::Act360,
        discount_curve_id: "USD-OIS".into(),
    })
    .unwrap();
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!()
    };
    spec.rate_spec.reset_lag_days = 0;
    let instrument: Arc<dyn Instrument> = Arc::new(bond);

    let market_t0 = market(as_of_t0);
    // The 2024-10-02 fixing published at 7.5%, far from the 3% projection.
    let mut market_t1 = market(as_of_t1);
    market_t1
        .insert_fixing(
            INDEX,
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(reset, 0.075), (date!(2025 - 01 - 02), 0.03)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .unwrap();
    let market_t1 = market_t1
        .with_published_fixings(date!(2025 - 01 - 02), vec![INDEX.into()])
        .unwrap();

    // Hand: the first coupon 2024-10-02 → 2025-01-02 is 92 days Act/360 at
    // the realized 7.5%.
    let realized_coupon = 1_000_000.0 * 0.075 * 92.0 / 360.0;
    // Before the fix every method booked the 3% projection, 7,696.77.
    let projected_coupon = 7_696.77;
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let reference = attribute_pnl(&AttributionMethod::Parallel, &request)
        .unwrap()
        .rates_curves_pnl
        .amount();
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        AttributionMethod::MetricsBased,
    ] {
        let pnl = attribute_pnl(&method, &request)
            .unwrap_or_else(|e| panic!("{method:?} with an in-window reset: {e}"));
        let mtm = pnl.mark_to_market_pnl.expect("raw endpoint P&L").amount();
        let cash = pnl.total_pnl.amount() - mtm;
        assert!(
            (cash - realized_coupon).abs() < 1e-6,
            "{method:?}: period cash {cash} vs realized coupon {realized_coupon}; notes {:?}",
            pnl.meta.notes
        );
        // The fixing surprise in that cash (≈ 11,470) is rates, not residual.
        assert!(
            pnl.rates_curves_pnl.amount() > realized_coupon - projected_coupon - 100.0,
            "{method:?}: rates {} must hold the fixing surprise; notes {:?}",
            pnl.rates_curves_pnl.amount(),
            pnl.meta.notes
        );
        assert!(
            (pnl.rates_curves_pnl.amount() - reference).abs() < 0.02 * reference.abs(),
            "{method:?}: rates {} vs Parallel {reference}",
            pnl.rates_curves_pnl.amount()
        );
    }
}
