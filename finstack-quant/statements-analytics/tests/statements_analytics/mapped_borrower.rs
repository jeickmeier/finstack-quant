//! A borrower's statements, imported through a source mapping, run through
//! every consumer of the standard line items with no node argument.
#![allow(clippy::expect_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{CheckOutcome, CheckReport, DatedOpening};
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec};
use finstack_quant_statements_analytics::analysis::{
    CreditPolicy, CreditScoringModel, LboAcquisition, LboDebtFunding, LboEarnings,
    LboEarningsBasis, LboFunding, LboRequest, StatementValuationCut, ThreeStatementPolicy,
    credit_assessment, credit_underwriting_checks, evaluate_lbo, score_statement,
    three_statement_checks,
};
use time::macros::date;

const YEARS: [&str; 4] = ["FY24", "FY25", "FY26", "FY27"];

fn year(year: i32) -> PeriodId {
    PeriodId::annual(year).expect("valid year")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money")
}

fn rows(rows: &[(&'static str, [f64; 4])]) -> Vec<(&'static str, Vec<Option<f64>>)> {
    rows.iter()
        .map(|(label, values)| (*label, values.iter().copied().map(Some).collect()))
        .collect()
}

/// Four years of a borrower's three statements, in its own labels, with costs
/// and cash outflows reported as negatives. The statements articulate:
/// retained earnings opened at 110 and cash at 90.
fn source() -> SourceTable {
    let income = SourceTable::from_rows(
        "income",
        &YEARS,
        &rows(&[
            ("Net sales", [1000.0, 1100.0, 1200.0, 1300.0]),
            ("Adjusted EBITDA", [200.0, 220.0, 240.0, 260.0]),
            ("Depreciation", [-50.0, -50.0, -50.0, -50.0]),
            ("Operating profit", [150.0, 170.0, 190.0, 210.0]),
            ("Finance costs", [-40.0, -40.0, -40.0, -40.0]),
            ("Taxation", [-30.0, -35.0, -40.0, -45.0]),
            ("Profit for the year", [80.0, 95.0, 110.0, 125.0]),
        ]),
    )
    .expect("income");
    let balance = SourceTable::from_rows(
        "balance",
        &YEARS,
        &rows(&[
            ("Cash at bank", [100.0, 120.0, 150.0, 190.0]),
            ("Trade debtors", [150.0, 160.0, 170.0, 180.0]),
            ("Stocks", [100.0, 105.0, 110.0, 115.0]),
            ("Current assets", [350.0, 385.0, 430.0, 485.0]),
            ("Tangible fixed assets", [500.0, 520.0, 540.0, 560.0]),
            ("Total assets", [850.0, 905.0, 970.0, 1045.0]),
            ("Trade creditors", [80.0, 85.0, 90.0, 95.0]),
            ("Current liabilities", [80.0, 85.0, 90.0, 95.0]),
            ("Borrowings", [500.0, 480.0, 460.0, 440.0]),
            ("Total liabilities", [580.0, 565.0, 550.0, 535.0]),
            ("Profit and loss reserve", [170.0, 240.0, 320.0, 410.0]),
            ("Shareholders' funds", [270.0, 340.0, 420.0, 510.0]),
        ]),
    )
    .expect("balance");
    let cash_flow = SourceTable::from_rows(
        "cash_flow",
        &YEARS,
        &rows(&[
            ("Working capital movement", [-10.0, -10.0, -10.0, -10.0]),
            ("Operating cash flow", [120.0, 135.0, 150.0, 165.0]),
            ("Purchase of fixed assets", [-70.0, -70.0, -70.0, -70.0]),
            ("Investing cash flow", [-70.0, -70.0, -70.0, -70.0]),
            ("Dividends paid", [-20.0, -25.0, -30.0, -35.0]),
            ("Financing cash flow", [-40.0, -45.0, -50.0, -55.0]),
        ]),
    )
    .expect("cash flow");
    income
        .append(balance)
        .expect("distinct sections")
        .append(cash_flow)
        .expect("distinct sections")
}

fn mapping() -> SourceMapping {
    SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "currency": "USD", "available_on": "2026-03-31",
             "columns": [ { "header": "FY24", "period": "2024", "available_on": "2025-03-31" },
                          { "header": "FY25", "period": "2025" },
                          { "header": "FY26", "period": "2026" }, { "header": "FY27", "period": "2027" } ],
             "rows": [
               { "source": "Net sales", "section": "income", "to": "revenue" },
               { "source": "Adjusted EBITDA", "section": "income", "to": "ebitda" },
               { "source": "Depreciation", "section": "income", "to": "depreciation", "sign": -1 },
               { "source": "Operating profit", "section": "income", "to": "ebit" },
               { "source": "Finance costs", "section": "income", "to": "interest_expense", "sign": -1 },
               { "source": "Taxation", "section": "income", "to": "tax_expense", "sign": -1 },
               { "source": "Profit for the year", "section": "income", "to": "net_income" },
               { "source": "Cash at bank", "section": "balance", "to": "cash" },
               { "source": "Trade debtors", "section": "balance", "to": "accounts_receivable" },
               { "source": "Stocks", "section": "balance", "to": "inventory" },
               { "source": "Current assets", "section": "balance", "to": "current_assets" },
               { "source": "Tangible fixed assets", "section": "balance", "to": "ppe" },
               { "source": "Total assets", "section": "balance", "to": "total_assets" },
               { "source": "Trade creditors", "section": "balance", "to": "accounts_payable" },
               { "source": "Current liabilities", "section": "balance", "to": "current_liabilities" },
               { "source": "Borrowings", "section": "balance", "to": "total_debt" },
               { "source": "Total liabilities", "section": "balance", "to": "total_liabilities" },
               { "source": "Profit and loss reserve", "section": "balance", "to": "retained_earnings" },
               { "source": "Shareholders' funds", "section": "balance", "to": "total_equity" },
               { "source": "Working capital movement", "section": "cash_flow",
                 "to": "change_in_working_capital" },
               { "source": "Operating cash flow", "section": "cash_flow", "to": "cfo" },
               { "source": "Purchase of fixed assets", "section": "cash_flow", "to": "capex", "sign": -1 },
               { "source": "Investing cash flow", "section": "cash_flow", "to": "cfi" },
               { "source": "Dividends paid", "section": "cash_flow", "to": "dividends", "sign": -1 },
               { "source": "Financing cash flow", "section": "cash_flow", "to": "cff" } ] }"#,
    )
    .expect("mapping")
}

