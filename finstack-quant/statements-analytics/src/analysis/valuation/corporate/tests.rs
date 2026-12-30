use super::dcf::{evaluate_dcf, evaluate_dcf_from_results, resolve_exit_multiple_metric};
use super::path::evaluate_dcf_monte_carlo;
use super::sensitivity::{
    DcfMultipleShocks, DcfRateShocks, DcfSensitivityEndpoint, DcfSensitivityGridSpec,
    DcfSensitivityShocks, DcfTerminalShocks, dcf_sensitivity_grid, dcf_sensitivity_on_results,
    evaluate_dcf_with_sensitivity,
};
use super::types::{
    CorporateDcfRequest, CorporateValuationResult, DcfInputs, DcfOptions, DcfProjection,
    TerminalFcffBasis,
};
use super::wacc::{WaccInputs, wacc};
use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::equity::dcf_equity::{
    TerminalValueSpec, ValuationDiscounts,
};

fn request(
    model: &FinancialModelSpec,
    inputs: DcfInputs,
    options: DcfOptions,
) -> CorporateDcfRequest {
    let as_of = model.periods[0].get_start();
    let terminal_date = model
        .periods
        .last()
        .unwrap()
        .get_end()
        .previous_day()
        .unwrap();
    let normalized_annual_fcff = match inputs.terminal_value {
        TerminalValueSpec::ExitMultiple { .. } => None,
        _ => Some(TerminalFcffBasis::TrailingAdditive),
    };
    CorporateDcfRequest {
        cut: StatementValuationCut {
            as_of,
            observed_through: as_of,
            currency: Currency::USD,
        },
        inputs,
        projection: DcfProjection {
            terminal_date,
            normalized_annual_fcff,
            forward_remainder_node: None,
            stable_growth_ceiling: None,
        },
        options,
    }
}

#[test]
fn dated_dcf_matches_independent_value_and_rejects_another_cut() {
    use time::macros::date;

    let as_of = date!(2024 - 12 - 31);
    let forecast = PeriodId::annual(2025).unwrap();
    let mut builder = ModelBuilder::new("dated-dcf-pin");
    builder.periods("2025..2025", None).unwrap();
    builder.value_money("ufcf", &[(forecast, Money::from((100_i64, Currency::USD)))]);
    builder.with_meta("currency", serde_json::json!("USD"));
    builder.source_snapshot("authored-forecast-2024-12-31");
    let model = builder.build().unwrap();
    let mut request = CorporateDcfRequest {
        cut: StatementValuationCut {
            as_of,
            observed_through: as_of,
            currency: Currency::USD,
        },
        inputs: DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            },
            ufcf_node: "ufcf".to_string(),
            net_debt_override: Some(50.0),
        },
        projection: DcfProjection {
            terminal_date: date!(2026 - 01 - 01),
            normalized_annual_fcff: Some(TerminalFcffBasis::Authored {
                amount: Money::from((100_i64, Currency::USD)),
            }),
            forward_remainder_node: None,
            stable_growth_ceiling: None,
        },
        options: DcfOptions::default(),
    };
    let results = request.cut.evaluate(&model, None).unwrap();
    let direct = evaluate_dcf(&model, &request, None).unwrap();
    let reused = evaluate_dcf_from_results(&model, &results, &request).unwrap();
    assert_eq!(direct.enterprise_value, reused.enterprise_value);
    assert!((reused.enterprise_value.amount() - 1_249.78).abs() < 0.005);
    assert!((reused.equity_value.amount() - 1_199.78).abs() < 0.005);
    request.projection.stable_growth_ceiling = Some(0.025);
    let points = dcf_sensitivity_grid(
        &model,
        &results,
        &request,
        &DcfSensitivityGridSpec {
            wacc_values: vec![0.09, 0.11],
            terminal_values: vec![0.01, 0.02, 0.03],
        },
    )
    .unwrap();
    assert_eq!(points.cells.len(), 2);
    assert!(points.cells.iter().all(|row| row.len() == 3));
    assert!(matches!(
        points.cells[0][2],
        DcfSensitivityEndpoint::Unavailable { level: 0.03, .. }
    ));
    let DcfSensitivityEndpoint::Priced { change, .. } = points.cells[0][1] else {
        panic!("admitted 9% WACC and 2% terminal growth must price");
    };
    assert!((change.amount() - 178.56).abs() < 0.02);

    let shock = DcfRateShocks {
        low: DecimalWire("0.01".parse().unwrap()),
        high: DecimalWire("0.01".parse().unwrap()),
    };
    let shocks = DcfSensitivityShocks {
        wacc: shock,
        terminal: DcfTerminalShocks::StableGrowth(shock),
    };
    let sensitivity = dcf_sensitivity_on_results(&model, &results, &request, &shocks).unwrap();
    let (baseline, combined) =
        evaluate_dcf_with_sensitivity(&model, &request, &shocks, None).unwrap();
    assert_eq!(baseline.enterprise_value, reused.enterprise_value);
    assert_eq!(combined.unwrap(), sensitivity);
    assert_eq!(sensitivity.pairs[0].parameter_id, "wacc");
    let growth = &sensitivity.pairs[1];
    let DcfSensitivityEndpoint::Priced { level, change, .. } = growth.low else {
        panic!("the admitted opposite terminal endpoint must price");
    };
    assert!((level - 0.01).abs() < 1e-15);
    assert!((change.amount() + 138.86).abs() < 0.02);
    assert!(matches!(
        growth.high,
        DcfSensitivityEndpoint::Unavailable { .. }
    ));

    use finstack_quant_statements::evaluator::{
        MonteCarloConfig, MonteCarloContext, ObservationCutoff,
    };
    let market = MarketContext::new();
    let context = Some(MonteCarloContext {
        market: &market,
        as_of,
        cutoff: ObservationCutoff::Through(as_of),
    });
    let config = MonteCarloConfig {
        n_paths: 3,
        seed: 7,
        metrics: vec!["ufcf".to_owned()],
        percentiles: vec![0.10, 0.90],
        include_path_data: true,
        undefined_base_as_tail: false,
    };
    let paths = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, context)
        .unwrap();
    let distribution = evaluate_dcf_monte_carlo(&model, &results, &paths, &request).unwrap();
    assert_eq!(distribution.paths.len(), 3);
    assert!(
        distribution
            .paths
            .iter()
            .all(|path| path.enterprise_value == reused.enterprise_value)
    );
    assert!(
        distribution
            .quantiles
            .iter()
            .all(|point| point.equity_value == reused.equity_value)
    );
    let no_paths = Evaluator::new()
        .evaluate_monte_carlo(
            &model,
            &MonteCarloConfig {
                include_path_data: false,
                ..config
            },
            context,
        )
        .unwrap();
    assert!(evaluate_dcf_monte_carlo(&model, &results, &no_paths, &request).is_err());
    request.cut.observed_through = date!(2024 - 12 - 30);
    assert!(evaluate_dcf_from_results(&model, &results, &request).is_err());
}

