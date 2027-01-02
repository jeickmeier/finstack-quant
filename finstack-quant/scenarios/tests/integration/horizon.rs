//! Horizon returns, calendar rolls, attribution and endpoint valuation through the public API.

use finstack_quant_attribution::{AttributionFactor, AttributionMethod, PnlAttribution};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, HorizonResult, OperationSpec, Result, ScenarioEngine,
    ScenarioSpec, TimeRollMode, compute_horizon_return, horizon_breakeven,
    normalize_horizon_return,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use std::sync::Arc;
use time::macros::date;

use super::super::hierarchy_json::HierarchyJson;

/// Build a simple 2-year fixed-rate bond for testing.
fn test_bond(base_date: Date) -> Result<Arc<dyn Instrument>> {
    Ok(Arc::new(fixed_bond(base_date)?))
}

fn fixed_bond(base_date: Date) -> Result<Bond> {
    let bond = Bond::builder()
        .id("TEST-BOND".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(base_date)
        .maturity(base_date + time::Duration::days(730))
        .cashflow_spec(
            CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::annual(),
                DayCount::Thirty360,
            )
            .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()?;
    Ok(bond)
}

/// Build a market with explicit USD discount factors.
fn test_market(base_date: Date) -> Result<MarketContext> {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    Ok(MarketContext::new()
        .insert(curve)
        .expect("insert market curve"))
}

// Offline Hagan-West discounts for USD 5 and 105 due on the 1Y and 2Y
// knots. Modified Following moves 15 February to 17 February (day 33).
// The 50bp shock shifts continuous zeros for the remaining maturity.
// Allow sub-cent repricing roundoff and floating-point annualization.
fn check_bond_horizon(
    result: &HorizonResult,
    terminal: f64,
    carry: f64,
    rates: f64,
    pnl: f64,
    total_return: f64,
    annual: Option<f64>,
) {
    assert!((result.get_initial_value().amount() - 104.65).abs() < 1e-10);
    assert!((result.get_terminal_value().amount() - terminal).abs() < 1e-10);
    let a = result.get_attribution();
    assert!(
        (a.carry.amount() - carry).abs() < 1e-10,
        "carry {}",
        a.carry.amount()
    );
    assert!(
        (a.rates_curves_pnl.amount() - rates).abs() < 1e-10,
        "rates {}",
        a.rates_curves_pnl.amount()
    );
    for inactive in [
        a.credit_curves_pnl,
        a.inflation_curves_pnl,
        a.correlations_pnl,
        a.fx_pnl,
        a.vol_pnl,
        a.cross_factor_pnl,
        a.model_params_pnl,
        a.market_scalars_pnl,
        a.residual,
    ] {
        assert!(inactive.amount().abs() < 1e-10, "{inactive:?}");
    }
    assert!((a.total_pnl.amount() - pnl).abs() < 1e-10);
    assert!((result.total_return().unwrap() - total_return).abs() < 1e-12);
    if let Some(target) = annual {
        assert_eq!(result.get_horizon_days(), Some(33));
        assert!((result.annualized_return().unwrap() - target).abs() < 1e-11);
    } else {
        assert_eq!(result.get_horizon_days(), None);
        assert_eq!(result.annualized_return(), None);
    }
}

#[test]
fn no_op_scenario_returns_zero_pnl() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "no_op".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    check_bond_horizon(&result, 104.65, 0., 0., 0., 0., None);
    Ok(())
}

#[test]
fn time_roll_only_has_horizon_days_and_carry() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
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
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    check_bond_horizon(
        &result,
        104.81573573342462,
        0.16573573342461145,
        0.,
        0.16573573342461145,
        0.0015837146051085327,
        Some(0.017657062037254923),
    );
    Ok(())
}

#[test]
fn combined_time_roll_and_shock() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_and_shock".into(),
        name: None,
        description: None,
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
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    check_bond_horizon(
        &result,
        103.84408982080714,
        0.16573573342461145,
        -0.9716459126174706,
        -0.805910179192864,
        -0.007701005056787946,
        Some(-0.08195370017622283),
    );
    Ok(())
}

#[test]
fn shock_only_has_no_horizon_and_zero_carry() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "rate_shock".into(),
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
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    check_bond_horizon(
        &result,
        103.63303206452366,
        0.,
        -1.0169679354763446,
        -1.0169679354763446,
        -0.009717801581235919,
        None,
    );
    Ok(())
}

#[test]
fn waterfall_restore_requires_every_ordered_price_step_and_its_factor_amount() -> Result<()> {
    let start = date!(2025 - 01 - 15);
    let scenario = ScenarioSpec {
        id: "waterfall-shock".into(),
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        ..Default::default()
    };
    let order = vec![
        AttributionFactor::Carry,
        AttributionFactor::RatesCurves,
        AttributionFactor::Fx,
    ];
    let result = compute_horizon_return(
        &test_bond(start)?,
        &test_market(start)?,
        start,
        &scenario,
        horizon_controls(AttributionMethod::Waterfall(order), None),
        None,
    )?;
    // Independent 1Y and 2Y USD 5 and 105 discounting as above. Only
    // RatesCurves changes the price, including the full 50bp move.
    check_bond_horizon(
        &result,
        103.63303206452366,
        0.,
        -1.0169679354763446,
        -1.0169679354763446,
        -0.009717801581235919,
        None,
    );
    let steps = &result.get_attribution().waterfall_steps;
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].step_pnl, Money::zero(Currency::USD));
    assert!((steps[1].pv_before.amount() - 104.65).abs() < 1e-10);
    assert!((steps[1].pv_after.amount() - 103.63303206452366).abs() < 1e-10);
    assert!((steps[1].step_pnl.amount() + 1.0169679354763446).abs() < 1e-10);
    assert_eq!(steps[2].step_pnl, Money::zero(Currency::USD));
    let wire = serde_json::to_value(result.report()).expect("waterfall projection");
    let restored: HorizonResult = serde_json::from_value(wire.clone()).expect("valid waterfall");
    assert!((restored.get_terminal_value().amount() - 103.63303206452366).abs() < 1e-10);
    use serde_json::json;
    for (field, tamper) in [
        ("/waterfall_steps", json!([])),
        ("/waterfall_steps/0/step_pnl/amount", json!("100000")),
        ("/waterfall_steps/1/step_index", json!(2)),
        ("/waterfall_steps/1/factor", json!("fx")),
        ("/waterfall_steps/1/pv_before/amount", json!("105")),
        ("/waterfall_steps/1/pv_after/amount", json!("104")),
        ("/carry_detail", json!(null)),
        ("/carry_detail/total/amount", json!("123456")),
    ] {
        let mut changed = wire.clone();
        *changed["attribution"]
            .pointer_mut(field)
            .expect("step field") = tamper;
        assert!(
            serde_json::from_value::<HorizonResult>(changed).is_err(),
            "{field}"
        );
    }
    // Even a zero-valued, arithmetically balanced split would assert an
    // unelected methodology. Also reject altered coupon and roll amounts.
    for amount in ["0", "9"] {
        for field in ["coupon_income", "roll_down", "pull_to_par", "funding_cost"] {
            let mut changed = wire.clone();
            let money = json!({"amount": amount, "currency": "USD"});
            changed["attribution"]["carry_detail"][field] = match field {
                "coupon_income" | "roll_down" => json!({"total": money}),
                _ => money,
            };
            assert!(
                serde_json::from_value::<HorizonResult>(changed).is_err(),
                "{field} {amount}"
            );
        }
    }
    // A permutation preserves the headline and every step's own delta.
    let mut changed = wire.clone();
    changed["attribution"]["waterfall_steps"]
        .as_array_mut()
        .expect("steps")
        .swap(0, 2);
    assert!(serde_json::from_value::<HorizonResult>(changed).is_err());
    // Reassigning a bucket can preserve the overall residual but contradict
    // the retained stages.
    let mut changed = wire;
    changed["attribution"]["fx_pnl"] = changed["attribution"]["rates_curves_pnl"].take();
    changed["attribution"]["rates_curves_pnl"] = json!({"amount":"0","currency":"USD"});
    assert!(serde_json::from_value::<HorizonResult>(changed).is_err());

    // Keep all steps and the running PV chain internally consistent while
    // moving the 50 bp rate effect to an undeclared credit dependency.
    let result = compute_horizon_return(
        &test_bond(start)?,
        &test_market(start)?,
        start,
        &scenario,
        horizon_controls(
            AttributionMethod::Waterfall(vec![
                AttributionFactor::Carry,
                AttributionFactor::RatesCurves,
                AttributionFactor::CreditCurves,
            ]),
            None,
        ),
        None,
    )?;
    let steps = &result.get_attribution().waterfall_steps;
    assert!((steps[1].step_pnl.amount() + 1.0169679354763446).abs() < 1e-10);
    assert_eq!(steps[2].step_pnl, Money::zero(Currency::USD));
    let mut changed = serde_json::to_value(result.report()).expect("credit step");
    let pnl = &mut changed["attribution"];
    let rates = pnl["rates_curves_pnl"].take();
    pnl["rates_curves_pnl"] = pnl["credit_curves_pnl"].take();
    pnl["credit_curves_pnl"] = rates;
    let steps = &mut pnl["waterfall_steps"];
    let initial = steps[1]["pv_before"].clone();
    steps[1]["pv_after"] = initial.clone();
    steps[2]["pv_before"] = initial;
    let effect = steps[1]["step_pnl"].take();
    steps[1]["step_pnl"] = steps[2]["step_pnl"].take();
    steps[2]["step_pnl"] = effect;
    let error = serde_json::from_value::<HorizonResult>(changed)
        .expect_err("balanced waterfall with impossible credit effect");
    assert!(
        error
            .to_string()
            .contains("undeclared horizon factor credit_curves"),
        "{error}"
    );
    Ok(())
}

