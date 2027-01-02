//! Tests for JSON serialization stability.

use finstack_quant_core::currency::Currency;
use finstack_quant_scenarios::ScenarioMarketTarget;
use finstack_quant_scenarios::{
    CurveKind, OperationSpec, ScenarioSpec, TenorMatchMode, TimeRollMode,
};
use indexmap::IndexMap;

#[test]
fn test_scenario_json_roundtrip() {
    let scenario = ScenarioSpec {
        id: "test_scenario".into(),
        name: Some("Test Scenario".into()),
        description: Some("For JSON testing".into()),
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -10.0,
            },
            OperationSpec::MarketFxPct {
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 5.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Serialize to JSON
    let json = serde_json::to_string_pretty(&scenario).unwrap();

    // Deserialize back
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    // Verify equality
    assert_eq!(scenario.id, deserialized.id);
    assert_eq!(scenario.name, deserialized.name);
    assert_eq!(scenario.operations.len(), deserialized.operations.len());
    assert_eq!(scenario.priority, deserialized.priority);
}

#[test]
fn test_all_operation_types_serialize() {
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_scenarios::RateBindingSpec;
    use finstack_quant_valuations::pricer::InstrumentType;

    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Energy".into());

    let operations = vec![
        OperationSpec::MarketFxPct {
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 5.0,
        },
        OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -10.0,
        },
        OperationSpec::InstrumentPricePctByAttr {
            attrs: attrs.clone(),
            pct: -3.0,
        },
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            bp: 50.0,
        },
        OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Forward,
            curve_id: "USD_LIBOR".into(),
            discount_curve_id: None,
            nodes: vec![("1Y".into(), 25.0), ("5Y".into(), -10.0)],
            match_mode: TenorMatchMode::Interpolate,
        },
        OperationSpec::CommodityCurveParallelPct {
            curve_id: "WTI".into(),
            pct: 8.0,
        },
        OperationSpec::CommodityCurveNodePct {
            curve_id: "WTI".into(),
            nodes: vec![("6M".into(), 4.0)],
            match_mode: TenorMatchMode::Exact,
        },
        OperationSpec::VolIndexParallelPts {
            curve_id: "VIX".into(),
            points: 2.5,
        },
        OperationSpec::VolIndexNodePts {
            curve_id: "VIX".into(),
            nodes: vec![("3M".into(), 1.5)],
            match_mode: TenorMatchMode::Exact,
        },
        OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX".into(),
            points: 0.05,
        },
        OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX".into(),
            detachment_bp: Some(vec![300, 700]),
            points: 0.02,
        },
        OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "SPX".into(),
            pct: 20.0,
        },
        OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            expiries: Some(vec!["1M".into()]),
            secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                values: vec![100.0],
            }),
            pct: 15.0,
        },
        OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: -5.0,
        },
        OperationSpec::StmtForecastAssign {
            node_id: "Cost".into(),
            value: 100_000.0.into(),
        },
        OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "InterestExpense".into(),
                source: finstack_quant_scenarios::RateSource::Discount {
                    curve_id: "USD_SOFR".into(),
                },
                start: time::macros::date!(2025 - 01 - 01),
                end: time::macros::date!(2026 - 01 - 01),
                compounding: Compounding::Continuous,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                context: Default::default(),
            },
        },
        OperationSpec::InstrumentSpreadBpByAttr { attrs, bp: 50.0 },
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: -2.0,
        },
        OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::TermLoan],
            bp: 75.0,
        },
        OperationSpec::AssetCorrelationPts {
            instrument_ids: vec!["CLO-EXAMPLE".into()],
            delta_pts: 0.02,
        },
        OperationSpec::StructuredCreditAssumptions {
            prepayment_spec: Some(PrepaymentModelSpec::constant_cpr(0.1).unwrap()),
            default_spec: Some(DefaultModelSpec::constant_cdr(0.05).unwrap()),
            recovery_spec: Some(RecoveryModelSpec::constant(0.4, 6).unwrap()),
        },
        OperationSpec::HazardReplay {
            curve_id: "ACME-HZD".into(),
            action: finstack_quant_scenarios::HazardAction::RecoveryReplay {
                discount_curve_id: "USD-OIS".into(),
                recovery_rate: 0.4,
            },
        },
        OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: HierarchyTarget::new(vec!["Rates".into()], None).unwrap(),
            bp: 25.0,
            discount_curve_id: None,
        },
        OperationSpec::HierarchyCommodityCurveParallelPct {
            target: HierarchyTarget::new(vec!["Commodities".into()], None).unwrap(),
            pct: 10.0,
        },
        OperationSpec::HierarchyVolSurfaceParallelPct {
            target: HierarchyTarget::new(vec!["Vol".into()], None).unwrap(),
            pct: 15.0,
        },
        OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget::new(vec!["Equities".into()], None).unwrap(),
            pct: -10.0,
        },
        OperationSpec::HierarchyBaseCorrParallelPts {
            target: HierarchyTarget::new(vec!["Credit".into()], None).unwrap(),
            points: 0.03,
        },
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
    ];
    assert_eq!(operations.len(), 28);
    assert_eq!(
        operations
            .iter()
            .map(OperationSpec::kind)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        28
    );

    let scenario = ScenarioSpec {
        id: "all_ops".into(),
        name: None,
        description: None,
        operations,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Roundtrip
    let json = serde_json::to_string(&scenario).unwrap();
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized, scenario);
}