/// `DcfOptions` is the host input for DCF options: a partial document
/// fills the rest from `Default`, and an unknown key is rejected.
#[test]
fn dcf_options_partial_json_fills_defaults() {
    let options: DcfOptions = serde_json::from_str(r#"{"exit_multiple_metric_node": "ebitda"}"#)
        .expect("partial options parse");
    assert_eq!(options.exit_multiple_metric_node.as_deref(), Some("ebitda"));
    assert!(!options.mid_year_convention);
    assert!(options.equity_bridge.is_none());

    let empty: DcfOptions = serde_json::from_str("{}").expect("empty options parse");
    assert!(empty.exit_multiple_metric_node.is_none());
    for name in [
        "wacc_sensitivity_bump",
        "wacc_denominator_epsilon",
        "max_stable_growth_rate",
        "exit_multiple_bump",
    ] {
        let json = format!(r#"{{"{name}":0.1}}"#);
        assert!(serde_json::from_str::<DcfOptions>(&json).is_err());
    }
}

#[test]
fn evaluate_dcf_requires_explicit_currency_metadata() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("dcf-missing-currency");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder_1.value(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::amount(100_000.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::amount(110_000.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder_1.value(
            "total_debt",
            &[(
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(50_000.0),
            )],
        );
        model_builder_1.value(
            "cash",
            &[(
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(10_000.0),
            )],
        );
        model_builder_1.source_snapshot("authored-dcf-fixture");
        model_builder_1.build().expect("valid model")
    };

    let result = evaluate_dcf(
        &model,
        &request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: 0.02,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: None,
            },
            DcfOptions::default(),
        ),
        None,
    );
    assert!(result.is_err(), "currency metadata must be explicit");
}

#[test]
fn evaluate_dcf_requires_balance_sheet_inputs_without_override() {
    let model = {
        let mut model_builder_1 = ModelBuilder::new("dcf-missing-balance-sheet");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder_1.value(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::amount(100_000.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::amount(110_000.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder_1.with_meta("currency", serde_json::json!("USD"));
        model_builder_1.source_snapshot("authored-dcf-fixture");
        model_builder_1.build().expect("valid model")
    };

    let mut request = request(
        &model,
        DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            },
            ufcf_node: "ufcf".to_string(),
            net_debt_override: None,
        },
        DcfOptions::default(),
    );
    request.projection.normalized_annual_fcff = Some(TerminalFcffBasis::Authored {
        amount: Money::from((210_000_i64, Currency::USD)),
    });
    let error = evaluate_dcf(&model, &request, None).unwrap_err();
    assert!(error.to_string().contains("No balance-sheet period"));
}

#[test]
fn valuation_discount_reconciles_the_equity_bridge() {
    let model = sensitivity_model();
    let gordon = || TerminalValueSpec::GordonGrowth {
        stable_growth_rate: 0.02,
    };
    let plain = evaluate_dcf(
        &model,
        &request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: gordon(),
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(200.0),
            },
            DcfOptions::default(),
        ),
        None,
    )
    .expect("plain DCF");
    assert_eq!(plain.valuation_discount.amount(), 0.0);

    let discounted = evaluate_dcf(
        &model,
        &request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: gordon(),
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(200.0),
            },
            DcfOptions {
                valuation_discounts: Some(ValuationDiscounts {
                    dlom: Some(0.25),
                    ..ValuationDiscounts::default()
                }),
                ..DcfOptions::default()
            },
        ),
        None,
    )
    .expect("discounted DCF");
    // As of Jan 1, 2025: ACT/365.25 annual receipts of 100, 110 and
    // 120 plus the 1,530 Gordon terminal, 200 debt, 25% equity haircut.
    for value in [&plain, &discounted] {
        assert!((value.enterprise_value.amount() - 1422.1190804457965).abs() < 0.01);
        assert_eq!(value.net_debt.amount(), 200.0);
        assert_eq!(
            value.equity_bridge.as_ref().unwrap().net_adjustment(),
            200.0
        );
    }
    assert!((plain.equity_value.amount() - 1222.1190804457965).abs() < 0.01);
    assert!((discounted.valuation_discount.amount() - 305.5297701114491).abs() < 0.01);
    assert!((discounted.equity_value.amount() - 916.5893103343474).abs() < 0.01);
}

