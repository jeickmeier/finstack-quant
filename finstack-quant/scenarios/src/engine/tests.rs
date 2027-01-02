use super::*;
use crate::spec::ScenarioSpec;
use crate::spec::{OperationSpec, TimeRollMode};
use crate::{
    ApplicationReport, AppliedShock, AppliedShockTarget, ExecutionContext, ScenarioChangeManifest,
    ScenarioMarketTarget, ShockMagnitude, ShockNode, ShockUnit, compose_scenarios,
};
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
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: crate::TimeRollPolicy {
                fixings: crate::RollFixings::Project,
                volatility: crate::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 1,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };
    let s2 = ScenarioSpec {
        id: "roll_1y".into(),
        name: Some("Roll 1Y".into()),
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1Y".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: crate::TimeRollPolicy {
                fixings: crate::RollFixings::Project,
                volatility: crate::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 2,
        template_lineage: Vec::new(),
        resolution_mode: ResolutionMode::Cumulative,
    };

    let err = compose_scenarios("composed", vec![s1, s2])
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
            template_lineage: Vec::new(),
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
            template_lineage: Vec::new(),
            resolution_mode: ResolutionMode::Cumulative,
        },
    ];

    let strict = compose_scenarios("credit_down+rates_up", scenarios).expect("valid compose");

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
        template_lineage: Vec::new(),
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
        template_lineage: Vec::new(),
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
            policy: crate::TimeRollPolicy {
                fixings: crate::RollFixings::Project,
                volatility: crate::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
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
        "actions": [], "changed_actions": 0, "unchanged_actions": 0, "changed_effects": 0,
        "scenario_id": "empty",
        "template_lineage": [],
        "hierarchy_selections": [],
        "warnings": [],
        "meta": null
    }"#;
    let error = serde_json::from_str::<ApplicationReport>(incomplete_json)
        .expect_err("changes is required by the canonical report contract");
    assert!(error.to_string().contains("changes"));

    let report = ApplicationReport {
        scenario_id: "empty".into(),
        operations_applied: 0,
        user_operations: 0,
        expanded_operations: 0,
        actions: Vec::new(),
        changed_actions: 0,
        unchanged_actions: 0,
        changed_effects: 0,
        template_lineage: Vec::new(),
        hierarchy_selections: vec![],
        changes: ScenarioChangeManifest::default(),
        applied_shocks: Vec::new(),
        warnings: vec![],
        meta: None,
        statements: None,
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
        .insert_price(
            "AAPL",
            MarketScalar::equity_quote(200.0, Currency::USD).expect("valid scalar"),
        );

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
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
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
        template_lineage: Vec::new(),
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
        ShockMagnitude::Equity(crate::EquityDelivery {
            value: -10.0,
            unit: ShockUnit::Percent,
            // SCENARIOS-004: 200 USD per share scaled by 90 percent.
            before: MarketScalar::equity_quote(200.0, Currency::USD).expect("spot"),
            after: MarketScalar::equity_quote(180.0, Currency::USD).expect("spot"),
        })
    );
    let level = equity.level_change.expect("scalar levels are recorded");
    assert_eq!(level.before, 200.0);
    assert!((level.after - 180.0).abs() < 1e-12);
    let stored = ctx
        .market
        .get_price("AAPL")
        .expect("price")
        .get_equity_quote()
        .expect("AAPL stays a binary64 equity quote");
    assert_eq!(level.after, stored);

    assert_eq!(
        shocks[2].applies_to,
        market(&ScenarioMarketTarget::Fx {
            base: Currency::EUR,
            quote: Currency::USD
        })
    );
    assert_eq!(shocks[2].level_change, None);
    let ShockMagnitude::Fx(delivery) = &shocks[2].shock else {
        panic!("expected FX delivery")
    };
    assert_eq!(delivery.unit, ShockUnit::Percent);
    assert_eq!(delivery.value, 5.0);
    assert_eq!(
        delivery.policy,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate
    );
    assert_eq!(delivery.on, as_of);
    assert_eq!(delivery.before, 1.10);
    // One rounded product of the represented binary64 operands 1.10 and 1.05.
    assert_eq!(delivery.after, 1.1550000000000002);
    assert_eq!(delivery.pivot, None);
    assert!(delivery.comparisons.is_empty());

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
        template_lineage: Vec::new(),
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
        template_lineage: Vec::new(),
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
        OperationSpec::AssetCorrelationPts {
            instrument_ids: vec!["CLO-EXAMPLE".into()],
            delta_pts: 0.02,
        },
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
    let spec = single_op_spec(
        "",
        OperationSpec::AssetCorrelationPts {
            instrument_ids: vec!["CLO-EXAMPLE".into()],
            delta_pts: 0.02,
        },
    );
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect_err("blank id must fail");
    assert!(
        error.to_string().contains("Scenario ID cannot be empty"),
        "{error}"
    );
}

