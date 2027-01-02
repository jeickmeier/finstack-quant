//! Tests for `MarketDataHierarchy` serde loading, strict validation, and preorder resolution.

use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::hierarchy::{
    HierarchyTarget, MarketDataHierarchy, ResolvedTargetMatch, TagFilter, TagPredicate,
};
use finstack_quant_core::types::CurveId;

use super::hierarchy_json::HierarchyJson;

fn resolved_matches(h: &MarketDataHierarchy, target: &HierarchyTarget) -> Vec<ResolvedTargetMatch> {
    h.resolve_matches(target)
        .expect("target resolution should succeed")
}

fn resolved_ids(h: &MarketDataHierarchy, target: &HierarchyTarget) -> Vec<CurveId> {
    resolved_matches(h, target)
        .into_iter()
        .map(|matched| matched.target.id().clone())
        .collect()
}

fn root_names(h: &MarketDataHierarchy) -> Vec<String> {
    serde_json::to_value(h).unwrap()["roots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_string())
        .collect()
}

fn all_targets(h: &MarketDataHierarchy) -> Vec<MarketDataTarget> {
    root_names(h)
        .into_iter()
        .flat_map(|root| {
            let target = HierarchyTarget::new(vec![root], None).unwrap();
            resolved_matches(h, &target).into_iter().map(|m| m.target)
        })
        .collect()
}

#[test]
fn empty_hierarchy_has_no_roots() {
    let h = MarketDataHierarchy::default();
    assert!(root_names(&h).is_empty());
    assert!(h.roots().is_empty());
}

#[test]
fn hierarchy_node_built_from_a_path_starts_empty() {
    let h = HierarchyJson::default()
        .add_node("Rates/USD")
        .build()
        .expect("valid hierarchy");
    let node = h
        .get_node(&["Rates".to_string(), "USD".to_string()])
        .expect("USD node");
    assert!(node.targets().is_empty());
    assert!(node.children().is_empty());
    assert!(node.tags().is_empty());
}

#[test]
fn creates_hierarchy_with_slash_paths_and_typed_targets() {
    let h = HierarchyJson::default()
        .add_node("Rates/USD/OIS")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Rates/USD/Forward/SOFR")
        .targets([
            MarketDataTarget::ForwardCurve(CurveId::from("USD-SOFR-3M")),
            MarketDataTarget::ForwardCurve(CurveId::from("USD-SOFR-6M")),
        ])
        .add_node("Credit/US/IG/Financials")
        .tag("sector", "Financials")
        .tag("rating", "A")
        .targets([
            MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y")),
            MarketDataTarget::HazardCurve(CurveId::from("GS-5Y")),
        ])
        .build()
        .unwrap();

    let roots = root_names(&h);
    assert_eq!(roots, vec!["Rates".to_string(), "Credit".to_string()]);

    let path: Vec<String> = vec!["Rates".into(), "USD".into(), "OIS".into()];
    let node = h.get_node(&path).unwrap();
    assert_eq!(
        node.targets(),
        &[MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))]
    );

    let credit_path: Vec<String> = vec![
        "Credit".into(),
        "US".into(),
        "IG".into(),
        "Financials".into(),
    ];
    let credit_node = h.get_node(&credit_path).unwrap();
    assert_eq!(credit_node.tags().get("sector").unwrap(), "Financials");
    assert_eq!(credit_node.tags().get("rating").unwrap(), "A");
}

#[test]
fn rejects_duplicate_exact_targets() {
    let result = HierarchyJson::default()
        .add_node("Rates/USD")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Credit/US")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .build();

    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("USD-OIS"),
        "Error should mention the duplicate target: {err}"
    );
}