#[test]
fn test_reject_unknown_fields() {
    let json = r#"{
        "id": "test",
        "operations": [],
        "priority": 0,
        "unknown_field": "should_fail"
    }"#;

    let result = serde_json::from_str::<ScenarioSpec>(json);
    assert!(result.is_err(), "Should reject unknown fields");
}

#[test]
fn test_attribute_selector_serde() {
    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Energy".into());
    attrs.insert("rating".into(), "BBB".into());

    let op = OperationSpec::InstrumentPricePctByAttr { attrs, pct: -5.0 };

    let scenario = ScenarioSpec {
        id: "attr_test".into(),
        name: None,
        description: None,
        operations: vec![op],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let json = serde_json::to_string_pretty(&scenario).unwrap();
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    match &deserialized.operations[0] {
        OperationSpec::InstrumentPricePctByAttr { attrs, pct } => {
            assert_eq!(attrs.len(), 2);
            assert_eq!(attrs.get("sector").unwrap(), "Energy");
            assert_eq!(*pct, -5.0);
        }
        _ => panic!("Wrong operation type"),
    }
}

#[test]
fn test_time_roll_forward_requires_explicit_apply_shocks() {
    let json = r#"{
        "kind": "time_roll_forward",
        "period": "1M",
        "apply_shocks": true,
        "roll_mode": "weekends_only_modified_following",
        "policy":{"fixings":"project","volatility":"preserve","carry":false,"hazard_rolls":[]}
    }"#;
    for omitted in ["roll_mode", "apply_shocks", "policy"] {
        let mut incomplete: serde_json::Value = serde_json::from_str(json).unwrap();
        incomplete.as_object_mut().unwrap().remove(omitted);
        assert!(
            serde_json::from_value::<OperationSpec>(incomplete).is_err(),
            "{omitted}"
        );
    }
    let deserialized: OperationSpec = serde_json::from_str(json).unwrap();

    match deserialized {
        OperationSpec::TimeRollForward {
            period,
            apply_shocks,
            roll_mode,
            policy,
        } => {
            assert_eq!(
                policy,
                finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![]
                }
            );
            assert_eq!(period, "1M");
            assert!(apply_shocks);
            assert_eq!(roll_mode, TimeRollMode::WeekendsOnlyModifiedFollowing);
        }
        _ => panic!("Wrong operation type"),
    }
}

#[test]
fn test_time_roll_forward_apply_shocks_false() {
    let op = OperationSpec::TimeRollForward {
        period: "1W".into(),
        apply_shocks: false,
        roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
        policy: finstack_quant_scenarios::TimeRollPolicy {
            fixings: finstack_quant_scenarios::RollFixings::Project,
            volatility: finstack_quant_scenarios::RollVolatility::Preserve,
            carry: false,
            hazard_rolls: vec![],
        },
    };

    let json = serde_json::to_string(&op).unwrap();
    let deserialized: OperationSpec = serde_json::from_str(&json).unwrap();

    match deserialized {
        OperationSpec::TimeRollForward {
            period,
            apply_shocks,
            roll_mode,
            policy,
        } => {
            assert_eq!(
                policy,
                finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![]
                }
            );
            assert_eq!(period, "1W");
            assert!(!apply_shocks);
            assert_eq!(roll_mode, TimeRollMode::WeekendsOnlyModifiedFollowing);
        }
        _ => panic!("Wrong operation type"),
    }
}

#[test]
fn test_instrument_type_operations_serde() {
    use finstack_quant_valuations::pricer::InstrumentType;

    let ops = vec![
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond, InstrumentType::Cds],
            pct: -5.0,
        },
        OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::TermLoan],
            bp: 100.0,
        },
    ];

    let scenario = ScenarioSpec {
        id: "inst_types".into(),
        name: None,
        description: None,
        operations: ops,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let json = serde_json::to_string_pretty(&scenario).unwrap();
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized, scenario);
}

#[test]
fn test_tenor_match_mode_must_be_explicit() {
    let json = r#"{
        "kind": "curve_node_bp",
        "curve_kind": "discount",
        "curve_id": "USD_SOFR",
        "nodes": [["5Y", 50.0]]
    }"#;
    let error = serde_json::from_str::<OperationSpec>(json).expect_err("missing match_mode");
    assert!(error.to_string().contains("match_mode"));
    let json = r#"{
        "kind": "curve_node_bp",
        "curve_kind": "discount",
        "curve_id": "USD_SOFR",
        "nodes": [["5Y", 50.0]],
        "match_mode": "interpolate"
    }"#;
    let deserialized: OperationSpec = serde_json::from_str(json).unwrap();

    match deserialized {
        OperationSpec::CurveNodeBp {
            curve_kind,
            curve_id,
            discount_curve_id,
            nodes,
            match_mode,
        } => {
            assert_eq!(curve_kind, CurveKind::Discount);
            assert_eq!(curve_id.as_str(), "USD_SOFR");
            assert_eq!(discount_curve_id, None);
            assert_eq!(nodes, vec![("5Y".into(), 50.0)]);
            assert_eq!(match_mode, TenorMatchMode::Interpolate);
        }
        _ => panic!("Wrong operation type"),
    }
}

