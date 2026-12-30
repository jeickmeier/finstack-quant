//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_scenarios::{
    AssetClass, OperationSpec, ScenarioSpec, build_from_template, build_template_component,
    compose_scenarios, list_builtin_template_metadata,
};

fn builtin_ids() -> Vec<&'static str> {
    vec![
        "gfc_2008",
        "covid_2020",
        "rate_shock_2022",
        "svb_2023",
        "ltcm_1998",
    ]
}

#[test]
fn embedded_registry_contains_all_five_builtins_end_to_end() {
    let metadata = list_builtin_template_metadata()
        .unwrap_or_else(|error| panic!("failed to load embedded templates: {error}"));
    let listed_ids: Vec<_> = metadata
        .iter()
        .map(|metadata| metadata.id.as_str())
        .collect();

    assert_eq!(listed_ids, builtin_ids());

    for metadata in metadata {
        let template_id = metadata.id.as_str();
        let scenario = build_from_template(template_id)
            .unwrap_or_else(|error| panic!("missing builtin template {template_id}: {error}"));
        assert_eq!(scenario.id, template_id);
        assert!(!scenario.operations.is_empty());
        assert_eq!(metadata.components.len(), 5);

        for component_id in &metadata.components {
            let component = build_template_component(template_id, component_id)
                .unwrap_or_else(|error| panic!("missing component {component_id}: {error}"));
            assert_eq!(&component.id, component_id);
            assert!(!component.operations.is_empty());
        }
    }
}

#[test]
fn embedded_registry_filters_historical_cross_asset_builtins() {
    let metadata = list_builtin_template_metadata()
        .unwrap_or_else(|error| panic!("failed to load embedded templates: {error}"));
    let historical_ids: Vec<_> = metadata
        .iter()
        .filter(|metadata| metadata.tags.iter().any(|tag| tag == "historical"))
        .map(|metadata| metadata.id.as_str())
        .collect();
    let fx_ids: Vec<_> = metadata
        .iter()
        .filter(|metadata| metadata.asset_classes.contains(&AssetClass::FX))
        .map(|metadata| metadata.id.as_str())
        .collect();

    assert_eq!(historical_ids, builtin_ids());
    assert_eq!(fx_ids, builtin_ids());
}

#[test]
fn cross_template_component_composition_still_works() {
    let rate_spec = build_template_component("rate_shock_2022", "rate_shock_2022_rates")
        .unwrap_or_else(|error| panic!("missing rate_shock_2022_rates: {error}"));
    let svb_credit_spec = build_template_component("svb_2023", "svb_2023_credit")
        .unwrap_or_else(|error| panic!("missing svb_2023_credit: {error}"));

    let mut composed = compose_scenarios(vec![rate_spec.clone(), svb_credit_spec.clone()])
        .unwrap_or_else(|error| panic!("failed to compose scenarios: {error}"));
    composed.id = "cross_template".to_string();
    composed
        .validate()
        .unwrap_or_else(|error| panic!("failed to validate composed scenario: {error}"));

    assert_eq!(composed.id, "cross_template");
    assert_eq!(
        composed.operations.len(),
        rate_spec.operations.len() + svb_credit_spec.operations.len()
    );
}

#[test]
fn embedded_registry_svb_credit_component_contains_attr_spread_shock() {
    let credit = build_template_component("svb_2023", "svb_2023_credit")
        .unwrap_or_else(|error| panic!("missing svb_2023_credit: {error}"));

    assert!(credit.operations.iter().any(|operation| {
        matches!(
            operation,
            OperationSpec::InstrumentSpreadBpByAttr { attrs, bp }
                if attrs.get("sector").map(String::as_str) == Some("regional_banks")
                    && (*bp - 150.0).abs() < f64::EPSILON
        )
    }));
}

#[test]
fn embedded_registry_built_scenario_roundtrips_through_serde_and_validation() {
    let scenario = build_from_template("ltcm_1998")
        .unwrap_or_else(|error| panic!("missing ltcm_1998: {error}"));

    let json = serde_json::to_string(&scenario)
        .unwrap_or_else(|error| panic!("failed to serialize scenario: {error}"));
    let roundtrip: ScenarioSpec = serde_json::from_str(&json)
        .unwrap_or_else(|error| panic!("failed to deserialize scenario: {error}"));

    roundtrip
        .validate()
        .unwrap_or_else(|error| panic!("roundtrip scenario should validate: {error}"));
    assert_eq!(roundtrip.id, "ltcm_1998");
    assert_eq!(roundtrip.operations.len(), scenario.operations.len());
}

/// Everything the built-in registry exposes, in registry order: metadata,
/// the composite scenario, and every component scenario.
fn built_registry_snapshot() -> serde_json::Value {
    let templates = list_builtin_template_metadata()
        .unwrap_or_else(|error| panic!("failed to load embedded templates: {error}"))
        .into_iter()
        .map(|metadata| {
            let id = metadata.id.as_str();
            let scenario =
                build_from_template(id).unwrap_or_else(|error| panic!("build {id}: {error}"));
            let components = metadata
                .components
                .iter()
                .map(|component_id| {
                    build_template_component(id, component_id)
                        .unwrap_or_else(|error| panic!("component {component_id}: {error}"))
                })
                .collect::<Vec<_>>();
            serde_json::json!({
                "metadata": metadata,
                "scenario": scenario,
                "components": components,
            })
        })
        .collect::<Vec<_>>();
    serde_json::Value::Array(templates)
}