#[test]
fn same_raw_id_allowed_across_distinct_target_namespaces() {
    let h = HierarchyJson::default()
        .add_node("Equity/SPX")
        .targets([
            MarketDataTarget::PriceScalar(CurveId::from("SPX")),
            MarketDataTarget::VolSurface(CurveId::from("SPX")),
        ])
        .build()
        .expect("distinct namespaces with same raw ID should coexist");

    let matches = resolved_matches(
        &h,
        &HierarchyTarget::new(vec!["Equity".into()], None).unwrap(),
    );
    assert_eq!(matches.len(), 2);
    assert_eq!(
        matches[0].target,
        MarketDataTarget::PriceScalar(CurveId::from("SPX"))
    );
    assert_eq!(
        matches[1].target,
        MarketDataTarget::VolSurface(CurveId::from("SPX"))
    );
}

#[test]
fn json_rejects_invalid_segments_and_blank_tag_keys() {
    for path in ["", "Rates/", "Rates//USD", "   ", "Rates/   "] {
        let build_result = HierarchyJson::default()
            .add_node(path)
            .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
            .build();
        assert!(
            build_result.is_err(),
            "hierarchy JSON should reject invalid path {path:?}"
        );
    }
    assert!(
        HierarchyJson::default()
            .add_node("Rates/USD")
            .tag("   ", "rates")
            .build()
            .is_err()
    );
}

#[test]
fn preserves_non_blank_whitespace_in_segments() {
    let h = HierarchyJson::default()
        .add_node("Credit/ US ")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .build()
        .expect("segment with surrounding spaces must be preserved verbatim");

    assert!(
        h.get_node(&["Credit".into(), "US".into()]).is_none(),
        "segments must not be trimmed"
    );
    let node = h
        .get_node(&["Credit".into(), " US ".into()])
        .expect("exact untrimmed segment lookup");
    assert_eq!(node.targets().len(), 1);
}

#[test]
fn root_resolution_collects_entire_tree() {
    let h = HierarchyJson::default()
        .add_node("Rates/USD/OIS")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Rates/EUR/ESTR")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("EUR-ESTR"))])
        .add_node("Credit/US/IG")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .build()
        .unwrap();

    assert_eq!(all_targets(&h).len(), 3);
}

#[test]
fn numeric_root_and_child_names_preserve_authored_order() {
    let h = HierarchyJson::default()
        .add_node("2/10")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("C-2-10"))])
        .add_node("2/1")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("C-2-1"))])
        .add_node("1")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("C-1"))])
        .build()
        .unwrap();

    let json = serde_json::to_string_pretty(&h).unwrap();
    let restored: MarketDataHierarchy = serde_json::from_str(&json).unwrap();
    assert_eq!(root_names(&restored), vec!["2", "1"]);

    let children_of_2: Vec<&str> = restored
        .get_node(&["2".into()])
        .unwrap()
        .children()
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(children_of_2, vec!["10", "1"]);
}

#[test]
fn serde_round_trip() {
    let h = HierarchyJson::default()
        .add_node("Rates/USD/OIS")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Credit/US/IG/Financials")
        .tag("sector", "Financials")
        .targets([
            MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y")),
            MarketDataTarget::HazardCurve(CurveId::from("GS-5Y")),
        ])
        .build()
        .unwrap();

    let json = serde_json::to_string_pretty(&h).unwrap();
    let deserialized: MarketDataHierarchy = serde_json::from_str(&json).unwrap();

    assert_eq!(root_names(&deserialized), root_names(&h));
    assert_eq!(all_targets(&deserialized), all_targets(&h));

    let path: Vec<String> = vec![
        "Credit".into(),
        "US".into(),
        "IG".into(),
        "Financials".into(),
    ];
    let node = deserialized.get_node(&path).unwrap();
    assert_eq!(node.tags().get("sector").unwrap(), "Financials");
    assert_eq!(node.targets().len(), 2);
}

