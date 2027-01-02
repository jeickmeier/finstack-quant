//! Tests for hierarchy-targeted scenario operations.

use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{OperationSpec, ScenarioSpec, compose_scenarios};

use super::hierarchy_json::HierarchyJson;

/// A tag filter that matches both a parent node and one of its children
/// reaches the child's targets once per selector at the child's matched depth
/// and retains stable preorder placement order (`BANK-5Y`, then `OXY-5Y`).
use finstack_quant_core::market_data::term_structures::DiscountCurve;

fn test_discount_curve<const N: usize>(
    id: &str,
    base: time::Date,
    knots: [(f64, f64); N],
) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build")
}

#[test]
fn tag_filter_matching_parent_and_child_shocks_each_curve_once() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, TagFilter, TagPredicate};
    use finstack_quant_scenarios::ScenarioMarketTarget;
    use finstack_quant_scenarios::{
        AppliedShockTarget, CurveKind, ExecutionContext, ScenarioEngine,
    };
    use time::macros::date;

    let hierarchy = HierarchyJson::default()
        .add_node("Credit/US")
        .tag("region", "us")
        .add_node("Credit/US/Banks")
        .tag("region", "us")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("BANK-5Y"))])
        .add_node("Credit/US/Energy")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("OXY-5Y"))])
        .build()
        .expect("hierarchy should build");
    let base = date!(2025 - 01 - 01);
    let curve = |id: &str| test_discount_curve(id, base, [(0.0, 1.0), (5.0, 0.90)]);
    let mut market = MarketContext::new()
        .insert(curve("BANK-5Y"))
        .expect("insert market curve")
        .insert(curve("OXY-5Y"))
        .expect("insert market curve");
    market.set_hierarchy(hierarchy);

    let scenario = ScenarioSpec {
        id: "tagged".into(),
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget {
                path: vec!["Credit".into()],
                tag_filter: Some(TagFilter {
                    predicates: vec![TagPredicate::Equals {
                        key: "region".into(),
                        value: "us".into(),
                    }],
                }),
            },
            bp: 50.0,
            discount_curve_id: None,
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let report = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect("scenario should apply");

    let shocked: Vec<&str> = report
        .applied_shocks
        .iter()
        .map(|shock| match &shock.applies_to {
            AppliedShockTarget::Market {
                target: ScenarioMarketTarget::Curve { curve_id, .. },
            } => curve_id.as_str(),
            other => panic!("unexpected shock target {other:?}"),
        })
        .collect();
    assert_eq!(shocked, vec!["BANK-5Y", "OXY-5Y"]);
    assert_eq!(report.expanded_operations, 2);
}

/// Existing direct-targeted JSON must still deserialize correctly.
#[test]
fn existing_direct_target_json_round_trips() {
    let json = r#"{
        "id": "test",
        "operations": [
            {
                "kind": "curve_parallel_bp",
                "curve_kind": "discount",
                "curve_id": "USD-OIS",
                "bp": 50.0
            }
        ]
    }"#;
    let spec: ScenarioSpec = serde_json::from_str(json).unwrap();
    assert_eq!(spec.operations.len(), 1);
    match &spec.operations[0] {
        OperationSpec::CurveParallelBp { curve_id, bp, .. } => {
            assert_eq!(curve_id.as_str(), "USD-OIS");
            assert!((bp - 50.0).abs() < f64::EPSILON);
        }
        other => panic!("Expected CurveParallelBp, got: {:?}", other),
    }
}

/// JSON with explicit `resolution_mode` deserializes correctly.
#[test]
fn resolution_mode_field_deserializes_from_json() {
    let json = r#"{
        "id": "test",
        "operations": [],
        "resolution_mode": "cumulative"
    }"#;
    let spec: ScenarioSpec = serde_json::from_str(json).unwrap();
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    assert_eq!(spec.resolution_mode, ResolutionMode::Cumulative);
}

/// JSON without `resolution_mode` defaults to `MostSpecificWins`.
#[test]
fn resolution_mode_defaults_to_most_specific_wins() {
    let json = r#"{"id": "test", "operations": []}"#;
    let spec: ScenarioSpec = serde_json::from_str(json).unwrap();
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    assert_eq!(spec.resolution_mode, ResolutionMode::MostSpecificWins);
}

/// Hierarchy-targeted `HierarchyCurveParallelBp` resolves to one bump per matched curve.
#[test]
fn hierarchy_curve_parallel_bp_resolves_to_individual_bumps() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let h = HierarchyJson::default()
        .add_node("Rates/USD/OIS")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Rates/USD/Treasury")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-TSY"))])
        .build()
        .unwrap();

    let base = date!(2025 - 01 - 01);
    let ois = test_discount_curve("USD-OIS", base, [(0.0, 1.0), (1.0, 0.95), (5.0, 0.78)]);
    let tsy = test_discount_curve("USD-TSY", base, [(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)]);

    let mut market = MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert(tsy)
        .expect("insert market curve");
    market.set_hierarchy(h);

    // Use hierarchy-targeted operation targeting the "Rates/USD" subtree,
    // which resolves to both USD-OIS and USD-TSY.
    let scenario = ScenarioSpec {
        id: "hierarchy_bump".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget {
                path: vec!["Rates".into(), "USD".into()],
                tag_filter: None,
            },
            bp: 50.0,
            discount_curve_id: None,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    // Should have applied 2 bumps (one per resolved curve: USD-OIS, USD-TSY)
    assert_eq!(
        report.operations_applied, 2,
        "Expected 2 operations applied (one per resolved curve), got {}. Warnings: {:?}",
        report.operations_applied, report.warnings
    );
    // Offline: 0.95 * exp(-0.005) and 0.96 * exp(-0.005).
    let ois_df = market.get_discount("USD-OIS").unwrap().df(1.0).unwrap();
    let tsy_df = market.get_discount("USD-TSY").unwrap().df(1.0).unwrap();
    assert!(
        (ois_df - 0.9452618552330482).abs() < 1e-12,
        "USD-OIS DF(1Y) got {ois_df}"
    );
    assert!(
        (tsy_df - 0.955211980024975).abs() < 1e-12,
        "USD-TSY DF(1Y) got {tsy_df}"
    );
}

