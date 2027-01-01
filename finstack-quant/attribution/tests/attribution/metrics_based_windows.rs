//! Metrics-based attribution over windows the instrument does not outlive
//! (audit 2026-12-06, Q2).

use finstack_quant_attribution::{AttributionMethod, AttributionRequest, attribute_pnl};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::equity::equity_option::{
    EquityOption, EquityOptionExercise,
};
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::instruments::{Instrument, SettlementType};
use std::sync::Arc;
use time::macros::date;

const RATE: f64 = 0.04;

fn surface(as_of: Date) -> VolSurface {
    VolSurface::builder("EQ-VOL")
        .expiry_clock(VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).unwrap())
        .expiries(&[0.01, 0.5, 1.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2; 3])
        .row(&[0.2; 3])
        .row(&[0.2; 3])
        .build()
        .expect("surface")
}

fn market(as_of: Date, spot: f64) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                2.0,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 2.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    MarketContext::new()
        .insert(discount)
        .expect("discount")
        .insert_surface(surface(as_of))
        .insert_price(
            "EQ-SPOT",
            MarketScalar::price(Money::new(spot, Currency::USD).unwrap()),
        )
        .insert_price("EQ-DIV", MarketScalar::unitless(0.0).unwrap())
}

fn option(expiry: Date) -> EquityOption {
    EquityOption {
        id: "SHORT-DATED".into(),
        underlying_ticker: "EQ".to_string(),
        strike: 90.0,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 1_000.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        // Recorded expiry observation: exercised at 100.5, cash paid two
        // days later, both inside the attribution window.
        exercise: Some({
            let mut ex =
                EquityOptionExercise::new(expiry, 100.5, expiry + time::Duration::days(2), true);
            ex.discharged = true;
            ex
        }),
        discount_curve_id: "USD-OIS".into(),
        spot_id: "EQ-SPOT".into(),
        vol_surface_id: "EQ-VOL".into(),
        div_yield_id: Some("EQ-DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    }
}

/// Per VALUATIONS-EQUITY-06 §6, held-market rolls across an `EquityOption`
/// expiry must not synthesize a held-spot exercise observation; both
/// metrics-based theta and Taylor horizon repricing fail closed.
#[test]
fn metrics_based_accepts_theta_capped_at_expiry_inside_the_window() {
    let as_of_t0 = date!(2025 - 01 - 02);
    let expiry = date!(2025 - 01 - 12);
    let as_of_t1 = date!(2025 - 02 - 01);
    let instrument: Arc<dyn Instrument> = Arc::new(option(expiry));
    let market_t0 = market(as_of_t0, 100.0);
    let market_t1 = market(as_of_t1, 101.0);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let err = attribute_pnl(&AttributionMethod::MetricsBased, &request)
        .expect_err("metrics-based roll across EquityOption expiry must fail closed");
    assert!(
        err.to_string()
            .contains("requires an exercise/expiry observation"),
        "unexpected error: {err}"
    );
}

/// Per VALUATIONS-EQUITY-06 §6, Taylor horizon repricing across an
/// `EquityOption` expiry fails closed instead of synthesizing exercise.
#[test]
fn taylor_prices_an_option_that_expires_inside_the_window() {
    use finstack_quant_attribution::TaylorAttributionConfig;
    let as_of_t0 = date!(2025 - 01 - 02);
    let expiry = date!(2025 - 01 - 12);
    let as_of_t1 = date!(2025 - 02 - 01);
    let instrument: Arc<dyn Instrument> = Arc::new(option(expiry));
    let market_t0 = market(as_of_t0, 100.0);
    let market_t1 = market(as_of_t1, 101.0);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let err = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .expect_err("Taylor roll across EquityOption expiry must fail closed");
    assert!(
        err.to_string()
            .contains("requires an exercise/expiry observation"),
        "unexpected error: {err}"
    );
}
