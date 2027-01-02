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
fn standalone_operation_wire_validates_before_publication_and_after_loading() {
    let equity = OperationSpec::EquityPricePct {
        ids: vec!["A".into()],
        pct: f64::NAN,
    };
    let nodes = OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        nodes: vec![("1Y".into(), f64::INFINITY)],
        match_mode: TenorMatchMode::Exact,
    };
    for operation in [equity, nodes] {
        let error = operation.to_json().expect_err("nonfinite size");
        assert!(error.to_string().contains("finite"), "{error}");
    }
    for wire in [
        r#"{"kind":"equity_price_pct","ids":[],"pct":1.0}"#,
        r#"{"kind":"equity_price_pct","ids":["A"],"pct":-125.0}"#,
        r#"{"kind":"equity_price_pct","ids":["A"],"pct":0,"pct":1}"#,
        r#"{"kind":"equity_price_pct","ids":["A"],"pct":1,"bp":1}"#,
    ] {
        assert!(OperationSpec::from_json(wire).is_err(), "{wire}");
    }
    let wipeout =
        OperationSpec::from_json(r#"{"kind":"equity_price_pct","ids":["A"],"pct":-100.0}"#)
            .expect("equity prices can reach zero");
    assert_eq!(
        wipeout,
        OperationSpec::EquityPricePct {
            ids: vec!["A".into()],
            pct: -100.0,
        }
    );
}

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
        template_lineage: Vec::new(),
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
                roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::TimeRollForward {
                period: "1W".into(),
                apply_shocks: false,
                roll_mode: TimeRollMode::CalendarDays,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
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
        template_lineage: Vec::new(),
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
        policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        base: Currency::USD,
        quote: Currency::USD,
        pct: 5.0,
    };
    // FX rejects -100% because spot must remain positive. Equity and instrument
    // price shocks accept an exact wipeout but reject negative post-shock prices.
    let pct_floor = OperationSpec::MarketFxPct {
        policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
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
    let asset_corr_large = OperationSpec::AssetCorrelationPts {
        instrument_ids: vec!["CLO-EXAMPLE".into()],
        delta_pts: 25.0,
    };
    let asset_corr_negative = OperationSpec::AssetCorrelationPts {
        instrument_ids: vec!["CLO-EXAMPLE".into()],
        delta_pts: -3.5,
    };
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
    OperationSpec::AssetCorrelationPts {
        instrument_ids: vec!["CLO-EXAMPLE".into()],
        delta_pts: 0.15,
    }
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
fn checked_spec_rejects_repeated_exact_targets_and_conflicting_interpolated_points() {
    let request = |a, b, size, mode| {
        serde_json::json!({
            "id": "duplicate-target",
            "operations": [{
                "kind": "curve_node_bp",
                "curve_kind": "discount",
                "curve_id": "USD-OIS",
                "nodes": [[a, 10.0], [b, size]],
                "match_mode": mode
            }]
        })
        .to_string()
    };
    for (a, b) in [("5Y", "5Y"), ("2M", "2m"), ("time:1", "time:1.0")] {
        for (size, mode) in [(10.0, "exact"), (11.0, "exact"), (11.0, "interpolate")] {
            let err =
                ScenarioSpec::from_json(&request(a, b, size, mode)).expect_err("duplicate target");
            assert!(err.to_string().contains("Duplicate"), "{err}");
        }
        ScenarioSpec::from_json(&request(a, b, 10.0, "interpolate"))
            .expect("equal-size points may coalesce under the amended shock curve");
    }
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
            source: finstack_quant_scenarios::RateSource::Discount {
                curve_id: "USD_SOFR".into(),
            },
            start: time::macros::date!(2025 - 01 - 01),
            end: time::macros::date!(2025 - 01 - 01),
            compounding: Compounding::Continuous,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            context: Default::default(),
        },
    };
    let blank_roll = OperationSpec::TimeRollForward {
        period: " ".into(),
        apply_shocks: true,
        roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
        policy: finstack_quant_scenarios::TimeRollPolicy {
            fixings: finstack_quant_scenarios::RollFixings::Project,
            volatility: finstack_quant_scenarios::RollVolatility::Preserve,
            carry: false,
            hazard_rolls: vec![],
        },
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
            .expect_err("zero rate binding interval should fail")
            .to_string()
            .contains("RateBinding start must precede end")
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
        policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        base: Currency::EUR,
        quote: Currency::USD,
        pct: f64::NAN,
    };
    let fx_floor = OperationSpec::MarketFxPct {
        policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        base: Currency::EUR,
        quote: Currency::USD,
        pct: -100.0,
    };

    // Vol surfaces admit pct == -100% (vol-to-zero stress) and reject pct < -100%,
    // matching instrument price shock floors.
    let vol_floor_admitted = OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        expiries: None,
        secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
            axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            values: vec![100.0],
        }),
        pct: -100.0,
    };
    let vol_below_floor = OperationSpec::VolSurfaceParallelPct {
        vol_surface_id: "SPX".into(),
        pct: -100.1,
    };
    let vol_bucket_below_floor = OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        expiries: None,
        secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
            axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            values: vec![100.0],
        }),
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
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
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
                expiries: Some(vec!["1Y".into()]),
                secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                    axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    values: vec![95.0, 105.0],
                }),
                pct: 10.0,
            },
            OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "InterestRate".into(),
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
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
        ],
        priority: 1,
        template_lineage: Vec::new(),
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
        template_lineage: Vec::new(),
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
        "policy": "cashflow_date",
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
fn rate_binding_requires_resolved_dates_and_rejects_legacy_tenors() {
    for tenor in ["tomorrow-ish", " 1Y", " "] {
        let retired = serde_json::json!({"node_id": "InterestExpense", "curve_id": "USD-SOFR", "tenor": tenor});
        assert!(serde_json::from_value::<RateBindingSpec>(retired).is_err());
    }
    let reversed = RateBindingSpec {
        node_id: "InterestExpense".into(),
        source: finstack_quant_scenarios::RateSource::Discount {
            curve_id: "USD-SOFR".into(),
        },
        start: time::macros::date!(2027 - 01 - 01),
        end: time::macros::date!(2026 - 01 - 01),
        compounding: Compounding::Continuous,
        day_count: finstack_quant_core::dates::DayCount::Act365F,
        context: Default::default(),
    };
    assert!(reversed.validate().is_err());

    let invalid_day_count = r#"{
        "node_id": "InterestExpense",
        "source": {"kind":"discount","curve_id": "USD-SOFR"},
        "start": "2025-01-01", "end":"2026-01-01",
        "compounding": "continuous",
        "day_count": "actual/made-up"
    }"#;
    assert!(serde_json::from_str::<RateBindingSpec>(invalid_day_count).is_err());
}

