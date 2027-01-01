//! Equity barrier monitoring boundaries (record CORE-CONVENTIONS-020).

use super::helpers::{DISC_ID, DIV_ID, SPOT_ID, VOL_ID, build_market_with_day_count};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring, Position};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
use finstack_quant_valuations_exotics::exotics::barrier_option::{
    BarrierOption, BarrierPdeConfig, FlatCarryPolicy,
};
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
        position: Position::Long,
        barrier_type: BarrierType::UpAndIn,
        expiry: EXPIRY,
        payment_date: None,
        payment_status: None,
        flat_carry_policy: FlatCarryPolicy::ExactConstant,
        pde_config: Some(BarrierPdeConfig {
            space_points: 200,
            time_steps: 100,
            truncation_std_devs: 5.0,
            min_truncation_half_width: 0.5,
            grid_concentration: 0.1,
            max_grid_work: 50_000_000,
        }),
        monitoring_start_date: Some(AS_OF),
        at_hit_payment: None,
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
        assert!(price(engine, &contract, &market).is_err());
        contract.at_hit_payment = Some(
            finstack_quant_valuations_core::instruments::AtHitPayment::Unpaid {
                hit_date: AS_OF,
                due_date: AS_OF,
            },
        );
        assert_eq!(price(engine, &contract, &MarketContext::new()).unwrap(), 3.);
        contract.at_hit_payment = Some(
            finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
                hit_date: AS_OF,
                discharge_date: AS_OF,
            },
        );
        assert_eq!(price(engine, &contract, &market).unwrap(), 0.0);
        contract.at_hit_payment = None;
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
fn completed_no_hit_window_fixes_knockin_cash_before_simulation() {
    let mut contract = option(true);
    contract.monitoring = Monitoring::Discrete {
        observation_dates: vec![date!(2026 - 01 - 30)],
    };
    contract.monitoring_start_date = Some(date!(2026 - 01 - 30));
    contract.observed_barrier_breached = Some(false);
    // QuantLib FlatForward at 5%, one year, USD 3 total rebate.
    for engine in [ModelKey::MonteCarloGBM, ModelKey::MonteCarloHeston] {
        let pv = price(engine, &contract, &market()).unwrap();
        assert!((pv - 2.853_688_273_502_142).abs() < 1e-12);
    }
}

#[test]
fn outstanding_cash_respects_due_date_and_monitoring_eligibility() {
    use finstack_quant_valuations_core::instruments::AtHitPayment;
    let mut contract = option(false);
    contract.barrier_type = BarrierType::UpAndOut;
    contract.observed_barrier_breached = Some(true);
    contract.rebate_timing = Some(PayoutTiming::AtHit);
    contract.at_hit_payment = Some(AtHitPayment::Unpaid {
        hit_date: AS_OF,
        due_date: EXPIRY,
    });
    let pv = price(ModelKey::BarrierBSContinuous, &contract, &market()).unwrap();
    // QuantLib FlatForward at 5%, one year, USD 3 total outstanding.
    assert!((pv - 2.853_688_273_502_142).abs() < 1e-12);
    contract.at_hit_payment = Some(AtHitPayment::Discharged {
        hit_date: AS_OF,
        discharge_date: EXPIRY,
    });
    assert!(price(ModelKey::BarrierBSContinuous, &contract, &market()).is_err());
    contract.at_hit_payment = Some(AtHitPayment::Unpaid {
        hit_date: date!(2026 - 01 - 30),
        due_date: date!(2026 - 02 - 02),
    });
    assert!(contract.validate_invariants().is_err());
    contract.monitoring_start_date = Some(date!(2026 - 01 - 30));
    assert!(contract.validate_invariants().is_ok());
    assert!(price(ModelKey::BarrierBSContinuous, &contract, &market()).is_err());
}

#[test]
fn historical_hit_has_one_dated_receipt_after_expiry() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_valuations_core::instruments::AtHitPayment;
    use finstack_quant_valuations_core::metrics::collect_period_cash;
    let mut contract = option(false);
    contract.barrier_type = BarrierType::UpAndOut;
    contract.rebate_timing = Some(PayoutTiming::AtHit);
    contract.observed_barrier_breached = Some(true);
    let due_date = date!(2027 - 05 - 03);
    contract.at_hit_payment = Some(AtHitPayment::Unpaid {
        hit_date: AS_OF,
        due_date,
    });
    let empty = MarketContext::new();
    assert_eq!(
        contract.last_payment_date(&empty, EXPIRY).unwrap(),
        Some(due_date)
    );
    let rows = contract
        .get_settlements(&empty, EXPIRY, EXPIRY, true)
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, due_date);
    assert_eq!(rows[0].1.amount(), 3.);
    let before = collect_period_cash(&contract, &empty, EXPIRY, due_date, Currency::USD).unwrap();
    assert_eq!(before.total.amount(), 0.);
    let on_due = collect_period_cash(
        &contract,
        &empty,
        due_date,
        date!(2027 - 05 - 04),
        Currency::USD,
    )
    .unwrap();
    assert_eq!(on_due.total.amount(), 3.);
    contract.at_hit_payment = Some(AtHitPayment::Discharged {
        hit_date: AS_OF,
        discharge_date: due_date,
    });
    assert_eq!(contract.last_payment_date(&empty, due_date).unwrap(), None);
    assert!(
        contract
            .cashflow_schedule(&empty, due_date)
            .unwrap()
            .get_flows()
            .is_empty()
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
