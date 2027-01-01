//! Instrument shocks on composites: legs, cached values and failed applications.

use crate::common::scenario;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{ExecutionContext, OperationSpec, ScenarioEngine};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::composite::{
    CompositeInstrument, CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
};
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::pricer::InstrumentType;
use time::macros::date;

#[test]
fn descendant_shocks_replace_warmed_composite_legs_and_preserve_state_and_overrides() {
    let as_of = date!(2025 - 01 - 01);
    let mut composite = CompositeInstrument::example().expect("composite");
    composite
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(0.05);
    let original_state = serde_json::to_value(&composite.state).expect("state");
    let mut market = MarketContext::new();
    // Pricing materializes the boxed legs before the scenario is applied.
    assert!(
        (composite
            .value(&market, as_of)
            .expect("warm value")
            .amount()
            - 10.5)
            .abs()
            < 1e-12
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(composite)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of,
    };
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect("descendant shock");
    assert_eq!(report.changes.changed_instrument_indices, vec![0]);
    let shocked = instruments[0]
        .as_any()
        .downcast_ref::<CompositeInstrument>()
        .expect("composite remains");
    assert_eq!(
        serde_json::to_value(&shocked.state).expect("state"),
        original_state
    );
    assert_eq!(
        shocked
            .scenario_pricing_overrides
            .scenario_price_shock_decimal,
        Some(0.05)
    );
    assert!(
        (shocked
            .value(&market, as_of)
            .expect("updated value")
            .amount()
            - 11.55)
            .abs()
            < 1e-12
    );
    assert_eq!(
        shocked.value(&market, as_of).expect("same cached value"),
        shocked.clone().value(&market, as_of).expect("fresh value")
    );
}

#[test]
fn descendant_shocks_refresh_warmed_nested_composite_values() {
    let as_of = date!(2025 - 01 - 01);
    let child = CompositeInstrument::example().expect("child composite");
    let parent = CompositeSpec::new(
        "PARENT",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "COMPOSITE-EXAMPLE",
                InstrumentJson::Composite(Box::new(child)),
                2.0,
            ),
            CompositeLegSpec::new(
                "PARENT-SPOT",
                InstrumentJson::Equity(
                    finstack_quant_valuations::instruments::equity::spot::Equity::new(
                        "PARENT-SPOT",
                        "PARENT-SPOT",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_quantity(1.0)
                    .with_quoted_spot(50.0),
                ),
                1.0,
            ),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(as_of)
    .expect("parent state")
    .instrument;
    let mut market = MarketContext::new();
    assert!(
        (parent
            .value(&market, as_of)
            .expect("warm nested value")
            .amount()
            - 70.0)
            .abs()
            < 1e-12
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(parent)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of,
    };
    ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect("nested descendant shock");
    assert!(
        (instruments[0]
            .value(&market, as_of)
            .expect("updated nested value")
            .amount()
            - 77.0)
            .abs()
            < 1e-12
    );
}

/// A leg that fails its own pricing validation cannot be rebuilt with the
/// shock, so the operation fails and names it instead of shocking the other leg
/// alone.
#[test]
fn descendant_shock_fails_when_a_composite_leg_cannot_be_rebuilt() {
    let mut composite = CompositeInstrument::example().expect("composite");
    let InstrumentJson::Equity(long) = composite.spec.legs[0].instrument.as_mut() else {
        panic!("the example's first leg is an equity");
    };
    long.scenario_pricing_overrides.scenario_price_shock_decimal = Some(f64::INFINITY);

    let mut market = MarketContext::new();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(composite)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let error = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect_err("an unbuildable leg fails the shock")
        .to_string();
    assert!(
        error.contains("COMPOSITE-EXAMPLE") && error.contains("COMPOSITE-LONG"),
        "{error}"
    );
}

/// The caller's instruments are published with the market: when a later shock
/// fails, neither has changed.
#[test]
fn a_failed_application_leaves_the_instruments_unchanged() {
    let shock = OperationSpec::InstrumentPricePctByType {
        instrument_types: vec![InstrumentType::Composite],
        pct: -10.0,
    };
    let missing_curve = OperationSpec::CurveParallelBp {
        curve_kind: finstack_quant_scenarios::CurveKind::Discount,
        curve_id: "MISSING".into(),
        discount_curve_id: None,
        bp: 1.0,
    };
    for (operations, expected) in [
        (vec![shock.clone(), missing_curve], None),
        (vec![shock], Some(-0.1)),
    ] {
        let mut market = MarketContext::new();
        let mut instruments: Vec<Box<dyn Instrument>> =
            vec![Box::new(CompositeInstrument::example().expect("composite"))];
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: Some(&mut instruments),
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let outcome = ScenarioEngine::default().apply(&scenario(operations), &mut ctx);
        assert_eq!(outcome.is_ok(), expected.is_some());
        assert_eq!(
            instruments[0]
                .get_scenario_pricing_overrides()
                .expect("overrides")
                .scenario_price_shock_decimal,
            expected
        );
    }
}
