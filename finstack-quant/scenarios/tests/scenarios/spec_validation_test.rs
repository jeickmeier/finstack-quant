//! Spec validation test tests for scenarios.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use finstack_quant_core::market_data::hierarchy::ResolutionMode;
use finstack_quant_core::math::Compounding;
use finstack_quant_scenarios::{
    CurveKind, OperationSpec, RateBindingSpec, ScenarioSpec, TenorMatchMode, TimeRollMode,
};
use finstack_quant_valuations::pricer::InstrumentType;

#[test]
fn base_correlation_bucket_coordinates_are_unique_and_bounded_even_for_zero_shocks() {
    let operation = |bp| OperationSpec::BaseCorrBucketPts {
        surface_id: "CDX".into(),
        detachment_bp: Some(bp),
        points: 0.0,
    };
    for valid in [vec![], vec![0, 50, 700, 10_000]] {
        operation(valid).validate().expect("valid coordinates");
    }
    for invalid in [vec![-1], vec![10_001], vec![700, 700]] {
        assert!(operation(invalid).validate().is_err());
    }
}

#[test]
fn scenario_validate_rejects_empty_id() {
    let scenario = ScenarioSpec {
        id: "   ".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        resolution_mode: ResolutionMode::default(),
    };

    let error = scenario
        .validate()
        .expect_err("blank scenario IDs should fail validation");
    let message = error.to_string();

    assert!(message.contains("Scenario ID cannot be empty"));
}

#[test]
fn scenario_validate_rejects_multiple_time_rolls() {
    let scenario = ScenarioSpec {
        id: "two_rolls".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1D".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::BusinessDays,
            },
            OperationSpec::TimeRollForward {
                period: "1W".into(),
                apply_shocks: false,
                roll_mode: TimeRollMode::CalendarDays,
            },
        ],
        priority: 0,
        resolution_mode: ResolutionMode::default(),
    };

    let error = scenario
        .validate()
        .expect_err("multiple time rolls should fail validation");
    let message = error.to_string();

    assert!(message.contains("at most one is allowed"));
    assert!(message.contains("2"));
}

#[test]
fn scenario_validate_prefixes_invalid_operation_index() {
    let scenario = ScenarioSpec {
        id: "bad_op".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -5.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "   ".into(),
                discount_curve_id: None,
                bp: 10.0,
            },
        ],
        priority: 0,
        resolution_mode: ResolutionMode::default(),
    };

    let error = scenario
        .validate()
        .expect_err("invalid operation should bubble up with its index");
    let message = error.to_string();

    assert!(message.contains("Operation 1"));
    assert!(message.contains("curve_id"));
}

#[test]
fn operation_validate_rejects_invalid_inputs() {
    let same_currency = OperationSpec::MarketFxPct {
        base: Currency::USD,
        quote: Currency::USD,
        pct: 5.0,
    };
    // FX rejects -100% because spot must remain positive. Equity and instrument
    // price shocks accept an exact wipeout but reject negative post-shock prices.
    let pct_floor = OperationSpec::MarketFxPct {
        base: Currency::EUR,
        quote: Currency::USD,
        pct: -100.0,
    };
    let invalid_price_shocks = [
        OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -100.01,
        },
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::EquityOption],
            pct: -125.0,
        },
        OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget {
                path: vec!["equities".into()],
                tag_filter: None,
            },
            pct: -150.0,
        },
    ];
    let empty_hierarchy = OperationSpec::HierarchyCurveParallelBp {
        curve_kind: CurveKind::Discount,
        target: HierarchyTarget {
            path: vec![],
            tag_filter: None,
        },
        bp: 25.0,
        discount_curve_id: None,
    };

    assert!(
        same_currency
            .validate()
            .expect_err("same-currency FX pair should fail")
            .to_string()
            .contains("Base and quote currencies must be different")
    );
    assert!(
        pct_floor
            .validate()
            .expect_err("percent floor should fail")
            .to_string()
            .contains("greater than -100%")
    );
    for shock in invalid_price_shocks {
        assert!(
            shock
                .validate()
                .expect_err("negative post-shock prices should fail")
                .to_string()
                .contains("must be at least -100%")
        );
    }
    assert!(
        empty_hierarchy
            .validate()
            .expect_err("empty hierarchy target should fail")
            .to_string()
            .contains("Hierarchy target path cannot be empty")
    );
}