#[test]
fn horizon_restore_reconciles_sensitivity_working_with_its_parent_factor() -> Result<()> {
    let start = date!(2025 - 01 - 15);
    let scenario = ScenarioSpec {
        id: "sensitivity-shock".into(),
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        ..Default::default()
    };
    for method in [
        AttributionMethod::Taylor(finstack_quant_attribution::TaylorAttributionConfig {
            include_gamma: true,
            ..Default::default()
        }),
        AttributionMethod::MetricsBased,
    ] {
        let result = compute_horizon_return(
            &test_bond(start)?,
            &test_market(start)?,
            start,
            &scenario,
            horizon_controls(method.clone(), None),
            None,
        )?;
        // Same two independently discounted cashflows as the Waterfall
        // control. Neither sensitivity expansion changes the endpoint P&L.
        assert!((result.get_initial_value().amount() - 104.65).abs() < 1e-10);
        assert!((result.get_terminal_value().amount() - 103.63303206452366).abs() < 1e-10);
        let wire = serde_json::to_value(result.report()).expect("sensitivity projection");
        let restored: HorizonResult = serde_json::from_value(wire.clone()).expect("valid working");
        assert!((restored.get_attribution().total_pnl.amount() + 1.0169679354763446).abs() < 1e-10);
        use serde_json::json;
        for (field, tamper) in [
            ("/sensitivity_steps", json!([])),
            ("/sensitivity_steps/0/explained_pnl/amount", json!("100000")),
            ("/sensitivity_steps/0/move_unit", json!("percent")),
            ("/sensitivity_steps/0/factor", json!("Spot")),
        ] {
            let mut changed = wire.clone();
            *changed["attribution"]
                .pointer_mut(field)
                .expect("row field") = tamper;
            assert!(
                serde_json::from_value::<HorizonResult>(changed).is_err(),
                "{method} {field}"
            );
        }
        let mut duplicated = wire.clone();
        let rows = duplicated["attribution"]["sensitivity_steps"]
            .as_array_mut()
            .expect("rows");
        rows.insert(0, rows[0].clone());
        assert!(serde_json::from_value::<HorizonResult>(duplicated).is_err());
        if matches!(method, AttributionMethod::Taylor(_)) {
            // Both cashflows lie exactly at key-rate nodes. Offline Decimal
            // (84 digits) 4.90 exp(∓0.0001) + 99.75 exp(∓0.0002)
            // gives USD 104.62956201936619 and 104.67044201963382. The
            // first and second central differences scale by 25 and 1250.
            // USD 1e-9 covers binary64 cancellation after the larger scaling.
            let rates = &restored.get_attribution().sensitivity_steps[0];
            assert_eq!(rates.factor, "Rates:USD-OIS");
            assert!((rates.explained_pnl.amount() + 1.0220000066908334).abs() < 1e-10);
            assert!((rates.gamma_pnl.expect("gamma").amount() - 0.005048750016676042).abs() < 1e-9);
            for (field, tamper) in [
                ("/0/factor", json!("Rates:MISSING")),
                ("/0/gamma_pnl/amount", json!("100000")),
                ("/0/gamma_model_value", json!(100000.0)),
                ("/0/buckets/0/sensitivity/amount", json!("100000")),
                ("/0/buckets/0/tenor_years", json!(100.0)),
            ] {
                let mut changed = wire.clone();
                *changed["attribution"]["sensitivity_steps"]
                    .pointer_mut(field)
                    .expect("Taylor working") = tamper;
                assert!(
                    serde_json::from_value::<HorizonResult>(changed).is_err(),
                    "{field}"
                );
            }
            let mut changed = wire;
            let rows = changed["attribution"]["sensitivity_steps"]
                .as_array_mut()
                .expect("rows");
            let theta = rows
                .iter_mut()
                .find(|row| row["factor"] == "Theta")
                .expect("theta");
            theta["repriced_pv"]["amount"] = json!("102");
            assert!(serde_json::from_value::<HorizonResult>(changed).is_err());
        } else {
            let mut changed = wire;
            let rows = changed["attribution"]["sensitivity_steps"]
                .as_array_mut()
                .expect("rows");
            let convexity = rows
                .iter_mut()
                .find(|row| row["factor"] == "RatesConvexity")
                .expect("bond convexity");
            convexity["market_move"] = json!(1234.0);
            assert!(serde_json::from_value::<HorizonResult>(changed).is_err());
        }
    }
    Ok(())
}

#[test]
fn explicit_identity_roll_keeps_same_day_rate_pnl_and_checks_restored_evidence() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;
    let scenario = ScenarioSpec {
        id: "identity-then-shift".into(),
        operations: vec![
            OperationSpec::time_roll_forward(
                "2025-01-15",
                true,
                TimeRollMode::ExactDate,
                finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Preserve,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            ),
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
        ],
        ..Default::default()
    };
    let controls = horizon_controls(AttributionMethod::Parallel, None);
    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, controls, None)?;
    // Same independently discounted USD 5 and 105 as the no-roll control.
    // A civil span of zero changes provenance only, and settles no cash.
    assert_eq!(result.get_horizon_days(), Some(0));
    assert_eq!(result.annualized_return(), None);
    assert_eq!(result.get_settlement_cash(), Money::zero(Currency::USD));
    assert!((result.get_initial_value().amount() - 104.65).abs() < 1e-10);
    assert!((result.get_terminal_value().amount() - 103.63303206452366).abs() < 1e-10);
    assert!((result.get_attribution().total_pnl.amount() + 1.0169679354763446).abs() < 1e-10);
    let summary = result.summary();
    assert!((summary.total_return.unwrap() + 0.009717801581235919).abs() < 1e-12);
    assert!(
        (summary.factor_contributions[&AttributionFactor::RatesCurves].unwrap()
            + 0.009717801581235919)
            .abs()
            < 1e-12
    );
    assert_eq!(summary.cross_factor_contribution, Some(0.0));
    assert_eq!(summary.residual_contribution, Some(0.0));
    assert!(!summary.fx_translation_active);
    assert_eq!(summary.fx_translation_contribution, None);

    let mut wire = serde_json::to_value(result.report()).expect("report projection");
    wire["summary"]["total_return"] = serde_json::json!(1.0);
    let restored: HorizonResult =
        serde_json::from_value(wire.clone()).expect("authoritative marks");
    assert!((restored.total_return().unwrap() + 0.009717801581235919).abs() < 1e-12);
    for (field, tamper) in [
        ("/horizon_days", serde_json::json!(1)),
        ("/settlement_cash/amount", serde_json::json!("1")),
        (
            "/attribution/meta/opening_provenance/requested_as_of",
            serde_json::json!("2025-01-14"),
        ),
        ("/terminal_value/amount", serde_json::json!("103")),
        ("/attribution/residual/amount", serde_json::json!("0.01")),
        ("/controls/residual_abs", serde_json::json!(100.0)),
        ("/controls/full_cross_attribution", serde_json::json!(true)),
        (
            "/attribution/meta/full_cross_attribution",
            serde_json::json!(true),
        ),
    ] {
        let mut changed = wire.clone();
        *changed.pointer_mut(field).expect("report field") = tamper;
        assert!(
            serde_json::from_value::<HorizonResult>(changed).is_err(),
            "{field}"
        );
    }
    let mut changed = wire;
    changed["attribution"]["meta"]["closing_provenance"]["scenario_price_shock_decimal"] =
        serde_json::json!(-0.5);
    assert!(serde_json::from_value::<HorizonResult>(changed.clone()).is_err());
    for endpoint in ["opening_provenance", "closing_provenance"] {
        changed["attribution"]["meta"][endpoint]["scenario_price_shock_decimal"] =
            serde_json::json!(-2.0);
    }
    assert!(serde_json::from_value::<HorizonResult>(changed).is_err());
    // A sensitivity approximation leaves genuine higher-order rate P&L.
    // Both elected materiality limits are exactly zero for this request.
    let controls = finstack_quant_scenarios::HorizonControls {
        residual_abs: 0.0,
        residual_fraction: 0.0,
        ..horizon_controls(AttributionMethod::MetricsBased, None)
    };
    let error = compute_horizon_return(&instrument, &market, as_of, &scenario, controls, None)
        .expect_err("unqualified residual");
    assert!(error.to_string().contains("horizon residual"), "{error}");
    Ok(())
}

