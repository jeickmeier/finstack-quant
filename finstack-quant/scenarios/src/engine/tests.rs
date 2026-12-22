use super::*;
use crate::compose_scenarios;
use crate::spec::ScenarioSpec;
use crate::spec::{OperationSpec, TimeRollMode};
use crate::warning::Warning;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::{
    HierarchyTarget, MarketDataHierarchy, ResolutionMode,
};
use finstack_quant_statements::types::FinancialModelSpec;
use time::macros::date;

#[test]
fn compose_rejects_two_time_rolls() {
    let s1 = ScenarioSpec {
        id: "roll_6m".into(),
        name: Some("Roll 6M".into()),
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "6M".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::default(),
        }],
        priority: 1,
        resolution_mode: ResolutionMode::Cumulative,
    };
    let s2 = ScenarioSpec {
        id: "roll_1y".into(),
        name: Some("Roll 1Y".into()),
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1Y".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::default(),
        }],
        priority: 2,
        resolution_mode: ResolutionMode::Cumulative,
    };

    let err = compose_scenarios(vec![s1, s2])
        .expect_err("duplicate TimeRollForward must error at compose time");
    let msg = format!("{err}");
    assert!(msg.contains("TimeRollForward"));
}

#[test]
fn compose_preserves_source_ids_and_names() {
    let scenarios = vec![
        ScenarioSpec {
            id: "rates_up".into(),
            name: Some("Rates Up".into()),
            description: None,
            operations: vec![OperationSpec::StmtForecastPercent {
                node_id: "Revenue".into(),
                pct: 1.0,
            }],
            priority: 2,
            resolution_mode: ResolutionMode::Cumulative,
        },
        ScenarioSpec {
            id: "credit_down".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::StmtForecastPercent {
                node_id: "Expenses".into(),
                pct: -1.0,
            }],
            priority: 1,
            resolution_mode: ResolutionMode::Cumulative,
        },
    ];

    let strict = compose_scenarios(scenarios).expect("valid compose");

    assert_eq!(strict.id.as_str(), "credit_down+rates_up");
    assert_eq!(strict.name.as_deref(), Some("credit_down + Rates Up"));
    assert_eq!(strict.operations.len(), 2);
    assert_eq!(strict.resolution_mode, ResolutionMode::Cumulative);
}