/// W7 regression: correlation point deltas must lie in [-2, 2]. Anything
/// outside cannot produce a valid correlation (|Δρ| ≤ 2 since ρ ∈ [-1, 1])
/// and is almost certainly a unit mistake (e.g. 25 meaning "0.25").
#[test]
fn operation_validate_rejects_out_of_range_correlation_deltas() {
    let asset_corr_large = OperationSpec::AssetCorrelationPts { delta_pts: 25.0 };
    let asset_corr_negative = OperationSpec::AssetCorrelationPts { delta_pts: -3.5 };
    let base_corr_parallel = OperationSpec::BaseCorrParallelPts {
        surface_id: "CDX.IG".into(),
        points: 5.0,
    };

    for op in [asset_corr_large, asset_corr_negative, base_corr_parallel] {
        let err = op
            .validate()
            .expect_err("out-of-range correlation delta must be rejected");
        assert!(
            err.to_string().contains("[-2, 2] points"),
            "missing bound message: {err}"
        );
    }

    // In-range values still pass.
    OperationSpec::AssetCorrelationPts { delta_pts: 0.15 }
        .validate()
        .expect("0.15 is a sane correlation delta");
    OperationSpec::BaseCorrParallelPts {
        surface_id: "CDX.IG".into(),
        points: -0.05,
    }
    .validate()
    .expect("-0.05 is a sane base-correlation point shock");
}

#[test]
fn operation_validate_rejects_curve_node_and_binding_shape_errors() {
    let empty_nodes = OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD_SOFR".into(),
        discount_curve_id: None,
        nodes: vec![],
        match_mode: TenorMatchMode::Interpolate,
    };
    let empty_tenor = OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD_SOFR".into(),
        discount_curve_id: None,
        nodes: vec![("   ".into(), 5.0)],
        match_mode: TenorMatchMode::Interpolate,
    };
    let bad_binding = OperationSpec::RateBinding {
        binding: RateBindingSpec {
            node_id: "InterestRate".into(),
            curve_id: "USD_SOFR".into(),
            tenor: " ".into(),
            compounding: Compounding::Continuous,
            day_count: None,
        },
    };
    let blank_roll = OperationSpec::TimeRollForward {
        period: " ".into(),
        apply_shocks: true,
        roll_mode: TimeRollMode::BusinessDays,
    };

    assert!(
        empty_nodes
            .validate()
            .expect_err("empty curve nodes should fail")
            .to_string()
            .contains("Curve nodes cannot be empty")
    );
    assert!(
        empty_tenor
            .validate()
            .expect_err("blank curve node tenor should fail")
            .to_string()
            .contains("Curve node tenor cannot be empty")
    );
    assert!(
        bad_binding
            .validate()
            .expect_err("blank rate binding tenor should fail")
            .to_string()
            .contains("RateBinding tenor: must not be blank")
    );
    assert!(
        blank_roll
            .validate()
            .expect_err("blank time roll period should fail")
            .to_string()
            .contains("Time roll period cannot be empty")
    );
}