/// The mapped model: the first two years are actuals.
fn borrower() -> (FinancialModelSpec, StatementResult) {
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2024..2027", Some("2025"))
        .expect("valid periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    // A dated valuation needs the data set named; the mapping supplies the
    // model's currency and the publication date of every figure.
    builder.source_snapshot("borrower-fy25-accounts");
    builder
        .import_mapped(&source(), &mapping())
        .expect("import");
    let model = builder.build().expect("model");
    let results = Evaluator::new().evaluate(&model).expect("evaluation");
    (model, results)
}

fn outcome(report: &CheckReport, id: &str) -> CheckOutcome {
    report
        .results
        .iter()
        .find(|result| result.check_id == id)
        .unwrap_or_else(|| panic!("no check '{id}' in the report"))
        .outcome
}

/// Slice 6 exit evidence: the check suites, the credit assessment, a credit
/// score and the LBO exit bridge run on a mapped model with no node argument.
#[test]
fn a_mapped_borrower_runs_every_consumer_with_no_node_argument() {
    let (model, results) = borrower();
    let opening = |value| {
        Some(DatedOpening {
            date: date!(2024 - 01 - 01),
            value: AmountOrScalar::amount(value, Currency::USD).expect("valid money"),
        })
    };

    let policy = ThreeStatementPolicy {
        opening_cash: opening(90.0),
        opening_retained_earnings: opening(110.0),
        opening_dividends_payable: None,
        config: Default::default(),
    };
    let statements = three_statement_checks(&model, policy)
        .expect("valid suite")
        .run(&model, &results)
        .expect("suite should run");
    // Cash dividends are mapped, but the borrower did not report dividends declared.
    assert_eq!(
        statements.outcome,
        CheckOutcome::Incomplete,
        "{statements:#?}"
    );
    assert_eq!(
        outcome(&statements, "retained_earnings_reconciliation"),
        CheckOutcome::Incomplete
    );
    for id in [
        "balance_sheet_articulation",
        "cash_reconciliation",
        "working_capital_consistency",
        "effective_tax_rate",
        "growth_rate_consistency",
        "non_finite",
        "missing_value",
    ] {
        assert_eq!(outcome(&statements, id), CheckOutcome::Pass, "{id}");
    }
    // The borrower reports no capex split, declared dividend or capital structure.
    for id in [
        "capex_reconciliation",
        "depreciation_reconciliation",
        "dividend_reconciliation",
        "interest_expense_reconciliation",
    ] {
        assert_eq!(outcome(&statements, id), CheckOutcome::Unevaluated, "{id}");
    }

    let credit = credit_underwriting_checks(&model, CreditPolicy::default())
        .expect("valid suite")
        .run(&model, &results)
        .expect("suite should run");
    assert_eq!(credit.outcome, CheckOutcome::Pass, "{credit:#?}");
    for id in ["leverage_range", "coverage_floor", "fcf_sign"] {
        assert_eq!(outcome(&credit, id), CheckOutcome::Pass, "{id}");
    }
    assert_eq!(
        outcome(&credit, "liquidity_runway"),
        CheckOutcome::Unevaluated
    );

    let assessment = credit_assessment(&results, year(2025)).expect("assessment");
    assert_eq!(assessment.currency, Some(Currency::USD));
    // Debt of 480 over EBITDA of 220; net of 120 of cash; EBITDA over interest of 40.
    assert!((assessment.leverage_ratio.expect("leverage") - 2.1818181818181817).abs() < 1e-12);
    assert!((assessment.net_leverage.expect("net leverage") - 1.6363636363636365).abs() < 1e-12);
    assert!((assessment.interest_coverage.expect("coverage") - 5.5).abs() < 1e-12);
    // No cash interest is reported, so EBITDA less capex of 70 is over the
    // interest expense.
    let after_capex = assessment.ebitda_less_capex_coverage.expect("coverage");
    assert!((after_capex - 3.75).abs() < 1e-12);
    assert_eq!(assessment.cash_interest_coverage, None);

    let score =
        score_statement(&results, &year(2025), &CreditScoringModel::Zmijewski).expect("score");
    // Decimal reference using net income 95, borrowings 480 and current ratio 385 / 85, on assets of 905.
    let expected = -1.7795563860903477;
    assert!((score.score - expected).abs() < 1e-12);

    // The FY25 accounts were published on 31 March 2026; the deal closes two
    // weeks later, priced on them.
    let entry = date!(2026 - 04 - 15);
    let earnings = |period, multiple: i64| LboEarnings {
        node: "ebitda".into(),
        period,
        multiple: DecimalWire(rust_decimal::Decimal::from(multiple)),
        basis: LboEarningsBasis::AsObserved,
    };
    let request = LboRequest {
        cut: StatementValuationCut {
            as_of: entry,
            observed_through: date!(2026 - 03 - 31),
            currency: Currency::USD,
        },
        exit_valuation_date: date!(2027 - 12 - 31),
        entry: earnings(year(2025), 8),
        funding: LboFunding {
            date: entry,
            acquisition: LboAcquisition::CashFreeDebtFree,
            transaction_fees: usd(20.0),
            closing_credits: usd(0.0),
            debt: vec![LboDebtFunding {
                name: "term".into(),
                cash_proceeds: usd(480.0),
                opening_face: usd(480.0),
            }],
            sponsor_commitment: Some(usd(1300.0)),
        },
        exit: earnings(year(2027), 9),
        exit_claims_node: None,
        interim_distributions_node: None,
        include_waterfall_equity_distributions: false,
        checks: None,
    };
    let lbo = evaluate_lbo(&model, &request, None).expect("lbo");
    // Exit value of 9 x 260, less debt of 440, plus cash of 190.
    assert_eq!(lbo.entry_earnings, usd(220.0));
    assert_eq!(lbo.exit.common_equity_residual, usd(2090.0));

    // The day before publication the accounts cannot price a deal.
    let mut early = request;
    early.cut.observed_through = date!(2026 - 03 - 30);
    assert!(evaluate_lbo(&model, &early, None).is_err());
}