/// Pins what the built-in templates produce, so a change to the embedded
/// document format or the loader cannot change a host-visible scenario.
/// Review the snapshot against the authored operations when templates change.
#[test]
fn embedded_registry_output_matches_snapshot() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/templates_built.json"
    );
    let rendered = serde_json::to_string_pretty(&built_registry_snapshot())
        .unwrap_or_else(|error| panic!("serialize snapshot: {error}"))
        + "\n";
    let snapshot =
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"));
    assert_eq!(
        rendered, snapshot,
        "built-in template output drifted from {path}"
    );
}

/// Every built-in par-CDS shock names its discount curve, so applying it never
/// guesses one (SCENARIOS-007 §3 requires an explicit discount binding).
#[test]
fn builtin_par_cds_shocks_carry_a_discount_curve() {
    let mut par_cds = 0;
    for id in builtin_ids() {
        let scenario = build_from_template(id).unwrap_or_else(|error| panic!("{id}: {error}"));
        for op in &scenario.operations {
            if let OperationSpec::CurveParallelBp {
                curve_kind: finstack_quant_scenarios::CurveKind::ParCDS,
                curve_id,
                discount_curve_id,
                ..
            } = op
            {
                par_cds += 1;
                assert_eq!(
                    discount_curve_id.as_ref().map(|id| id.as_str()),
                    Some("USD-SOFR"),
                    "{id}: {curve_id}"
                );
            }
        }
    }
    // 2 + 2 + 2 + 0 + 3 par-CDS shocks in GFC, COVID, 2022, SVB and LTCM.
    assert_eq!(par_cds, 9);
}

/// `retarget` replaces every bound market identifier (curve, discount curve,
/// volatility surface and equity IDs), keeps unbound ones and the scenario
/// identity, and ignores bindings that name nothing in the scenario.
#[test]
fn retarget_binds_template_placeholders_to_market_identifiers() {
    let template = build_from_template("gfc_2008").unwrap_or_else(|error| panic!("{error}"));
    let bindings = indexmap::IndexMap::from(
        [
            ("USD-SOFR", "USD-OIS"),
            ("USD-HY", "ACME-HZD"),
            ("SPX", "SPX-SPOT"),
            ("SPX_VOL", "SPX-VOL"),
            ("NOT-IN-TEMPLATE", "ANYTHING"),
        ]
        .map(|(from, to)| (from.to_string(), to.to_string())),
    );

    let bound = template
        .retarget(&bindings)
        .unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(bound.id, template.id);
    assert_eq!(bound.operations.len(), template.operations.len());
    let mut targets = Vec::new();
    for op in &bound.operations {
        match op {
            OperationSpec::CurveParallelBp {
                curve_id,
                discount_curve_id,
                ..
            }
            | OperationSpec::CurveNodeBp {
                curve_id,
                discount_curve_id,
                ..
            } => {
                targets.push(curve_id.as_str().to_string());
                if let Some(discount) = discount_curve_id {
                    targets.push(format!("discount:{}", discount.as_str()));
                }
            }
            OperationSpec::EquityPricePct { ids, .. } => targets.extend(ids.iter().cloned()),
            OperationSpec::VolSurfaceParallelPct { vol_surface_id, .. } => {
                targets.push(vol_surface_id.as_str().to_string());
            }
            OperationSpec::MarketFxPct { .. } => {}
            other => panic!("unexpected operation {}", other.kind()),
        }
    }
    assert_eq!(
        targets,
        vec![
            "USD-OIS",
            "USD-OIS",
            "USD-IG",
            "discount:USD-OIS",
            "ACME-HZD",
            "discount:USD-OIS",
            "SPX-SPOT",
            "RTY",
            "SPX-VOL",
        ]
    );
}

/// A binding to a blank identifier fails validation instead of producing an
/// unusable scenario.
#[test]
fn retarget_rejects_a_blank_target() {
    let template = build_from_template("gfc_2008").unwrap_or_else(|error| panic!("{error}"));
    let bindings = indexmap::IndexMap::from([("USD-SOFR".to_string(), " ".to_string())]);

    let Err(error) = template.retarget(&bindings) else {
        panic!("a blank target must be rejected");
    };
    assert!(
        matches!(error, finstack_quant_scenarios::Error::Validation(_)),
        "{error:?}"
    );
    // In the credit component the blank lands only on the discount curve.
    let credit = build_template_component("gfc_2008", "gfc_2008_credit")
        .unwrap_or_else(|error| panic!("{error}"));
    let Err(error) = credit.retarget(&bindings) else {
        panic!("a blank discount curve must be rejected");
    };
    assert!(error.to_string().contains("Operation 0"), "{error}");
}