/// Cumulative mode stacks all matching shocks from every hierarchy level.
///
/// Two operations target overlapping subtrees:
///   - +50bp on all of "Credit" (matches JPM-5Y and OXY-5Y)
///   - +100bp on "Credit/US/HY" (matches OXY-5Y only)
///
/// With Cumulative mode the engine expands both operations independently, so
/// OXY-5Y receives two bumps and JPM-5Y receives one. Total: 3 operations applied.
#[test]
fn cumulative_mode_stacks_shocks_down_tree() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    use finstack_quant_scenarios::ScenarioMarketTarget;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let h = HierarchyJson::default()
        .add_node("Credit/US/IG/Financials")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("JPM-5Y"))])
        .add_node("Credit/US/HY/Energy")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("OXY-5Y"))])
        .build()
        .unwrap();

    let base = date!(2025 - 01 - 01);
    let jpm = test_discount_curve("JPM-5Y", base, [(0.0, 1.0), (5.0, 0.90)]);
    let oxy = test_discount_curve("OXY-5Y", base, [(0.0, 1.0), (5.0, 0.85)]);

    let mut market = MarketContext::new()
        .insert(jpm)
        .expect("insert market curve")
        .insert(oxy)
        .expect("insert market curve");
    market.set_hierarchy(h);

    // Op1: +50bp on all Credit (matches JPM-5Y and OXY-5Y → 2 expansions)
    // Op2: +100bp on Credit/US/HY (matches OXY-5Y only → 1 expansion)
    // Cumulative: all 3 expansions applied → operations_applied == 3
    let scenario = ScenarioSpec {
        id: "cumulative_test".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Credit".into()],
                    tag_filter: None,
                },
                bp: 50.0,
                discount_curve_id: None,
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Credit".into(), "US".into(), "HY".into()],
                    tag_filter: None,
                },
                bp: 100.0,
                discount_curve_id: None,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    // Credit-wide op: JPM-5Y + OXY-5Y = 2 bumps
    // HY-specific op: OXY-5Y = 1 bump
    // Cumulative total: 3 operations applied
    assert_eq!(
        report.operations_applied, 3,
        "Expected 3 operations (2 from Credit-wide + 1 from HY-specific), got {}. Warnings: {:?}",
        report.operations_applied, report.warnings
    );
    assert_eq!(report.changes.market_targets.len(), 2);
    assert!(
        report
            .changes
            .market_targets
            .contains(&ScenarioMarketTarget::Curve {
                curve_kind: CurveKind::Discount,
                curve_id: "JPM-5Y".into(),
            })
    );
    assert!(
        report
            .changes
            .market_targets
            .contains(&ScenarioMarketTarget::Curve {
                curve_kind: CurveKind::Discount,
                curve_id: "OXY-5Y".into(),
            })
    );
    // Five-year continuous zero shifts on 0.90 JPM and 0.85 OXY.
    assert!(
        (market.get_discount("JPM-5Y").unwrap().df(5.).unwrap() - 0.8777789208254994).abs() < 1e-12
    );
    assert!(
        (market.get_discount("OXY-5Y").unwrap().df(5.).unwrap() - 0.7885819633792699).abs() < 1e-12
    );
    assert_eq!(report.applied_shocks.len(), 3);
    for (id, bp) in [("JPM-5Y", 50.), ("OXY-5Y", 50.), ("OXY-5Y", 100.)] {
        use finstack_quant_scenarios::{AppliedShockTarget, ShockMagnitude, ShockUnit};
        assert!(report.applied_shocks.iter().any(|entry| entry.applies_to
            == AppliedShockTarget::Market {
                target: finstack_quant_scenarios::ScenarioMarketTarget::Curve {
                    curve_id: id.into(),
                    curve_kind: CurveKind::Discount
                }
            }
            && entry.shock
                == ShockMagnitude::Uniform {
                    unit: ShockUnit::Bp,
                    value: bp
                }));
    }
}

/// MostSpecificWins keeps only the deepest matching shock per curve.
///
/// Two operations target overlapping subtrees:
///   - +50bp on all of "Credit" (path depth 1, matches JPM-5Y and OXY-5Y)
///   - +100bp on "Credit/US/HY" (path depth 3, matches OXY-5Y only)
///
/// With MostSpecificWins the engine deduplicates by curve ID keeping the deepest
/// match. OXY-5Y is matched by depth-3 and depth-1; depth-3 wins. JPM-5Y is
/// matched only by depth-1. Total: 2 operations applied (one per curve).
#[test]
fn most_specific_wins_keeps_only_deepest_shock() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let h = HierarchyJson::default()
        .add_node("Credit/US/IG/Financials")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("JPM-5Y"))])
        .add_node("Credit/US/HY/Energy")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("OXY-5Y"))])
        .build()
        .unwrap();

    let base = date!(2025 - 01 - 01);
    let jpm = test_discount_curve("JPM-5Y", base, [(0.0, 1.0), (5.0, 0.90)]);
    let oxy = test_discount_curve("OXY-5Y", base, [(0.0, 1.0), (5.0, 0.85)]);

    let mut market = MarketContext::new()
        .insert(jpm)
        .expect("insert market curve")
        .insert(oxy)
        .expect("insert market curve");
    market.set_hierarchy(h);

    // Op1 path depth 1 (Credit):     JPM-5Y → depth 1, OXY-5Y → depth 1
    // Op2 path depth 3 (Credit/US/HY): OXY-5Y → depth 3
    // MostSpecificWins: max depth per curve_id:
    //   JPM-5Y → 1, OXY-5Y → 3
    // Kept: JPM-5Y from Op1 (depth 1 == max 1), OXY-5Y from Op2 (depth 3 == max 3)
    // Dropped: OXY-5Y from Op1 (depth 1 < max 3)
    // operations_applied == 2
    let scenario = ScenarioSpec {
        id: "msw_test".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Credit".into()],
                    tag_filter: None,
                },
                bp: 50.0,
                discount_curve_id: None,
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Credit".into(), "US".into(), "HY".into()],
                    tag_filter: None,
                },
                bp: 100.0,
                discount_curve_id: None,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    // JPM-5Y: only matched at depth 1 → +50bp applied
    // OXY-5Y: depth-3 match wins over depth-1 match → +100bp applied
    // Total: 2 operations (one per curve, deepest match only)
    assert_eq!(
        report.operations_applied, 2,
        "Expected 2 operations (one per curve, deepest match wins), got {}. Warnings: {:?}",
        report.operations_applied, report.warnings
    );
    // Five-year continuous zero shifts on 0.90 JPM and 0.85 OXY.
    assert!(
        (market.get_discount("JPM-5Y").unwrap().df(5.).unwrap() - 0.8777789208254994).abs() < 1e-12
    );
    assert!(
        (market.get_discount("OXY-5Y").unwrap().df(5.).unwrap() - 0.8085450108256069).abs() < 1e-12
    );
    for (id, bp) in [("JPM-5Y", 50.), ("OXY-5Y", 100.)] {
        use finstack_quant_scenarios::{AppliedShockTarget, ShockMagnitude, ShockUnit};
        assert!(report.applied_shocks.iter().any(|entry| entry.applies_to
            == AppliedShockTarget::Market {
                target: finstack_quant_scenarios::ScenarioMarketTarget::Curve {
                    curve_id: id.into(),
                    curve_kind: CurveKind::Discount
                }
            }
            && entry.shock
                == ShockMagnitude::Uniform {
                    unit: ShockUnit::Bp,
                    value: bp
                }));
    }
}