/// The exported working reproduces every reported DCF number: rows sum to
/// the explicit PV, explicit plus terminal PV is EV, the terminal PV is the
/// undiscounted terminal value over its compounding, and the bridge nets
/// to net debt.
#[test]
fn dcf_detail_reconciles_to_enterprise_and_equity_value() {
    let model = sensitivity_model();
    // Independent ACT/365.25 worksheet. Receipt days 364/729/1094,
    // midpoint days 182/547/912. Terminal value remains at day 1094.
    // Tolerances cover binary64 rounding and currency reporting to cents.
    use time::macros::date;
    let dates = [
        date!(2025 - 12 - 31),
        date!(2026 - 12 - 31),
        date!(2027 - 12 - 31),
    ];
    for (mid_year_convention, rows, explicit, enterprise, equity) in [
        (
            false,
            [
                (
                    100.0,
                    0.9965776865160849,
                    0.909387485924007,
                    90.9387485924007,
                ),
                (
                    110.0,
                    1.995893223819302,
                    0.8267698299091351,
                    90.94468129000485,
                ),
                (
                    120.0,
                    2.9952087611225187,
                    0.7516579700384187,
                    90.19895640461024,
                ),
            ],
            272.08238628701577,
            1422.1190804457965,
            1222.1190804457965,
        ),
        (
            true,
            [
                (
                    100.0,
                    0.49828884325804246,
                    0.9536181027665147,
                    95.36181027665147,
                ),
                (
                    110.0,
                    1.4976043805612593,
                    0.8669821047971052,
                    95.36803152768158,
                ),
                (
                    120.0,
                    2.4969199178644765,
                    0.7882169684675708,
                    94.5860362161085,
                ),
            ],
            285.3158780204416,
            1435.352572179222,
            1235.352572179222,
        ),
    ] {
        let result = evaluate_dcf(
            &model,
            &request(
                &model,
                DcfInputs {
                    wacc: 0.10,
                    terminal_value: TerminalValueSpec::GordonGrowth {
                        stable_growth_rate: 0.02,
                    },
                    ufcf_node: "ufcf".to_string(),
                    net_debt_override: Some(200.0),
                },
                DcfOptions {
                    mid_year_convention,
                    ..DcfOptions::default()
                },
            ),
            None,
        )
        .expect("DCF");
        let wacc = result.wacc.expect("wacc");
        assert_eq!(wacc, 0.10);
        let dcf = result.dcf_instrument.as_ref().expect("instrument");
        assert_eq!(result.periods.len(), 3);
        assert_eq!(dcf.flows.len(), 3);
        for (i, (flow, years, factor, pv)) in rows.into_iter().enumerate() {
            let row = &result.periods[i];
            assert_eq!(row.date, dates[i]);
            assert_eq!(dcf.flows[i].0, dates[i]);
            assert_eq!(row.free_cash_flow, flow);
            assert_eq!(dcf.flows[i].1.amount(), flow);
            assert!((row.discount_years - years).abs() < 1e-15);
            assert!((row.discount_factor - factor).abs() < 1e-15);
            assert!((row.present_value - pv).abs() < 1e-9);
        }
        assert!((dcf.calculate_pv_explicit_flows().unwrap() - explicit).abs() < 1e-12);
        assert!((result.pv_explicit.unwrap().amount() - explicit).abs() < 0.01);
        assert!((result.enterprise_value.amount() - enterprise).abs() < 0.01);
        assert!((result.terminal_value.unwrap().amount() - 1530.0).abs() < 0.01);
        assert!((result.terminal_discount_years.unwrap() - 2.9952087611225187).abs() < 1e-15);
        assert!((result.terminal_value_pv.amount() - 1150.0366941587806).abs() < 0.01);

        // A flat net-debt override is reported as gross debt, zero cash.
        let bridge = result.equity_bridge.as_ref().expect("bridge");
        assert_eq!((bridge.total_debt, bridge.cash), (200.0, 0.0));
        assert_eq!(result.net_debt.amount(), 200.0);
        assert_eq!(bridge.net_adjustment(), 200.0);
        assert!((result.equity_value.amount() - equity).abs() < 0.01);

        // The detail crosses the wire; the instrument does not.
        let json = serde_json::to_string(&result).expect("serialize");
        let back: CorporateValuationResult = serde_json::from_str(&json).expect("round trip");
        assert_eq!(back.periods, result.periods);
        assert_eq!(back.pv_explicit, result.pv_explicit);
        assert_eq!(back.terminal_value, result.terminal_value);
        assert!(back.dcf_instrument.is_none());
    }
}