#[test]
fn normalize_horizon_return_preserves_civil_days_and_exact_capital_boundaries() -> Result<()> {
    let start = date!(2025 - 01 - 15);
    let capital = Money::from((100_i64, Currency::USD));
    let gain = Money::from((10_i64, Currency::USD));
    let same = normalize_horizon_return(capital, gain, start, start)?;
    assert_eq!(same.total_return, Some(0.1));
    assert_eq!(same.annualized_return, None);

    // Independent 80-digit Decimal powers, 1.1^(365/366) and
    // (1e-28)^(365/36500) less one. The absolute 1e-15 budget covers
    // rounding in log, year fraction, division and exponential increment.
    let span = normalize_horizon_return(capital, gain, start, date!(2026 - 01 - 16))?;
    assert_eq!(span.total_return, Some(0.1));
    assert!((span.annualized_return.unwrap() - 0.09971358593414124).abs() < 1e-15);
    let end = date!(2124 - 12 - 22);
    let unit = Money::from((1_i64, Currency::USD));
    // The three losses all round to -1 on the display basis. Only the exact
    // wipeout permits an annual equivalent of -1.
    let near = normalize_horizon_return(
        unit,
        Money::from_decimal_str("-0.9999999999999999999999999999", Currency::USD)?,
        start,
        end,
    )?;
    assert_eq!(near.total_return, Some(-1.0));
    assert!((near.annualized_return.unwrap() + 0.4751925397502274).abs() < 1e-15);
    let wipeout = normalize_horizon_return(unit, Money::from((-1_i64, Currency::USD)), start, end)?;
    assert_eq!(wipeout.total_return, Some(-1.0));
    assert_eq!(wipeout.annualized_return, Some(-1.0));
    let excess = normalize_horizon_return(
        unit,
        Money::from_decimal_str("-1.0000000000000000000000000001", Currency::USD)?,
        start,
        end,
    )?;
    assert_eq!(excess.total_return, Some(-1.0));
    assert_eq!(excess.annualized_return, None);
    Ok(())
}

#[test]
fn normalize_horizon_return_distinguishes_unavailable_invalid_and_unrepresentable() -> Result<()> {
    use finstack_quant_core::ErrorKind;
    let start = date!(2025 - 01 - 15);
    let end = date!(2025 - 01 - 16);
    let base = Money::from((100_i64, Currency::USD));
    for initial in [
        Money::zero(Currency::USD),
        Money::from((-100_i64, Currency::USD)),
    ] {
        let unavailable = normalize_horizon_return(initial, base, start, end)?;
        assert_eq!(unavailable.total_return, None);
        assert_eq!(unavailable.annualized_return, None);
        assert_eq!(
            serde_json::to_value(unavailable).unwrap(),
            serde_json::json!({"total_return": null, "annualized_return": null})
        );
        assert_eq!(
            normalize_horizon_return(initial, Money::from((1_i64, Currency::EUR)), start, end)
                .unwrap_err()
                .kind(),
            ErrorKind::Validation
        );
    }
    assert_eq!(
        normalize_horizon_return(base, base, end, start)
            .unwrap_err()
            .kind(),
        ErrorKind::Validation
    );
    // 0.9^365 = 1.9884558162725615e-17 (80-digit Decimal), below half
    // the binary64 spacing above -1. A tenfold gain gives 10^365,
    // exceeding finite binary64. Neither is an unavailable return.
    for amount in [-10_i64, 900] {
        assert_eq!(
            normalize_horizon_return(base, Money::from((amount, Currency::USD)), start, end)
                .unwrap_err()
                .kind(),
            ErrorKind::Computation
        );
    }
    Ok(())
}

#[test]
fn horizon_requires_method_and_budgets_for_every_schedule() -> Result<()> {
    use finstack_quant_attribution::ExecutionPolicy;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_scenarios::HorizonControls;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    let start = date!(2025 - 01 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(
        Deposit::builder()
            .id("DEP-0".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(start)
            .maturity(date!(2025 - 07 - 15))
            .day_count(DayCount::Act360)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .fixed_rate_opt(Some("0.04".parse().unwrap()))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(Attributes::new())
            .build()?,
    );
    let market = MarketContext::new().insert(
        DiscountCurve::builder("USD-OIS")
            .base_date(start)
            .knots([(0., 1.), (0.5, 0.98), (1., 0.96), (2., 0.92)])
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::MonotoneConvex)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()?,
    )?;
    let spec = ScenarioSpec {
        id: "up25".into(),
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            bp: 25.,
            discount_curve_id: None,
        }],
        ..Default::default()
    };
    for policy in [ExecutionPolicy::Parallel, ExecutionPolicy::Serial] {
        let controls = HorizonControls {
            execution_policy: policy,
            ..horizon_controls(AttributionMethod::Parallel, None)
        };
        let result = compute_horizon_return(&instrument, &market, start, &spec, controls, None)?;
        // Independently evaluated 70-digit Decimal exp(-0.0025 × 181/365) − 1.
        // Absolute 1e-12 covers discount interpolation and Money ratio rounding.
        assert!((result.total_return().unwrap() + 0.001238957884547443).abs() < 1e-12);
        assert_eq!(
            result.get_attribution().meta.method,
            AttributionMethod::Parallel
        );
        assert_eq!(result.get_attribution().meta.execution_policy, Some(policy));
        assert_eq!(
            result.get_attribution().meta.full_cross_attribution,
            Some(false)
        );
        assert_eq!(result.get_attribution().meta.tolerance_abs, 1.0);
        assert_eq!(result.get_attribution().meta.tolerance_pct, 0.1);
        let wire = serde_json::to_value(&result).unwrap();
        for field in [
            "method",
            "execution_policy",
            "full_cross_attribution",
            "residual_abs",
            "residual_fraction",
        ] {
            let mut missing = wire.clone();
            missing["controls"]
                .as_object_mut()
                .unwrap()
                .remove(field)
                .unwrap();
            let mut null = wire.clone();
            null["controls"][field] = serde_json::Value::Null;
            for malformed in [missing, null] {
                assert!(
                    serde_json::from_value::<HorizonControls>(malformed["controls"].clone())
                        .is_err()
                );
                assert!(serde_json::from_value::<HorizonResult>(malformed).is_err());
            }
        }
        let mut omitted = wire.clone();
        omitted.as_object_mut().unwrap().remove("controls").unwrap();
        assert!(serde_json::from_value::<HorizonResult>(omitted).is_err());
        let mut null = wire;
        null["controls"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<HorizonResult>(null).is_err());
    }
    Ok(())
}

#[test]
fn horizon_uses_the_elected_model_at_both_endpoints() -> Result<()> {
    use finstack_quant_valuations::pricer::ModelKey;
    let start = date!(2025 - 01 - 15);
    let bond = test_bond(start)?;
    let market = test_market(start)?;
    let hold = ScenarioSpec {
        id: "hold-model".into(),
        ..Default::default()
    };
    let mut controls = horizon_controls(AttributionMethod::Parallel, None);
    controls.model = Some(ModelKey::Discounting);
    let result = compute_horizon_return(&bond, &market, start, &hold, controls.clone(), None)?;
    // Independent knot marks, 5 × 0.98 + 105 × 0.95 = USD 104.65.
    assert!((result.get_initial_value().amount() - 104.65).abs() < 1e-10);
    assert!((result.get_terminal_value().amount() - 104.65).abs() < 1e-10);
    let meta = &result.get_attribution().meta;
    assert_eq!(
        meta.opening_provenance.as_ref().unwrap().model,
        ModelKey::Discounting
    );
    assert_eq!(
        meta.closing_provenance.as_ref().unwrap().model,
        ModelKey::Discounting
    );
    let mut tampered = serde_json::to_value(result.report()).unwrap();
    tampered["controls"]["model"] = serde_json::json!("black76");
    assert!(serde_json::from_value::<HorizonResult>(tampered).is_err());
    controls.model = Some(ModelKey::Black76);
    let error = compute_horizon_return(&bond, &market, start, &hold, controls, None)
        .expect_err("Black-76 is not a registered bond model");
    assert!(
        error.to_string().to_ascii_lowercase().contains("black76"),
        "{error}"
    );
    Ok(())
}