#[test]
fn hierarchy_schema_checks_local_names_tags_and_typed_uniqueness() {
    use serde_json::json;

    let schema = serde_json::to_value(schemars::schema_for!(MarketDataHierarchy)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let discount = json!({"kind":"discount_curve","id":"A"});
    let vol = json!({"kind":"vol_surface","id":"A"});
    let valid = json!({"roots":[{"name":" Rates ","node":{
        "tags":{"desk":""},"targets":[discount,vol]
    }}]});
    assert!(validator.is_valid(&valid));
    assert!(serde_json::from_value::<MarketDataHierarchy>(valid).is_ok());
    // Unicode White_Space includes NEXT LINE but excludes ZERO WIDTH NO-BREAK SPACE.
    let bom = json!({"roots":[{"name":"\u{feff}","node":{"tags":{"\u{feff}":"USD"}}}]});
    assert!(validator.is_valid(&bom));
    assert!(serde_json::from_value::<MarketDataHierarchy>(bom).is_ok());
    for invalid in [
        json!({"roots":[{"name":"\u{85}","node":{}}]}),
        json!({"roots":[{"name":"R","node":{"tags":{"\u{85}":"USD"}}}]}),
        json!({"roots":[{"name":"R/USD","node":{}}]}),
        json!({"roots":[{"name":" ","node":{}}]}),
        json!({"roots":[{"name":"R","node":{"tags":{" ":"USD"}}}]}),
        json!({"roots":[{"name":"R","node":{"targets":[discount,discount]}}]}),
    ] {
        assert!(!validator.is_valid(&invalid), "{invalid}");
        assert!(serde_json::from_value::<MarketDataHierarchy>(invalid).is_err());
    }
}

#[test]
fn hierarchy_rejects_unknown_association_fields_before_execution() {
    let input = r#"{"roots":[{"name":"Rates","node":{"targets":[
        {"kind":"discount_curve","id":"USD-OIS","currency":"USD"}
    ]}}]}"#;
    let error = finstack_quant_core::wire::parse_json::<MarketDataHierarchy>(input, "hierarchy")
        .expect_err("unrecognized binding information must not disappear");
    // Serde's adjacent-tag visitor reports the unexpected key and both
    // permitted names. A generic decoding failure would not identify this defect.
    assert!(
        error
            .to_string()
            .contains(r#"string "currency", expected "kind" or "id""#),
        "{error}"
    );
    let schema = serde_json::to_value(schemars::schema_for!(MarketDataTarget)).unwrap();
    let variants = schema["oneOf"].as_array().unwrap();
    assert!(!variants.is_empty());
    for variant in variants {
        assert_eq!(variant["additionalProperties"], false, "{variant}");
    }
}

#[test]
fn json_loader_rejects_duplicate_siblings_and_duplicate_keys() {
    let dup_roots = r#"{
        "roots": [
            {"name": "Rates", "node": {}},
            {"name": "Rates", "node": {}}
        ]
    }"#;
    assert!(serde_json::from_str::<MarketDataHierarchy>(dup_roots).is_err());

    let dup_children = r#"{
        "roots": [{
            "name": "Rates",
            "node": {
                "children": [
                    {"name": "USD", "node": {}},
                    {"name": "USD", "node": {}}
                ]
            }
        }]
    }"#;
    assert!(serde_json::from_str::<MarketDataHierarchy>(dup_children).is_err());

    let dup_tags = r#"{
        "roots": [{
            "name": "Rates",
            "node": {
                "tags": {"desk": "a", "desk": "b"}
            }
        }]
    }"#;
    assert!(serde_json::from_str::<MarketDataHierarchy>(dup_tags).is_err());
}

// ─── Resolution engine tests ─────────────────────────────────────────────────

