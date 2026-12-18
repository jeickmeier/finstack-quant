//! Generated portfolio schemas describe exactly what serde writes.
//!
//! Covers the contracts with a hand-written wire: candidate positions (the
//! instrument travels as its tagged `InstrumentJson`, referenced from the
//! published valuations artifact) and the margin results (sorted wire
//! structs). Each value is serialized, validated against the schema the
//! registry publishes for its type (a root artifact or a `$defs` entry of one)
//! and read back.

use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_margin::types::{ImMethodology, NettingSetId, SimmSensitivities};
use finstack_quant_portfolio::optimization::TradeUniverse;
use finstack_quant_portfolio::{Portfolio, PortfolioSpec};
use finstack_quant_portfolio::{margin::NettingSetMargin, margin::PortfolioMarginResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use time::macros::date;

use crate::materialization_schema::external_schema_resources;

/// Schema for `type_name`: its root artifact, or a `$defs` entry of a
/// registered artifact wrapped under that artifact's `$id` so local and
/// published references both resolve.
fn schema_for(type_name: &str) -> Value {
    let mut nested = None;
    for artifact in finstack_quant_portfolio::schema::ARTIFACTS {
        let schema = artifact.generate().expect("schema renders");
        if artifact.type_name() == type_name {
            return schema;
        }
        if nested.is_none() && schema["$defs"].get(type_name).is_some() {
            nested = Some(json!({
                "$id": schema["$id"].clone(),
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$ref": format!("#/$defs/{type_name}"),
                "$defs": schema["$defs"].clone(),
            }));
        }
    }
    nested.unwrap_or_else(|| panic!("{type_name} is not published by the portfolio registry"))
}

fn assert_wire_matches_schema<T: Serialize + DeserializeOwned>(type_name: &str, value: &T) {
    let wire = serde_json::to_value(value).expect("serialize");
    let registry = jsonschema::Registry::new()
        .extend(external_schema_resources())
        .and_then(jsonschema::RegistryBuilder::prepare)
        .expect("external schemas should register");
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&schema_for(type_name))
        .expect("schema compiles");
    let errors: Vec<String> = validator
        .iter_errors(&wire)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{type_name}: {errors:?}");
    let back: T = serde_json::from_value(wire.clone()).expect("deserialize");
    assert_eq!(
        serde_json::to_value(&back).expect("reserialize"),
        wire,
        "{type_name} round trip"
    );
}

#[test]
fn trade_universe_candidate_validates_against_published_instrument_schema() {
    let deposit: Value = serde_json::from_str(include_str!(
        "../../../valuations/tests/instruments/json_examples/deposit.json"
    ))
    .expect("canonical deposit example parses");
    let universe: TradeUniverse = serde_json::from_value(json!({
        "candidates": [{
            "id": "CAND-1",
            "entity_id": "FUND",
            "instrument_spec": deposit["instrument"].clone(),
            "unit": "units",
            "max_weight": 0.25,
            "min_weight": 0.0
        }]
    }))
    .expect("candidate universe deserializes");
    assert_wire_matches_schema("TradeUniverse", &universe);
}

/// A two-position book with one sub-book, a tag and a position attribute.
fn portfolio_spec_document() -> Value {
    let deposit: Value = serde_json::from_str(include_str!(
        "../../../valuations/tests/instruments/json_examples/deposit.json"
    ))
    .expect("canonical deposit example parses");
    let instrument_id = &deposit["instrument"]["spec"]["id"];
    json!({
        "id": "JSON-BOOK",
        "name": "Document book",
        "base_currency": "USD",
        "as_of": "2025-01-15",
        "entities": {"FUND": {"id": "FUND", "name": "Fund"}},
        "positions": [
            {
                "position_id": "POS-1",
                "entity_id": "FUND",
                "instrument_id": instrument_id,
                "instrument_spec": deposit["instrument"].clone(),
                "quantity": 1.0,
                "unit": "units",
                "book_id": "CASH",
                "attributes": {"sector": "cash"}
            },
            {
                "position_id": "POS-2",
                "entity_id": "FUND",
                "instrument_id": instrument_id,
                "instrument_spec": deposit["instrument"].clone(),
                "quantity": -0.5,
                "unit": "units"
            }
        ],
        "books": {
            "CASH": {
                "id": "CASH",
                "name": "Cash",
                "parent_id": null,
                "position_ids": ["POS-1"],
                "child_book_ids": []
            }
        },
        "tags": {"desk": "rates"}
    })
}