/// Engine smoke test: adding `resolution_mode` to `ScenarioSpec` does not break
/// the existing engine flow for a direct curve-targeted operation.
#[test]
fn engine_works_with_resolution_mode_field() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let h = HierarchyJson::default()
        .add_node("Rates/USD/OIS")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Rates/USD/Treasury")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-TSY"))])
        .build()
        .unwrap();

    let base = date!(2025 - 01 - 01);
    let ois = test_discount_curve("USD-OIS", base, [(0.0, 1.0), (1.0, 0.95), (5.0, 0.78)]);
    let tsy = test_discount_curve("USD-TSY", base, [(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)]);

    let mut market = MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert(tsy)
        .expect("insert market curve");
    market.set_hierarchy(h);

    // Bump USD-OIS directly with resolution_mode explicitly set
    let scenario = ScenarioSpec {
        id: "test_hierarchy".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(
        report.operations_applied, 1,
        "Expected exactly 1 operation applied, got {}",
        report.operations_applied
    );
    // Offline: USD-OIS DF(1Y) = 0.95 * exp(-0.005); USD-TSY stays 0.96.
    let ois_df = market.get_discount("USD-OIS").unwrap().df(1.0).unwrap();
    let tsy_df = market.get_discount("USD-TSY").unwrap().df(1.0).unwrap();
    assert!(
        (ois_df - 0.9452618552330482).abs() < 1e-12,
        "USD-OIS DF(1Y) got {ois_df}"
    );
    assert!(
        (tsy_df - 0.96).abs() < 1e-12,
        "USD-TSY DF(1Y) must stay unchanged, got {tsy_df}"
    );
}

/// `HierarchyCurveParallelBp` with a `TagFilter` survives a JSON round-trip intact.
///
/// Verifies that:
/// - The operation serializes with the correct `"kind": "hierarchy_curve_parallel_bp"` tag.
/// - The `target.path`, `curve_kind`, and `bp` fields are preserved exactly.
/// - The optional `tag_filter` with a `TagPredicate::Equals` predicate round-trips correctly.
#[test]
fn hierarchy_operation_json_round_trip() {
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::hierarchy::{TagFilter, TagPredicate};
    use finstack_quant_scenarios::{CurveKind, OperationSpec};

    let op = OperationSpec::HierarchyCurveParallelBp {
        curve_kind: CurveKind::Discount,
        target: HierarchyTarget {
            path: vec!["Credit".into(), "US".into(), "IG".into()],
            tag_filter: Some(TagFilter {
                predicates: vec![TagPredicate::Equals {
                    key: "sector".into(),
                    value: "Financials".into(),
                }],
            }),
        },
        bp: 50.0,
        discount_curve_id: None,
    };

    let json = serde_json::to_string_pretty(&op).unwrap();

    // The OperationSpec enum uses #[serde(tag = "kind", rename_all = "snake_case")]
    // so the JSON must contain the snake_case variant name as the "kind" field.
    assert!(
        json.contains("hierarchy_curve_parallel_bp"),
        "JSON must contain the snake_case kind tag; got: {}",
        json
    );

    let deserialized: OperationSpec = serde_json::from_str(&json).unwrap();

    match deserialized {
        OperationSpec::HierarchyCurveParallelBp {
            curve_kind,
            target,
            bp,
            ..
        } => {
            assert_eq!(curve_kind, CurveKind::Discount);
            assert_eq!(
                target.path,
                vec!["Credit".to_string(), "US".to_string(), "IG".to_string()]
            );
            let filter = target
                .tag_filter
                .as_ref()
                .expect("tag_filter should be Some");
            assert_eq!(filter.predicates.len(), 1);
            match &filter.predicates[0] {
                TagPredicate::Equals { key, value } => {
                    assert_eq!(key, "sector");
                    assert_eq!(value, "Financials");
                }
                other => panic!("Expected Equals predicate, got: {:?}", other),
            }
            assert!(
                (bp - 50.0).abs() < f64::EPSILON,
                "bp should be exactly 50.0, got {}",
                bp
            );
        }
        other => panic!("Expected HierarchyCurveParallelBp, got: {:?}", other),
    }
}