#[test]
fn operation_validate_rejects_non_finite_and_fx_floor_violation() {
    let non_finite_fx = OperationSpec::MarketFxPct {
        base: Currency::EUR,
        quote: Currency::USD,
        pct: f64::NAN,
    };
    let fx_floor = OperationSpec::MarketFxPct {
        base: Currency::EUR,
        quote: Currency::USD,
        pct: -100.0,
    };

    // Vol surfaces admit pct == -100% (vol-to-zero stress) and reject pct < -100%,
    // matching instrument price shock floors.
    let vol_floor_admitted = OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        tenors: None,
        strikes: Some(vec![100.0]),
        pct: -100.0,
    };
    let vol_below_floor = OperationSpec::VolSurfaceParallelPct {
        vol_surface_id: "SPX".into(),
        pct: -100.1,
    };
    let vol_bucket_below_floor = OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        tenors: None,
        strikes: Some(vec![100.0]),
        pct: -100.1,
    };
    let hier_vol_below_floor = OperationSpec::HierarchyVolSurfaceParallelPct {
        target: HierarchyTarget {
            path: vec!["Vol".into()],
            tag_filter: None,
        },
        pct: -100.1,
    };
    let type_floor_rejected = OperationSpec::InstrumentPricePctByType {
        instrument_types: vec![InstrumentType::Bond],
        pct: -125.0,
    };

    assert!(
        non_finite_fx
            .validate()
            .expect_err("NaN percentages should fail")
            .to_string()
            .contains("must be finite")
    );
    assert!(
        fx_floor
            .validate()
            .expect_err("FX percent floor should fail")
            .to_string()
            .contains("greater than -100%")
    );
    vol_floor_admitted
        .validate()
        .expect("vol surface -100% bucket shock should validate");
    for rejected in [
        vol_below_floor,
        vol_bucket_below_floor,
        hier_vol_below_floor,
    ] {
        assert!(
            rejected
                .validate()
                .expect_err("vol shocks below -100% should fail")
                .to_string()
                .contains("must be at least -100%")
        );
    }
    assert!(
        type_floor_rejected
            .validate()
            .expect_err("instrument price shocks below -100% should fail")
            .to_string()
            .contains("must be at least -100%")
    );
}

#[test]
fn scenario_validate_accepts_mixed_valid_operations() {
    let scenario = ScenarioSpec {
        id: "broad_valid_spec".into(),
        name: Some("Broad valid spec".into()),
        description: None,
        operations: vec![
            OperationSpec::MarketFxPct {
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 5.0,
            },
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                nodes: vec![("2Y".into(), 10.0), ("10Y".into(), -5.0)],
                match_mode: TenorMatchMode::Interpolate,
            },
            OperationSpec::BaseCorrBucketPts {
                surface_id: "CDX_IG".into(),
                detachment_bp: Some(vec![300, 700]),
                points: 0.02,
            },
            OperationSpec::VolSurfaceBucketPct {
                vol_surface_id: "SPX".into(),
                tenors: Some(vec!["1Y".into()]),
                strikes: Some(vec![95.0, 105.0]),
                pct: 10.0,
            },
            OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "InterestRate".into(),
                    curve_id: "USD_SOFR".into(),
                    tenor: "1Y".to_string(),
                    compounding: Compounding::Continuous,
                    day_count: None,
                },
            },
            OperationSpec::InstrumentSpreadBpByType {
                instrument_types: vec![InstrumentType::Bond, InstrumentType::TermLoan],
                bp: 25.0,
            },
            OperationSpec::HierarchyVolSurfaceParallelPct {
                target: HierarchyTarget {
                    path: vec!["Vol".into(), "Equity".into()],
                    tag_filter: None,
                },
                pct: 7.5,
            },
            OperationSpec::HierarchyBaseCorrParallelPts {
                target: HierarchyTarget {
                    path: vec!["Credit".into(), "Index".into()],
                    tag_filter: None,
                },
                points: 0.01,
            },
            OperationSpec::TimeRollForward {
                period: "1W".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::CalendarDays,
            },
        ],
        priority: 1,
        resolution_mode: ResolutionMode::default(),
    };

    scenario
        .validate()
        .expect("mixed valid scenario should pass validation");
}

/// `ScenarioEngine::apply` must enforce `ScenarioSpec::validate` on every
/// entry path so FFI callers that bypass validate() still get safety.
#[test]
fn engine_apply_rejects_invalid_spec() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_scenarios::{ExecutionContext, ScenarioEngine};
    use time::macros::date;

    let spec = ScenarioSpec {
        id: "".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        resolution_mode: ResolutionMode::default(),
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
    let err = engine
        .apply(&spec, &mut ctx)
        .expect_err("empty-id spec should be rejected by engine.apply");
    assert!(err.to_string().contains("Scenario ID cannot be empty"));
}