#[test]
fn short_equity_gain_has_no_normalized_contributions() -> Result<()> {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    let start = date!(2025 - 01 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(Equity::example()?.with_quantity(-1.0));
    let market = MarketContext::new().insert_price(
        "AAPL-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let scenario = ScenarioSpec {
        id: "short".into(),
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["AAPL-SPOT".into()],
            pct: -25.0,
        }],
        ..Default::default()
    };
    let result = compute_horizon_return(
        &instrument,
        &market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    // A one-share short opened at USD 100 gains USD 25 at USD 75.
    assert_eq!(
        result.get_initial_value(),
        Money::from((-100_i64, Currency::USD))
    );
    assert_eq!(
        result.get_terminal_value(),
        Money::from((-75_i64, Currency::USD))
    );
    assert_eq!(
        result.get_attribution().total_pnl,
        Money::from((25_i64, Currency::USD))
    );
    let summary = result.summary();
    assert!(summary.total_return.is_none());
    assert!(summary.factor_contributions.values().all(Option::is_none));
    assert!(summary.cross_factor_contribution.is_none());
    assert!(summary.residual_contribution.is_none());
    Ok(())
}

#[test]
fn settled_coupon_and_principal_are_required_even_without_inventory_carry() -> Result<()> {
    let opening = date!(2025 - 01 - 15);
    let instrument = test_bond(opening)?;
    let market = MarketContext::new().insert(DiscountCurve::flat(
        "USD-OIS",
        opening,
        0.0,
        DayCount::Act365F,
    )?)?;
    // At zero rates every discount factor is one. This annual 5% bullet
    // pays USD 5 on 2026-01-15 and USD 105 on 2027-01-15. Moving either
    // payment out of the mark and into cash leaves holder wealth unchanged.
    for (end, terminal, cash, price_change) in [
        ("2026-01-16", 105_i64, 5_i64, -5_i64),
        ("2027-01-19", 0_i64, 110_i64, -110_i64),
    ] {
        let scenario = ScenarioSpec {
            id: "hold".into(),
            operations: vec![OperationSpec::time_roll_forward(
                end,
                false,
                TimeRollMode::ExactDate,
                finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Preserve,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            )],
            ..Default::default()
        };
        let result = compute_horizon_return(
            &instrument,
            &market,
            opening,
            &scenario,
            horizon_controls(AttributionMethod::Parallel, None),
            None,
        )?;
        assert_eq!(
            result.get_initial_value(),
            Money::from((110_i64, Currency::USD))
        );
        assert_eq!(
            result.get_terminal_value(),
            Money::from((terminal, Currency::USD))
        );
        assert_eq!(
            result.get_settlement_cash(),
            Money::from((cash, Currency::USD))
        );
        assert_eq!(
            result.get_attribution().total_pnl,
            Money::zero(Currency::USD)
        );
        assert_eq!(result.total_return(), Some(0.0));
        assert_eq!(result.annualized_return(), Some(0.0));

        let waterfall = compute_horizon_return(
            &instrument,
            &market,
            opening,
            &scenario,
            horizon_controls(
                AttributionMethod::Waterfall(vec![AttributionFactor::Carry]),
                None,
            ),
            None,
        )?;
        let restored: HorizonResult = serde_json::from_value(
            serde_json::to_value(waterfall.report()).expect("carry projection"),
        )
        .expect("signed cash is outside the price change");
        assert_eq!(
            restored.get_settlement_cash(),
            Money::from((cash, Currency::USD))
        );
        assert_eq!(
            restored.get_attribution().waterfall_steps[0].step_pnl,
            Money::from((price_change, Currency::USD))
        );
        assert_eq!(restored.get_attribution().carry, Money::zero(Currency::USD));
        assert_eq!(
            restored.get_attribution().total_pnl,
            Money::zero(Currency::USD)
        );
    }
    Ok(())
}

#[test]
fn horizon_rejects_zero_statement_action_before_market_resolution() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let scenario = ScenarioSpec {
        id: "statement".into(),
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "MISSING".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
            OperationSpec::StmtForecastPercent {
                node_id: "Revenue".into(),
                pct: 0.0,
            },
        ],
        ..Default::default()
    };
    let error = compute_horizon_return(
        &test_bond(as_of)?,
        &test_market(as_of)?,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )
    .expect_err("market only");
    assert!(
        error.to_string().contains("stmt_forecast_percent"),
        "{error}"
    );
    Ok(())
}

#[test]
fn instrument_scoped_shocks_are_rejected_in_horizon_analysis() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "instrument_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
            pct: -10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let err = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )
    .expect_err("instrument-scoped horizon shocks should fail loudly");

    assert!(
        err.to_string().contains("instrument_price_pct_by_type")
            && err.to_string().contains("not supported by HorizonAnalysis"),
        "unexpected error: {err}"
    );
    Ok(())
}

// Buy EUR 256 for a fixed USD amount, with cash spot at par and both
// yield curves flat at zero. Contract rates 0.609375, 1 and 1.390625 fix
// USD 156, 256 and 356 respectively. A 1.953125% move in EURUSD changes
// the received leg by USD 5. These binary-exact quotes preserve the prior
// exact controls through the actual pricing, roll and attribution owners.
fn forward_inputs(contract_rate: f64) -> Result<(Arc<dyn Instrument>, MarketContext, Date)> {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_valuations::instruments::fx::{FxSpotBasis, fx_forward::FxForward};
    let start = date!(2025 - 01 - 15);
    let provider = Arc::new(SimpleFxProvider::new());
    provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.0)])?;
    let market = MarketContext::new()
        .insert_fx(FxMatrix::new(provider, None))
        .insert(DiscountCurve::flat(
            "USD-OIS",
            start,
            0.,
            DayCount::Act365F,
        )?)?
        .insert(DiscountCurve::flat(
            "EUR-OIS",
            start,
            0.,
            DayCount::Act365F,
        )?)?;
    let instrument: Arc<dyn Instrument> = Arc::new(
        FxForward::builder()
            .id("EURUSD".into())
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .maturity(date!(2027 - 01 - 15))
            .spot_basis(FxSpotBasis::Cash)
            .notional(Money::from((256_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .contract_rate(contract_rate)
            .attributes(Attributes::new())
            .build()?,
    );
    Ok((instrument, market, start))
}

#[test]
fn waterfall_requires_changed_active_sources_even_when_marks_are_equal() -> Result<()> {
    let (instrument, market, start) = forward_inputs(1.0)?;
    let scenario = ScenarioSpec {
        id: "fx-forward-matched-rates".into(),
        operations: ["EUR-OIS", "USD-OIS"]
            .into_iter()
            .map(|id| OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: id.into(),
                discount_curve_id: None,
                bp: 10.0,
            })
            .collect(),
        ..Default::default()
    };
    let price = |order| {
        compute_horizon_return(
            &instrument,
            &market,
            start,
            &scenario,
            horizon_controls(AttributionMethod::Waterfall(order), None),
            None,
        )
    };
    // EUR 256 received and USD 256 paid are identical in USD at unit spot
    // and matched discount factors, both before and after the common shock.
    let matched = price(vec![
        AttributionFactor::Carry,
        AttributionFactor::RatesCurves,
    ])?;
    assert_eq!(matched.get_initial_value(), Money::zero(Currency::USD));
    assert_eq!(matched.get_terminal_value(), Money::zero(Currency::USD));
    assert_eq!(
        matched.get_attribution().rates_curves_pnl,
        Money::zero(Currency::USD)
    );
    let missing = price(vec![AttributionFactor::Carry]).expect_err("rates stage required");
    assert!(
        missing.to_string().contains("omits changed RatesCurves"),
        "{missing}"
    );
    let mut wire = serde_json::to_value(matched.report()).expect("waterfall projection");
    for field in [
        "/controls/method/waterfall",
        "/attribution/meta/method/waterfall",
        "/attribution/waterfall_steps",
    ] {
        wire.pointer_mut(field)
            .expect("ordered factors")
            .as_array_mut()
            .expect("order")
            .truncate(1);
    }
    assert!(serde_json::from_value::<HorizonResult>(wire).is_err());
    Ok(())
}

fn forward_horizon(contract_rate: f64, pct: f64, end: &str) -> Result<HorizonResult> {
    use finstack_quant_core::money::fx::FxConversionPolicy;
    let (instrument, market, start) = forward_inputs(contract_rate)?;
    let scenario = ScenarioSpec {
        id: "fx-forward-hold".into(),
        operations: vec![
            OperationSpec::time_roll_forward(
                end,
                true,
                TimeRollMode::ExactDate,
                finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Preserve,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            ),
            OperationSpec::MarketFxPct {
                policy: FxConversionPolicy::CashflowDate,
                base: Currency::EUR,
                quote: Currency::USD,
                pct,
            },
        ],
        ..Default::default()
    };
    compute_horizon_return(
        &instrument,
        &market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )
}

#[test]
fn currency_mismatch_rejects_normalization_and_forged_reports() -> Result<()> {
    // SCENARIOS-015 requires one currency even when the resulting ratio
    // would look plausible. Retain the USD 100 and EUR 10 mismatch at
    // 30 and 365 days and reject each corrupted monetary assertion.
    for (end, date) in [
        ("2025-02-14", date!(2025 - 02 - 14)),
        ("2026-01-15", date!(2026 - 01 - 15)),
    ] {
        let error = normalize_horizon_return(
            Money::from((100_i64, Currency::USD)),
            Money::from((10_i64, Currency::EUR)),
            date!(2025 - 01 - 15),
            date,
        )
        .unwrap_err();
        assert!(matches!(
            error,
            finstack_quant_scenarios::Error::Core(
                finstack_quant_core::Error::CurrencyMismatch { .. }
            )
        ));
        let valid = forward_horizon(0.609375, 3.90625, end)?;
        assert_eq!(
            valid.get_initial_value(),
            Money::from((100_i64, Currency::USD))
        );
        assert_eq!(
            valid.get_terminal_value(),
            Money::from((110_i64, Currency::USD))
        );
        assert_eq!(
            valid.get_attribution().total_pnl,
            Money::from((10_i64, Currency::USD))
        );
        for field in ["total_pnl", "carry", "residual", "cross_factor_pnl"] {
            let mut wire = serde_json::to_value(valid.report()).unwrap();
            *wire
                .pointer_mut(&format!("/attribution/{field}/currency"))
                .unwrap() = serde_json::json!("EUR");
            assert!(
                serde_json::from_value::<HorizonResult>(wire).is_err(),
                "{field}"
            );
        }
    }
    Ok(())
}

#[test]
fn compare_lists_factor_contributions_per_result() -> Result<()> {
    let same = forward_horizon(0.609375, 3.90625, "2025-02-14")?;
    let no_capital = forward_horizon(1.0, 3.90625, "2025-02-14")?;
    let table = HorizonResult::compare([&same, &no_capital]).expect("compare");
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        table.column("total_pnl").map(|column| &column.data),
        Some(&TableColumnData::Float64(vec![10.0, 10.0])),
    );
    assert_eq!(
        table.column("total_return").map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![Some(0.1), None])),
    );
    assert_eq!(
        table.column("fx_contribution").map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![Some(0.1), None])),
    );
    assert_eq!(
        table
            .column("carry_contribution")
            .map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![Some(0.0), None])),
    );
    let names: Vec<&str> = table
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    let at = |name: &str| names.iter().position(|n| *n == name).expect(name);
    assert_eq!(at("carry_contribution"), at("horizon_days") + 1);
    assert_eq!(at("market_scalars_contribution") + 1, at("user_operations"));
    assert_eq!(same.to_table().expect("single").get_row_count(), 1);
    let table = no_capital.to_table()?;
    for field in [
        "total_return",
        "annualized_return",
        "carry_contribution",
        "cross_factor_contribution",
        "residual_contribution",
        "fx_translation_contribution",
    ] {
        assert_eq!(
            table.column(field).map(|column| &column.data),
            Some(&TableColumnData::NullableFloat64(vec![None])),
            "{field}"
        );
    }
    Ok(())
}

