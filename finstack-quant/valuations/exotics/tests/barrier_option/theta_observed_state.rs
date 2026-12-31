//! Theta for seasoned equity barrier options.
//!
//! Theta holds the market fixed, so observation dates inside the roll see the
//! as-of spot: the barrier is breached over the roll only when that spot is
//! at or beyond it. Verify the observed state and the resulting USD theta.

use super::helpers::*;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::BarrierType;
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_exotics::exotics::barrier_option::BarrierOption;
use time::macros::date;

const SPOT: f64 = 100.0;

fn market(as_of: Date) -> MarketContext {
    build_market_with_day_count(as_of, SPOT, 0.2, 0.05, 0.01, DayCount::Act365F)
}

fn theta(option: &BarrierOption, market: &MarketContext, as_of: Date) -> f64 {
    option
        .price_with_metrics(market, as_of, &[MetricId::Theta], PricingOptions::default())
        .expect("theta prices")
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
fn discrete_barrier_theta_observes_the_held_spot_on_dates_inside_the_roll() {
    let as_of = date!(2024 - 01 - 02);
    let expiry = date!(2024 - 04 - 02);

    // Offline NumPy Philox4x32-10 stream 3860874518790595566, 2,000
    // paths. GBM spot observations on days 0, 31, 62, 91. The knocked-in
    // rolled leg is a QuantLib 1.43 BlackCalculator vanilla call.
    for (barrier_type, barrier, breached, expected) in [
        (BarrierType::UpAndOut, 120.0, false, -0.1274906031663341),
        (BarrierType::DownAndIn, SPOT, true, -0.05472401724213327),
    ] {
        let mut option = create_down_and_out_call(as_of, expiry, 100.0, barrier, DayCount::Act365F);
        option
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        option.barrier_type = barrier_type;
        option.monitoring = Monitoring::Discrete {
            observation_dates: vec![as_of, date!(2024 - 02 - 02), date!(2024 - 03 - 04), expiry],
        };
        option.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);
        let rolled = as_of + time::Duration::days(1);
        assert!(
            option
                .value(&market(as_of).condition(rolled).expect("condition"), rolled)
                .is_err(),
            "{barrier_type:?}: ordinary pricing past an observation date still requires observed_barrier_breached"
        );

        let observed = option
            .theta_observed_state(&market(as_of), as_of, rolled, option.default_model())
            .expect("roll state")
            .expect("one observed date");
        let rolled_option = observed
            .as_any()
            .downcast_ref::<BarrierOption>()
            .expect("barrier");
        assert_eq!(rolled_option.observed_barrier_breached, Some(breached));
        let label = format!("discrete {barrier_type:?}");
        let actual = theta(&option, &market(as_of), as_of);
        assert_close(actual, expected, &label);
    }
}

#[test]
fn continuous_barrier_theta_capped_at_expiry_uses_the_held_spot() {
    let expiry = date!(2024 - 04 - 02);
    let as_of = date!(2024 - 04 - 01);
    let mut option = create_down_and_out_call(as_of, expiry, 95.0, 80.0, DayCount::Act365F);
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    // QuantLib 1.43 analytic barrier, one ACT/365F day remaining.
    let expected = -0.010273206744364494;
    let observed = option
        .theta_observed_state(&market(as_of), as_of, expiry, option.default_model())
        .expect("expiry roll")
        .expect("terminal state");
    assert_eq!(
        observed
            .as_any()
            .downcast_ref::<BarrierOption>()
            .expect("barrier")
            .observed_barrier_breached,
        Some(false)
    );
    let actual = theta(&option, &market(as_of), as_of);
    assert_close(
        actual,
        expected,
        "continuous down-and-out call rolled to expiry",
    );
    assert!(
        actual < 0.0,
        "an in-the-money down-and-out call loses its remaining time value, got {actual}"
    );
}