/// A full `ScenarioSpec` with `resolution_mode: Cumulative` round-trips through JSON.
///
/// Verifies that:
/// - The serialized JSON contains the string `"cumulative"` (snake_case serde output).
/// - Deserialization restores `resolution_mode` to `ResolutionMode::Cumulative`.
#[test]
fn scenario_with_resolution_mode_json_round_trip() {
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;
    use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};

    let scenario = ScenarioSpec {
        id: "hierarchy_test".into(),
        name: Some("Hierarchy Test".into()),
        description: None,
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget {
                path: vec!["Rates".into()],
                tag_filter: None,
            },
            bp: 25.0,
            discount_curve_id: None,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };

    let json = serde_json::to_string_pretty(&scenario).unwrap();

    // ResolutionMode uses #[serde(rename_all = "snake_case")] so Cumulative → "cumulative"
    assert!(
        json.contains("cumulative"),
        "JSON must contain \"cumulative\" for ResolutionMode::Cumulative; got: {}",
        json
    );

    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();
    assert_eq!(
        deserialized.resolution_mode,
        ResolutionMode::Cumulative,
        "resolution_mode should deserialize back to Cumulative"
    );
    assert_eq!(deserialized.id, "hierarchy_test");
    assert_eq!(deserialized.operations.len(), 1);
}

#[test]
fn compose_preserves_resolution_mode_when_inputs_agree() {
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;

    let s1 = ScenarioSpec {
        id: "one".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };
    let s2 = ScenarioSpec {
        id: "two".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 1,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };

    let composed = compose_scenarios("composed", vec![s1, s2]).expect("compose should succeed");
    assert_eq!(composed.resolution_mode, ResolutionMode::Cumulative);
}

#[test]
fn compose_rejects_mixed_resolution_modes() {
    use finstack_quant_core::market_data::hierarchy::ResolutionMode;

    let most_specific = ScenarioSpec {
        id: "one".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
    };
    let cumulative = ScenarioSpec {
        id: "two".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 1,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };

    let err = compose_scenarios("composed", vec![most_specific, cumulative])
        .expect_err("compose with mixed resolution modes must fail");
    assert!(err.to_string().contains("resolution_mode"), "{err}");
}

#[test]
fn most_specific_wins_uses_matched_node_depth_not_target_path_depth() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::{
        HierarchyTarget, ResolutionMode, TagFilter, TagPredicate,
    };
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let hierarchy = HierarchyJson::default()
        .add_node("Credit/US/IG/Financials")
        .tag("sector", "financials")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("JPM-5Y"))])
        .build()
        .unwrap();

    let base = date!(2025 - 01 - 01);
    let curve = test_discount_curve("JPM-5Y", base, [(0.0, 1.0), (5.0, 0.90)]);

    let mut hierarchy_market = MarketContext::new()
        .insert(curve.clone())
        .expect("insert market curve");
    hierarchy_market.set_hierarchy(hierarchy);
    let mut direct_market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let hierarchy_scenario = ScenarioSpec {
        id: "hier-depth".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Credit".into()],
                    tag_filter: Some(TagFilter {
                        predicates: vec![TagPredicate::Equals {
                            key: "sector".into(),
                            value: "financials".into(),
                        }],
                    }),
                },
                bp: 100.0,
                discount_curve_id: None,
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Credit".into(), "US".into()],
                    tag_filter: None,
                },
                bp: 50.0,
                discount_curve_id: None,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
    };

    let direct_scenario = ScenarioSpec {
        id: "direct".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "JPM-5Y".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
    };

    let engine = ScenarioEngine::default();

    let mut hierarchy_ctx = ExecutionContext {
        market: &mut hierarchy_market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let mut direct_ctx = ExecutionContext {
        market: &mut direct_market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };

    engine
        .apply(&hierarchy_scenario, &mut hierarchy_ctx)
        .unwrap();
    engine.apply(&direct_scenario, &mut direct_ctx).unwrap();

    let hierarchy_df = hierarchy_market
        .get_discount("JPM-5Y")
        .unwrap()
        .df(5.0)
        .unwrap();
    let direct_df = direct_market
        .get_discount("JPM-5Y")
        .unwrap()
        .df(5.0)
        .unwrap();
    assert!((hierarchy_df - 0.8561064820506427).abs() < 1e-12);
    assert!(
        (hierarchy_df - direct_df).abs() < 1e-12,
        "hierarchy-targeted MostSpecificWins should match the direct +100bp outcome; got hierarchy_df={hierarchy_df}, direct_df={direct_df}"
    );
}