#[test]
fn negative_initial_value_has_no_sign_inverted_return() -> Result<()> {
    let gain_on_liability = forward_horizon(1.390625, 1.953125, "2025-02-14")?;
    assert_eq!(
        gain_on_liability.get_initial_value(),
        Money::from((-100_i64, Currency::USD))
    );
    assert_eq!(
        gain_on_liability.get_terminal_value(),
        Money::from((-95_i64, Currency::USD))
    );
    assert_eq!(
        gain_on_liability.get_attribution().total_pnl,
        Money::from((5_i64, Currency::USD))
    );
    assert_eq!(gain_on_liability.total_return(), None);
    assert_eq!(gain_on_liability.annualized_return(), None);
    assert_eq!(
        gain_on_liability.factor_contribution(&AttributionFactor::Carry),
        None
    );
    assert_eq!(
        gain_on_liability.factor_contribution(&AttributionFactor::Fx),
        None
    );
    assert!(
        gain_on_liability
            .to_string()
            .starts_with("Horizon Total Return: unavailable")
    );
    Ok(())
}

#[test]
fn zero_initial_value_has_undefined_return_even_with_pnl() -> Result<()> {
    for (pct, pnl) in [(0., 0_i64), (1.953125, 5), (-1.953125, -5)] {
        let result = forward_horizon(1.0, pct, "2025-02-14")?;
        assert_eq!(result.get_initial_value(), Money::zero(Currency::USD));
        assert_eq!(
            result.get_terminal_value(),
            Money::from((pnl, Currency::USD))
        );
        assert_eq!(
            result.get_attribution().total_pnl,
            Money::from((pnl, Currency::USD))
        );
        assert_eq!(result.total_return(), None);
        assert_eq!(result.factor_contribution(&AttributionFactor::Carry), None);
        assert_eq!(result.annualized_return(), None);
    }
    Ok(())
}

#[test]
fn summary_reports_the_accessor_values_and_undefined_returns() -> Result<()> {
    let result = forward_horizon(0.609375, 1.953125, "2025-02-14")?;
    assert_eq!(
        result.get_initial_value(),
        Money::from((100_i64, Currency::USD))
    );
    assert_eq!(
        result.get_terminal_value(),
        Money::from((105_i64, Currency::USD))
    );
    assert_eq!(
        result.get_attribution().total_pnl,
        Money::from((5_i64, Currency::USD))
    );
    let summary = result.summary();
    // 5% over 30 calendar days, annualized on a 365-day basis.
    assert_eq!(summary.total_return, Some(0.05));
    assert!((summary.annualized_return.unwrap() - 0.8105192164554333).abs() < 1e-12);
    assert_eq!(
        summary.factor_contributions[&AttributionFactor::Carry],
        Some(0.)
    );
    assert_eq!(
        summary.factor_contributions[&AttributionFactor::Fx],
        Some(0.05)
    );
    assert_eq!(summary.total_return, result.total_return());
    assert_eq!(summary.annualized_return, result.annualized_return());
    assert_eq!(summary.currency, Currency::USD);
    assert_eq!(summary.factor_contributions.len(), 9);
    assert_eq!(
        summary.factor_contributions[&AttributionFactor::Carry],
        result.factor_contribution(&AttributionFactor::Carry)
    );
    let no_capital = forward_horizon(1., 3.90625, "2025-02-14")?;
    let unavailable = no_capital.summary();
    assert_eq!(unavailable.total_return, None);
    assert_eq!(unavailable.annualized_return, None);

    let report = serde_json::to_value(result.report()).expect("serialize report");
    let plain = serde_json::to_value(&result).expect("serialize result");
    for (key, value) in plain.as_object().expect("object") {
        assert_eq!(&report[key], value, "flattened field {key}");
    }
    assert_eq!(report["summary"]["total_return"], serde_json::json!(0.05));
    assert!(report["summary"]["factor_contributions"]["carry"].is_number());
    Ok(())
}

/// An unknown calendar identifier must fail loudly at compute time rather
/// than silently degrading to an unadjusted roll.
#[test]
fn unknown_calendar_id_is_rejected() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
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
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let err = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(
            AttributionMethod::Parallel,
            Some("not_a_real_calendar".into()),
        ),
        None,
    )
    .expect_err("unknown calendar id should fail loudly");
    assert!(
        err.to_string().contains("not_a_real_calendar"),
        "error should name the bad calendar: {err}"
    );
    Ok(())
}

/// A named holiday calendar must actually reach the time-roll adapter: a
/// roll targeting a market holiday has to land past it.
#[test]
fn named_calendar_adjusts_horizon_past_a_holiday() -> Result<()> {
    // Thu 2025-06-19 (Juneteenth) is an NYSE holiday, and is the
    // unadjusted 1M target from Mon 2025-05-19.
    let as_of = date!(2025 - 05 - 19);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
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
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Weekends-only adjustment: 2025-06-19 is a Thursday, so no adjustment.
    let base = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    assert_eq!(base.get_horizon_days(), Some(31));

    let mut scenario = scenario;
    if let OperationSpec::TimeRollForward { roll_mode, .. } = &mut scenario.operations[0] {
        *roll_mode = TimeRollMode::ModifiedFollowing;
    }
    // NYSE: Juneteenth is a holiday, so ModifiedFollowing carries to Fri 06-20.
    let adjusted = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, Some("nyse".into())),
        None,
    )?;
    assert_eq!(
        adjusted.get_horizon_days(),
        Some(32),
        "NYSE calendar should push the horizon past Juneteenth"
    );
    Ok(())
}