#[test]
fn test_optional_fields_serialize() {
    let scenario = ScenarioSpec {
        id: "test".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::BaseCorrBucketPts {
                surface_id: "CDX".into(),
                detachment_bp: None,
                points: 0.05,
            },
            OperationSpec::VolSurfaceBucketPct {
                vol_surface_id: "SPX".into(),
                expiries: None,
                secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                    axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    values: vec![100.0, 110.0],
                }),
                pct: 10.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let json = serde_json::to_string_pretty(&scenario).unwrap();
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized, scenario);
    match &deserialized.operations[0] {
        OperationSpec::BaseCorrBucketPts { detachment_bp, .. } => {
            assert_eq!(*detachment_bp, None);
        }
        _ => panic!("Wrong operation type"),
    }
    match &deserialized.operations[1] {
        OperationSpec::VolSurfaceBucketPct {
            expiries,
            secondary,
            ..
        } => {
            assert_eq!(*expiries, None);
            assert_eq!(
                *secondary,
                Some(finstack_quant_scenarios::VolSurfaceFilter {
                    axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    values: vec![100.0, 110.0],
                })
            );
        }
        _ => panic!("Wrong operation type"),
    }
}

#[test]
fn base_corr_bucket_rejects_removed_maturities_field() {
    let legacy = serde_json::json!({
        "kind": "base_corr_bucket_pts",
        "surface_id": "CDX",
        "detachment_bp": [300, 700],
        "maturities": ["5Y"],
        "points": 0.01,
    });

    assert!(serde_json::from_value::<OperationSpec>(legacy).is_err());
}

#[test]
fn vol_surface_contracts_reject_removed_surface_kind() {
    let legacy_operations = [
        serde_json::json!({
            "kind": "vol_surface_parallel_pct",
            "surface_kind": "equity",
            "vol_surface_id": "SPX",
            "pct": 10.0,
        }),
        serde_json::json!({
            "kind": "vol_surface_bucket_pct",
            "surface_kind": "credit",
            "vol_surface_id": "CDX-VOL",
            "expiries": ["5Y"],
            "secondary": null,
            "pct": 10.0,
        }),
        serde_json::json!({
            "kind": "hierarchy_vol_surface_parallel_pct",
            "surface_kind": "swaption",
            "target": {"path": ["Rates"]},
            "pct": 10.0,
        }),
    ];

    for legacy in legacy_operations {
        let mut canonical = legacy.clone();
        canonical
            .as_object_mut()
            .expect("operation JSON object")
            .remove("surface_kind");
        assert!(serde_json::from_value::<OperationSpec>(canonical).is_ok());
        assert!(serde_json::from_value::<OperationSpec>(legacy).is_err());
    }

    let legacy_target = serde_json::json!({
        "kind": "vol_surface",
        "surface_kind": "equity",
        "vol_surface_id": "SPX",
    });
    let mut canonical_target = legacy_target.clone();
    canonical_target
        .as_object_mut()
        .expect("market target JSON object")
        .remove("surface_kind");
    assert!(serde_json::from_value::<ScenarioMarketTarget>(canonical_target).is_ok());
    assert!(serde_json::from_value::<ScenarioMarketTarget>(legacy_target).is_err());
}

#[test]
fn test_scenario_with_metadata() {
    let scenario = ScenarioSpec {
        id: "full_metadata".into(),
        name: Some("Full Scenario Name".into()),
        description: Some("This is a comprehensive test scenario".into()),
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -10.0,
        }],
        priority: 5,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let json = serde_json::to_string_pretty(&scenario).unwrap();
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.id, "full_metadata");
    assert_eq!(deserialized.name, Some("Full Scenario Name".into()));
    assert_eq!(
        deserialized.description,
        Some("This is a comprehensive test scenario".into())
    );
    assert_eq!(deserialized.priority, 5);
}

#[test]
fn correlation_wire_rejects_targetless_and_withdrawn_operations() {
    for wire in [
        r#"{"kind":"asset_correlation_pts","delta_pts":0.05}"#,
        r#"{"kind":"prepay_default_correlation_pts","delta_pts":0.05}"#,
        r#"{"kind":"prepay_default_correlation_pts","instrument_ids":["DEAL"],"delta_pts":0.05}"#,
    ] {
        assert!(
            serde_json::from_str::<OperationSpec>(wire).is_err(),
            "{wire}"
        );
    }
}
