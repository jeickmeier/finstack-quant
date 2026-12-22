//! Schema examples for DCF, LBO, WACC and corporate analysis contracts.

use super::fixtures::{
    SENIOR_BOND, appraisal, corporate_cut, corporate_dcf_request, corporate_model, date, dcf_cut,
    dcf_inputs, dcf_projection, dcf_run, usd, without_timing,
};
use crate::analysis::{
    CorporateAnalysis, CorporateAnalysisOptions, CorporateCreditRequest, CreditMeasure,
    DcfDistributionResult, DcfDriver, DcfGoalSeekSpec, DcfOptions, DcfRateShocks,
    DcfSensitivityGridSpec, DcfSensitivityShocks, DcfTarget, DcfTerminalShocks, LboAcquisition,
    LboDebtFunding, LboEarnings, LboEarningsBasis, LboFunding, LboRequest, LboResult,
    TerminalFcffBasis, WaccInputs, dcf_goal_seek, dcf_sensitivity_grid, dcf_sensitivity_on_results,
    evaluate_dcf_from_results, evaluate_dcf_monte_carlo, evaluate_lbo, run_corporate_analysis,
    wacc,
};
use crate::analysis::{ScenarioDefinition, ScenarioSet, evaluate_dcf_scenarios};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::schema::example;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::builtins::{NodeSelection, NonFiniteCheck};
use finstack_quant_statements::checks::{BuiltinCheckSpec, CheckSuiteSpec};
use finstack_quant_statements::evaluator::{
    Evaluator, MonteCarloConfig, MonteCarloContext, ObservationCutoff,
};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec};
use rust_decimal::Decimal;
use serde_json::Value;

// --- Corporate DCF -------------------------------------------------------

/// The 2024 year-end cut, observed through the valuation date, in USD.
pub(super) fn statement_valuation_cut_examples() -> Result<Vec<Value>> {
    example(&dcf_cut()?)
}

/// A one-year horizon whose terminal value grows an authored 100 USD FCFF.
pub(super) fn dcf_projection_examples() -> Result<Vec<Value>> {
    example(&dcf_projection()?)
}

/// Both terminal bases: an authored annual amount and the trailing forecast year.
pub(super) fn terminal_fcff_basis_examples() -> Result<Vec<Value>> {
    let mut examples = example(&TerminalFcffBasis::Authored {
        amount: Money::from((100_i64, Currency::USD)),
    })?;
    examples.extend(example(&TerminalFcffBasis::TrailingAdditive)?);
    Ok(examples)
}

/// A 10% WACC, 2% Gordon growth and 50 USD net debt on the `ufcf` node.
pub(super) fn dcf_inputs_examples() -> Result<Vec<Value>> {
    example(&dcf_inputs())
}

/// Mid-year discounting with a share count, accepted by a DCF run.
pub(super) fn dcf_options_examples() -> Result<Vec<Value>> {
    let (model, results, mut request) = dcf_run()?;
    request.options = DcfOptions {
        mid_year_convention: true,
        shares_outstanding: Some(10.0),
        ..DcfOptions::default()
    };
    evaluate_dcf_from_results(&model, &results, &request)?;
    example(&request.options)
}

/// The complete request the DCF examples price.
pub(super) fn corporate_dcf_request_examples() -> Result<Vec<Value>> {
    let (model, results, request) = dcf_run()?;
    evaluate_dcf_from_results(&model, &results, &request)?;
    example(&request)
}

/// One-point WACC and stable-growth shocks in each direction.
fn sensitivity_shocks() -> DcfSensitivityShocks {
    let point = DcfRateShocks {
        low: DecimalWire(Decimal::new(1, 2)),
        high: DecimalWire(Decimal::new(1, 2)),
    };
    DcfSensitivityShocks {
        wacc: point,
        terminal: DcfTerminalShocks::StableGrowth(point),
    }
}

/// One-point WACC and stable-growth shocks in each direction.
pub(super) fn dcf_sensitivity_shocks_examples() -> Result<Vec<Value>> {
    example(&sensitivity_shocks())
}

/// Ranked shocks; 3% growth exceeds the 2.5% ceiling and stays unavailable.
pub(super) fn dcf_shock_report_examples() -> Result<Vec<Value>> {
    let (model, results, request) = dcf_run()?;
    example(&dcf_sensitivity_on_results(
        &model,
        &results,
        &request,
        &sensitivity_shocks(),
    )?)
}

/// Two WACC levels against three stable-growth levels.
fn grid_axes() -> DcfSensitivityGridSpec {
    DcfSensitivityGridSpec {
        wacc_values: vec![0.09, 0.11],
        terminal_values: vec![0.01, 0.02, 0.03],
    }
}

