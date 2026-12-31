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

/// The option expires on day 10 of a 30-day window and settles on day 12.
/// Theta caps its roll at settlement, so `ThetaPeriodDays` is 12, not 30.
/// Before the fix metrics-based carry demanded an exact 30-day horizon and
/// the whole call failed.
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
    let pnl = attribute_pnl(&AttributionMethod::MetricsBased, &request)
        .unwrap_or_else(|e| panic!("metrics-based over an expiring window: {e}"));
    // BSM cash call on 100, strike 90, 1,000 units, 4% and 20%:
    // USD 10,099.124356843 at 10 days. Carry holds the opening spot of 100,
    // which settles at USD 10,000. The recorded exercise spot of 100.5 pays
    // USD 10,500, so the holder made USD 400.875643157 in all.
    let hand_carry: f64 = -99.124356843;
    let hand_total: f64 = 400.875643157;
    assert!(
        (pnl.total_pnl.amount() - hand_total).abs() < 1e-6,
        "{pnl:?}"
    );
    assert!((pnl.pv_t0.unwrap().amount() - 10_099.124356843).abs() < 1e-6);
    assert!(
        (pnl.carry.amount() - hand_carry).abs() <= 1e-6 * hand_carry.abs().max(1.0),
        "carry {} vs hand {hand_carry}; notes {:?}",
        pnl.carry.amount(),
        pnl.meta.notes
    );
}

/// Taylor measures rate and vol sensitivities at the horizon. An option that
/// expires inside the window has none left there: the call still prices and
/// books no rate or vol P&L.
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
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap_or_else(|e| panic!("Taylor over an expiring window: {e}"));
    assert!(!pnl.result_invalid, "{:?}", pnl.meta.notes);
    assert!(pnl.rates_curves_pnl.amount().abs() < 1e-9, "{pnl:?}");
    assert!(pnl.vol_pnl.amount().abs() < 1e-9, "{pnl:?}");
}