#[test]
fn apply_rejects_hierarchy_op_without_hierarchy() {
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let scenario = ScenarioSpec {
        id: "h_no_attach".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget {
                path: vec!["equities".into(), "us".into()],
                tag_filter: None,
            },
            pct: -10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("hierarchy op without hierarchy must error");
    assert!(err.to_string().contains("hierarchy"));
}

#[test]
fn apply_errors_when_hierarchy_target_matches_no_targets() {
    // Empty hierarchy attached, so the target path does not resolve.
    let hierarchy = MarketDataHierarchy::default();
    let mut market = MarketContext::new();
    market.set_hierarchy(hierarchy);
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let scenario = ScenarioSpec {
        id: "h_empty".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::HierarchyEquityPricePct {
            target: HierarchyTarget {
                path: vec!["equities".into(), "us".into()],
                tag_filter: None,
            },
            pct: -10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("unmatched hierarchy target must fail");
    assert!(err.to_string().contains("equities/us"), "{err}");
}

#[test]
fn market_only_context_applies_without_statement_model() {
    let mut market = MarketContext::new();
    let scenario = ScenarioSpec {
        id: "market_only_roll".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1D".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };

    let report = engine
        .apply(&scenario, &mut ctx)
        .expect("market-only scenario should not require a statement model");

    assert_eq!(report.operations_applied, 1);
    assert!(report.changes.as_of_changed);
    assert!(report.changes.all_dirty);
    assert_eq!(ctx.as_of, date!(2025 - 01 - 02));
}

#[test]
fn application_report_requires_change_manifest() {
    let incomplete_json = r#"{
        "operations_applied": 0,
        "user_operations": 0,
        "expanded_operations": 0,
        "warnings": [],
        "meta": null
    }"#;
    let error = serde_json::from_str::<ApplicationReport>(incomplete_json)
        .expect_err("changes is required by the canonical report contract");
    assert!(error.to_string().contains("changes"));

    let report = ApplicationReport {
        operations_applied: 0,
        user_operations: 0,
        expanded_operations: 0,
        changes: ScenarioChangeManifest::default(),
        applied_shocks: Vec::new(),
        warnings: vec![],
        meta: None,
        time_roll: None,
    };
    let encoded = serde_json::to_value(&report).expect("report should serialize");
    assert_eq!(encoded["changes"]["market_targets"], serde_json::json!([]));
    assert_eq!(encoded["changes"]["all_dirty"], serde_json::json!(false));
    // An empty shock list is omitted, and a report written before the field
    // existed still deserializes.
    assert!(encoded.get("applied_shocks").is_none());
    let reparsed: ApplicationReport =
        serde_json::from_value(encoded).expect("report without applied_shocks parses");
    assert!(reparsed.applied_shocks.is_empty());
}

/// Every market shock is reported with its size and unit, in application
/// order, and reconciles with the change manifest.
#[test]
fn application_report_records_the_size_of_each_market_shock() {
    use crate::spec::{CurveKind, TenorMatchMode};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};

    let as_of = date!(2025 - 01 - 01);
    let knots = [(0.0, 1.0), (1.0, 0.97), (5.0, 0.85), (10.0, 0.70)];
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let provider = std::sync::Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("quote should set");
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None))
        .insert_price("AAPL", MarketScalar::unitless(200.0).expect("valid scalar"));

    let scenario = ScenarioSpec {
        id: "sized".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 25.0,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["AAPL".into()],
                pct: -10.0,
            },
            OperationSpec::MarketFxPct {
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 5.0,
            },
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                nodes: vec![("3Y".into(), 10.0)],
                match_mode: TenorMatchMode::Interpolate,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let report = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect("scenario should apply");

    let curve_target = ScenarioMarketTarget::Curve {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
    };
    let market = |target: &ScenarioMarketTarget| AppliedShockTarget::Market {
        target: target.clone(),
    };
    let shocks = &report.applied_shocks;
    assert_eq!(shocks.len(), report.operations_applied);

    assert_eq!(
        shocks[0],
        AppliedShock {
            applies_to: market(&curve_target),
            shock: ShockMagnitude::Uniform {
                value: 25.0,
                unit: ShockUnit::Bp
            },
            level_change: None,
        }
    );

    let equity = &shocks[1];
    assert_eq!(
        equity.applies_to,
        market(&ScenarioMarketTarget::EquityPrice {
            spot_id: "AAPL".into()
        })
    );
    assert_eq!(
        equity.shock,
        ShockMagnitude::Uniform {
            value: -10.0,
            unit: ShockUnit::Percent
        }
    );
    let level = equity.level_change.expect("scalar levels are recorded");
    assert_eq!(level.before, 200.0);
    assert!((level.after - 180.0).abs() < 1e-12);
    let stored = ctx
        .market
        .get_price("AAPL")
        .expect("price")
        .get_unitless()
        .expect("AAPL stays unitless");
    assert_eq!(level.after, stored);

    assert_eq!(
        shocks[2],
        AppliedShock {
            applies_to: market(&ScenarioMarketTarget::Fx {
                base: Currency::EUR,
                quote: Currency::USD
            }),
            shock: ShockMagnitude::Uniform {
                value: 5.0,
                unit: ShockUnit::Percent
            },
            level_change: None,
        }
    );

    // The node shock is delivered as key-rate bumps on the curve's own
    // knots: one entry per bump, each naming its knot. A single 3Y node is a
    // flat shock curve, so every knot (0, 1, 5 and 10Y) carries its 10bp.
    let key_rates = &shocks[3..];
    assert_eq!(key_rates.len(), 4);
    for (shock, target_time) in key_rates.iter().zip([0.0, 1.0, 5.0, 10.0]) {
        assert_eq!(shock.applies_to, market(&curve_target));
        let ShockMagnitude::KeyRate {
            time_years,
            value,
            unit,
        } = shock.shock
        else {
            panic!("node shock on a discount curve is a key-rate bump: {shock:?}");
        };
        assert_eq!(unit, ShockUnit::Bp);
        assert_eq!(time_years, target_time);
        assert_eq!(value, 10.0);
    }

    // Every manifest target has at least one sized entry, and vice versa.
    for target in &report.changes.market_targets {
        assert!(shocks.iter().any(|s| s.applies_to == market(target)));
    }
    for shock in shocks {
        let AppliedShockTarget::Market { target } = &shock.applies_to else {
            panic!("no instrument shock was requested");
        };
        assert!(report.changes.market_targets.contains(target));
    }

    let json = serde_json::to_value(&report).expect("report serializes");
    assert_eq!(
        json["applied_shocks"][0],
        serde_json::json!({
            "applies_to": {
                "scope": "market",
                "target": {"kind": "curve", "curve_kind": "discount", "curve_id": "USD-OIS"}
            },
            "shock": {"kind": "uniform", "value": 25.0, "unit": "bp"}
        })
    );
    let reparsed: ApplicationReport = serde_json::from_value(json).expect("report round-trips");
    assert_eq!(&reparsed.applied_shocks, shocks);
}