#[test]
fn resolve_emits_unique_targets_in_preorder_with_deepest_matching_ancestor() {
    // Both `Credit` and `Credit/US` match `Exists(scope)`. JPM-5Y must be emitted
    // once (not twice), with deepest matching ancestor `Credit/US` (depth 2).
    // Meanwhile `Credit/B` matches at `Credit` (depth 1) and must keep preorder after `Credit/US`.
    let h = HierarchyJson::default()
        .add_node("Credit")
        .tag("scope", "all")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("ROOT-CDS"))])
        .add_node("Credit/US")
        .tag("scope", "us")
        .add_node("Credit/US/IG")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .add_node("Credit/B")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("B-CDS"))])
        .build()
        .unwrap();

    let target = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Exists {
                key: "scope".into(),
            }],
        }),
    )
    .unwrap();

    let matches = resolved_matches(&h, &target);
    assert_eq!(
        matches,
        vec![
            ResolvedTargetMatch {
                target: MarketDataTarget::HazardCurve(CurveId::from("ROOT-CDS")),
                matched_depth: 1,
                matched_path: vec!["Credit".into()],
            },
            ResolvedTargetMatch {
                target: MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y")),
                matched_depth: 2,
                matched_path: vec!["Credit".into(), "US".into()],
            },
            ResolvedTargetMatch {
                target: MarketDataTarget::HazardCurve(CurveId::from("B-CDS")),
                matched_depth: 1,
                matched_path: vec!["Credit".into()],
            },
        ]
    );
}

#[test]
fn resolve_treats_empty_tag_filter_identically_to_none() {
    let h = HierarchyJson::default()
        .add_node("Credit/US/IG")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .build()
        .unwrap();

    let none_target = HierarchyTarget {
        path: vec!["Credit".into()],
        tag_filter: None,
    };
    let empty_target = HierarchyTarget {
        path: vec!["Credit".into()],
        tag_filter: Some(TagFilter { predicates: vec![] }),
    };

    assert_eq!(none_target, empty_target);
    assert_eq!(
        serde_json::to_string(&none_target).unwrap(),
        serde_json::to_string(&empty_target).unwrap()
    );
    assert_eq!(
        resolved_matches(&h, &none_target),
        resolved_matches(&h, &empty_target)
    );
    assert_eq!(resolved_matches(&h, &empty_target)[0].matched_depth, 1);

    let from_json =
        HierarchyTarget::from_json(r#"{"path":["Credit"],"tag_filter":{"predicates":[]}}"#)
            .unwrap();
    assert!(from_json.tag_filter.is_none());
}

#[test]
fn resolve_errors_on_nonexistent_path_and_zero_matches() {
    let h = HierarchyJson::default()
        .add_node("Rates/USD")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .build()
        .unwrap();

    let missing = HierarchyTarget::new(vec!["Nonexistent".into()], None).unwrap();
    assert!(h.resolve_matches(&missing).is_err());

    let no_tag_match = HierarchyTarget::new(
        vec!["Rates".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Exists {
                key: "nonexistent".into(),
            }],
        }),
    )
    .unwrap();
    assert!(h.resolve_matches(&no_tag_match).is_err());
}

#[test]
fn resolve_with_tag_filter_includes_descendants_of_matching_parent_even_if_child_differs() {
    let h = HierarchyJson::default()
        .add_node("Credit/US")
        .tag("region", "us")
        .add_node("Credit/US/Sub")
        .tag("region", "eu")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .build()
        .unwrap();

    let target = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Equals {
                key: "region".into(),
                value: "us".into(),
            }],
        }),
    )
    .unwrap();

    // Subtree inclusion under matching parent `Credit/US` retains descendants.
    let matches = resolved_matches(&h, &target);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].target.id(), &CurveId::from("JPM-5Y"));
    assert_eq!(matches[0].matched_path, vec!["Credit", "US"]);
}

#[test]
fn multi_predicate_filter_evaluates_locally_per_node() {
    // Parent has region=us, child has only rating=A; neither node satisfies BOTH locally.
    let h = HierarchyJson::default()
        .add_node("Credit/US")
        .tag("region", "us")
        .add_node("Credit/US/IG")
        .tag("rating", "A")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .build()
        .unwrap();

    let target = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![
                TagPredicate::Equals {
                    key: "region".into(),
                    value: "us".into(),
                },
                TagPredicate::Equals {
                    key: "rating".into(),
                    value: "A".into(),
                },
            ],
        }),
    )
    .unwrap();

    assert!(h.resolve_matches(&target).is_err());
}