#[test]
fn most_specific_wins_deduplicates_per_operation_family_not_raw_identifier() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, ResolutionMode};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_scenarios::{ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let hierarchy = HierarchyJson::default()
        .add_node("Equity/US/LargeCap")
        .targets([
            MarketDataTarget::VolSurface(CurveId::from("SPX")),
            MarketDataTarget::PriceScalar(CurveId::from("SPX")),
        ])
        .build()
        .unwrap();

    let surface = VolSurface::builder("SPX")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20])
        .row(&[0.20, 0.20])
        .build()
        .unwrap();

    let mut hierarchy_market = MarketContext::new()
        .insert_surface(surface.clone())
        .insert_price(
            "SPX",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
        );
    hierarchy_market.set_hierarchy(hierarchy);

    let mut direct_market = MarketContext::new().insert_surface(surface).insert_price(
        "SPX",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
    );

    let hierarchy_scenario = ScenarioSpec {
        id: "family-collision".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::HierarchyVolSurfaceParallelPct {
                target: HierarchyTarget {
                    path: vec!["Equity".into()],
                    tag_filter: None,
                },
                pct: 10.0,
            },
            OperationSpec::HierarchyEquityPricePct {
                target: HierarchyTarget {
                    path: vec!["Equity".into(), "US".into()],
                    tag_filter: None,
                },
                pct: -5.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
    };

    let direct_scenario = ScenarioSpec {
        id: "direct".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "SPX".into(),
                pct: 10.0,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPX".into()],
                pct: -5.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
    };

    let engine = ScenarioEngine::default();
    let base = date!(2025 - 01 - 01);

    let mut hierarchy_ctx = ExecutionContext {
        market: &mut hierarchy_market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let mut direct_ctx = ExecutionContext {
        market: &mut direct_market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };

    engine
        .apply(&hierarchy_scenario, &mut hierarchy_ctx)
        .unwrap();
    engine.apply(&direct_scenario, &mut direct_ctx).unwrap();

    let hierarchy_spot = hierarchy_market
        .get_price("SPX")
        .unwrap()
        .get_price()
        .expect("expected SPX price")
        .amount();
    let direct_spot = direct_market
        .get_price("SPX")
        .unwrap()
        .get_price()
        .expect("expected SPX price")
        .amount();

    let hierarchy_surface = hierarchy_market.get_surface("SPX").unwrap();
    let hierarchy_vol =
        finstack_quant_models::volatility::get_surface_vol_clamped(&hierarchy_surface, 1.0, 100.0)
            .expect("valid volatility lookup");
    let direct_surface = direct_market.get_surface("SPX").unwrap();
    let direct_vol =
        finstack_quant_models::volatility::get_surface_vol_clamped(&direct_surface, 1.0, 100.0)
            .expect("valid volatility lookup");

    assert!((hierarchy_spot - 95.).abs() < 1e-12);
    assert!((hierarchy_vol - 0.22).abs() < 1e-12);
    assert!((hierarchy_spot - direct_spot).abs() < 1e-12);
    assert!((hierarchy_vol - direct_vol).abs() < 1e-12);
}

#[test]
fn mixed_family_subtree_projects_declared_family_and_errors_on_zero_compatible_targets() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let base = date!(2025 - 01 - 01);
    let hierarchy = HierarchyJson::default()
        .add_node("Rates/USD")
        .targets([
            MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS")),
            MarketDataTarget::ForwardCurve(CurveId::from("USD-SOFR")),
        ])
        .build()
        .unwrap();

    let ois = test_discount_curve("USD-OIS", base, [(0.0, 1.0), (5.0, 0.85)]);
    let sofr = ForwardCurve::flat(
        "USD-SOFR",
        base,
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();

    let mut market = MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert(sofr)
        .expect("insert market curve");
    market.set_hierarchy(hierarchy);

    // Discount bump projects out the ForwardCurve without error.
    let ok_spec = ScenarioSpec {
        id: "disc-only".into(),
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget::new(vec!["Rates".into(), "USD".into()], None).unwrap(),
            bp: 25.0,
            discount_curve_id: None,
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let report = ScenarioEngine::default().apply(&ok_spec, &mut ctx).unwrap();
    assert_eq!(report.expanded_operations, 1);
    assert!(
        (market.get_discount("USD-OIS").unwrap().df(5.0).unwrap() - 0.8394411304197992).abs()
            < 1e-12
    );
    assert!(
        (market.get_forward("USD-SOFR").unwrap().df(2.0).unwrap() - 0.9417645335842487).abs()
            < 1e-12
    );

    // Zero-sized shock targeting a family absent from the subtree still fails explicitly.
    let zero_mismatch_spec = ScenarioSpec {
        id: "cds-missing".into(),
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            target: HierarchyTarget::new(vec!["Rates".into(), "USD".into()], None).unwrap(),
            bp: 0.0,
            discount_curve_id: Some("USD-OIS".into()),
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let mismatch_err = ScenarioEngine::default()
        .apply(&zero_mismatch_spec, &mut ctx)
        .expect_err("absent ParCDS family must fail");
    assert!(
        matches!(mismatch_err, finstack_quant_scenarios::Error::Validation(_))
            || matches!(
                mismatch_err,
                finstack_quant_scenarios::Error::MarketDataNotFound { .. }
            ),
        "{mismatch_err:?}"
    );
}

#[test]
fn hierarchy_execution_rolls_back_market_and_as_of_on_missing_or_wrong_kind_active_target() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine, TimeRollMode};
    use time::macros::date;

    let base = date!(2025 - 01 - 01);
    let hierarchy = HierarchyJson::default()
        .add_node("Rates/USD")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Equity/Missing")
        .targets([MarketDataTarget::PriceScalar(CurveId::from("NO-SUCH-EQ"))])
        .add_node("Equity/WrongKind")
        .targets([MarketDataTarget::UnitlessScalar(CurveId::from("SPX"))])
        .build()
        .unwrap();

    let ois = test_discount_curve("USD-OIS", base, [(0.0, 1.0), (5.0, 0.85)]);
    let orig_df = ois.df(5.0).unwrap();

    let mut market = MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert_price(
            "SPX",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money")),
        );
    market.set_hierarchy(hierarchy);

    // Prior TimeRollForward + USD-OIS bump must not survive failure on later active equity target.
    let failing_missing = ScenarioSpec {
        id: "atomic-rollback".into(),
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget::new(vec!["Rates".into(), "USD".into()], None).unwrap(),
                bp: 50.0,
                discount_curve_id: None,
            },
            OperationSpec::HierarchyEquityPricePct {
                target: HierarchyTarget::new(vec!["Equity".into(), "Missing".into()], None)
                    .unwrap(),
                pct: -5.0,
            },
        ],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let missing_err = ScenarioEngine::default()
        .apply(&failing_missing, &mut ctx)
        .expect_err("missing active equity target must fail");
    assert!(
        missing_err.to_string().contains("NO-SUCH-EQ"),
        "{missing_err:?}"
    );
    assert_eq!(
        ctx.as_of, base,
        "failed scenario must not advance ctx.as_of"
    );
    assert!(
        (ctx.market.get_discount("USD-OIS").unwrap().df(5.0).unwrap() - orig_df).abs() < 1e-12,
        "failed scenario must restore base market"
    );
    // The opening 5Y knot is the explicit contractual factor 0.85.
    assert!((ctx.market.get_discount("USD-OIS").unwrap().df(5.0).unwrap() - 0.85).abs() < 1e-12);

    // UnitlessScalar declaration against a MarketScalar::Price entry must also fail cleanly.
    let wrong_scalar_subkind = ScenarioSpec {
        id: "wrong-subkind".into(),
        operations: vec![OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget::new(vec!["Equity".into(), "WrongKind".into()], None).unwrap(),
            pct: -5.0,
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let subkind_err = ScenarioEngine::default()
        .apply(&wrong_scalar_subkind, &mut ctx)
        .expect_err("wrong scalar subkind must fail");
    assert!(subkind_err.to_string().contains("SPX"), "{subkind_err:?}");
    assert_eq!(
        ctx.market
            .get_price("SPX")
            .unwrap()
            .get_price()
            .unwrap()
            .amount(),
        100.0,
        "failed wrong_scalar_subkind must leave SPX unchanged"
    );
}

/// m7: under `MostSpecificWins`, operations reaching a curve at the same
/// deepest depth all survive. Two composed scenarios each shocking
/// `Rates/USD` by +25bp stack to +50bp: the 1Y continuous zero of USD-OIS
/// moves from -ln(0.96) by exactly 0.0050.
#[test]
fn most_specific_wins_ties_at_equal_depth_stack() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, ResolutionMode};
    use finstack_quant_core::math::Compounding;
    use finstack_quant_scenarios::{
        CurveKind, ExecutionContext, ScenarioEngine, compose_scenarios,
    };
    use time::macros::date;

    let base = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(curve).expect("insert curve");
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Rates/USD")
            .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
            .build()
            .unwrap(),
    );
    let rates_usd = |id: &str| ScenarioSpec {
        id: id.into(),
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget {
                path: vec!["Rates".into(), "USD".into()],
                tag_filter: None,
            },
            bp: 25.0,
            discount_curve_id: None,
        }],
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::MostSpecificWins,
        ..Default::default()
    };
    let composed =
        compose_scenarios("composed", vec![rates_usd("a"), rates_usd("b")]).expect("compose");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let report = ScenarioEngine::default()
        .apply(&composed, &mut ctx)
        .unwrap();
    assert_eq!(report.operations_applied, 2);
    let zero = market
        .get_discount("USD-OIS")
        .unwrap()
        .zero_rate(1.0, Compounding::Continuous)
        .unwrap();
    assert!((zero - 0.04582199452025517).abs() < 1e-12, "{zero}");
}

