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

#[test]
fn first_match_records_the_child_occurrence_and_preserves_root_sizing() {
    use finstack_quant_scenarios::{AppliedShockTarget, InstrumentParameter};
    use finstack_quant_valuations::instruments::{PricingOptions, equity::spot::Equity};
    use finstack_quant_valuations::results::ValuationDetails;
    let as_of = date!(2025 - 01 - 01);
    let mut child = CompositeInstrument::example().expect("child");
    child
        .spec
        .attributes
        .meta
        .insert("bucket".into(), String::new());
    let parent = CompositeSpec::new(
        "ROOT",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "COMPOSITE-EXAMPLE",
                InstrumentJson::Composite(Box::new(child)),
                2.0,
            ),
            CompositeLegSpec::new(
                "DIRECT",
                InstrumentJson::Equity(
                    Equity::new("DIRECT", "DIRECT", Currency::USD, "USD")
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
    .expect("parent")
    .instrument;
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(parent)];
    let mut market = MarketContext::new();
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByAttr {
                attrs: indexmap::IndexMap::from([("bucket".into(), String::new())]),
                pct: 10.0,
            }]),
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut instruments),
                calendar: None,
                as_of,
            },
        )
        .expect("nested shock");
    let AppliedShockTarget::Instruments { indices, overrides } =
        &report.applied_shocks[0].applies_to
    else {
        panic!("missing instrument effect");
    };
    assert_eq!(indices, &[0]);
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].root_index, 0);
    assert_eq!(overrides[0].root_id, "ROOT");
    assert_eq!(overrides[0].leg_path, ["COMPOSITE-EXAMPLE"]);
    assert_eq!(overrides[0].parameter, InstrumentParameter::PriceDecimal);
    assert_eq!(overrides[0].before, None);
    assert_eq!(overrides[0].after, Some(0.1));
    // SCENARIOS-011: child holds +100 and -90, both scaled by 1.1;
    // parent holds two child lots and a direct, unselected +50.
    let mark = instruments[0]
        .price_with_metrics(&market, as_of, &[], PricingOptions::default())
        .expect("mark");
    assert_eq!(mark.value.amount(), 72.0);
    let Some(ValuationDetails::Composite(details)) = mark.details else {
        panic!("missing composite");
    };
    // Only the child is selected. Its signed mark of 11 is retained
    // twice in the unadjusted root, together with a USD 50 direct lot.
    assert_eq!(details.leg_results[0].reporting_value.amount(), 22.0);
    assert_eq!(details.leg_results[1].reporting_value.amount(), 50.0);
    assert_eq!(details.exposures.paths[2].value.amount(), 50.0);
}

#[test]
fn stopped_branch_cannot_split_repeated_definitions() {
    let as_of = date!(2025 - 01 - 01);
    let mut child = CompositeInstrument::example().expect("child");
    let InstrumentJson::Equity(leaf) = child.spec.legs[0].instrument.as_mut() else {
        panic!("equity leg");
    };
    leaf.attributes_mut()
        .meta
        .insert("selected".into(), "yes".into());
    child
        .attributes_mut()
        .meta
        .insert("selected".into(), "yes".into());
    let direct = child.spec.legs[0].clone();
    let parent = CompositeSpec::new(
        "ROOT",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "COMPOSITE-EXAMPLE",
                InstrumentJson::Composite(Box::new(child)),
                2.0,
            ),
            direct,
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(as_of)
    .expect("consistent repeated definitions")
    .instrument;
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(parent)];
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of,
    };
    let err = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByAttr {
                attrs: indexmap::IndexMap::from([("selected".into(), "yes".into())]),
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect_err("one occurrence would be shaded by a parent match");
    assert!(err.to_string().contains("conflicting definitions"), "{err}");
    // Both occurrences still have the original mark after rollback.
    assert_eq!(
        ctx.instruments.as_ref().expect("inventory")[0]
            .value(ctx.market, as_of)
            .expect("rollback mark")
            .amount(),
        120.0
    );
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect("all occurrences selected");
    let finstack_quant_scenarios::AppliedShockTarget::Instruments { indices, overrides } =
        &report.applied_shocks[0].applies_to
    else {
        panic!("missing instrument effect");
    };
    assert_eq!(indices, &[0]);
    assert_eq!(overrides.len(), 3);
    assert_eq!(report.changed_actions, 1);
    assert_eq!(report.changed_effects, 3);
    assert_eq!(report.changes.changed_instrument_indices, [0]);
    assert_eq!(
        overrides[0].leg_path,
        ["COMPOSITE-EXAMPLE", "COMPOSITE-LONG"]
    );
    assert_eq!(overrides[2].leg_path, ["COMPOSITE-LONG"]);
    // Original +120 USD comprises 2 x (+100 - 90) and +100. All marks rise by 10%.
    assert!(
        (instruments[0]
            .value(&market, as_of)
            .expect("adjusted mark")
            .amount()
            - 132.0)
            .abs()
            < 1e-12
    );
}

#[test]
fn restored_cancelled_shocks_require_complete_ordered_evidence() {
    use finstack_quant_scenarios::{ApplicationResult, apply_scenario};
    let as_of = date!(2025 - 01 - 01);
    let request = scenario(vec![
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Equity],
            pct: 100.0,
        },
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Equity],
            pct: -50.0,
        },
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Equity],
            pct: 0.0,
        },
    ]);
    let result = apply_scenario(
        &request,
        MarketContext::new(),
        as_of,
        None,
        Some(vec![Box::new(
            CompositeInstrument::example().expect("book"),
        )]),
        None,
        None,
    )
    .expect("application");
    let wire = serde_json::to_string(result.to_envelope()).expect("wire");
    let restored = ApplicationResult::from_json(&wire).expect("admitted snapshot");
    // Both leaf marks double then halve. The zero step is a verified identity.
    // Every leaf returns to the opening override, so there is no net dirty root.
    assert_eq!(restored.report.changed_actions, 2);
    assert_eq!(restored.report.unchanged_actions, 1);
    assert_eq!(restored.report.changed_effects, 4);
    assert!(
        restored
            .report
            .changes
            .changed_instrument_indices
            .is_empty()
    );
    let inventory = restored.instruments.as_ref().expect("restored inventory");
    assert_eq!(
        inventory[0]
            .value(&restored.market, as_of)
            .expect("restored USD 100 long and 90 short")
            .amount(),
        10.0
    );
    restored
        .report
        .validate_evidence()
        .expect("standalone evidence");
    let mut broken = restored.report.clone();
    let finstack_quant_scenarios::AppliedShockTarget::Instruments { overrides, .. } =
        &mut broken.applied_shocks[2].applies_to
    else {
        panic!("missing identity")
    };
    // This is a valid identity in isolation. It cannot follow the preceding
    // complete reversal for the same inventory occurrence.
    overrides[0].before = Some(0.25);
    overrides[0].after = Some(0.25);
    assert!(broken.validate_evidence().is_err());
    for (key, invalid) in [
        ("leg_path", serde_json::json!(["COMPOSITE-SHORT"])),
        ("before", serde_json::json!(0.25)),
        ("after", serde_json::json!(1.25)),
        ("parameter", serde_json::json!("spread_bp")),
    ] {
        let mut tampered: serde_json::Value = serde_json::from_str(&wire).expect("wire");
        tampered["report"]["applied_shocks"][0]["applies_to"]["overrides"][0][key] = invalid;
        assert!(
            ApplicationResult::from_json(&tampered.to_string()).is_err(),
            "accepted invalid {key}"
        );
    }
}
