use super::operations::*;
use super::types::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use finstack_quant_core::math::Compounding;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;

/// One value of every [`OperationSpec`] variant.
fn one_of_each() -> Vec<OperationSpec> {
    let target = HierarchyTarget {
        path: vec!["Rates".into()],
        tag_filter: None,
    };
    let attrs: IndexMap<String, String> = [("sector".to_string(), "energy".to_string())]
        .into_iter()
        .collect();
    let nodes = vec![("5Y".to_string(), 10.0)];
    vec![
        OperationSpec::MarketFxPct {
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 1.0,
        },
        OperationSpec::EquityPricePct {
            ids: vec!["SPX".into()],
            pct: 1.0,
        },
        OperationSpec::InstrumentPricePctByAttr {
            attrs: attrs.clone(),
            pct: 1.0,
        },
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 1.0,
        },
        OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            nodes: nodes.clone(),
            match_mode: TenorMatchMode::Exact,
        },
        OperationSpec::VolIndexParallelPts {
            curve_id: "VIX".into(),
            points: 1.0,
        },
        OperationSpec::VolIndexNodePts {
            curve_id: "VIX".into(),
            nodes: nodes.clone(),
            match_mode: TenorMatchMode::Exact,
        },
        OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX".into(),
            points: 0.01,
        },
        OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX".into(),
            detachment_bp: None,
            points: 0.01,
        },
        OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "SPX".into(),
            pct: 1.0,
        },
        OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX".into(),
            tenors: None,
            strikes: None,
            pct: 1.0,
        },
        OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: 1.0,
        },
        OperationSpec::StmtForecastAssign {
            node_id: "Revenue".into(),
            value: 1.0,
        },
        OperationSpec::RateBinding {
            binding: RateBindingSpec {
                node_id: "Rate".into(),
                curve_id: "USD-OIS".into(),
                tenor: "1Y".into(),
                compounding: Compounding::Periodic(std::num::NonZeroU32::MIN),
                day_count: None,
            },
        },
        OperationSpec::InstrumentSpreadBpByAttr { attrs, bp: 1.0 },
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: 1.0,
        },
        OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 1.0,
        },
        OperationSpec::AssetCorrelationPts { delta_pts: 0.01 },
        OperationSpec::PrepayDefaultCorrelationPts { delta_pts: 0.01 },
        OperationSpec::StructuredCreditAssumptions {
            prepayment_spec: None,
            default_spec: Some(
                finstack_quant_cashflows::builder::DefaultModelSpec::constant_cdr(0.02),
            ),
            recovery_spec: None,
        },
        OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: target.clone(),
            bp: 1.0,
            discount_curve_id: None,
        },
        OperationSpec::HierarchyVolSurfaceParallelPct {
            target: target.clone(),
            pct: 1.0,
        },
        OperationSpec::HierarchyEquityPricePct {
            target: target.clone(),
            pct: 1.0,
        },
        OperationSpec::HierarchyBaseCorrParallelPts {
            target: target.clone(),
            points: 0.01,
        },
        OperationSpec::CommodityCurveParallelPct {
            curve_id: "WTI".into(),
            pct: 1.0,
        },
        OperationSpec::CommodityCurveNodePct {
            curve_id: "WTI".into(),
            nodes,
            match_mode: TenorMatchMode::default(),
        },
        OperationSpec::HierarchyCommodityCurveParallelPct { target, pct: 1.0 },
        OperationSpec::time_roll_forward("1M", None, None),
    ]
}

/// `kind()` is the serde `kind` tag for every variant, so hosts and
/// diagnostics can name an operation without serializing it.
#[test]
fn kind_is_the_serde_tag_for_every_variant() {
    let operations = one_of_each();
    assert_eq!(operations.len(), 28);
    for operation in operations {
        let wire = serde_json::to_value(&operation).expect("operation serializes");
        assert_eq!(Some(operation.kind()), wire["kind"].as_str(), "{wire}");
    }
}