#[test]
fn hierarchy_evidence_preserves_suppression_direct_slots_and_equal_depth_ties() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::{
        HierarchyTarget, ResolutionMode, TagFilter, TagPredicate,
    };
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let base = date!(2025 - 01 - 15);
    let hierarchy = HierarchyJson::default()
        .add_node("Rates")
        .tag("desk", "USD")
        .add_node("Rates/2")
        .tag("desk", "USD")
        .targets([
            MarketDataTarget::DiscountCurve("A".into()),
            MarketDataTarget::VolSurface("A".into()),
        ])
        .add_node("Rates/1")
        .targets([MarketDataTarget::DiscountCurve("B".into())])
        .build()
        .unwrap();
    let broad = HierarchyTarget::new(vec!["Rates".into()], None).unwrap();
    let tagged = HierarchyTarget::new(
        vec!["Rates".into()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Equals {
                key: "desk".into(),
                value: "USD".into(),
            }],
        }),
    )
    .unwrap();
    let narrow = HierarchyTarget::new(vec!["Rates".into(), "2".into()], None).unwrap();
    let shift = |target, bp| OperationSpec::HierarchyCurveParallelBp {
        curve_kind: CurveKind::Discount,
        target,
        bp,
        discount_curve_id: None,
    };
    // A starts at 4%. The direct +25 and two tied +25 shifts survive
    // alongside the filtered -25. Only Cumulative retains the broad +50.
    // B receives +50 and -25. Offline exp(-r) at 4.5%, 5%, 4.25%.
    // Absolute 1e-14 covers several binary64 factor products at unit scale.
    for (resolution_mode, broad_a, expanded, factor_a) in [
        (
            ResolutionMode::MostSpecificWins,
            false,
            6,
            "0.9559974818330999".parse::<f64>().unwrap(),
        ),
        (ResolutionMode::Cumulative, true, 7, 0.951229424500714),
    ] {
        let mut market = MarketContext::new()
            .insert(DiscountCurve::flat("A", base, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(DiscountCurve::flat("B", base, 0.04, DayCount::Act365F).unwrap())
            .unwrap();
        market.set_hierarchy(hierarchy.clone());
        let spec = ScenarioSpec {
            id: "overlap".into(),
            operations: vec![
                shift(broad.clone(), 50.0),
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "A".into(),
                    bp: 25.0,
                    discount_curve_id: None,
                },
                shift(tagged.clone(), -25.0),
                shift(narrow.clone(), 25.0),
                shift(narrow.clone(), 25.0),
            ],
            resolution_mode,
            ..Default::default()
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base,
        };
        let report = ScenarioEngine::default().apply(&spec, &mut ctx).unwrap();
        assert_eq!(report.user_operations, 5);
        assert_eq!(report.expanded_operations, expanded);
        assert_eq!(report.hierarchy_selections.len(), 6);
        let slots: Vec<_> = report
            .actions
            .iter()
            .map(|row| row.operation_index)
            .collect();
        match resolution_mode {
            ResolutionMode::MostSpecificWins => assert_eq!(slots, [0, 1, 2, 2, 3, 4]),
            ResolutionMode::Cumulative => assert_eq!(slots, [0, 0, 1, 2, 2, 3, 4]),
        }
        for (row, (index, selector, id, path, depth, retained)) in
            report.hierarchy_selections.iter().zip([
                (0, &broad, "A", vec!["Rates"], 1, broad_a),
                (0, &broad, "B", vec!["Rates"], 1, true),
                (2, &tagged, "A", vec!["Rates", "2"], 2, true),
                (2, &tagged, "B", vec!["Rates"], 1, true),
                (3, &narrow, "A", vec!["Rates", "2"], 2, true),
                (4, &narrow, "A", vec!["Rates", "2"], 2, true),
            ])
        {
            assert_eq!(row.operation_index, index);
            assert_eq!(&row.selector, selector);
            assert_eq!(row.target, MarketDataTarget::DiscountCurve(id.into()));
            assert_eq!(row.matched_path, path);
            assert_eq!(row.matched_depth, depth);
            assert_eq!(row.retained, retained);
        }
        assert!((market.get_discount("A").unwrap().df(1.0).unwrap() - factor_a).abs() < 1e-14);
        assert!(
            (market.get_discount("B").unwrap().df(1.0).unwrap() - 0.958390465520947).abs() < 1e-14
        );
        let mut encoded = serde_json::to_value(&report).unwrap();
        // Preserve index, depth, retention and raw ID B. A forward-curve
        // substitution is invisible to checks of row counts or ID text.
        let mut wrong_kind = encoded.clone();
        wrong_kind["hierarchy_selections"][1]["target"]["kind"] =
            serde_json::json!("forward_curve");
        let error =
            serde_json::from_value::<finstack_quant_scenarios::ApplicationReport>(wrong_kind)
                .expect_err("standalone reports must retain the exact typed source");
        assert!(error.to_string().contains("delivered source"));
        encoded["hierarchy_selections"][0]["matched_depth"] = serde_json::json!(2);
        let error = serde_json::from_value::<finstack_quant_scenarios::ApplicationReport>(encoded)
            .expect_err("restored evidence must not assign artificial specificity");
        assert!(error.to_string().contains("matched path and depth"));
    }
}