#[test]
fn statement_operation_without_model_errors_clearly() {
    let mut market = MarketContext::new();
    let scenario = ScenarioSpec {
        id: "missing_model".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: -10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("statement operation should require a statement model");

    assert!(matches!(
        err,
        crate::error::Error::MissingStatementModel { .. }
    ));
}

fn single_op_spec(id: &str, operation: OperationSpec) -> ScenarioSpec {
    ScenarioSpec {
        id: id.into(),
        name: None,
        description: None,
        operations: vec![operation],
        priority: 0,
        resolution_mode: Default::default(),
    }
}

#[test]
fn apply_rejects_instrument_scoped_operations_without_inventory() {
    let operations = [
        OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
            pct: -5.0,
        },
        OperationSpec::AssetCorrelationPts { delta_pts: 0.02 },
    ];
    for operation in operations {
        let mut market = MarketContext::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let error = ScenarioEngine::default()
            .apply(&single_op_spec("needs_inventory", operation), &mut ctx)
            .expect_err("instrument-scoped operation without an inventory must fail");
        assert!(
            matches!(&error, crate::error::Error::Validation(message)
                if message.contains("no instruments were supplied")),
            "unexpected error: {error}"
        );
    }
}

#[test]
fn apply_reports_spec_errors_before_the_missing_inventory() {
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let spec = single_op_spec("", OperationSpec::AssetCorrelationPts { delta_pts: 0.02 });
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect_err("blank id must fail");
    assert!(
        error.to_string().contains("Scenario ID cannot be empty"),
        "{error}"
    );
}

#[test]
fn apply_accepts_instrument_scoped_operations_with_an_empty_inventory() {
    let mut market = MarketContext::new();
    let mut inventory = Vec::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let report = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "empty",
                OperationSpec::AssetCorrelationPts { delta_pts: 0.02 },
            ),
            &mut ctx,
        )
        .expect("an empty inventory is an inventory");
    assert_eq!(report.operations_applied, 0);
}

#[test]
fn compose_rejects_invalid_inputs_naming_the_scenario() {
    let blank = single_op_spec(
        "",
        OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: 1.0,
        },
    );
    let valid = single_op_spec(
        "a",
        OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: 1.0,
        },
    );
    let error = compose_scenarios(vec![valid.clone(), blank])
        .expect_err("a blank-id input must be rejected")
        .to_string();
    assert!(
        error.contains("Cannot compose scenario ''")
            && error.contains("Scenario ID cannot be empty"),
        "{error}"
    );

    let nan = single_op_spec(
        "nan",
        OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: f64::NAN,
        },
    );
    let error = compose_scenarios(vec![valid, nan])
        .expect_err("a non-finite operation must be rejected")
        .to_string();
    assert!(error.contains("Cannot compose scenario 'nan'"), "{error}");
}