/// Exactly a total loss annualizes to `-100%`; losses beyond initial
/// capital have no compounded annualized return.
#[test]
fn annualized_return_total_loss_returns_minus_one() -> Result<()> {
    let total_loss = forward_horizon(0.609375, -39.0625, "2025-02-14")?;
    assert_eq!(
        total_loss.get_initial_value(),
        Money::from((100_i64, Currency::USD))
    );
    assert_eq!(total_loss.get_terminal_value(), Money::zero(Currency::USD));
    assert_eq!(
        total_loss.get_attribution().total_pnl,
        Money::from((-100_i64, Currency::USD))
    );
    assert_eq!(total_loss.total_return(), Some(-1.0));
    assert_eq!(total_loss.annualized_return(), Some(-1.0));

    // A loss beyond initial capital has a negative accumulation factor
    // and cannot be annualized as a compounded capital return.
    let blown_up = forward_horizon(0.609375, -46.875, "2025-02-14")?;
    assert_eq!(
        blown_up.get_terminal_value(),
        Money::from((-20_i64, Currency::USD))
    );
    assert_eq!(
        blown_up.get_attribution().total_pnl,
        Money::from((-120_i64, Currency::USD))
    );
    assert_eq!(blown_up.total_return(), Some(-1.2));
    assert!(blown_up.annualized_return().is_none());
    Ok(())
}

#[test]
fn json_view_contains_canonical_returns_and_null_undefined_values() -> Result<()> {
    let result = forward_horizon(0.609375, 3.90625, "2026-01-15")?;
    let json = serde_json::to_value(result.report()).unwrap();
    assert_eq!(
        json["initial_value"],
        serde_json::to_value(result.get_initial_value()).unwrap()
    );
    assert_eq!(json["summary"]["total_return"], 0.1);
    assert!(
        (json["summary"]["annualized_return"]
            .as_f64()
            .expect("annual return")
            - 0.1)
            .abs()
            < 1e-12
    );
    let factors = json["summary"]["factor_contributions"]
        .as_object()
        .expect("factor map");
    assert_eq!(factors.len(), 9);
    assert_eq!(factors["carry"], 0.0);
    assert_eq!(factors["model_parameters"], 0.0);
    assert_eq!(factors["fx"], 0.1);

    for (strike, opening, closing) in [(1., 0_i64, 10_i64), (1.390625, -100, -90)] {
        let result = forward_horizon(strike, 3.90625, "2026-01-15")?;
        assert_eq!(
            result.get_initial_value(),
            Money::from((opening, Currency::USD))
        );
        assert_eq!(
            result.get_terminal_value(),
            Money::from((closing, Currency::USD))
        );
        assert_eq!(
            result.get_attribution().total_pnl,
            Money::from((10_i64, Currency::USD))
        );
        let json = serde_json::to_value(result.report()).unwrap();
        assert!(json["summary"]["total_return"].is_null());
        assert!(json["summary"]["annualized_return"].is_null());
        assert!(json["summary"]["factor_contributions"]["carry"].is_null());
        assert!(json["summary"]["factor_contributions"]["fx"].is_null());
    }
    let leveraged_loss = forward_horizon(0.609375, -85.9375, "2026-01-15")?;
    assert_eq!(
        leveraged_loss.get_terminal_value(),
        Money::from((-120_i64, Currency::USD))
    );
    assert_eq!(
        leveraged_loss.get_attribution().total_pnl,
        Money::from((-220_i64, Currency::USD))
    );
    let json = serde_json::to_value(leveraged_loss.report()).unwrap();
    assert_eq!(json["summary"]["total_return"], -2.2);
    assert!(json["summary"]["annualized_return"].is_null());
    Ok(())
}

#[test]
fn floating_horizon_materializes_crossed_fixing_for_all_methods() -> Result<()> {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let origin = date!(2025 - 01 - 02);
    let horizon = date!(2025 - 01 - 06);
    // Offline ACT/360 simple forwards from 3% continuously compounded
    // growth, 150 bp spread, quarterly cashflows, ModifiedFollowing payment dates
    // and Hagan-West USD discounts. Jan 2 issues have a one-day stub
    // paid Jan 3 using the full 91-day reset. Include the USD 125.31677245
    // projected or USD 250 published coupon in the return, excluding it
    // from the closing mark. Jan 6 starts use a 90-day reset on 87 days
    // of accrual. Allow microdollars for interpolation and rate roundoff.
    for (issue_date, after_release, fixing, opening, closing, ret) in [
        (
            origin,
            false,
            Some(0.030114038080667944),
            994014.0807485278,
            994440.0648004062,
            0.0005546207392852498,
        ),
        (
            date!(2025 - 01 - 03),
            false,
            Some(0.030112781778135755),
            993888.7813474961,
            994440.0648004061,
            0.0005546731820059403,
        ),
        (
            origin,
            true,
            Some(0.075),
            994138.7466924888,
            994440.0648004061,
            0.0005545685748107321,
        ),
        (
            horizon,
            false,
            None,
            993517.5582920077,
            994068.6358374443,
            0.0005546731820060824,
        ),
        (
            horizon,
            true,
            Some(0.030112781778135755),
            993517.5582920077,
            994068.6358374443,
            0.0005546731820060824,
        ),
    ] {
        let mut bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                id: "HORIZON-FRN".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 150.into(),
                issue_date,
                maturity: date!(2026 - 01 - 03),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            }, finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate)?;
        if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
            spec.rate_spec.reset_lag_days = 0;
        }
        // T+2 settles on Mon 2025-01-06 from Thu 2025-01-02 so the horizon-issued case
        // settles on issue_date without relying on silent pre-issue clamping (Rec 02 §1).
        if let Some(conv) = bond.settlement_convention.as_mut() {
            conv.settlement_days = 2;
        }
        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let mut market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(origin)
                    .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()?,
            )
            .expect("insert market curve")
            .insert(ForwardCurve::flat(
                "USD-SOFR-3M",
                origin,
                0.03,
                DayCount::Act360,
            )?)
            .expect("insert market curve");
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        let observations = if after_release {
            market = market.with_published_fixings(origin, vec!["USD-SOFR-3M".into()])?;
            vec![(origin, 0.075)]
        } else {
            vec![]
        };
        market.insert_series_mut(ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            observations,
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )?);
        let scenario = ScenarioSpec {
            id: "crossed-reset".into(),
            operations: vec![OperationSpec::TimeRollForward {
                period: "4D".into(),
                apply_shocks: false,
                roll_mode: TimeRollMode::CalendarDays,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            }],
            ..Default::default()
        };
        let mut fixing_market = market.clone();
        let mut inventory = vec![instrument.clone_box()];
        let mut ctx = ExecutionContext {
            market: &mut fixing_market,
            as_of: origin,
            model: None,
            instruments: Some(&mut inventory),
            calendar: None,
        };
        ScenarioEngine::default().apply(&scenario, &mut ctx)?;
        assert_eq!(ctx.as_of, horizon);
        match fixing {
            Some(expected) => {
                let actual = fixing_market
                    .get_series("FIXING:USD-SOFR-3M")?
                    .get_value_exact(issue_date)?;
                assert!(
                    (actual - expected).abs() < 1e-12,
                    "{issue_date}: {actual} vs {expected}"
                );
            }
            None => assert!(fixing_market.get_series("FIXING:USD-SOFR-3M")?.is_empty()),
        }

        for method in [
            AttributionMethod::Parallel,
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            AttributionMethod::MetricsBased,
            AttributionMethod::Taylor(Default::default()),
        ] {
            let result = compute_horizon_return(
                &instrument,
                &market,
                origin,
                &scenario,
                horizon_controls(method.clone(), None),
                None,
            )?;
            assert_eq!(result.get_horizon_days(), Some(4), "{method}");
            assert_eq!(result.get_initial_value().currency(), Currency::USD);
            assert_eq!(result.get_terminal_value().currency(), Currency::USD);
            assert!(
                (result.get_initial_value().amount() - opening).abs() < 1e-6,
                "{method} {issue_date}: opening {:?}",
                result.get_initial_value()
            );
            assert!(
                (result.get_terminal_value().amount() - closing).abs() < 1e-6,
                "{method} {issue_date}: closing {:?}",
                result.get_terminal_value()
            );
            assert!(
                (result.total_return().unwrap() - ret).abs() < 1e-12,
                "{method} {issue_date}: {}",
                result.total_return().unwrap()
            );
            assert!(
                result
                    .get_attribution()
                    .meta
                    .notes
                    .iter()
                    .all(|note| !note.contains("theta factor failed")),
                "{method}: {:?}",
                result.get_attribution().meta.notes
            );
            assert!(
                result.get_scenario_report().warnings.is_empty(),
                "{method}: {:?}",
                result.get_scenario_report().warnings
            );
        }
        assert_eq!(
            !market.get_series("FIXING:USD-SOFR-3M")?.is_empty(),
            after_release
        );
    }
    Ok(())
}