#[test]
fn apply_requires_a_match_even_with_an_explicit_empty_inventory() {
    let mut market = MarketContext::new();
    let mut inventory = Vec::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let error = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "empty",
                OperationSpec::AssetCorrelationPts {
                    instrument_ids: vec!["CLO-EXAMPLE".into()],
                    delta_pts: 0.02,
                },
            ),
            &mut ctx,
        )
        .expect_err("an explicit empty inventory cannot resolve a mandatory target");
    assert!(matches!(error, crate::Error::NoInstrumentMatch { .. }));
    assert!(ctx.instruments.as_deref().expect("inventory").is_empty());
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
    let error = compose_scenarios("composed", vec![valid.clone(), blank])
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
    let error = compose_scenarios("composed", vec![valid, nan])
        .expect_err("a non-finite operation must be rejected")
        .to_string();
    assert!(error.contains("Cannot compose scenario 'nan'"), "{error}");
}

#[test]
fn correlation_shocks_validate_bounds_and_skip_zero_delta() {
    use finstack_quant_models::credit::pool::{PoolGranularity, StochasticDefaultSpec};
    use finstack_quant_valuations::instruments::{
        Instrument, fixed_income::structured_credit::StructuredCredit,
    };

    // The stochastic waterfall consumes the default copula coefficient. The
    // separate revolver-spread parameter is inactive on this collateral.
    let mut instrument = StructuredCredit::example().expect("example");
    instrument.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.20));
    instrument
        .instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity = Some(PoolGranularity::PerName);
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
        .apply(
            &single_op_spec(
                "correlation",
                OperationSpec::AssetCorrelationPts {
                    instrument_ids: vec!["CLO-EXAMPLE".into()],
                    delta_pts: 0.05,
                },
            ),
            &mut ctx,
        )
        .expect("apply");
    assert_eq!(report.operations_applied, 1);
    assert_eq!(report.changes.changed_instrument_indices, vec![0]);
    assert_eq!(
        report.applied_shocks,
        vec![AppliedShock {
            applies_to: AppliedShockTarget::Instruments {
                indices: vec![0],
                overrides: vec![crate::InstrumentOverrideEffect {
                    root_index: 0,
                    root_id: "CLO-EXAMPLE".into(),
                    leg_path: Vec::new(),
                    parameter: crate::InstrumentParameter::DefaultCopula,
                    before: Some(0.20),
                    after: Some(0.25),
                }],
            },
            shock: ShockMagnitude::Uniform {
                value: 0.05,
                unit: ShockUnit::Absolute
            },
            level_change: None,
        }]
    );
    assert!(report.warnings.is_empty());
    let deal = ctx.instruments.as_deref().expect("inventory")[0]
        .as_any()
        .downcast_ref::<StructuredCredit>()
        .expect("structured credit");
    let correlation = deal
        .credit_model
        .stochastic_default_spec
        .as_ref()
        .and_then(StochasticDefaultSpec::correlation)
        .expect("selected default model");
    assert!((correlation - 0.25).abs() < 1e-12);

    let mut altered = report;
    let AppliedShockTarget::Instruments { overrides, .. } =
        &mut altered.applied_shocks[0].applies_to
    else {
        panic!("missing default override");
    };
    overrides[0].after = Some(0.24);
    assert!(altered.validate_evidence().is_err());

    // Zero delta matches the deal without counting a change or warning no-match.
    let zero_report = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "correlation-zero",
                OperationSpec::AssetCorrelationPts {
                    instrument_ids: vec!["CLO-EXAMPLE".into()],
                    delta_pts: 0.0,
                },
            ),
            &mut ctx,
        )
        .expect("zero delta apply");
    assert_eq!(zero_report.operations_applied, 0);
    assert!(zero_report.changes.changed_instrument_indices.is_empty());
    assert!(zero_report.warnings.is_empty());
    assert_eq!(zero_report.unchanged_actions, 1);
    assert_eq!(zero_report.changed_effects, 0);
    let AppliedShockTarget::Instruments { overrides, .. } =
        &zero_report.applied_shocks[0].applies_to
    else {
        panic!("missing unchanged default override");
    };
    assert_eq!(overrides[0].before, Some(0.25));
    assert_eq!(overrides[0].after, Some(0.25));

    // Out-of-range bump rejects instead of clamping.
    let err = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "correlation-oob",
                OperationSpec::AssetCorrelationPts {
                    instrument_ids: vec!["CLO-EXAMPLE".into()],
                    delta_pts: 0.90,
                },
            ),
            &mut ctx,
        )
        .expect_err("out-of-range correlation must fail");
    assert!(matches!(
        err,
        crate::Error::Core(finstack_quant_core::Error::Validation(_))
    ));
}