#[test]
fn correlation_shocks_update_inventory_and_report_clamping() {
    use finstack_quant_models::credit::pool::CorrelationStructure;
    use finstack_quant_valuations::instruments::{
        Instrument, fixed_income::structured_credit::StructuredCredit,
    };
    for (delta_pts, expected_asset, clamped) in [(0.05, 0.25, false), (0.90, 0.99, true)] {
        let operation = OperationSpec::AssetCorrelationPts { delta_pts };
        let mut instrument = StructuredCredit::example().expect("example");
        instrument.credit_model.correlation_structure =
            Some(CorrelationStructure::flat(0.20, -0.30).expect("valid correlations"));
        let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(instrument)];
        let mut market = MarketContext::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: Some(&mut inventory),
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let report = ScenarioEngine::default()
            .apply(&single_op_spec("correlation", operation), &mut ctx)
            .expect("apply");
        assert_eq!(report.operations_applied, 1);
        assert_eq!(report.changes.changed_instrument_indices, vec![0]);
        assert_eq!(
            report.applied_shocks,
            vec![AppliedShock {
                applies_to: AppliedShockTarget::Instruments { indices: vec![0] },
                shock: ShockMagnitude::Uniform {
                    value: delta_pts,
                    unit: ShockUnit::Absolute
                },
                level_change: None,
            }]
        );
        assert_eq!(
            report
                .warnings
                .iter()
                .any(|w| matches!(w, Warning::CorrelationClamped { .. })),
            clamped
        );
        let instrument = inventory[0]
            .as_any()
            .downcast_ref::<StructuredCredit>()
            .expect("structured credit");
        let correlations = instrument
            .credit_model
            .correlation_structure
            .as_ref()
            .expect("correlations");
        assert!((correlations.asset_correlation() - expected_asset).abs() < 1e-12);
        assert_eq!(correlations.prepay_default_correlation(), -0.30);
    }
}

/// Prepayments and defaults share one factor, so this shock could not change a
/// value. It must fail for every deal and note that carries a correlation, a
/// zero shock included, and before an earlier operation has touched anything.
#[test]
fn prepay_default_correlation_shock_fails_before_any_mutation() {
    use finstack_quant_models::credit::pool::CorrelationStructure;
    use finstack_quant_valuations::instruments::{
        Instrument,
        fixed_income::structured_credit::{StructuredCredit, StructuredCreditTranche},
    };
    let correlation = CorrelationStructure::flat(0.20, -0.30).expect("valid correlations");
    let mut deal = StructuredCredit::example().expect("example");
    deal.credit_model.correlation_structure = Some(correlation.clone());
    let mut note = StructuredCreditTranche::example().expect("example note");
    note.set_correlation(correlation.clone());
    let targets: [(&str, Box<dyn Instrument>); 2] = [
        (deal.id.as_str(), Box::new(deal.clone())),
        (note.id(), Box::new(note.clone())),
    ];
    for (id, target) in targets {
        for delta_pts in [0.10, 0.0] {
            let mut inventory = vec![target.clone_box()];
            let mut market = MarketContext::new();
            let mut ctx = ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of: date!(2025 - 01 - 01),
            };
            let mut spec = single_op_spec(
                "correlation",
                OperationSpec::AssetCorrelationPts { delta_pts: 0.05 },
            );
            spec.operations
                .push(OperationSpec::PrepayDefaultCorrelationPts { delta_pts });
            let error = ScenarioEngine::default()
                .apply(&spec, &mut ctx)
                .expect_err("the pricer does not read this correlation")
                .to_string();
            assert!(
                error.contains("prepay_default_correlation_pts") && error.contains(id),
                "{error}"
            );
            let held = inventory[0].as_any();
            let held = held
                .downcast_ref::<StructuredCredit>()
                .or_else(|| {
                    held.downcast_ref::<StructuredCreditTranche>()
                        .map(StructuredCreditTranche::deal)
                })
                .and_then(|deal| deal.credit_model.correlation_structure.as_ref());
            assert_eq!(held, Some(&correlation), "the asset shock was not applied");
        }
    }
}