/// Two WACC levels against three stable-growth levels.
pub(super) fn dcf_sensitivity_grid_spec_examples() -> Result<Vec<Value>> {
    example(&grid_axes())
}

/// The repriced grid; the 3% growth column exceeds the ceiling.
pub(super) fn dcf_sensitivity_grid_result_examples() -> Result<Vec<Value>> {
    let (model, results, request) = dcf_run()?;
    example(&dcf_sensitivity_grid(
        &model,
        &results,
        &request,
        &grid_axes(),
    )?)
}

/// Solve stable growth for an equity value of 1,200 USD.
fn goal_seek_spec() -> Result<DcfGoalSeekSpec> {
    Ok(DcfGoalSeekSpec {
        driver: DcfDriver::TerminalGrowth,
        target: DcfTarget::EquityValue,
        target_value: AmountOrScalar::Amount(usd(1_200.0)?),
        target_tolerance: AmountOrScalar::Amount(usd(0.01)?),
        driver_tolerance: 1e-10,
        max_iterations: 100,
        search: None,
    })
}

/// Solve stable growth for an equity value of 1,200 USD.
pub(super) fn dcf_goal_seek_spec_examples() -> Result<Vec<Value>> {
    example(&goal_seek_spec()?)
}

/// The solved 2.0% growth rate and the valuation at that rate.
pub(super) fn dcf_goal_seek_result_examples() -> Result<Vec<Value>> {
    let (model, _, request) = dcf_run()?;
    example(&dcf_goal_seek(&model, &request, &goal_seek_spec()?, None)?)
}

/// Three seeded statement paths repriced at the baseline DCF terms.
pub(super) fn dcf_distribution_result_examples() -> Result<Vec<Value>> {
    let (model, results, request) = dcf_run()?;
    let market = MarketContext::new();
    let context = MonteCarloContext {
        market: &market,
        as_of: request.cut.as_of,
        cutoff: ObservationCutoff::Through(request.cut.observed_through),
    };
    let config = MonteCarloConfig {
        n_paths: 3,
        seed: 7,
        metrics: vec!["ufcf".to_owned()],
        percentiles: vec![0.10, 0.90],
        include_path_data: true,
        undefined_base_as_tail: false,
    };
    let paths = Evaluator::new().evaluate_monte_carlo(&model, &config, Some(context))?;
    let distribution: DcfDistributionResult =
        evaluate_dcf_monte_carlo(&model, &results, &paths, &request)?;
    example(&distribution)
}

/// The DCF run valued as authored (`base`) and with its `ufcf` forecast
/// raised to 120 USD (`upside`).
pub(super) fn dcf_scenario_results_examples() -> Result<Vec<Value>> {
    let (model, _, request) = dcf_run()?;
    let mut upside = ScenarioDefinition::default();
    upside.overrides.insert(
        "ufcf".to_owned(),
        AmountOrScalar::Amount(Money::from((120_i64, Currency::USD))),
    );
    let scenarios = ScenarioSet {
        scenarios: [
            ("base".to_owned(), ScenarioDefinition::default()),
            ("upside".to_owned(), upside),
        ]
        .into_iter()
        .collect(),
    };
    example(&evaluate_dcf_scenarios(&model, &scenarios, &request, None)?)
}

/// A 60/40 equity/debt mix at 10% equity cost and 6% pre-tax debt cost.
pub(super) fn wacc_inputs_examples() -> Result<Vec<Value>> {
    let inputs = WaccInputs {
        equity_weight: DecimalWire(Decimal::new(6, 1)),
        cost_of_equity: 0.10,
        debt_weight: DecimalWire(Decimal::new(4, 1)),
        cost_of_debt: 0.06,
        tax_rate: 0.25,
    };
    wacc(&inputs)?;
    example(&inputs)
}

// --- LBO -----------------------------------------------------------------

