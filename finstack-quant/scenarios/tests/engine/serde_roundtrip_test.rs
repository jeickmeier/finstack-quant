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
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 5.0,
            },
        ],
        priority: 0,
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
            tenors: Some(vec!["1M".into()]),
            strikes: Some(vec![100.0]),
            pct: 15.0,
        },
        OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: -5.0,
        },
        OperationSpec::StmtForecastAssign {
            node_id: "Cost".into(),
            value: 100_000.0,
        },
        OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "InterestExpense".into(),
                curve_id: "USD_SOFR".into(),
                tenor: "1Y".into(),
                compounding: Compounding::Continuous,
                day_count: None,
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
        OperationSpec::AssetCorrelationPts { delta_pts: 0.02 },
        OperationSpec::StructuredCreditAssumptions {
            prepayment_spec: Some(PrepaymentModelSpec::constant_cpr(0.1).unwrap()),
            default_spec: Some(DefaultModelSpec::constant_cdr(0.05).unwrap()),
            recovery_spec: Some(RecoveryModelSpec::with_lag(0.4, 6).unwrap()),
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
            roll_mode: TimeRollMode::BusinessDays,
        },
    ];
    assert_eq!(operations.len(), 27);

    let scenario = ScenarioSpec {
        id: "all_ops".into(),
        name: None,
        description: None,
        operations,
        priority: 0,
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
fn test_time_roll_forward_default_apply_shocks() {
    let json = r#"{
        "kind": "time_roll_forward",
        "period": "1M"
    }"#;
    let deserialized: OperationSpec = serde_json::from_str(json).unwrap();

    match deserialized {
        OperationSpec::TimeRollForward {
            period,
            apply_shocks,
            roll_mode,
        } => {
            assert_eq!(period, "1M");
            assert!(apply_shocks);
            assert_eq!(roll_mode, TimeRollMode::BusinessDays);
        }
        _ => panic!("Wrong operation type"),
    }
}

#[test]
fn test_time_roll_forward_apply_shocks_false() {
    let op = OperationSpec::TimeRollForward {
        period: "1W".into(),
        apply_shocks: false,
        roll_mode: TimeRollMode::BusinessDays,
    };

    let json = serde_json::to_string(&op).unwrap();
    let deserialized: OperationSpec = serde_json::from_str(&json).unwrap();

    match deserialized {
        OperationSpec::TimeRollForward {
            period,
            apply_shocks,
            roll_mode,
        } => {
            assert_eq!(period, "1W");
            assert!(!apply_shocks);
            assert_eq!(roll_mode, TimeRollMode::BusinessDays);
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
        resolution_mode: Default::default(),
    };

    let json = serde_json::to_string_pretty(&scenario).unwrap();
    let deserialized: ScenarioSpec = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized, scenario);
}

#[test]
fn test_tenor_match_mode_default() {
    let json = r#"{
        "kind": "curve_node_bp",
        "curve_kind": "discount",
        "curve_id": "USD_SOFR",
        "nodes": [["5Y", 50.0]]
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
                tenors: None,
                strikes: Some(vec![100.0, 110.0]),
                pct: 10.0,
            },
        ],
        priority: 0,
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
            tenors, strikes, ..
        } => {
            assert_eq!(*tenors, None);
            assert_eq!(*strikes, Some(vec![100.0, 110.0]));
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
            "tenors": ["5Y"],
            "strikes": null,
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