#[test]
fn hierarchy_native_hazard_suppresses_unavailable_cds_replay_before_live_binding() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let base = date!(2025 - 01 - 15);
    let hazard = HazardCurve::builder("A-HZD")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.02), (5.0, 0.03)])
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(hazard).unwrap();
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Credit/A")
            .targets([MarketDataTarget::HazardCurve("A-HZD".into())])
            .build()
            .unwrap(),
    );
    let spec = ScenarioSpec {
        id: "native-only".into(),
        operations: vec![
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                target: HierarchyTarget::new(vec!["Credit".into()], None).unwrap(),
                discount_curve_id: Some("ABSENT".into()),
                bp: 100.0,
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::HazardIntensity,
                target: HierarchyTarget::new(vec!["Credit".into(), "A".into()], None).unwrap(),
                discount_curve_id: None,
                bp: 10.0,
            },
        ],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let report = ScenarioEngine::default().apply(&spec, &mut ctx).unwrap();
    assert_eq!(report.expanded_operations, 1);
    assert_eq!(report.hierarchy_selections.len(), 2);
    assert!(!report.hierarchy_selections[0].retained);
    assert!(report.hierarchy_selections[1].retained);
    // +10 bp adds 0.001 to both annual intensities regardless of recovery.
    // Absolute tolerance allows binary64 conversion and addition at 3% scale.
    let delivered = market.get_hazard("A-HZD").unwrap();
    assert!((delivered.hazard_rate(1.0).unwrap() - 0.021).abs() < 1e-16);
    assert!((delivered.hazard_rate(5.0).unwrap() - 0.031).abs() < 1e-16);

    // Suppression defers live lookup only. The CDS selector must still
    // name its discount dependency before precedence is evaluated.
    let mut malformed = spec;
    malformed.operations[0] = OperationSpec::HierarchyCurveParallelBp {
        curve_kind: CurveKind::ParCDS,
        target: HierarchyTarget::new(vec!["Credit".into()], None).unwrap(),
        discount_curve_id: None,
        bp: 100.0,
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let error = ScenarioEngine::default()
        .apply(&malformed, &mut ctx)
        .expect_err("suppressed operations must pass structural validation");
    assert!(error.to_string().contains("discount_curve_id"), "{error}");
    let unchanged = ctx.market.get_hazard("A-HZD").unwrap();
    assert!((unchanged.hazard_rate(1.0).unwrap() - 0.021).abs() < 1e-16);
    assert!((unchanged.hazard_rate(5.0).unwrap() - 0.031).abs() < 1e-16);
}

#[test]
fn hierarchy_zero_shock_checks_placement_and_mixed_composition() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, ResolutionMode};
    use finstack_quant_scenarios::{CurveKind, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let spec = ScenarioSpec {
        id: "zero".into(),
        operations: vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget::new(vec!["Missing".into()], None).unwrap(),
            discount_curve_id: None,
            bp: 0.0,
        }],
        ..Default::default()
    };
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 15),
    };
    let engine = ScenarioEngine::default();
    let absent = engine
        .apply(&spec, &mut ctx)
        .expect_err("no opening hierarchy");
    assert!(
        absent.to_string().contains("no hierarchy attached"),
        "{absent}"
    );
    ctx.market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Rates")
            .targets([MarketDataTarget::DiscountCurve("A".into())])
            .build()
            .unwrap(),
    );
    let missing = engine.apply(&spec, &mut ctx).expect_err("no matching path");
    assert!(
        missing
            .to_string()
            .contains("path 'Missing' does not exist"),
        "{missing}"
    );
    let cumulative = ScenarioSpec {
        id: "zero-cumulative".into(),
        resolution_mode: ResolutionMode::Cumulative,
        ..spec.clone()
    };
    let conflict = compose_scenarios("mixed", vec![spec, cumulative])
        .expect_err("a zero request still has an authored mode");
    assert!(
        conflict.to_string().contains("resolution_mode"),
        "{conflict}"
    );
}

#[test]
fn hierarchy_equity_preserves_qualified_numeric_basis_and_rejects_unpriced_zero_after_a_change() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_scenarios::{ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let mut market = MarketContext::new()
        .insert_price(
            "A",
            MarketScalar::equity_quote(100.0, Currency::USD).unwrap(),
        )
        .insert_price("BETA", MarketScalar::unitless(1.0).unwrap());
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Stocks")
            .targets([MarketDataTarget::PriceScalar("A".into())])
            .add_node("Statistics")
            .targets([MarketDataTarget::UnitlessScalar("BETA".into())])
            .build()
            .unwrap(),
    );
    let spec = ScenarioSpec {
        id: "qualified".into(),
        operations: vec![OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget::new(vec!["Stocks".into()], None).unwrap(),
            pct: -25.0,
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 15),
    };
    let engine = ScenarioEngine::default();
    let report = engine.apply(&spec, &mut ctx).unwrap();
    assert_eq!(report.hierarchy_selections.len(), 1);
    assert_eq!(
        report.hierarchy_selections[0].target,
        MarketDataTarget::PriceScalar("A".into())
    );
    let spot = ctx.market.get_price("A").unwrap();
    // 100 USD/share times the exact binary fraction 3/4.
    assert_eq!(spot.get_equity_quote(), Some(75.0));
    assert_eq!(spot.get_unitless(), None);
    assert_eq!(spot.get_price_currency(), Some(Currency::USD));
    let mut invalid = spec;
    invalid
        .operations
        .push(OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget::new(vec!["Statistics".into()], None).unwrap(),
            pct: 0.0,
        });
    let error = engine
        .apply(&invalid, &mut ctx)
        .expect_err("generic statistics cannot be equity prices");
    assert!(error.to_string().contains("BETA"), "{error}");
    assert_eq!(
        ctx.market.get_price("A").unwrap().get_equity_quote(),
        Some(75.0)
    );
    assert_eq!(
        ctx.market.get_price("BETA").unwrap().get_unitless(),
        Some(1.0)
    );
}