#[test]
fn prepay_default_correlation_shock_without_a_target_only_warns() {
    let mut inventory = Vec::new();
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let report = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "correlation",
                OperationSpec::PrepayDefaultCorrelationPts { delta_pts: 0.10 },
            ),
            &mut ctx,
        )
        .expect("nothing to shock");
    assert_eq!(report.operations_applied, 0);
    assert_eq!(report.warnings, vec![Warning::CorrelationShockNoMatch]);
}

#[test]
fn structured_credit_assumptions_replace_deal_and_note_assumptions() {
    use finstack_quant_cashflows::builder::{DefaultModelSpec, RecoveryModelSpec};
    use finstack_quant_valuations::instruments::{
        Instrument,
        fixed_income::structured_credit::{StructuredCredit, StructuredCreditTranche},
    };
    let deal = StructuredCredit::example().expect("example");
    let original_prepayment = deal.credit_model.prepayment_spec.clone();
    let note = StructuredCreditTranche::example().expect("example note");
    let note_id = note.id().to_owned();
    // What a caller would otherwise build by hand: the deal with the stressed
    // specs, and the note re-issued on that deal.
    let mut stressed_deal = deal.clone();
    stressed_deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05);
    stressed_deal.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.25, 6);
    let mut stressed_note_deal = note.deal().clone();
    stressed_note_deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05);
    stressed_note_deal.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.25, 6);
    let stressed_note = note
        .with_deal(stressed_note_deal)
        .expect("note on stressed deal");
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(deal), Box::new(note)];
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let stressed_default = DefaultModelSpec::constant_cdr(0.05);
    let stressed_recovery = RecoveryModelSpec::with_lag(0.25, 6);
    let report = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "collateral-stress",
                OperationSpec::StructuredCreditAssumptions {
                    prepayment_spec: None,
                    default_spec: Some(stressed_default.clone()),
                    recovery_spec: Some(stressed_recovery.clone()),
                },
            ),
            &mut ctx,
        )
        .expect("apply");
    // Instrument shocks count each changed instrument as one application.
    assert_eq!(report.operations_applied, 2);
    assert_eq!(report.changes.changed_instrument_indices, vec![0, 1]);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let deal = inventory[0]
        .as_any()
        .downcast_ref::<StructuredCredit>()
        .expect("deal");
    assert_eq!(deal.credit_model.default_spec, stressed_default);
    assert_eq!(deal.credit_model.recovery_spec, stressed_recovery);
    assert_eq!(deal.credit_model.prepayment_spec, original_prepayment);
    let note = inventory[1]
        .as_any()
        .downcast_ref::<StructuredCreditTranche>()
        .expect("note");
    assert_eq!(note.id(), note_id);
    assert_eq!(note.deal().credit_model.default_spec, stressed_default);
    assert_eq!(note.deal().credit_model.recovery_spec, stressed_recovery);
    assert_eq!(
        serde_json::to_value(deal).expect("deal json"),
        serde_json::to_value(&stressed_deal).expect("expected deal json")
    );
    assert_eq!(
        serde_json::to_value(note).expect("note json"),
        serde_json::to_value(&stressed_note).expect("expected note json")
    );
}

#[test]
fn structured_credit_assumptions_need_a_spec_and_warn_without_a_deal() {
    use finstack_quant_cashflows::builder::RecoveryModelSpec;
    let empty = single_op_spec(
        "nothing",
        OperationSpec::StructuredCreditAssumptions {
            prepayment_spec: None,
            default_spec: None,
            recovery_spec: None,
        },
    );
    let error = empty
        .validate()
        .expect_err("an operation without a spec is invalid");
    assert!(error.to_string().contains("at least one of"), "{error}");

    let mut market = MarketContext::new();
    let mut inventory = Vec::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let report = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "no-deal",
                OperationSpec::StructuredCreditAssumptions {
                    prepayment_spec: None,
                    default_spec: None,
                    recovery_spec: Some(RecoveryModelSpec::with_lag(0.25, 6)),
                },
            ),
            &mut ctx,
        )
        .expect("apply");
    assert!(
        report
            .warnings
            .iter()
            .any(|w| matches!(w, Warning::StructuredCreditAssumptionsNoMatch))
    );
}