#[test]
fn equity_near_wipeout_preserves_factor_precision() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;

    let pct = (-100.0_f64).next_up();
    // Exact 2^-46 USD on USD 100 at (-100.0_f64).next_up().
    const EXPECTED_USD: f64 = 1.4210854715202004e-14;
    let mut market = MarketContext::new().insert_price(
        "SPX",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("money")),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "near-wipeout",
                OperationSpec::EquityPricePct {
                    ids: vec!["SPX".into()],
                    pct,
                },
            ),
            &mut ctx,
        )
        .expect("apply near-wipeout");
    let after = market
        .get_price("SPX")
        .expect("SPX")
        .get_price()
        .expect("price")
        .amount();
    assert!(
        (after - EXPECTED_USD).abs() < 1e-28,
        "expected {EXPECTED_USD:.17e}, got {after:.17e}"
    );
}

#[test]
fn correlation_rejects_inactive_revolver_only_input() {
    use finstack_quant_models::credit::pool::CorrelationStructure;
    use finstack_quant_valuations::instruments::{
        Instrument, fixed_income::structured_credit::StructuredCredit,
    };

    // Retain the historical input. There is neither a default copula nor a
    // revolver spread process on the example's single fixed-rate bond.
    let mut instrument = StructuredCredit::example().expect("example");
    instrument.credit_model.correlation_structure =
        Some(CorrelationStructure::flat(0.20).expect("valid correlations"));
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(instrument)];
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    for delta_pts in [0.05, 0.0, 0.90] {
        let error = ScenarioEngine::default()
            .apply(
                &single_op_spec(
                    "correlation",
                    OperationSpec::AssetCorrelationPts {
                        instrument_ids: vec!["CLO-EXAMPLE".into()],
                        delta_pts,
                    },
                ),
                &mut ctx,
            )
            .expect_err("this scalar has no active default-copula consumer");
        assert!(
            matches!(error, crate::Error::UnsupportedInstrumentShock { .. }),
            "{error}"
        );
    }
    let deal = inventory[0]
        .as_any()
        .downcast_ref::<StructuredCredit>()
        .expect("deal");
    let correlations = deal
        .credit_model
        .correlation_structure
        .as_ref()
        .expect("unchanged");
    assert!((correlations.asset_correlation().expect("flat") - 0.20).abs() < 1e-12);
}