#[test]
fn hierarchy_uses_the_opening_tree_and_the_conditioned_curve_at_execution() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::{CurveState, MarketContext};
    use finstack_quant_scenarios::{
        ExecutionContext, RollFixings, RollVolatility, ScenarioEngine, TimeRollMode, TimeRollPolicy,
    };
    use time::macros::date;

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../data/hierarchy_overlap.json")).unwrap();
    let base = date!(2025 - 01 - 15);
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("A", base, 0.04, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(DiscountCurve::flat("B", base, 0.04, DayCount::Act365F).unwrap())
        .unwrap();
    market.set_hierarchy(serde_json::from_value(fixture["hierarchy"].clone()).unwrap());
    let mut spec = ScenarioSpec::from_json(&fixture["scenario"].to_string()).unwrap();
    spec.operations.push(OperationSpec::TimeRollForward {
        period: "2025-02-15".into(),
        apply_shocks: true,
        roll_mode: TimeRollMode::ExactDate,
        policy: TimeRollPolicy {
            fixings: RollFixings::Preserve,
            volatility: RollVolatility::Preserve,
            carry: false,
            hazard_rolls: vec![],
        },
    });
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let report = ScenarioEngine::default().apply(&spec, &mut ctx).unwrap();
    assert_eq!(ctx.as_of, date!(2025 - 02 - 15));
    assert_eq!(
        serde_json::to_value(ctx.market.hierarchy()).unwrap(),
        fixture["hierarchy"]
    );
    assert_eq!(
        serde_json::to_value(&report.hierarchy_selections).unwrap(),
        fixture["selections"]
    );
    let slots: Vec<_> = report
        .actions
        .iter()
        .map(|row| row.operation_index)
        .collect();
    assert_eq!(slots, [5, 0, 1, 2, 2, 3, 4]);
    let CurveState::Discount(rolled) = &report.actions[1].curve.as_ref().unwrap().before else {
        panic!("expected the first retained hierarchy action on a discount source");
    };
    assert_eq!(rolled.id().as_str(), "B");
    assert_eq!(rolled.base_date(), date!(2025 - 02 - 15));
    assert_eq!(rolled.source_base_date(), base);
    // The original sources are flat with log-linear interpolation and extension.
    // Conditioning cancels the elapsed 31 days. The one-year references and
    // absolute tolerance from hierarchy_overlap.json still apply.
    let factor_a = "0.9559974818330999".parse::<f64>().unwrap();
    assert!((ctx.market.get_discount("A").unwrap().df(1.0).unwrap() - factor_a).abs() < 1e-14);
    assert!(
        (ctx.market.get_discount("B").unwrap().df(1.0).unwrap() - 0.958390465520947).abs() < 1e-14
    );
}

#[test]
fn hierarchy_selector_schema_and_rust_admission_agree_on_segments_and_predicates() {
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use serde_json::json;

    let schema = serde_json::to_value(schemars::schema_for!(HierarchyTarget)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for invalid in [
        json!({"path":[]}),
        json!({"path":["   "]}),
        json!({"path":["Rates/USD"]}),
        json!({"path":["Rates"],"tag_filter":{"predicates":[{"exists":{"key":" "}}]}}),
        json!({"path":["Rates"],"tag_filter":{"predicates":[{"equals":{"key":"a","value":"","extra":true}}]}}),
    ] {
        assert!(!validator.is_valid(&invalid), "{invalid}");
        assert!(HierarchyTarget::from_json(&invalid.to_string()).is_err());
    }
    let valid = json!({"path":[" Rates ", "2"],"tag_filter":{"predicates":[{"equals":{"key":"a","value":""}}]}});
    assert!(validator.is_valid(&valid));
    let target = HierarchyTarget::from_json(&valid.to_string()).unwrap();
    assert_eq!(target.path, vec![" Rates ", "2"]);
    assert!(HierarchyTarget::from_json(r#"{"path":["Rates"],"path":["Credit"]}"#).is_err());
    let invalid = HierarchyTarget {
        path: vec!["Rates/USD".into()],
        tag_filter: None,
    };
    assert!(invalid.to_json().is_err());
}

#[test]
fn first_direct_failure_precedes_later_hierarchy_binding() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::{
        context::MarketContext, hierarchy::HierarchyTarget, scalars::MarketScalar,
    };
    use finstack_quant_scenarios::{CurveKind, Error, ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let mut market = MarketContext::new().insert_price(
        "SPX",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("USD")),
    );
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Credit")
            .targets([MarketDataTarget::HazardCurve("LATER".into())])
            .build()
            .expect("membership"),
    );
    let spec = ScenarioSpec {
        id: "error-order".into(),
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["SPX".into()],
                pct: -10.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "FIRST".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                target: HierarchyTarget::new(vec!["Credit".into()], None).expect("selector"),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            },
        ],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 15),
    };
    // Binding LATER ahead of calculating FIRST masks the authored failure.
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect_err("missing hazard");
    assert!(
        matches!(error, Error::MarketDataNotFound { ref id } if id == "FIRST"),
        "{error}"
    );
    assert_eq!(
        market
            .get_price("SPX")
            .expect("SPX")
            .get_price()
            .expect("USD")
            .amount(),
        100.0
    );
}