#[test]
fn operation_spec_rejects_unknown_variant_fields() {
    let value = serde_json::json!({
        "kind": "market_fx_pct",
        "base": "USD",
        "quote": "EUR",
        "pct": 5.0,
        "__nonexistent__": true
    });

    let error =
        serde_json::from_value::<OperationSpec>(value).expect_err("unknown operation fields fail");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn rate_binding_validate_eagerly_parses_tenor() {
    let invalid_tenor = RateBindingSpec {
        node_id: "InterestExpense".into(),
        curve_id: "USD-SOFR".into(),
        tenor: "tomorrow-ish".into(),
        compounding: Compounding::Continuous,
        day_count: None,
    };
    assert!(invalid_tenor.validate().is_err());

    let invalid_day_count = r#"{
        "node_id": "InterestExpense",
        "curve_id": "USD-SOFR",
        "tenor": "1Y",
        "compounding": "continuous",
        "day_count": "actual/made-up"
    }"#;
    assert!(serde_json::from_str::<RateBindingSpec>(invalid_day_count).is_err());
}

#[test]
fn rate_binding_compounding_uses_core_wire_form() {
    let base = serde_json::json!({
        "node_id": "rate",
        "curve_id": "USD-OIS",
        "tenor": "1Y",
    });
    let mut retired = base.clone();
    // schema-rejection-test: the scenarios-only `semi_annual` label is core `{"periodic": 2}`.
    retired["compounding"] = serde_json::json!("semi_annual");
    assert!(serde_json::from_value::<RateBindingSpec>(retired).is_err());
    let mut canonical = base;
    canonical["compounding"] = serde_json::json!({ "periodic": 2 });
    let spec: RateBindingSpec = serde_json::from_value(canonical).expect("core periodic basis");
    assert_eq!(spec.compounding, Compounding::SEMI_ANNUAL);
}

#[test]
fn time_roll_forward_constructor_matches_the_serde_defaults() {
    let from_wire: OperationSpec =
        serde_json::from_value(serde_json::json!({ "kind": "time_roll_forward", "period": "3M" }))
            .expect("minimal time roll");
    assert_eq!(
        OperationSpec::time_roll_forward("3M", None, None),
        from_wire
    );
    assert_eq!(
        OperationSpec::time_roll_forward("3M", Some(false), Some(TimeRollMode::CalendarDays)),
        OperationSpec::TimeRollForward {
            period: "3M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }
    );
}

#[test]
fn operation_validate_rejects_discount_curve_for_non_par_cds_bumps() {
    let target = HierarchyTarget {
        path: vec!["Rates".into(), "USD".into()],
        tag_filter: None,
    };
    for kind in [
        CurveKind::Discount,
        CurveKind::Forward,
        CurveKind::Inflation,
    ] {
        let operations = [
            OperationSpec::CurveParallelBp {
                curve_kind: kind,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: Some("USD_OIS".into()),
                bp: 10.0,
            },
            OperationSpec::CurveNodeBp {
                curve_kind: kind,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: Some("USD_OIS".into()),
                nodes: vec![("2Y".into(), 10.0)],
                match_mode: TenorMatchMode::Interpolate,
            },
            OperationSpec::HierarchyCurveParallelBp {
                curve_kind: kind,
                target: target.clone(),
                bp: 10.0,
                discount_curve_id: Some("USD_OIS".into()),
            },
        ];
        for operation in operations {
            let error = operation
                .validate()
                .expect_err("a discount curve on a non-par-CDS bump is inert");
            assert!(
                error
                    .to_string()
                    .contains("discount_curve_id applies only to par_cds"),
                "{kind:?}: {error}"
            );
        }
    }
    OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::ParCDS,
        curve_id: "ACME-HZD".into(),
        discount_curve_id: Some("USD_OIS".into()),
        bp: 10.0,
    }
    .validate()
    .expect("par-CDS bumps re-bootstrap against the named discount curve");
}