#[test]
fn correlation_requires_a_qualified_top_level_deal_at_the_execution_date() {
    use finstack_quant_models::credit::pool::{PoolGranularity, StochasticDefaultSpec};
    use finstack_quant_valuations::instruments::{
        Instrument,
        composite::CompositeInstrument,
        fixed_income::structured_credit::{StructuredCredit, StructuredCreditTranche},
    };

    let mut deal = StructuredCredit::example().expect("deal");
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.20));
    let mut inventory: Vec<Box<dyn Instrument>> = vec![
        Box::new(CompositeInstrument::example().expect("composite")),
        Box::new(StructuredCreditTranche::example().expect("note")),
        Box::new(deal.clone()),
    ];
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let scenario = |id: &str| {
        single_op_spec(
            "target",
            OperationSpec::AssetCorrelationPts {
                instrument_ids: vec![id.to_owned()],
                delta_pts: 0.0,
            },
        )
    };
    let engine = ScenarioEngine::default();
    for id in ["COMPOSITE-EXAMPLE", "STRUCTURED-CREDIT-NOTE-EXAMPLE"] {
        let error = engine
            .apply(&scenario(id), &mut ctx)
            .expect_err("unsupported top-level type");
        assert!(
            matches!(error, crate::Error::UnsupportedInstrumentShock { instrument_id, .. } if instrument_id == id)
        );
    }
    let error = engine
        .apply(&scenario("CLO-EXAMPLE"), &mut ctx)
        .expect_err("missing granularity");
    assert!(error.to_string().contains("granularity"), "{error}");
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity = Some(PoolGranularity::PerName);
    let mut overridden = deal.clone();
    overridden.pool.assets[0].mdr_override = Some(0.01);
    ctx.instruments.as_deref_mut().expect("inventory")[2] = Box::new(overridden);
    let error = engine
        .apply(&scenario("CLO-EXAMPLE"), &mut ctx)
        .expect_err("every asset overrides the pool default law");
    assert!(matches!(
        error,
        crate::Error::UnsupportedInstrumentShock { .. }
    ));
    ctx.as_of = deal.maturity;
    ctx.instruments.as_deref_mut().expect("inventory")[2] = Box::new(deal);
    let error = engine
        .apply(&scenario("CLO-EXAMPLE"), &mut ctx)
        .expect_err("expired deal");
    assert!(matches!(
        error,
        crate::Error::UnsupportedInstrumentShock { .. }
    ));
}

#[test]
fn correlation_inventory_order_is_explicit_and_a_late_missing_id_rolls_back() {
    use finstack_quant_models::credit::pool::{PoolGranularity, StochasticDefaultSpec};
    use finstack_quant_valuations::instruments::{
        Instrument, fixed_income::structured_credit::StructuredCredit,
    };

    let mut first = StructuredCredit::example().expect("deal");
    first
        .instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity = Some(PoolGranularity::ConditionalFraction);
    first.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.125));
    let mut second = first.clone();
    second.id = "SECOND".into();
    second.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.75));
    let mut excluded = first.clone();
    excluded.id = "EXCLUDED".into();
    let mut inventory: Vec<Box<dyn Instrument>> = vec![
        Box::new(first.clone()),
        Box::new(excluded),
        Box::new(second),
        Box::new(first),
    ];
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let scenario = |ids: &[&str], delta_pts| {
        single_op_spec(
            "exact",
            OperationSpec::AssetCorrelationPts {
                instrument_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
                delta_pts,
            },
        )
    };
    let engine = ScenarioEngine::default();
    for ids in [&[][..], &["SECOND", "SECOND"], &[" SECOND"], &[""]] {
        assert!(scenario(ids, 0.0).validate().is_err());
    }
    let report = engine
        .apply(&scenario(&["SECOND", "CLO-EXAMPLE"], 0.125), &mut ctx)
        .expect("active copulas");
    assert_eq!(report.operations_applied, 3);
    assert_eq!(report.changed_effects, 3);
    assert_eq!(report.changes.changed_instrument_indices, vec![0, 2, 3]);
    let AppliedShockTarget::Instruments { overrides, .. } = &report.applied_shocks[0].applies_to
    else {
        panic!("missing selected parameters");
    };
    // Exact binary eighths: 6/8 to 7/8 and both 1/8 holdings to 2/8.
    assert_eq!(
        overrides
            .iter()
            .map(|row| (row.root_index, row.before, row.after))
            .collect::<Vec<_>>(),
        vec![
            (2, Some(0.75), Some(0.875)),
            (0, Some(0.125), Some(0.25)),
            (3, Some(0.125), Some(0.25))
        ]
    );
    let error = engine
        .apply(&scenario(&["CLO-EXAMPLE", "MISSING"], 0.125), &mut ctx)
        .expect_err("the second required id cannot be resolved");
    assert!(matches!(error, crate::Error::NoInstrumentMatch { .. }));
    let holdings = ctx.instruments.as_deref().expect("holdings");
    for (index, expected) in [(0, 0.25), (1, 0.125), (2, 0.875), (3, 0.25)] {
        let deal = holdings[index]
            .as_any()
            .downcast_ref::<StructuredCredit>()
            .expect("deal");
        assert_eq!(
            deal.credit_model
                .stochastic_default_spec
                .as_ref()
                .and_then(StochasticDefaultSpec::correlation),
            Some(expected)
        );
    }
}