#[test]
fn shocks_table_lists_each_delivered_size() {
    use finstack_quant_core::table::TableColumnData;
    let report = ApplicationReport {
        applied_shocks: vec![
            AppliedShock {
                applies_to: AppliedShockTarget::Market {
                    target: ScenarioMarketTarget::Curve {
                        curve_kind: crate::spec::CurveKind::Discount,
                        curve_id: "USD-OIS".into(),
                    },
                },
                shock: ShockMagnitude::KeyRate {
                    time_years: 2.0,
                    value: 10.0,
                    unit: ShockUnit::Bp,
                },
                level_change: None,
            },
            AppliedShock {
                applies_to: AppliedShockTarget::Market {
                    target: ScenarioMarketTarget::Curve {
                        curve_kind: crate::spec::CurveKind::ParCDS,
                        curve_id: "ACME-HZD".into(),
                    },
                },
                shock: ShockMagnitude::Nodes {
                    nodes: vec![
                        ShockNode {
                            tenor: "1Y".into(),
                            value: 5.0,
                        },
                        ShockNode {
                            tenor: "5Y".into(),
                            value: 20.0,
                        },
                    ],
                    unit: ShockUnit::Bp,
                },
                level_change: None,
            },
            AppliedShock {
                applies_to: AppliedShockTarget::Instruments {
                    indices: vec![0, 2],
                },
                shock: ShockMagnitude::Uniform {
                    value: -5.0,
                    unit: ShockUnit::Percent,
                },
                level_change: None,
            },
        ],
        operations_applied: 3,
        user_operations: 3,
        expanded_operations: 3,
        changes: Default::default(),
        warnings: Vec::new(),
        meta: None,
        time_roll: None,
    };
    let table = report.to_shocks_table().expect("table");
    let column = |name: &str| table.column(name).expect(name).data.clone();
    assert_eq!(
        column("shock_index"),
        TableColumnData::UInt32(vec![0, 1, 1, 2, 2])
    );
    assert_eq!(
        column("shape"),
        TableColumnData::String(
            ["key_rate", "nodes", "nodes", "uniform", "uniform"]
                .map(str::to_owned)
                .to_vec()
        )
    );
    assert_eq!(
        column("target_id"),
        TableColumnData::NullableString(vec![
            Some("USD-OIS".into()),
            Some("ACME-HZD".into()),
            Some("ACME-HZD".into()),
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
        column("time_years"),
        TableColumnData::NullableFloat64(vec![Some(2.0), None, None, None, None])
    );
    assert_eq!(
        column("instrument_index"),
        TableColumnData::NullableUInt32(vec![None, None, None, Some(0), Some(2)])
    );
    assert_eq!(
        column("value"),
        TableColumnData::Float64(vec![10.0, 5.0, 20.0, -5.0, -5.0])
    );
    assert_eq!(
        column("unit"),
        TableColumnData::String(
            ["bp", "bp", "bp", "percent", "percent"]
                .map(str::to_owned)
                .to_vec()
        )
    );
}

#[test]
fn warnings_table_lists_kind_target_and_message() {
    use finstack_quant_core::table::TableColumnData;
    let report = ApplicationReport {
        applied_shocks: Vec::new(),
        operations_applied: 0,
        user_operations: 2,
        expanded_operations: 2,
        changes: Default::default(),
        warnings: vec![
            Warning::UnresolvedTarget {
                target_kind: crate::warning::UnresolvedTargetKind::Equity,
                target: "RTY".into(),
            },
            Warning::CorrelationShockNoMatch,
        ],
        meta: None,
        time_roll: None,
    };
    let table = report.to_warnings_table().expect("table");
    let column = |name: &str| table.column(name).expect(name).data.clone();
    assert_eq!(
        column("kind"),
        TableColumnData::String(vec![
            "unresolved_target".into(),
            "correlation_shock_no_match".into()
        ])
    );
    assert_eq!(
        column("target"),
        TableColumnData::NullableString(vec![Some("RTY".into()), None])
    );
    assert_eq!(
        column("message"),
        TableColumnData::String(vec![
            "Equity 'RTY' not found in market data; shock not applied".into(),
            "Correlation shock: no StructuredCredit instruments with correlation structure found"
                .into()
        ])
    );
}
