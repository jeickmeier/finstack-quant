//! Rejections at the equity barrier consumers (record CORE-CONVENTIONS-020).
//!
//! The QuantLib values around the barrier are goldens. The inputs here state no
//! expected value.

use super::helpers::{DISC_ID, DIV_ID, SPOT_ID, VOL_ID, build_market_with_day_count};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
use finstack_quant_valuations_exotics::exotics::barrier_option::BarrierOption;
use time::macros::date;

const AS_OF: Date = date!(2026 - 04 - 30);
const EXPIRY: Date = date!(2027 - 04 - 30);

fn market() -> MarketContext {
    build_market_with_day_count(AS_OF, 100.0, 0.20, 0.05, 0.02, DayCount::Act365F)
}

/// A one-year up-and-in call with a 3 USD rebate at expiry. A seasoned option
/// has a discrete observation before the valuation date.
fn option(seasoned: bool) -> BarrierOption {
    BarrierOption {
        expiry_fixing: None,
        id: "UP-AND-IN-CALL".into(),
        underlying_ticker: SPOT_ID.into(),
        strike: 100.0,
        barrier: 120.0,
        rebate: Some(Money::new(3.0, Currency::USD).expect("rebate")),
        rebate_timing: Some(PayoutTiming::AtExpiry),
        option_type: OptionType::Call,
        barrier_type: BarrierType::UpAndIn,
        expiry: EXPIRY,
        observed_barrier_breached: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        monitoring: if seasoned {
            Monitoring::Discrete {
                observation_dates: vec![date!(2026 - 01 - 30), date!(2026 - 10 - 30), EXPIRY],
            }
        } else {
            Monitoring::Continuous
        },
        discount_curve_id: DISC_ID.into(),
        spot_id: SPOT_ID.into(),
        vol_surface_id: VOL_ID.into(),
        div_yield_id: Some(DIV_ID.into()),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn price(
    model: ModelKey,
    option: &BarrierOption,
    market: &MarketContext,
) -> finstack_quant_core::Result<f64> {
    let registry = finstack_quant_valuations_exotics::EXOTICS.pricers();
    let pricer = registry
        .get_pricer(PricerKey::new(InstrumentType::BarrierOption, model))
        .expect("barrier pricer is registered");
    pricer
        .price_dyn(option, market, AS_OF)
        .map(|result| result.value.amount())
        .map_err(|error| finstack_quant_core::Error::Validation(error.to_string()))
}

#[test]
fn past_discrete_observation_without_recorded_history_is_rejected_by_every_engine() {
    let option = option(true);
    let market = market();
    for model in [
        ModelKey::BarrierBSContinuous,
        ModelKey::MonteCarloGBM,
        ModelKey::PdeCrankNicolson1D,
    ] {
        let error = price(model, &option, &market).expect_err("history is required");
        let text = error.to_string();
        assert!(
            text.contains("observed_barrier_breached") || text.contains("continuous monitoring"),
            "{model:?}: {text}"
        );
    }
}

#[test]
fn nonfinite_barrier_is_an_owner_validation_error() {
    let market = market();
    for barrier in [f64::NAN, f64::INFINITY] {
        let mut option = option(false);
        option.barrier = barrier;
        assert!(option.validate_invariants().is_err(), "barrier {barrier}");
        for model in [
            ModelKey::BarrierBSContinuous,
            ModelKey::MonteCarloGBM,
            ModelKey::PdeCrankNicolson1D,
        ] {
            assert!(
                price(model, &option, &market).is_err(),
                "{model:?} accepted barrier {barrier}"
            );
        }
    }
}