#[derive(Clone)]
struct CountingEndpoints {
    bond: Bond,
    origin: Date,
    initial_prices: Arc<std::sync::atomic::AtomicUsize>,
    all_prices: Arc<std::sync::atomic::AtomicUsize>,
}

impl finstack_quant_cashflows::CashflowScheduleSource for CountingEndpoints {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.bond.raw_cashflow_schedule(market, as_of)
    }
}

impl Instrument for CountingEndpoints {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.bond.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.bond.id()
    }
    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        self.bond.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.bond.default_model()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn attributes(&self) -> &Attributes {
        self.bond.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.bond.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        use std::sync::atomic::Ordering;
        if as_of == self.origin {
            self.initial_prices.fetch_add(1, Ordering::Relaxed);
        }
        self.all_prices.fetch_add(1, Ordering::Relaxed);
        self.bond.base_value(market, as_of)
    }
    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        metrics: &[finstack_quant_valuations::metrics::MetricId],
        options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<
        finstack_quant_valuations::results::ValuationResult,
        finstack_quant_valuations::pricer::PricingError,
    > {
        use std::sync::atomic::Ordering;
        // Count only PV requests. Advisory metric batches have separate work counters.
        if metrics.is_empty() {
            if as_of == self.origin {
                self.initial_prices.fetch_add(1, Ordering::Relaxed);
            }
            self.all_prices.fetch_add(1, Ordering::Relaxed);
        }
        self.bond
            .price_with_metrics(market, as_of, metrics, options)
    }
    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use std::sync::atomic::Ordering;
        if as_of == self.origin {
            self.initial_prices.fetch_add(1, Ordering::Relaxed);
        }
        self.all_prices.fetch_add(1, Ordering::Relaxed);
        self.bond.base_value_raw_with_currency(market, as_of)
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        self.bond.market_dependencies()
    }
}

#[test]
fn horizon_prices_each_endpoint_once() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let origin = date!(2025 - 01 - 15);
    let initial_prices = Arc::new(AtomicUsize::new(0));
    let all_prices = Arc::new(AtomicUsize::new(0));
    let instrument: Arc<dyn Instrument> = Arc::new(CountingEndpoints {
        bond: fixed_bond(origin)?,
        origin,
        initial_prices: Arc::clone(&initial_prices),
        all_prices: Arc::clone(&all_prices),
    });
    let scenario = ScenarioSpec {
        id: "count-endpoints".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        ..Default::default()
    };
    let result = compute_horizon_return(
        &instrument,
        &test_market(origin)?,
        origin,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    // The observer counts calls and delegates pricing and cashflows to
    // the standard bond. Condition the USD 5 and 105 cashflows on the
    // 31-day Hagan-West discount, with rounding error only.
    assert!((result.get_initial_value().amount() - 104.65).abs() < 1e-10);
    assert!((result.get_terminal_value().amount() - 104.80566039703997).abs() < 1e-10);
    // One opening endpoint, then the closing endpoint, carry, and rates
    // restore at T1. Horizon analysis should reuse both endpoint prices.
    assert_eq!(initial_prices.load(Ordering::Relaxed), 1);
    assert_eq!(all_prices.load(Ordering::Relaxed), 4);
    Ok(())
}

#[test]
fn annualized_return_preserves_tiny_moves_and_near_wipeout_in_decimal() {
    // Tiny positive PnL preserves precision rather than collapsing 1 + tr to 1.0.
    let start = date!(2025 - 01 - 15);
    let tiny = normalize_horizon_return(
        Money::from((100_i64, Currency::USD)),
        Money::from_decimal_str("0.0000000000000001", Currency::USD).expect("decimal pnl"),
        start,
        date!(2026 - 01 - 15),
    )
    .unwrap();
    let tiny_ann = tiny.annualized_return.expect("finite tiny return");
    assert!(
        (tiny_ann - 1e-18).abs() <= 1e-30,
        "expected ~1e-18 annualized return, got {tiny_ann}"
    );

    // USD 0.01 remains. Its one-year decimal return rounds to a false
    // -100% in binary64. SCENARIOS-015 §6 requires a calculation failure.
    let initial = Money::from_decimal_str("10000000000000000", Currency::USD).expect("decimal iv");
    let pnl = Money::from_decimal_str("-9999999999999999.99", Currency::USD).expect("decimal pnl");
    let error = normalize_horizon_return(initial, pnl, start, date!(2026 - 01 - 15)).unwrap_err();
    assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Computation);
    assert!(error.to_string().contains("collapsed positive growth"));

    // Independently computed offline: (1e-18)^(365/7300) - 1 = (1e-18)^0.05 - 1.
    // 2045-01-10 is 7,300 civil days after 2025-01-15.
    let expected = -0.8741074588205833_f64;
    let near_ann = normalize_horizon_return(initial, pnl, start, date!(2045 - 01 - 10))
        .unwrap()
        .annualized_return
        .expect("20-year annualized near-wipeout is representable");
    assert!(
        (near_ann - expected).abs() <= 1e-12,
        "expected {expected}, got {near_ann}"
    );
}

/// The explanation lists every non-zero attribution bucket, including the
/// cross-factor term, so its lines add up to the total P&L.
#[test]
fn display_reconciles_cross_factor_to_total() {
    // These literal inputs exercise the public explanation formatter only.
    // Reconcile them through production residual calculation. The full
    // HorizonResult display is checked on a repriced option with interactions.
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let mut pnl = PnlAttribution::new(
        usd(-44_208),
        "TEST",
        date!(2025 - 01 - 15),
        date!(2025 - 04 - 15),
        AttributionMethod::Parallel,
    );
    pnl.pv_t0 = Some(usd(1_000_000));
    pnl.pv_t1 = Some(usd(955_792));
    pnl.carry = usd(2_000);
    pnl.rates_curves_pnl = usd(-30_000);
    pnl.credit_curves_pnl = usd(-15_014);
    pnl.cross_factor_pnl = usd(-1_194);
    pnl.cross_factor_detail = Some(finstack_quant_attribution::CrossFactorDetail {
        total: usd(-1_194),
        by_pair: [("Rates×Credit".into(), usd(-1_194))].into(),
    });
    pnl.compute_residual().unwrap();
    assert_eq!(pnl.residual, Money::zero(Currency::USD));
    let text = pnl.explain(false);

    for line in [
        "Total P&L: USD -44208.00",
        "Carry: USD 2000.00",
        "Rates Curves: USD -30000.00",
        "Credit Curves: USD -15014.00",
        "Cross-Factor: USD -1194.00",
        "Residual: USD 0.00",
    ] {
        assert!(text.contains(line), "missing {line:?} in:\n{text}");
    }
    assert!(!text.contains("Vol:"), "zero buckets stay hidden:\n{text}");
}