#[test]
fn portfolio_spec_is_a_root_artifact_and_describes_what_the_loader_reads() {
    let artifact = finstack_quant_portfolio::schema::ARTIFACTS
        .iter()
        .find(|artifact| artifact.type_name() == "PortfolioSpec")
        .expect("PortfolioSpec is a root artifact, not only a definition of another");
    assert_eq!(
        artifact.relative_path,
        "schemas/portfolio/1/portfolio_spec.schema.json"
    );

    // A document with a book, a tag and an attribute validates, round-trips
    // and loads.
    let spec: PortfolioSpec =
        serde_json::from_value(portfolio_spec_document()).expect("document deserializes");
    assert_wire_matches_schema("PortfolioSpec", &spec);
    let portfolio = Portfolio::from_spec(spec).expect("document loads");
    assert_eq!(portfolio.positions().len(), 2);

    // What `to_spec` writes validates too.
    assert_wire_matches_schema("PortfolioSpec", &portfolio.to_spec());

    // The schema and the loader refuse the same mistakes: an unknown key and a
    // missing required key.
    let registry = jsonschema::Registry::new()
        .extend(external_schema_resources())
        .and_then(jsonschema::RegistryBuilder::prepare)
        .expect("external schemas should register");
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&schema_for("PortfolioSpec"))
        .expect("schema compiles");
    let mut unknown_key = portfolio_spec_document();
    unknown_key["valuation_date"] = json!("2025-01-15");
    let mut missing_key = portfolio_spec_document();
    missing_key
        .as_object_mut()
        .expect("document is an object")
        .remove("base_currency");
    for wrong in [unknown_key, missing_key] {
        assert!(!validator.is_valid(&wrong), "schema accepts {wrong}");
        assert!(
            serde_json::from_value::<PortfolioSpec>(wrong).is_err(),
            "loader accepts a document the schema refuses"
        );
    }
}

#[test]
fn margin_results_validate_against_their_wire_schemas() {
    let mut sensitivities = SimmSensitivities::new(Currency::USD);
    sensitivities
        .ir_delta
        .insert((Currency::USD, "5Y".to_string()), 12_500.0);
    let margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", "CSA_01"),
        date!(2025 - 01 - 15),
        Money::new(1_250_000.0, Currency::USD).expect("valid money"),
        Money::new(150_000.0, Currency::USD).expect("valid money"),
        4,
        ImMethodology::Simm,
    )
    .expect("valid margin")
    .with_simm_breakdown(sensitivities, Default::default());
    assert_wire_matches_schema("NettingSetMargin", &margin);

    let mut by_netting_set = FxHashMap::default();
    by_netting_set.insert(margin.netting_set_id.clone(), margin.clone());
    let result = PortfolioMarginResult {
        as_of: date!(2025 - 01 - 15),
        base_currency: Currency::USD,
        total_initial_margin: margin.initial_margin,
        total_variation_margin: margin.variation_margin,
        total_margin: margin.total_margin,
        by_netting_set,
        by_csa: FxHashMap::default(),
        total_required_im_collateral: Money::from((0_i64, Currency::USD)),
        total_im_transfer: Money::from((0_i64, Currency::USD)),
        total_segregated_im: Money::from((0_i64, Currency::USD)),
        total_positions: 4,
        positions_without_margin: 0,
        degraded_positions: vec![("POS-9".into(), "no CSA".to_string())],
        notes: Vec::new(),
    };
    assert_wire_matches_schema("PortfolioMarginResult", &result);
}