#[test]
fn correlation_scalar_pricing_rejects_sector_or_matrix_reduction_even_at_zero() {
    use finstack_quant_models::credit::pool::{
        CorrelationStructure, PoolGranularity, StochasticDefaultSpec,
    };
    use finstack_quant_valuations::instruments::{
        Instrument, fixed_income::structured_credit::StructuredCredit,
    };
    for structure in [
        CorrelationStructure::sectored(0.30, 0.20).expect("sector pair"),
        CorrelationStructure::matrix(vec![1.0], vec!["COLLATERAL-1".into()], 1e-12)
            .expect("one-name matrix"),
    ] {
        let mut deal = StructuredCredit::example().expect("deal");
        deal.credit_model.correlation_structure = Some(structure);
        deal.instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity = Some(PoolGranularity::PerName);
        deal.credit_model.stochastic_default_spec =
            Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.20));
        let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(deal)];
        let mut market = MarketContext::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: Some(&mut inventory),
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let error = ScenarioEngine::default()
            .apply(
                &single_op_spec(
                    "unsupported",
                    OperationSpec::AssetCorrelationPts {
                        instrument_ids: vec!["CLO-EXAMPLE".into()],
                        delta_pts: 0.0,
                    },
                ),
                &mut ctx,
            )
            .expect_err("a scalar route must not collapse a structured input");
        assert!(
            error.to_string().contains("flat asset correlation"),
            "{error}"
        );
    }
}