/// JSON written before the DCF detail fields existed still loads.
#[test]
fn corporate_valuation_result_reads_json_without_detail() {
    let legacy = r#"{"equity_value":{"amount":"90","currency":"USD"},
        "enterprise_value":{"amount":"100","currency":"USD"},
        "net_debt":{"amount":"10","currency":"USD"},
        "other_equity_claims":{"amount":"0","currency":"USD"},
        "valuation_discount":{"amount":"0","currency":"USD"},
        "terminal_value_pv":{"amount":"60","currency":"USD"},
        "equity_value_per_share":null,"diluted_shares":null}"#;
    let result: CorporateValuationResult = serde_json::from_str(legacy).expect("legacy");
    assert!(result.periods.is_empty());
    assert!(result.pv_explicit.is_none() && result.equity_bridge.is_none());
}

fn sensitivity_model() -> FinancialModelSpec {
    {
        let mut model_builder_1 = ModelBuilder::new("dcf-sensitivity");
        model_builder_1
            .periods("2025..2027", None)
            .expect("valid periods");
        model_builder_1.value_money(
            "ufcf",
            &[
                (
                    PeriodId::annual(2025).expect("valid annual period"),
                    Money::from((100_i64, Currency::USD)),
                ),
                (
                    PeriodId::annual(2026).expect("valid annual period"),
                    Money::from((110_i64, Currency::USD)),
                ),
                (
                    PeriodId::annual(2027).expect("valid annual period"),
                    Money::from((120_i64, Currency::USD)),
                ),
            ],
        );
        model_builder_1.with_meta("currency", serde_json::json!("USD"));
        model_builder_1.source_snapshot("authored-dcf-fixture");
        model_builder_1.build().expect("valid model")
    }
}

fn shock_value(
    wacc: f64,
    terminal_value: TerminalValueSpec,
    shocks: DcfSensitivityShocks,
) -> super::sensitivity::DcfShockReport {
    let model = sensitivity_model();
    let request = request(
        &model,
        DcfInputs {
            wacc,
            terminal_value,
            ufcf_node: "ufcf".to_owned(),
            net_debt_override: Some(0.0),
        },
        DcfOptions::default(),
    );
    let results = request.cut.evaluate(&model, None).unwrap();
    dcf_sensitivity_on_results(&model, &results, &request, &shocks).unwrap()
}