#[test]
fn operation_validate_requires_discount_curve_for_par_cds_bumps() {
    let target = HierarchyTarget {
        path: vec!["Credit".into(), "USD".into()],
        tag_filter: None,
    };
    let operations = [
        OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "ACME-HZD".into(),
            discount_curve_id: None,
            bp: 10.0,
        },
        OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "ACME-HZD".into(),
            discount_curve_id: None,
            nodes: vec![("5Y".into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        },
        OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            target,
            bp: 10.0,
            discount_curve_id: None,
        },
    ];
    for operation in operations {
        let error = operation
            .validate()
            .expect_err("a par-CDS bump names its discount curve");
        assert!(
            error
                .to_string()
                .contains("par_cds curve bumps require discount_curve_id"),
            "{error}"
        );
    }
}

/// Selectors that can match nothing, match twice or never parse are rejected
/// before the scenario runs.
#[test]
fn operation_validate_rejects_malformed_target_lists() {
    let node = |tenor: &str| OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        nodes: vec![(tenor.into(), 5.0)],
        match_mode: TenorMatchMode::Interpolate,
    };
    let vol_bucket = |tenor: &str| OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        tenors: Some(vec![tenor.into()]),
        strikes: None,
        pct: 10.0,
    };
    let equity = |ids: &[&str]| OperationSpec::EquityPricePct {
        ids: ids.iter().map(ToString::to_string).collect(),
        pct: -20.0,
    };
    let rejected = [
        (node("banana"), "banana"),
        (vol_bucket("banana"), "banana"),
        (equity(&["SPX", "NDX", "SPX"]), "duplicate equity id 'SPX'"),
        (
            OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![],
                pct: -5.0,
            },
            "instrument_types cannot be empty",
        ),
        (
            OperationSpec::InstrumentSpreadBpByType {
                instrument_types: vec![],
                bp: 25.0,
            },
            "instrument_types cannot be empty",
        ),
    ];
    for (operation, expected) in rejected {
        let error = operation
            .validate()
            .expect_err("malformed target list")
            .to_string();
        assert!(error.contains(expected), "{error}");
    }

    // `0Y` addresses the curve origin; an empty bucket list shocks no bucket.
    let no_bucket = OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        tenors: Some(vec![]),
        strikes: None,
        pct: 10.0,
    };
    for operation in [
        node("0Y"),
        node("18m"),
        vol_bucket("6M"),
        no_bucket,
        equity(&["SPX", "NDX"]),
    ] {
        operation.validate().expect("valid target list");
    }
}

#[test]
fn compose_rejects_roll_only_combined_with_other_operations() {
    let roll_only = ScenarioSpec {
        id: "roll_only".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        ..Default::default()
    };
    let shock = ScenarioSpec {
        id: "shock".into(),
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["SPY".into()],
            pct: -5.0,
        }],
        ..Default::default()
    };
    let err = finstack_quant_scenarios::compose_scenarios(vec![roll_only, shock])
        .expect_err("combining roll-only with shock must fail");
    assert!(err.to_string().contains("sole operation"), "{err}");
}

#[test]
fn duplicate_instrument_types_are_rejected() {
    for op in [
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond, InstrumentType::Bond],
            pct: -5.0,
        },
        OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond, InstrumentType::Bond],
            bp: 25.0,
        },
    ] {
        let err = op
            .validate()
            .expect_err("duplicate instrument_types must fail")
            .to_string();
        assert!(err.contains("duplicate instrument_type"), "{err}");
    }
}

#[test]
fn duplicate_json_keys_are_rejected_by_scenario_spec_loaders() {
    let json = r#"{"id":"a","id":"b","operations":[]}"#;
    let err = ScenarioSpec::from_json(json)
        .expect_err("duplicate JSON keys must be rejected by from_json")
        .to_string();
    assert!(err.contains("duplicate"), "{err}");

    let report_err = finstack_quant_scenarios::validate_scenario_spec_json(json)
        .expect_err("duplicate JSON keys must be rejected by validate_scenario_spec_json")
        .to_string();
    assert!(report_err.contains("duplicate"), "{report_err}");
}