/// An 8x entry at the 2025 close, exiting at 9x 2028 EBITDA.
fn lbo_inputs() -> Result<(FinancialModelSpec, LboRequest)> {
    let entry = PeriodId::annual(2025)?;
    let exit = PeriodId::annual(2028)?;
    let close = date(2025, 12, 31)?;
    let mut builder = ModelBuilder::new("dated-buyout");
    builder.periods("2025..2028", Some("2025"))?;
    builder.with_meta("currency", serde_json::json!("USD"));
    builder.source_snapshot("actuals-2025-12-31");
    builder.value_money("ebitda", &[(entry, usd(100.0)?), (exit, usd(120.0)?)]);
    builder.availability_dates("ebitda", &[(entry, close)])?;
    builder.value_money("total_debt", &[(exit, usd(440.0)?)]);
    builder.value_money("cash", &[(exit, usd(40.0)?)]);
    let model = builder.build()?;
    let earnings = |period, multiple: i64| LboEarnings {
        node: "ebitda".into(),
        period,
        multiple: DecimalWire(Decimal::from(multiple)),
        basis: LboEarningsBasis::AsObserved,
    };
    let request = LboRequest {
        cut: crate::analysis::StatementValuationCut {
            as_of: close,
            observed_through: close,
            currency: Currency::USD,
        },
        exit_valuation_date: date(2028, 12, 31)?,
        entry: earnings(entry, 8),
        funding: LboFunding {
            date: close,
            acquisition: LboAcquisition::CashFreeDebtFree,
            transaction_fees: usd(20.0)?,
            closing_credits: usd(0.0)?,
            debt: vec![LboDebtFunding {
                name: "term".into(),
                cash_proceeds: usd(500.0)?,
                opening_face: usd(520.0)?,
            }],
            sponsor_commitment: Some(usd(320.0)?),
        },
        exit: earnings(exit, 9),
        exit_claims_node: None,
        interim_distributions_node: None,
        include_waterfall_equity_distributions: false,
        checks: None,
    };
    Ok((model, request))
}

fn lbo_result() -> Result<LboResult> {
    let (model, request) = lbo_inputs()?;
    Ok(evaluate_lbo(&model, &request, None)?)
}

/// A fully funded 8x-in, 9x-out buyout of a 100 USD EBITDA business.
pub(super) fn lbo_request_examples() -> Result<Vec<Value>> {
    example(&lbo_inputs()?.1)
}

/// The buyout's reconciled sources and uses and sponsor returns.
pub(super) fn lbo_result_examples() -> Result<Vec<Value>> {
    example(&lbo_result()?)
}

/// Entry earnings: observed 2025 EBITDA at 8x.
pub(super) fn lbo_earnings_examples() -> Result<Vec<Value>> {
    example(&lbo_inputs()?.1.entry)
}

/// A term loan raising 500 USD of cash against 520 USD of opening face.
pub(super) fn lbo_debt_funding_examples() -> Result<Vec<Value>> {
    let (_, request) = lbo_inputs()?;
    super::fixtures::first(&request.funding.debt, "LBO debt funding")
}

/// Closing sources and uses with a 320 USD sponsor commitment.
pub(super) fn lbo_funding_examples() -> Result<Vec<Value>> {
    example(&lbo_inputs()?.1.funding)
}

/// The reconciled funding with no gap.
pub(super) fn lbo_funding_result_examples() -> Result<Vec<Value>> {
    example(&lbo_result()?.funding)
}

/// The 2028 exit bridge with sized and funded returns.
pub(super) fn lbo_exit_bridge_examples() -> Result<Vec<Value>> {
    example(&lbo_result()?.exit)
}

// --- Corporate analysis --------------------------------------------------

/// Q1-Q2 loan-to-value on the senior bond against a matched appraisal.
fn credit_request() -> Result<CorporateCreditRequest> {
    Ok(CorporateCreditRequest {
        borrowing_id: SENIOR_BOND.to_owned(),
        periods: vec![PeriodId::quarter(2025, 1)?, PeriodId::quarter(2025, 2)?],
        measures: vec![CreditMeasure::LoanToValue],
        cfads_node: None,
        earnings_node: None,
        recognized_interest_node: None,
        cash_fees_node: None,
        reference_values: vec![appraisal()?],
    })
}

/// DCF, senior-bond loan-to-value and a non-finite check on one dated run.
fn analysis_options() -> Result<CorporateAnalysisOptions> {
    Ok(CorporateAnalysisOptions {
        dcf: Some(corporate_dcf_request()?),
        cut: Some(corporate_cut()?),
        credit: vec![credit_request()?],
        check_suite: Some(CheckSuiteSpec {
            name: "corporate".to_owned(),
            description: None,
            builtin_checks: vec![BuiltinCheckSpec::NonFinite(NonFiniteCheck {
                nodes: NodeSelection::all(),
            })],
            formula_checks: Vec::new(),
            config: Default::default(),
        }),
    })
}

/// The statement, equity and credit views of the corporate fixture.
pub(super) fn corporate_analysis() -> Result<CorporateAnalysis> {
    let mut analysis = run_corporate_analysis(
        corporate_model()?,
        analysis_options()?,
        Some(MarketContext::new()),
    )?;
    analysis.statement = without_timing(analysis.statement);
    Ok(analysis)
}

/// DCF, senior-bond loan-to-value and a non-finite check on one dated run.
pub(super) fn corporate_analysis_options_examples() -> Result<Vec<Value>> {
    example(&analysis_options()?)
}

/// The statement, equity and credit views of the corporate fixture.
pub(super) fn corporate_analysis_examples() -> Result<Vec<Value>> {
    example(&corporate_analysis()?)
}
