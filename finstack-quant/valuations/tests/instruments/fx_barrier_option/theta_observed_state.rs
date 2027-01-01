//! Theta for seasoned FX barrier and touch options.
//!
//! Theta holds the market fixed, so the observed barrier state over the roll
//! is the one the as-of spot implies: breached only when the current spot is
//! at or beyond the barrier. These tests check independently valued one-day changes
//! with that state and verify that ordinary pricing of the
//! rolled instrument without observed state still fails.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_core::types::PayoutTiming;
use finstack_quant_core::types::{BarrierDirection, CurveId};
use finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations::instruments::fx::fx_touch_option::{FxTouchOption, TouchType};
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;

/// An up-and-out call: instrument, market and valuation date.
/// Its monitoring starts on the valuation date, so any theta roll enters the
/// monitored window with no observed barrier state.
fn inputs() -> (FxBarrierOption, MarketContext, Date) {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/fx_barrier_inputs.json"))
            .expect("inputs JSON");
    let market: MarketContext = serde_json::from_value(fixture["market"].clone()).expect("market");
    let envelope: InstrumentEnvelope =
        serde_json::from_value(fixture["instrument"].clone()).expect("instrument");
    let InstrumentJson::FxBarrierOption(option) = envelope.instrument else {
        panic!("the instrument is an FX barrier option");
    };
    let as_of = finstack_quant_core::dates::parse_iso_date(
        fixture["valuation_date"].as_str().expect("valuation date"),
    )
    .expect("ISO valuation date");
    (option, market, as_of)
}

fn eurusd_spot(market: &MarketContext, as_of: Date) -> f64 {
    market
        .fx()
        .expect("FX matrix")
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("EURUSD quote")
        .rate
}

fn theta(instrument: &dyn Instrument, market: &MarketContext, as_of: Date) -> f64 {
    let result = instrument
        .price_with_metrics(market, as_of, &[MetricId::Theta], PricingOptions::default())
        .expect("theta prices");
    result
        .get_measures()
        .get(&MetricId::Theta)
        .copied()
        .expect("theta in measures")
}

fn assert_close(actual: f64, expected: f64, label: &str) {
    assert!(actual.is_finite(), "{label}: theta must be finite");
    assert!(
        (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
        "{label}: theta {actual} must equal the spot-held reprice {expected}"
    );
}

#[test]
fn fx_barrier_theta_rolls_observed_state_with_spot_held() {
    let (option, market, as_of) = inputs();
    let spot = eurusd_spot(&market, as_of);
    assert!(spot < option.barrier, "spot sits below the up barrier");

    let rolled_date = as_of + time::Duration::days(1);
    let rolled_market = market.condition(rolled_date).expect("condition market");
    assert!(
        option.value(&rolled_market, rolled_date).is_err(),
        "ordinary seasoned pricing still requires observed_barrier_breached"
    );

    // QuantLib 1.43 AnalyticBarrierEngine, 91 to 90 ACT/365F days,
    // EUR 1m at 1.10, 10% volatility, flat USD 4% / EUR 2.5%.
    let expected = -69.940_576_213_222_81;
    let actual = theta(&option, &market, as_of);
    assert_close(actual, expected, "FX up-and-out call");
    assert!(
        actual < 0.0,
        "a long up-and-out call far from its barrier decays, got {actual}"
    );
}

#[test]
fn fx_barrier_theta_with_spot_beyond_barrier_rolls_as_breached() {
    let (mut option, market, as_of) = inputs();
    option.barrier = 1.122;
    option.barrier_type = finstack_quant_core::types::BarrierType::DownAndIn;
    assert!(eurusd_spot(&market, as_of) < option.barrier);

    // The already breached knock-in is vanilla. QuantLib 1.43
    // AnalyticEuropeanEngine, same USD one-day change as above.
    assert_close(
        theta(&option, &market, as_of),
        -141.028_102_718_300_94,
        "FX down-and-in call with spot at or below its barrier",
    );
}

/// One-touch EURUSD option on the same market, monitored from `as_of`.
fn touch(market_as_of: Date, barrier: f64, direction: BarrierDirection) -> FxTouchOption {
    let mut option = FxTouchOption::example().expect("example touch option");
    option.barrier = barrier;
    option.barrier_direction = direction;
    option.touch_type = TouchType::OneTouch;
    option.payout_timing = PayoutTiming::AtExpiry;
    option.payout_amount = Money::new(1_000_000.0, Currency::USD).expect("payout");
    option.monitoring_start_date = Some(market_as_of);
    option.expiry = market_as_of + time::Duration::days(91);
    option.payment_date = option.expiry;
    option.vol_surface_id = CurveId::new("EURUSD-BARRIER-VOL-QL");
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option
}

#[test]
fn fx_touch_theta_rolls_observed_state_with_spot_held() {
    let (_, market, as_of) = inputs();
    // Independently evaluated USD one-day changes from the lognormal
    // first-passage probability and, once touched, the expiry cash claim.
    // Both use the same 91-to-90-day roll and rates as the barrier case.
    for (barrier, direction, expected, label) in [
        (
            1.25,
            BarrierDirection::Up,
            -469.973_764_728_22,
            "up one-touch above spot",
        ),
        (
            1.10,
            BarrierDirection::Down,
            108.507_530_032_657_09,
            "down one-touch at spot",
        ),
    ] {
        let option = touch(as_of, barrier, direction);
        let rolled_date = as_of + time::Duration::days(1);
        let rolled_market = market.condition(rolled_date).expect("condition market");
        assert!(
            option.value(&rolled_market, rolled_date).is_err(),
            "{label}: ordinary seasoned pricing still requires observed_barrier_breached"
        );
        assert_close(theta(&option, &market, as_of), expected, label);
    }
}