#[test]
fn correlation_shock_without_a_target_rejects_instead_of_warning() {
    let mut inventory = Vec::new();
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let error = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "correlation",
                OperationSpec::AssetCorrelationPts {
                    instrument_ids: vec!["CLO-EXAMPLE".into()],
                    delta_pts: 0.10,
                },
            ),
            &mut ctx,
        )
        .expect_err("required target");
    assert!(
        matches!(error, crate::Error::NoInstrumentMatch { selector } if selector.contains("CLO-EXAMPLE"))
    );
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
    stressed_deal.credit_model.default_spec =
        DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    stressed_deal.credit_model.recovery_spec =
        RecoveryModelSpec::constant(0.25, 6).expect("valid model");
    let mut stressed_note_deal = note.deal().clone();
    stressed_note_deal.credit_model.default_spec =
        DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    stressed_note_deal.credit_model.recovery_spec =
        RecoveryModelSpec::constant(0.25, 6).expect("valid model");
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
    let stressed_default = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    let stressed_recovery = RecoveryModelSpec::constant(0.25, 6).expect("valid model");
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
    let ShockMagnitude::CollateralAssumptions { changes } = &report.applied_shocks[0].shock else {
        panic!("missing collateral evidence");
    };
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].root_index, 0);
    assert_eq!(changes[1].root_id, note_id);
    for change in changes {
        assert_eq!(change.before.prepayment, None);
        assert_eq!(change.after.prepayment, None);
        assert_eq!(change.after.default.as_ref(), Some(&stressed_default));
        assert_eq!(change.after.recovery.as_ref(), Some(&stressed_recovery));
    }
    let repeated = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "already-stressed",
                OperationSpec::StructuredCreditAssumptions {
                    prepayment_spec: None,
                    default_spec: Some(stressed_default.clone()),
                    recovery_spec: Some(stressed_recovery.clone()),
                },
            ),
            &mut ctx,
        )
        .expect("matching unchanged deals");
    assert_eq!(repeated.operations_applied, 0);
    assert!(repeated.changes.changed_instrument_indices.is_empty());
    let ShockMagnitude::CollateralAssumptions { changes } = &repeated.applied_shocks[0].shock
    else {
        panic!("missing unchanged collateral evidence");
    };
    assert_eq!(changes.len(), 2);
    for change in changes {
        assert_eq!(change.before.default.as_ref(), Some(&stressed_default));
        assert_eq!(change.before.recovery.as_ref(), Some(&stressed_recovery));
        assert_eq!(change.changed_effects(), 0);
    }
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
fn structured_credit_assumptions_need_a_spec_and_a_matching_deal() {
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
    let error = ScenarioEngine::default()
        .apply(
            &single_op_spec(
                "no-deal",
                OperationSpec::StructuredCreditAssumptions {
                    prepayment_spec: None,
                    default_spec: None,
                    recovery_spec: Some(RecoveryModelSpec::constant(0.25, 6).expect("valid model")),
                },
            ),
            &mut ctx,
        )
        .expect_err("required collateral selector");
    assert!(
        matches!(error, crate::Error::NoInstrumentMatch { selector } if selector == "structured-credit deal or note")
    );
}

#[test]
fn shocks_table_lists_each_delivered_size() {
    use finstack_quant_core::table::TableColumnData;
    let shocks = &[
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
                overrides: vec![
                    crate::InstrumentOverrideEffect {
                        root_index: 0,
                        root_id: "A".into(),
                        leg_path: Vec::new(),
                        parameter: crate::InstrumentParameter::PriceDecimal,
                        before: None,
                        after: Some(-0.05),
                    },
                    crate::InstrumentOverrideEffect {
                        root_index: 2,
                        root_id: "B".into(),
                        leg_path: Vec::new(),
                        parameter: crate::InstrumentParameter::PriceDecimal,
                        before: None,
                        after: Some(-0.05),
                    },
                ],
            },
            shock: ShockMagnitude::Uniform {
                value: -5.0,
                unit: ShockUnit::Percent,
            },
            level_change: None,
        },
    ];
    let table = ApplicationReport::shocks_table(shocks).expect("table");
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
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
    use finstack_quant_core::table::TableColumnData;

    // SCENARIOS-004 and 009: one named empty bucket and one cross discrepancy
    // exercise both nullable target cases through the live warning producers.
    let fx = FxMatrix::new(
        std::sync::Arc::new(SimpleFxProvider::new()),
        Some(Currency::USD),
    );
    fx.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.2),
        (Currency::USD, Currency::JPY, 150.0),
        (Currency::EUR, Currency::JPY, 180.0),
    ])
    .expect("quotes");
    let surface = VolSurface::builder("RTY")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .row(&[0.20])
        .build()
        .expect("surface");
    let mut market = MarketContext::new().insert_fx(fx).insert_surface(surface);
    let mut context = ExecutionContext {
        market: &mut market,
        as_of: date!(2025 - 01 - 01),
        calendar: None,
        model: None,
        instruments: None,
    };
    let report = ScenarioEngine::default()
        .apply(
            &ScenarioSpec {
                id: "advisories".into(),
                operations: vec![
                    OperationSpec::VolSurfaceBucketPct {
                        vol_surface_id: "RTY".into(),
                        expiries: Some(vec![]),
                        secondary: None,
                        pct: -10.0,
                    },
                    OperationSpec::MarketFxPct {
                        base: Currency::EUR,
                        quote: Currency::USD,
                        pct: 10.0,
                        policy: FxConversionPolicy::CashflowDate,
                    },
                ],
                ..Default::default()
            },
            &mut context,
        )
        .expect("two advisory outcomes");
    let table = report.to_warnings_table().expect("table");
    let column = |name: &str| table.column(name).expect(name).data.clone();
    assert_eq!(
        column("kind"),
        TableColumnData::String(vec![
            "vol_surface_bucket_empty_selection".into(),
            "fx_triangulation_inconsistent".into()
        ])
    );
    assert_eq!(
        column("target"),
        TableColumnData::NullableString(vec![Some("RTY".into()), None])
    );
    assert_eq!(
        column("message"),
        TableColumnData::String(vec![
            "Vol surface 'RTY': bucket shock matched zero grid points (empty selector)".into(),
            "FX shock on EUR/USD leaves direct quote EUR/JPY inconsistent with USD-triangulated cross (direct=180.0000000000, implied=198.0000000000)"
                .into()
        ])
    );
}