#[test]
fn operations_table_has_one_row_per_operation_and_node() {
    use finstack_quant_core::table::TableColumnData;
    let spec = crate::ScenarioSpec {
        id: "stress".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::MarketFxPct {
                base: finstack_quant_core::currency::Currency::EUR,
                quote: finstack_quant_core::currency::Currency::USD,
                pct: -5.0,
            },
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "ACME-HZD".into(),
                discount_curve_id: Some("USD-OIS".into()),
                nodes: vec![("1Y".into(), 10.0), ("5Y".into(), 40.0)],
                match_mode: TenorMatchMode::Interpolate,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPX-SPOT".into(), "RTY-SPOT".into()],
                pct: -20.0,
            },
            OperationSpec::AssetCorrelationPts { delta_pts: 0.05 },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let table = spec.to_operations_table().expect("table");
    let column = |name: &str| table.column(name).expect(name).data.clone();
    assert_eq!(column("step"), TableColumnData::UInt32(vec![1, 2, 2, 3, 4]));
    assert_eq!(
        column("kind"),
        TableColumnData::String(
            [
                "market_fx_pct",
                "curve_node_bp",
                "curve_node_bp",
                "equity_price_pct",
                "asset_correlation_pts"
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
    assert_eq!(
        column("target"),
        TableColumnData::NullableString(vec![
            Some("EUR/USD".into()),
            Some("ACME-HZD".into()),
            Some("ACME-HZD".into()),
            Some("SPX-SPOT, RTY-SPOT".into()),
            None
        ])
    );
    assert_eq!(
        column("discount_curve_id"),
        TableColumnData::NullableString(vec![
            None,
            Some("USD-OIS".into()),
            Some("USD-OIS".into()),
            None,
            None
        ])
    );
    assert_eq!(
        column("tenor"),
        TableColumnData::NullableString(vec![
            None,
            Some("1Y".into()),
            Some("5Y".into()),
            None,
            None
        ])
    );
    assert_eq!(
        column("value"),
        TableColumnData::NullableFloat64(vec![
            Some(-5.0),
            Some(10.0),
            Some(40.0),
            Some(-20.0),
            Some(0.05)
        ])
    );
    assert_eq!(
        column("unit"),
        TableColumnData::NullableString(
            ["percent", "bp", "bp", "percent", "absolute"]
                .map(|unit| Some(unit.to_owned()))
                .to_vec()
        )
    );
}

#[test]
fn operations_table_reads_every_operation_variant() {
    use finstack_quant_core::table::TableColumnData;
    let operations = one_of_each();
    let count = operations.len();
    let spec = crate::ScenarioSpec {
        id: "all".into(),
        name: None,
        description: None,
        operations,
        priority: 0,
        resolution_mode: Default::default(),
    };
    let table = spec.to_operations_table().expect("table");
    let column = |name: &str| table.column(name).expect(name).data.clone();
    let TableColumnData::UInt32(steps) = column("step") else {
        panic!("step is u32");
    };
    let TableColumnData::String(kinds) = column("kind") else {
        panic!("kind is text");
    };
    let TableColumnData::NullableString(targets) = column("target") else {
        panic!("target is nullable text");
    };
    let TableColumnData::NullableFloat64(values) = column("value") else {
        panic!("value is nullable f64");
    };
    let TableColumnData::NullableString(units) = column("unit") else {
        panic!("unit is nullable text");
    };
    // Every operation contributes at least one row, in order.
    assert_eq!(steps.first(), Some(&1));
    assert_eq!(steps.last().copied(), u32::try_from(count).ok());
    for row in 0..steps.len() {
        let kind = kinds[row].as_str();
        let targetless = matches!(
            kind,
            "asset_correlation_pts"
                | "prepay_default_correlation_pts"
                | "structured_credit_assumptions"
        );
        assert_eq!(targets[row].is_none(), targetless, "target of {kind}");
        let sizeless = matches!(
            kind,
            "rate_binding" | "time_roll_forward" | "structured_credit_assumptions"
        );
        assert_eq!(values[row].is_none(), sizeless, "value of {kind}");
        assert_eq!(units[row].is_none(), sizeless, "unit of {kind}");
        if let Some(unit) = &units[row] {
            assert!(
                ["bp", "percent", "absolute"].contains(&unit.as_str()),
                "{kind}: {unit}"
            );
        }
    }
}