#[test]
fn breakeven_rate_move_zeroes_the_horizon_pnl() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;
    let hold = ScenarioSpec {
        id: "hold".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let shift = |bp: f64| OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp,
    };

    // One month of carry against a rate rise: the same hold with +50 bp loses
    // (combined_time_roll_and_shock), so the breakeven lies between 0 and 50 bp.
    let breakeven = horizon_breakeven(
        &instrument,
        &market,
        as_of,
        &hold,
        &shift(50.0),
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    assert!(
        breakeven.get_shift_bp() > 0.0 && breakeven.get_shift_bp() < 50.0,
        "{}",
        breakeven.get_shift_bp()
    );
    assert!(
        breakeven
            .get_result()
            .get_attribution()
            .total_pnl
            .amount()
            .abs()
            < 1e-6,
        "{}",
        breakeven.get_result().get_attribution().total_pnl
    );
    assert_eq!(breakeven.get_result().get_horizon_days(), Some(33));
    // First Hagan-West interval at u = 33/365 gives D33 = 0.9984187895809258876.
    // Offline 80-digit Newton solve of
    // 4.90 exp(-b * 332/3_650_000) + 99.75 exp(-b * 697/3_650_000) = 104.65 D33.
    // The accepted solver tolerance is in bp, separate from the USD bound above.
    assert!((breakeven.get_shift_bp() - 8.495311311323775).abs() <= 1e-6);
    let mut wire = serde_json::to_value(&breakeven).expect("breakeven report");
    let restored: finstack_quant_scenarios::HorizonBreakeven =
        serde_json::from_value(wire.clone()).expect("valid solved curve action");
    assert!((restored.get_shift_bp() - 8.495311311323775).abs() <= 1e-6);
    wire["shift_bp"] = serde_json::json!(999.0);
    let err = serde_json::from_value::<finstack_quant_scenarios::HorizonBreakeven>(wire)
        .expect_err("999 bp is not the delivered move");
    assert!(
        err.to_string()
            .contains("final direct parallel curve action")
    );

    // A falling rate only adds to the carry: no breakeven below zero.
    assert!(
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            &hold,
            &shift(-50.0),
            horizon_controls(AttributionMethod::Parallel, None),
            None
        )
        .is_err()
    );
    // Only a parallel curve move can be solved for.
    let roll = OperationSpec::TimeRollForward {
        period: "1M".into(),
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
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            &hold,
            &roll,
            horizon_controls(AttributionMethod::Parallel, None),
            None
        )
        .is_err()
    );
    assert!(
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            &hold,
            &shift(0.0),
            horizon_controls(AttributionMethod::Parallel, None),
            None
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn breakeven_reserves_template_identity_and_keeps_the_selected_blocks() -> Result<()> {
    use finstack_quant_scenarios::{HorizonBreakeven, build_template_component, compose_scenarios};
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let mut market = test_market(as_of)?;
    market.insert_equity_quote("SPX", 100.0, Currency::USD)?;
    market.insert_equity_quote("RTY", 80.0, Currency::USD)?;
    let equity = build_template_component("gfc_2008", "gfc_2008_equity")?;
    let shift = OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp: 100.0,
    };
    let solve = |spec: &ScenarioSpec| {
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            spec,
            &shift,
            horizon_controls(AttributionMethod::Parallel, None),
            None,
        )
    };
    let err = solve(&equity).expect_err("an appended move changes a registered scenario");
    assert!(
        err.to_string()
            .contains("compose_scenarios with a distinct scenario ID")
    );
    let trial = compose_scenarios("bond-gfc-rate-root", vec![equity])?;
    let solved = solve(&trial)?;
    let restored: HorizonBreakeven =
        serde_json::from_value(serde_json::to_value(&solved).expect("serialize zero endpoint"))
            .expect("valid zero endpoint");
    // Same-day fixed cashflows have no SPX or RTY exposure. Without a rate
    // change the opening and closing USD amounts coincide exactly.
    for breakeven in [solved, restored] {
        assert_eq!(breakeven.get_shift_bp(), 0.0);
        let result = breakeven.get_result();
        assert_eq!(
            result.get_attribution().total_pnl,
            Money::zero(Currency::USD)
        );
        let report = result.get_scenario_report();
        assert_eq!(report.scenario_id, "bond-gfc-rate-root");
        assert_eq!(report.template_lineage[0].components, ["gfc_2008_equity"]);
        assert_eq!(report.user_operations, 3);
        assert!(matches!(
            &report.actions[2].curve.as_ref().expect("zero shift").request,
            OperationSpec::CurveParallelBp { bp: 0.0, curve_kind: CurveKind::Discount, curve_id, .. }
                if curve_id.as_str() == "USD-OIS"
        ));
    }
    Ok(())
}

#[test]
fn breakeven_restore_requires_an_appended_direct_parallel_shift() -> Result<()> {
    use finstack_quant_scenarios::HorizonBreakeven;
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let mut market = test_market(as_of)?;
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Rates/USD")
            .targets([MarketDataTarget::DiscountCurve("USD-OIS".into())])
            .build()?,
    );
    let shift = OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        bp: 10.0,
        discount_curve_id: None,
    };
    // Each underlying horizon is valid. None can be the solver's final trial.
    for (operations, shift_bp) in [
        (vec![], 999.0),
        (vec![shift.clone(), shift], 10.0),
        (
            vec![OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::Discount,
                target: HierarchyTarget {
                    path: vec!["Rates".into()],
                    tag_filter: None,
                },
                bp: 10.0,
                discount_curve_id: None,
            }],
            10.0,
        ),
    ] {
        let result = compute_horizon_return(
            &instrument,
            &market,
            as_of,
            &ScenarioSpec {
                id: "direct-horizon".into(),
                operations,
                ..Default::default()
            },
            horizon_controls(AttributionMethod::Parallel, None),
            None,
        )?;
        let forged = serde_json::json!({ "shift_bp": shift_bp, "result": result });
        let err = serde_json::from_value::<HorizonBreakeven>(forged)
            .expect_err("a horizon without an eligible final move is not a breakeven");
        assert!(
            err.to_string()
                .contains("final direct parallel curve action"),
            "{err}"
        );
    }
    Ok(())
}

/// The breakeven is the size of one move on an otherwise fixed horizon, so a
/// scenario that already moves the searched curve in parallel, by name or
/// through the hierarchy, or stops at the roll, is refused with the reason.
#[test]
fn horizon_breakeven_refuses_a_scenario_that_fixes_or_skips_the_move() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let mut market = test_market(as_of)?;
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Rates/USD")
            .targets([MarketDataTarget::DiscountCurve("USD-OIS".into())])
            .build()?,
    );
    let roll = |apply_shocks: bool| OperationSpec::TimeRollForward {
        period: "1M".into(),
        apply_shocks,
        roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
        policy: finstack_quant_scenarios::TimeRollPolicy {
            fixings: finstack_quant_scenarios::RollFixings::Project,
            volatility: finstack_quant_scenarios::RollVolatility::Preserve,
            carry: false,
            hazard_rolls: vec![],
        },
    };
    let shift = |bp: f64| OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp,
    };
    let message = |operations: Vec<OperationSpec>| {
        let scenario = ScenarioSpec {
            id: "hold".into(),
            operations,
            ..Default::default()
        };
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            &scenario,
            &shift(50.0),
            horizon_controls(AttributionMethod::Parallel, None),
            None,
        )
        .expect_err("the scenario cannot be solved for this shift")
        .to_string()
    };

    let already_shifted = message(vec![roll(true), shift(20.0)]);
    assert!(
        already_shifted.contains("already shifts") && already_shifted.contains("USD-OIS"),
        "{already_shifted}"
    );
    let shifted_by_hierarchy = message(vec![OperationSpec::HierarchyCurveParallelBp {
        curve_kind: CurveKind::Discount,
        target: HierarchyTarget {
            path: vec!["Rates".into()],
            tag_filter: None,
        },
        bp: 20.0,
        discount_curve_id: None,
    }]);
    assert!(
        shifted_by_hierarchy.contains("already shifts") && shifted_by_hierarchy.contains("USD-OIS"),
        "{shifted_by_hierarchy}"
    );
    let roll_only = message(vec![roll(false)]);
    assert!(roll_only.contains("apply_shocks"), "{roll_only}");
    Ok(())
}

#[test]
fn horizon_breakeven_to_table_prepends_shift_bp() -> Result<()> {
    use finstack_quant_core::table::TableColumnData;

    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;
    let scenario = ScenarioSpec {
        id: "hold".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "3M".into(),
            apply_shocks: true,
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
    let shift = OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp: 200.0,
    };
    let breakeven = horizon_breakeven(
        &instrument,
        &market,
        as_of,
        &scenario,
        &shift,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )?;
    let table = breakeven.to_table()?;
    let result_table = breakeven.get_result().to_table()?;
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(table.get_columns()[0].name, "shift_bp");
    assert!(matches!(
        &table.get_columns()[0].data,
        TableColumnData::Float64(values) if values.len() == 1 && (values[0] - breakeven.get_shift_bp()).abs() == 0.0
    ));
    let tail_names: Vec<&str> = table.get_columns()[1..]
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    let result_names: Vec<&str> = result_table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(tail_names, result_names);
    Ok(())
}

// Existing method-specific native and percentage budgets in the attribution
// owner, expressed as fractions at the horizon boundary.
fn horizon_controls(
    method: AttributionMethod,
    calendar_id: Option<String>,
) -> finstack_quant_scenarios::HorizonControls {
    let (residual_abs, residual_fraction) = match method {
        AttributionMethod::Parallel => (1.0, 0.001),
        AttributionMethod::Waterfall(_) => (0.01, 0.00001),
        AttributionMethod::MetricsBased => (10.0, 0.01),
        AttributionMethod::Taylor(_) => (10.0, 0.05),
    };
    finstack_quant_scenarios::HorizonControls {
        method,
        model: None,
        execution_policy: finstack_quant_attribution::ExecutionPolicy::Parallel,
        full_cross_attribution: false,
        residual_abs,
        residual_fraction,
        calendar_id,
    }
}