#[test]
fn hierarchy_report_rejects_a_wrong_action_source_and_forged_suppression() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let case: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/data/hierarchy_overlap.json")).unwrap();
    let spec = ScenarioSpec::from_json(&case["scenario"].to_string()).unwrap();
    let base = date!(2025 - 01 - 15);
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("A", base, 0.04, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(DiscountCurve::flat("B", base, 0.04, DayCount::Act365F).unwrap())
        .unwrap();
    market.set_hierarchy(serde_json::from_value(case["hierarchy"].clone()).unwrap());
    let opening = market.clone();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let mut report = ScenarioEngine::default().apply(&spec, &mut ctx).unwrap();
    let _ = report.verify_hierarchy_selections(&spec, &opening).unwrap();
    // Corrupt only the retained attribution, keeping the number of actions,
    // matched depths and total effect counts unchanged.
    report.hierarchy_selections[0].retained = true;
    report.hierarchy_selections[1].retained = false;
    let error = report
        .validate_evidence()
        .expect_err("a deepest tie cannot be suppressed");
    assert!(
        error
            .to_string()
            .contains("suppression conflicts with matched depth")
    );
    assert!(matches!(
        report.validate(&spec),
        Err(crate::Error::Validation(_))
    ));
    assert!(matches!(
        report.verify_hierarchy_selections(&spec, &opening),
        Err(crate::Error::Validation(_))
    ));
}

#[test]
fn cancelling_shocks_keep_action_history_but_only_net_changes_invalidate() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;

    let mut market = MarketContext::new()
        .insert_price(
            "A",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("money")),
        )
        .insert_price(
            "B",
            MarketScalar::price(Money::new(80.0, Currency::USD).expect("money")),
        );
    let spec = ScenarioSpec {
        id: "cancel-one".into(),
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["A".into(), "B".into()],
                pct: 100.0,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["A".into()],
                pct: -50.0,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["B".into()],
                pct: 0.0,
            },
        ],
        ..ScenarioSpec::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let report = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect("shocks");
    // A doubles then halves. B doubles and the identity leaves it at 160.
    assert_eq!(
        market
            .get_price("A")
            .expect("A")
            .get_price()
            .expect("USD")
            .amount(),
        100.0
    );
    assert_eq!(
        market
            .get_price("B")
            .expect("B")
            .get_price()
            .expect("USD")
            .amount(),
        160.0
    );
    assert_eq!(report.user_operations, 3);
    assert_eq!(report.expanded_operations, 3);
    assert_eq!(report.changed_actions, 2);
    assert_eq!(report.unchanged_actions, 1);
    assert_eq!(report.changed_effects, 3);
    assert_eq!(report.actions[0].changed_effects, 2);
    assert_eq!(report.actions[1].changed_effects, 1);
    assert_eq!(report.actions[2].changed_effects, 0);
    assert!(!report.changes.all_dirty);
    assert_eq!(
        report.changes.market_targets,
        vec![ScenarioMarketTarget::EquityPrice {
            spot_id: "B".into()
        }]
    );
}