#[test]
fn tag_predicates_and_in_empty_semantics() {
    let h = HierarchyJson::default()
        .add_node("Credit/US/IG")
        .tag("rating", "A")
        .tag("sector", "Financials")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("JPM-5Y"))])
        .add_node("Credit/EU/IG")
        .tag("rating", "AA")
        .tag("sector", "Industrials")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("SIEMENS-5Y"))])
        .add_node("Credit/EU/HY")
        .tag("rating", "BB")
        .targets([MarketDataTarget::HazardCurve(CurveId::from("PEUGEOT-3Y"))])
        .build()
        .unwrap();

    let eq_target = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Equals {
                key: "rating".into(),
                value: "A".into(),
            }],
        }),
    )
    .unwrap();
    assert_eq!(resolved_ids(&h, &eq_target), vec![CurveId::from("JPM-5Y")]);

    let in_target = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::In {
                key: "rating".into(),
                values: vec!["A".into(), "AA".into()],
            }],
        }),
    )
    .unwrap();
    assert_eq!(
        resolved_ids(&h, &in_target),
        vec![CurveId::from("JPM-5Y"), CurveId::from("SIEMENS-5Y")]
    );

    let in_empty = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::In {
                key: "rating".into(),
                values: vec![],
            }],
        }),
    )
    .unwrap();
    assert!(h.resolve_matches(&in_empty).is_err());

    let exists_target = HierarchyTarget::new(
        vec!["Credit".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Exists {
                key: "sector".into(),
            }],
        }),
    )
    .unwrap();
    assert_eq!(
        resolved_ids(&h, &exists_target),
        vec![CurveId::from("JPM-5Y"), CurveId::from("SIEMENS-5Y")]
    );
}

#[test]
fn hierarchy_target_validation_rejects_invalid_shapes() {
    assert!(HierarchyTarget::new(vec![], None).is_err());
    assert!(HierarchyTarget::new(vec!["  ".into()], None).is_err());
    assert!(HierarchyTarget::new(vec!["Credit/US".into()], None).is_err());
    assert!(
        HierarchyTarget::from_json(
            r#"{"path":["Credit"],"tag_filter":{"predicates":[{"equals":{"key":" ","value":"a"}}]}}"#
        )
        .is_err()
    );
    assert!(
        HierarchyTarget::from_json(
            r#"{"path":["Credit"],"tag_filter":{"predicates":[{"equals":{"key":"k","value":"v","extra":1}}]}}"#
        )
        .is_err()
    );
    assert!(HierarchyTarget::from_json(r#"{"path":["Credit"],"unknown":1}"#).is_err());
    assert!(HierarchyTarget::from_json(r#"{"path":["Credit"],"path":["Rates"]}"#).is_err());
}

mod strict_raw_fields {
    use finstack_quant_core::market_data::hierarchy::MarketDataHierarchy;

    #[test]
    fn market_hierarchy_rejects_unknown_raw_fields_and_legacy_map_shape() {
        let top_level = serde_json::json!({
            "roots": [],
            "__nonexistent__": true
        });
        let nested = serde_json::json!({
            "roots": [{
                "name": "Rates",
                "node": {
                    "targets": [],
                    "__nonexistent__": true
                }
            }]
        });
        let legacy_map = serde_json::json!({
            "roots": {
                "Rates": {
                    "curves": []
                }
            }
        });

        for value in [top_level, nested] {
            let error = serde_json::from_value::<MarketDataHierarchy>(value)
                .expect_err("unknown raw hierarchy fields must fail");
            assert!(error.to_string().contains("unknown field"), "{error}");
        }
        assert!(
            serde_json::from_value::<MarketDataHierarchy>(legacy_map).is_err(),
            "legacy object-map roots shape must be rejected"
        );
    }
}