fn rate_shock(distance: &str) -> DcfRateShocks {
    let distance = DecimalWire(distance.parse().unwrap());
    DcfRateShocks {
        low: distance,
        high: distance,
    }
}

fn priced_change(endpoint: &DcfSensitivityEndpoint) -> f64 {
    let DcfSensitivityEndpoint::Priced { change, .. } = endpoint else {
        panic!("endpoint should price: {endpoint:?}");
    };
    change.amount()
}

#[test]
fn dcf_shocks_rank_wacc_and_growth_as_enterprise_value_deltas() {
    let rate = rate_shock("0.01");
    let result = shock_value(
        0.10,
        TerminalValueSpec::GordonGrowth {
            stable_growth_rate: 0.02,
        },
        DcfSensitivityShocks {
            wacc: rate,
            terminal: DcfTerminalShocks::StableGrowth(rate),
        },
    );
    assert_eq!(result.pairs.len(), 2);
    assert_eq!(result.baseline_enterprise_value.currency(), Currency::USD);
    // Same annual worksheet as the detail test. Revalued at 9/11%
    // WACC or 1/3% growth, each change in USD to within one cent.
    assert!((result.baseline_enterprise_value.amount() - 1422.1190804457965).abs() < 0.01);
    let wacc = &result.pairs[0];
    let growth = &result.pairs[1];
    assert_eq!(wacc.parameter_id, "wacc");
    assert_eq!(growth.parameter_id, "terminal_growth");
    assert!((priced_change(&wacc.low) - 205.7445459458704).abs() < 0.01);
    assert!((priced_change(&wacc.high) + 159.9755934388104).abs() < 0.01);
    assert!((priced_change(&growth.low) + 137.80396117371038).abs() < 0.01);
    assert!((priced_change(&growth.high) - 177.17652150905587).abs() < 0.01);
}

#[test]
fn dcf_shocks_record_unavailable_endpoints_and_preserve_the_opposite_direction() {
    let rate = rate_shock("0.03");
    let result = shock_value(
        0.06,
        TerminalValueSpec::GordonGrowth {
            stable_growth_rate: 0.055,
        },
        DcfSensitivityShocks {
            wacc: rate,
            terminal: DcfTerminalShocks::StableGrowth(rate),
        },
    );
    let wacc = result
        .pairs
        .iter()
        .find(|pair| pair.parameter_id == "wacc")
        .unwrap();
    assert!(
        matches!(wacc.low, DcfSensitivityEndpoint::Unavailable { level, .. } if (level - 0.03).abs() < 1e-12)
    );
    assert!((result.baseline_enterprise_value.amount() - 21558.160134815433).abs() < 0.01);
    assert!((priced_change(&wacc.high) + 18486.82063479694).abs() < 0.01);
    let growth = result
        .pairs
        .iter()
        .find(|pair| pair.parameter_id == "terminal_growth")
        .unwrap();
    assert!((priced_change(&growth.low) + 18313.610279390705).abs() < 0.01);
    assert!(
        matches!(growth.high, DcfSensitivityEndpoint::Unavailable { level, .. } if (level - 0.085).abs() < 1e-12)
    );

    let table = result.to_table().expect("valid table");
    table.validate().unwrap();
    assert_eq!(table.get_row_count(), 4);
    use finstack_quant_core::table::TableColumnData;
    let TableColumnData::NullableFloat64(changes) = &table.column("change").unwrap().data else {
        panic!("shock change must export as a float like the grid");
    };
    assert_eq!(changes.iter().filter(|value| value.is_none()).count(), 2);
    let TableColumnData::NullableString(reasons) = &table.column("reason").unwrap().data else {
        panic!("shock reason must export as text");
    };
    for (change, reason) in changes.iter().zip(reasons) {
        assert_ne!(change.is_some(), reason.is_some());
    }
}