#[test]
fn rate_binding_compounding_uses_core_wire_form() {
    let base = serde_json::json!({
        "node_id": "rate",
        "source": {"kind":"discount", "curve_id": "USD-OIS"},
        "start": "2025-01-01", "end":"2026-01-01", "day_count":"act_365f",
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
fn time_roll_forward_constructor_matches_explicit_wire_elections() {
    // SCENARIOS-001 requires explicit continuation and adjustment.
    assert!(
        serde_json::from_value::<OperationSpec>(
            serde_json::json!({ "kind": "time_roll_forward", "period": "3M" })
        )
        .is_err()
    );
    let from_wire: OperationSpec =
        serde_json::from_value(serde_json::json!({ "kind": "time_roll_forward", "period": "3M", "apply_shocks":true, "roll_mode":"weekends_only_modified_following", "policy":{"fixings":"project","volatility":"preserve","carry":false,"hazard_rolls":[]} }))
            .expect("explicit time roll");
    assert_eq!(
        OperationSpec::time_roll_forward(
            "3M",
            true,
            TimeRollMode::WeekendsOnlyModifiedFollowing,
            finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![]
            }
        ),
        from_wire
    );
    assert_eq!(
        OperationSpec::time_roll_forward(
            "3M",
            false,
            TimeRollMode::CalendarDays,
            finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![]
            }
        ),
        OperationSpec::TimeRollForward {
            period: "3M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![]
            },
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
        expiries: Some(vec![tenor.into()]),
        secondary: None,
        pct: 10.0,
    };
    let equity = |ids: &[&str]| OperationSpec::EquityPricePct {
        ids: ids.iter().map(ToString::to_string).collect(),
        pct: -20.0,
    };
    let rejected = [
        (node("banana"), "banana"),
        (node("time:NaN"), "time:NaN"),
        (node("time:inf"), "time:inf"),
        (node("time:1e-9999"), "time:1e-9999"),
        (node("2025-02-29"), "2025-02-29"),
        (node("2025-02-28+0Y"), "2025-02-28+0Y"),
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

    // Only an explicit native zero can address an eligible origin pillar.
    node("0Y").validate().expect_err("zero is not a tenor");
    let no_bucket = OperationSpec::VolSurfaceBucketPct {
        vol_surface_id: "SPX".into(),
        expiries: Some(vec![]),
        secondary: None,
        pct: 10.0,
    };
    for operation in [
        node("time:0"),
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
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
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
    let err = finstack_quant_scenarios::compose_scenarios("composed", vec![roll_only, shock])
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
