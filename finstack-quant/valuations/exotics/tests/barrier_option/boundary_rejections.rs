//! Equity barrier monitoring boundaries (record CORE-CONVENTIONS-020).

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
fn recorded_continuous_hit_and_new_contact_have_different_cash_states() {
    let mut contract = option(false);
    contract.barrier_type = BarrierType::UpAndOut;
    contract.observed_barrier_breached = Some(true);
    let market = market();
    for engine in [
        ModelKey::BarrierBSContinuous,
        ModelKey::MonteCarloGBM,
        ModelKey::MonteCarloHeston,
        ModelKey::PdeCrankNicolson1D,
    ] {
        contract.rebate_timing = Some(PayoutTiming::AtHit);
        assert_eq!(price(engine, &contract, &market).unwrap(), 0.0);
        contract.rebate_timing = Some(PayoutTiming::AtExpiry);
        // QuantLib FlatForward at 5%, one year, USD 3 total.
        let deferred = price(engine, &contract, &market).unwrap();
        assert!((deferred - 2.853_688_273_502_142).abs() < 1e-12);
    }
    contract.observed_barrier_breached = Some(false);
    contract.barrier = 100.0;
    contract.rebate_timing = Some(PayoutTiming::AtHit);
    assert_eq!(
        price(ModelKey::BarrierBSContinuous, &contract, &market).unwrap(),
        3.0
    );
}

#[test]
fn near_barrier_prices_match_quantlib_before_first_contact() {
    let mut contract = option(false);
    contract.barrier_type = BarrierType::UpAndOut;
    contract.rebate_timing = Some(PayoutTiming::AtHit);
    // QuantLib 1.44.1 AnalyticBarrierEngine, generate_barrier_boundary_quantlib.py
    // market. At 119 the discounted cash and surviving call second moments
    // are 8.689436056785478 and 0.706613443362456 (first-passage transform
    // and 64-node quadrature of the killed normal density). The 100k-path
    // standard error is 0.00234645. Use five SE for MC and half a cent for
    // the PDE. At the adjacent binary64 spot the value is at the cash limit.
    for (spot, reference, mc_limit, pde_limit) in [
        (119.0, 2.974_133_644_526_972_4, 0.012, 0.005),
        (119.999_999_999_999_99, 3.000_000_000_000_013_3, 5e-7, 5e-7),
    ] {
        let market = build_market_with_day_count(AS_OF, spot, 0.20, 0.05, 0.02, DayCount::Act365F);
        for (engine, tolerance) in [
            (ModelKey::MonteCarloGBM, mc_limit),
            (ModelKey::PdeCrankNicolson1D, pde_limit),
        ] {
            let actual = price(engine, &contract, &market).unwrap();
            assert!(
                (actual - reference).abs() <= tolerance,
                "{engine:?} at {spot}: {actual}"
            );
        }
    }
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