#[test]
fn dcf_shocks_the_exit_multiple() {
    let distance = DecimalWire("1".parse().unwrap());
    let result = shock_value(
        0.10,
        TerminalValueSpec::ExitMultiple {
            terminal_metric: Some(150.0),
            multiple: 8.0,
        },
        DcfSensitivityShocks {
            wacc: rate_shock("0.01"),
            terminal: DcfTerminalShocks::ExitMultiple(DcfMultipleShocks::Absolute {
                low: distance,
                high: distance,
            }),
        },
    );
    assert_eq!(result.pairs.len(), 2);
    // Terminal proceeds of 1,050, 1,200 and 1,350 on day 1094.
    assert!((result.baseline_enterprise_value.amount() - 1174.0719503331184).abs() < 0.01);
    let exit = &result.pairs[0];
    let wacc = &result.pairs[1];
    assert_eq!(exit.parameter_id, "exit_multiple");
    assert_eq!(wacc.parameter_id, "wacc");
    assert!((priced_change(&exit.low) + 112.74869550576295).abs() < 0.01);
    assert!((priced_change(&exit.high) - 112.74869550576295).abs() < 0.01);
    assert!((priced_change(&wacc.low) - 30.018942516728657).abs() < 0.01);
    assert!((priced_change(&wacc.high) + 28.977595881962998).abs() < 0.01);
}

fn inputs(
    equity_weight: &str,
    cost_of_equity: f64,
    debt_weight: &str,
    cost_of_debt: f64,
    tax_rate: f64,
) -> WaccInputs {
    WaccInputs {
        equity_weight: DecimalWire(equity_weight.parse().expect("equity fraction")),
        cost_of_equity,
        debt_weight: DecimalWire(debt_weight.parse().expect("debt fraction")),
        cost_of_debt,
        tax_rate,
    }
}

#[test]
fn wacc_blends_equity_and_after_tax_debt() {
    // 0.6 * 0.115 + 0.4 * 0.06 * 0.75 = 0.069 + 0.018 = 0.087
    let rate = wacc(&inputs("0.6", 0.115, "0.4", 0.06, 0.25)).expect("valid inputs");
    assert!((rate - 0.087).abs() < 1e-12, "{rate}");

    // An all-equity firm prices at the cost of equity.
    let unlevered = wacc(&inputs("1.0", 0.115, "0.0", 0.06, 0.25)).expect("valid inputs");
    assert!((unlevered - 0.115).abs() < 1e-12, "{unlevered}");

    // A zero tax rate removes the shield.
    let untaxed = wacc(&inputs("0.6", 0.115, "0.4", 0.06, 0.0)).expect("valid inputs");
    assert!((untaxed - 0.093).abs() < 1e-12, "{untaxed}");
}

#[test]
fn wacc_rejects_invalid_weights_and_rates() {
    assert!(
        wacc(&inputs("0.6", 0.115, "0.3", 0.06, 0.25)).is_err(),
        "weights must sum to 1"
    );
    assert!(
        wacc(&inputs("1.2", 0.115, "-0.2", 0.06, 0.25)).is_err(),
        "weights must be non-negative"
    );
    assert!(
        wacc(&inputs("0.6", 0.115, "0.4", 0.06, 1.5)).is_err(),
        "tax rate must be in [0, 1]"
    );
    assert!(
        wacc(&inputs("0.6", f64::NAN, "0.4", 0.06, 0.25)).is_err(),
        "inputs must be finite"
    );
}

#[test]
fn wacc_checks_exact_complements_and_component_cost_domains() {
    assert!(
        wacc(&inputs(
            "0.6000000000000000000000000001",
            0.115,
            "0.4",
            0.06,
            0.25
        ))
        .is_err()
    );
    assert!(
        wacc(&inputs(
            "0.6000000000000000000000000001",
            0.115,
            "0.3999999999999999999999999999",
            0.06,
            0.25
        ))
        .is_ok()
    );
    assert!(wacc(&inputs("1", 0.1, "0", -1.0, 0.25)).is_err());
}

fn exit_multiple_model() -> FinancialModelSpec {
    {
        let mut model_builder_1 = ModelBuilder::new("exit-multiple-node");
        model_builder_1
            .periods("2025..2027", None)
            .expect("valid periods");
        model_builder_1.value_money(
            "ufcf",
            &[
                (
                    PeriodId::annual(2025).expect("valid annual period"),
                    Money::from((100_i64, Currency::USD)),
                ),
                (
                    PeriodId::annual(2026).expect("valid annual period"),
                    Money::from((110_i64, Currency::USD)),
                ),
                (
                    PeriodId::annual(2027).expect("valid annual period"),
                    Money::from((120_i64, Currency::USD)),
                ),
            ],
        );
        model_builder_1.value(
            "ebitda",
            &[
                (
                    PeriodId::annual(2025).expect("valid annual period"),
                    AmountOrScalar::amount(100.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::annual(2026).expect("valid annual period"),
                    AmountOrScalar::amount(125.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::annual(2027).expect("valid annual period"),
                    AmountOrScalar::amount(150.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder_1.with_meta("currency", serde_json::json!("USD"));
        model_builder_1.source_snapshot("authored-dcf-fixture");
        model_builder_1.build().expect("valid model")
    }
}

#[test]
fn exit_multiple_metric_node_uses_last_forecast_period() {
    let model = exit_multiple_model();
    let options = DcfOptions {
        exit_multiple_metric_node: Some("ebitda".into()),
        ..Default::default()
    };
    let result = evaluate_dcf(
        &model,
        &request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::ExitMultiple {
                    // Explicit metric is ignored when the node is set.
                    terminal_metric: None,
                    multiple: 8.0,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            options,
        ),
        None,
    )
    .expect("DCF evaluation");

    let dcf = result.dcf_instrument.expect("instrument");
    let tv = dcf.calculate_terminal_value().expect("terminal value");
    assert!(
        (tv - 1_200.0).abs() < 1e-9,
        "last-forecast EBITDA 150 × 8x must yield TV 1200, got {tv}"
    );
}

#[test]
fn exit_multiple_metric_node_reports_the_implied_multiple() {
    let model = exit_multiple_model();
    let options = DcfOptions {
        exit_multiple_metric_node: Some("ebitda".into()),
        ..Default::default()
    };
    let inputs = |terminal_value| DcfInputs {
        wacc: 0.10,
        terminal_value,
        ufcf_node: "ufcf".to_string(),
        net_debt_override: Some(0.0),
    };
    // An exit-multiple terminal implies its own multiple: 1,200 / 150 = 8.
    let exit = evaluate_dcf(
        &model,
        &request(
            &model,
            inputs(TerminalValueSpec::ExitMultiple {
                terminal_metric: None,
                multiple: 8.0,
            }),
            options.clone(),
        ),
        None,
    )
    .expect("DCF evaluation");
    assert!((exit.implied_exit_multiple.expect("elected node") - 8.0).abs() < 1e-12);
    // A Gordon terminal reports terminal value over the same EBITDA of 150.
    let gordon = evaluate_dcf(
        &model,
        &request(
            &model,
            inputs(TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            }),
            options,
        ),
        None,
    )
    .expect("DCF evaluation");
    let tv = gordon.terminal_value.expect("terminal value").amount();
    assert_eq!(gordon.implied_exit_multiple, Some(tv / 150.0));
    let plain = evaluate_dcf(
        &model,
        &request(
            &model,
            inputs(TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            }),
            DcfOptions::default(),
        ),
        None,
    )
    .expect("DCF evaluation");
    assert_eq!(plain.implied_exit_multiple, None);
}

#[test]
fn exit_multiple_metric_requires_complete_trailing_year() {
    use finstack_quant_core::dates::{FiscalConfig, build_fiscal_periods, build_periods};
    for plan in [
        build_periods("2024Q1..Q4", Some("2024Q2")).unwrap(),
        build_fiscal_periods(
            "FY2024Q1..FY2024Q4",
            FiscalConfig::new(3, 1).unwrap(),
            Some("FY2024Q2"),
        )
        .unwrap(),
    ] {
        let vals: Vec<_> = plan
            .iter()
            .zip([10., 20., 30., 40.])
            .map(|(p, amount)| {
                (
                    p.get_id(),
                    AmountOrScalar::amount(amount, Currency::USD).unwrap(),
                )
            })
            .collect();
        let mut model = {
            let mut model_builder_1 = ModelBuilder::new("ltm");
            model_builder_1.periods_explicit(plan).unwrap();
            model_builder_1.value("ebitda", &vals);
            model_builder_1.with_meta("currency", serde_json::json!("USD"));
            model_builder_1.build().unwrap()
        };
        let results = Evaluator::new().evaluate(&model).unwrap();
        let terminal = TerminalValueSpec::ExitMultiple {
            terminal_metric: Some(999.),
            multiple: 8.,
        };
        let resolved =
            resolve_exit_multiple_metric(&model, &results, terminal.clone(), Some("ebitda"))
                .unwrap();
        let TerminalValueSpec::ExitMultiple {
            terminal_metric, ..
        } = resolved
        else {
            unreachable!()
        };
        assert_eq!(terminal_metric, Some(100.));
        model.periods = finstack_quant_core::dates::PeriodPlan::new(
            model.periods.get_calendar(),
            model.periods[1..].to_vec(),
        )
        .unwrap();
        assert!(
            resolve_exit_multiple_metric(&model, &results, terminal.clone(), Some("ebitda"))
                .is_err()
        );
        assert!(resolve_exit_multiple_metric(&model, &results, terminal, None).is_ok());
        for bad in [0.0, -5.0, f64::NAN] {
            let unset = TerminalValueSpec::ExitMultiple {
                terminal_metric: Some(bad),
                multiple: 8.,
            };
            assert!(
                resolve_exit_multiple_metric(&model, &results, unset, None).is_err(),
                "terminal_metric {bad} without a metric node must be rejected"
            );
        }
    }
}

#[test]
fn exit_multiple_metric_node_missing_errors() {
    let model = exit_multiple_model();
    let options = DcfOptions {
        exit_multiple_metric_node: Some("missing_ebitda".into()),
        ..Default::default()
    };
    let result = evaluate_dcf(
        &model,
        &request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::ExitMultiple {
                    terminal_metric: Some(150.0),
                    multiple: 8.0,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            options,
        ),
        None,
    );
    assert!(
        result.is_err(),
        "missing exit-multiple metric node must fail"
    );
}

#[test]
fn exit_multiple_explicit_metric_used_when_node_is_none() {
    let model = exit_multiple_model();
    let result = evaluate_dcf(
        &model,
        &request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::ExitMultiple {
                    terminal_metric: Some(150.0),
                    multiple: 8.0,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
        ),
        None,
    )
    .expect("DCF evaluation");

    let dcf = result.dcf_instrument.expect("instrument");
    let tv = dcf.calculate_terminal_value().expect("terminal value");
    assert!(
        (tv - 1_200.0).abs() < 1e-9,
        "explicit metric 150 × 8 = 1200, got {tv}"
    );
}

#[test]
fn dcf_scenarios_value_each_overridden_model_like_a_direct_dcf() {
    use crate::analysis::{ScenarioDefinition, ScenarioSet, evaluate_dcf_scenarios};
    use finstack_quant_core::table::TableColumnData;
    use time::macros::date;

    let as_of = date!(2024 - 12 - 31);
    let forecast = PeriodId::annual(2025).unwrap();
    let build = |ufcf: i64| {
        let mut builder = ModelBuilder::new("dated-dcf-pin");
        builder.periods("2025..2025", None).unwrap();
        builder.value_money("ufcf", &[(forecast, Money::from((ufcf, Currency::USD)))]);
        builder.with_meta("currency", serde_json::json!("USD"));
        builder.source_snapshot("authored-forecast-2024-12-31");
        builder.build().unwrap()
    };
    let model = build(100);
    let request = CorporateDcfRequest {
        cut: StatementValuationCut {
            as_of,
            observed_through: as_of,
            currency: Currency::USD,
        },
        inputs: DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            },
            ufcf_node: "ufcf".to_string(),
            net_debt_override: Some(50.0),
        },
        projection: DcfProjection {
            terminal_date: date!(2026 - 01 - 01),
            normalized_annual_fcff: Some(TerminalFcffBasis::Authored {
                amount: Money::from((100_i64, Currency::USD)),
            }),
            forward_remainder_node: None,
            stable_growth_ceiling: None,
        },
        options: DcfOptions::default(),
    };
    let mut upside = ScenarioDefinition::default();
    upside.overrides.insert(
        "ufcf".into(),
        AmountOrScalar::Amount(Money::from((120_i64, Currency::USD))),
    );
    let scenarios = ScenarioSet {
        scenarios: [
            ("base".to_string(), ScenarioDefinition::default()),
            ("upside".to_string(), upside),
        ]
        .into_iter()
        .collect(),
    };
    let results = evaluate_dcf_scenarios(&model, &scenarios, &request, None).unwrap();
    let base = evaluate_dcf(&model, &request, None).unwrap();
    let upside = evaluate_dcf(&build(120), &request, None).unwrap();
    assert_eq!(
        results.names(),
        vec!["base".to_string(), "upside".to_string()]
    );
    assert_eq!(
        results.get("base").unwrap().enterprise_value,
        base.enterprise_value
    );
    assert_eq!(
        results.get("upside").unwrap().equity_value,
        upside.equity_value
    );

    let table = results.to_table().unwrap();
    assert_eq!(
        table.column("equity_value").unwrap().data,
        TableColumnData::Float64(vec![
            base.equity_value.amount(),
            upside.equity_value.amount()
        ])
    );
    assert_eq!(
        table.column("currency").unwrap().data,
        TableColumnData::String(vec!["USD".into(), "USD".into()])
    );
    assert!(
        evaluate_dcf_scenarios(
            &model,
            &ScenarioSet {
                scenarios: Default::default()
            },
            &request,
            None
        )
        .is_err()
    );
}
