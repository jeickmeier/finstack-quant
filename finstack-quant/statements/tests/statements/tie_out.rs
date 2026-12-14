//! Tie-outs of a model imported through a source mapping.
#![allow(clippy::expect_used)]

use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{
    CheckOutcome, CheckReport, PeriodScope, Severity, taxonomy_checks,
};
use finstack_quant_statements::evaluator::ObservationCutoff;
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::FinancialModelSpec;

const DOCUMENT: &str = include_str!("../data/source/three_statements.md");
const MAPPING: &str = include_str!("../data/source/three_statements.mapping.json");

fn model(document: &str, mapping: &str, periods: &str, actuals: &str) -> FinancialModelSpec {
    let source = SourceTable::from_markdown(document).expect("markdown");
    let mapping = SourceMapping::from_json_str(mapping).expect("mapping");
    let mut builder = ModelBuilder::new("borrower");
    builder.periods(periods, Some(actuals)).expect("periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    builder.import_mapped(&source, &mapping).expect("import");
    builder.build().expect("model")
}

fn fixture(document: &str, mapping: &str) -> FinancialModelSpec {
    model(document, mapping, "2024Q1..2025Q4", "2025Q2")
}

fn run(model: &FinancialModelSpec) -> CheckReport {
    taxonomy_checks(model)
        .expect("tie-outs")
        .resolve()
        .expect("suite")
        .run_model(model, &ObservationCutoff::FullSnapshot, None)
        .expect("report")
}

fn outcome(report: &CheckReport, id: &str) -> CheckOutcome {
    report
        .results
        .iter()
        .find(|result| result.check_id == id)
        .unwrap_or_else(|| panic!("no check '{id}'"))
        .outcome
}

fn failed_periods(report: &CheckReport, id: &str) -> Vec<String> {
    report
        .results
        .iter()
        .find(|result| result.check_id == id)
        .unwrap_or_else(|| panic!("no check '{id}'"))
        .findings
        .iter()
        .map(|finding| finding.period.expect("period").to_string())
        .collect()
}

/// The document as reported ties out wherever it can be checked. It reports
/// one quarter and six months, so no year-to-date sum can be computed: those
/// comparisons are incomplete, and so is the suite. Nothing passes unchecked.
#[test]
fn the_fixture_ties_out_where_it_can_be_checked() {
    let model = fixture(DOCUMENT, MAPPING);
    let report = run(&model);
    let failed: Vec<_> = report
        .results
        .iter()
        .filter(|result| result.outcome == CheckOutcome::Fail)
        .map(|result| result.check_id.as_str())
        .collect();
    assert_eq!(failed, Vec::<&str>::new());
    assert_eq!(report.outcome, CheckOutcome::Incomplete);
    assert!(
        report
            .results
            .iter()
            .all(|result| result.outcome != CheckOutcome::Unevaluated),
        "a check with nothing to compare is not in the suite"
    );

    for id in [
        "tie_out.derived.gross_profit",
        "tie_out.derived.operating_income",
        "tie_out.derived.net_income",
        "tie_out.total.src.income.gross_profit",
        "tie_out.total.src.income.gross_profit.ytd",
        "tie_out.total.src.income.gross_profit.ltm",
        "tie_out.total.src.income.income_before_taxes",
        "tie_out.total.src.balance.total_current_assets",
        "tie_out.total.src.balance.total_liabilities_and_equity",
        "tie_out.total.src.cash_flow.net_increase_in_cash.ytd",
        "tie_out.balance_sheet",
    ] {
        assert_eq!(outcome(&report, id), CheckOutcome::Pass, "{id}");
    }
    // Q1 is not in the document, so six months cannot be summed; nor can
    // twelve, nor the cash movement from a quarter that is not reported.
    for id in [
        "tie_out.ytd.src.income.revenue",
        "tie_out.ltm.src.income.revenue",
        "tie_out.ytd.src.cash_flow.capital_expenditures",
        "tie_out.cash_roll_forward",
    ] {
        assert_eq!(outcome(&report, id), CheckOutcome::Incomplete, "{id}");
    }
    assert_eq!(
        failed_periods(&report, "tie_out.ytd.src.income.revenue"),
        ["2025Q2"],
        "an incomplete period is reported, not passed over"
    );

    // The cash-flow statement has no quarterly column: its rows have no
    // discrete total check, and the plain-number rows no cumulative one.
    let spec = taxonomy_checks(&model).expect("tie-outs");
    let ids: Vec<_> = spec.formula_checks.iter().map(|c| c.id.as_str()).collect();
    assert!(!ids.contains(&"tie_out.total.src.cash_flow.net_increase_in_cash"));
    assert!(!ids.contains(&"tie_out.derived.net_change_in_cash"));
    assert!(!ids.iter().any(|id| id.contains("gross_margin")));
    // Every check allows one reported unit: a thousand.
    assert!(
        spec.formula_checks
            .iter()
            .all(|c| c.tolerance == Some(1000.0))
    );

    // The two rows the mapping exempts are listed with their reasons.
    let description = spec.description.expect("description");
    assert!(!ids.contains(&"tie_out.derived.ebt"));
    assert!(!ids.contains(&"tie_out.derived.ebitda"));
    assert!(description.contains(
        "ebitda against `ebit + depreciation_amortization`: row 'Adjusted EBITDA' (section \
         'metrics', row 1) (adjusted for one-off costs)"
    ));
    assert!(description.contains("includes other income, which has no standard item"));
    assert!(description.contains("'Gross margin' (section 'income', row 14)"));
}

/// A missed sign flip: cost of sales is reported negative, and a mapping
/// that does not say so makes `cogs` negative. Reported gross profit then
/// disagrees with `revenue - cogs`. A derivation is not an identity every
/// filer's subtotal meets, so the difference is a warning: listed with the
/// period and the amount, and the suite does not fail on it.
#[test]
fn a_wrong_sign_is_listed_by_the_named_derivation_tie_out() {
    let wrong = MAPPING.replace(r#""to": "cogs", "sign": -1 }"#, r#""to": "cogs" }"#);
    assert_ne!(wrong, MAPPING);
    let report = run(&fixture(DOCUMENT, &wrong));
    assert_ne!(report.outcome, CheckOutcome::Fail);
    assert_eq!(
        outcome(&report, "tie_out.derived.gross_profit"),
        CheckOutcome::Pass
    );
    assert_eq!(
        failed_periods(&report, "tie_out.derived.gross_profit"),
        ["2024Q2", "2025Q2"]
    );
    let result = report
        .results
        .iter()
        .find(|result| result.check_id == "tie_out.derived.gross_profit")
        .expect("check");
    assert!(
        result
            .findings
            .iter()
            .all(|finding| finding.severity == Severity::Warning)
    );
    assert_eq!(
        result.findings[1].message,
        "2025Q2: reported 'gross_profit' from row 'Gross profit' (section 'income', row 3) \
         differs from `revenue - cogs`; check the sign and scale of the rows behind both"
    );
    // 570 reported against 1,300 - (-730), in units.
    let comparison = result.findings[1].comparison.as_ref().expect("comparison");
    assert!((comparison.difference.value() - (570_000.0 - 2_030_000.0)).abs() < 1e-6);
    // The rows as reported still add up: only the mapping is wrong.
    assert_eq!(
        outcome(&report, "tie_out.total.src.income.gross_profit"),
        CheckOutcome::Pass
    );
}

/// A misread digit: a parser reads total current assets of 1,330 as 1,380.
/// The total no longer equals its rows, and the finding names the cell: the
/// row, its section and position, and the period.
#[test]
fn a_misread_digit_fails_the_total_tie_out_naming_the_cell() {
    let misread = DOCUMENT.replace(
        "| Total current assets | 1,330 |",
        "| Total current assets | 1,380 |",
    );
    assert_ne!(misread, DOCUMENT);
    let report = run(&fixture(&misread, MAPPING));
    let id = "tie_out.total.src.balance.total_current_assets";
    assert_eq!(outcome(&report, id), CheckOutcome::Fail);
    let result = report
        .results
        .iter()
        .find(|result| result.check_id == id)
        .expect("check");
    assert_eq!(result.findings.len(), 1, "only the misread period fails");
    let finding = &result.findings[0];
    assert_eq!(finding.period.expect("period").to_string(), "2025Q2");
    assert_eq!(
        finding.message,
        "2025Q2: total row 'Total current assets' (section 'balance', row 5) differs from the \
         sum of its 3 rows; a cell of the total or of a child may be misread"
    );
    let comparison = finding.comparison.as_ref().expect("comparison");
    assert!((comparison.difference.value() - 50_000.0).abs() < 1e-6);
    // The total above it, which reads the misread row, fails too.
    assert_eq!(
        outcome(&report, "tie_out.total.src.balance.total_assets"),
        CheckOutcome::Fail
    );
}

const QUARTERS: &str = "\
## Income

| | Q1 2025 | Q2 2025 | Q3 2025 | Q4 2025 | 6M 2025 | FY 2025 | LTM Dec-25 |
|---|---|---|---|---|---|---|---|
| Revenue | 100 | 120 | 130 | 150 | 220 | 500 | 500 |
| Gross margin | 40.0% | 41.0% | 42.0% | 43.0% | 40.5% | 41.6% | 41.6% |

## Balance

| | Q1 2025 | Q2 2025 | 6M 2025 |
|---|---|---|---|
| Cash | 10 | 12 | 12 |
";

fn quarters_mapping(extra: &str) -> String {
    format!(
        r#"{{ "taxonomy": "corporate", "currency": "USD"{extra},
             "columns": [
               {{ "header": "Q1 2025", "period": "2025Q1" }},
               {{ "header": "Q2 2025", "period": "2025Q2" }},
               {{ "header": "Q3 2025", "period": "2025Q3" }},
               {{ "header": "Q4 2025", "period": "2025Q4" }},
               {{ "header": "6M 2025", "period": "2025Q2", "basis": "ytd" }},
               {{ "header": "FY 2025", "period": "2025Q4", "basis": "ytd" }},
               {{ "header": "LTM Dec-25", "period": "2025Q4", "basis": "ltm" }} ],
             "rows": [
               {{ "source": "Revenue", "section": "Income", "to": "revenue" }},
               {{ "source": "Gross margin", "section": "Income", "kind": "stock", "unit": "scalar" }},
               {{ "source": "Cash", "section": "Balance", "to": "cash" }} ] }}"#
    )
}

fn quarters(document: &str, extra: &str) -> CheckReport {
    run(&model(
        document,
        &quarters_mapping(extra),
        "2025Q1..2025Q4",
        "2025Q4",
    ))
}

/// With every quarter reported, the cumulative columns are checked: six
/// months and the full year against the sum of the quarters, twelve months
/// against the trailing sum, and a balance against its period-end figure.
#[test]
fn cumulative_columns_tie_out_to_the_discrete_series() {
    let report = quarters(QUARTERS, "");
    assert_eq!(report.outcome, CheckOutcome::Pass);
    let ids: Vec<_> = report.results.iter().map(|r| r.check_id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "tie_out.ytd.src.income.revenue",
            "tie_out.ltm.src.income.revenue",
            "tie_out.ytd.src.balance.cash",
        ]
    );
    // Two periods hold a year-to-date figure and one a twelve-month figure.
    assert_eq!(report.results[0].evaluated, 2);
    assert_eq!(report.results[1].evaluated, 1);
}

/// A wrong year-to-date figure fails its cumulative comparison, in the
/// period that holds it.
#[test]
fn a_wrong_year_to_date_figure_fails_its_cumulative_comparison() {
    let wrong = QUARTERS.replace("| 150 | 220 |", "| 150 | 250 |");
    assert_ne!(wrong, QUARTERS);
    let report = quarters(&wrong, "");
    assert_eq!(report.outcome, CheckOutcome::Fail);
    let result = &report.results[0];
    assert_eq!(result.check_id, "tie_out.ytd.src.income.revenue");
    assert_eq!(failed_periods(&report, &result.check_id), ["2025Q2"]);
    assert_eq!(
        result.findings[0].message,
        "2025Q2: the reported ytd figure of row 'Revenue' (section 'Income', row 1) differs \
         from the sum of the year's periods"
    );
    assert_eq!(
        outcome(&report, "tie_out.ltm.src.income.revenue"),
        CheckOutcome::Pass
    );

    // A wrong twelve-month figure, and a balance whose cumulative column
    // is not its period-end figure.
    let report = quarters(&QUARTERS.replace("| 500 | 500 |", "| 500 | 480 |"), "");
    assert_eq!(
        outcome(&report, "tie_out.ltm.src.income.revenue"),
        CheckOutcome::Fail
    );
    let report = quarters(
        &QUARTERS.replace("| 10 | 12 | 12 |", "| 10 | 12 | 22 |"),
        "",
    );
    assert_eq!(
        outcome(&report, "tie_out.ytd.src.balance.cash"),
        CheckOutcome::Fail
    );
}

/// A quarter with no figure makes the year's sum incomplete from there on:
/// the comparison is not checkable, and is not passed.
#[test]
fn a_missing_quarter_makes_the_cumulative_comparison_incomplete() {
    let gap = QUARTERS.replace("| Revenue | 100 | 120 | 130 |", "| Revenue | 100 | 120 | |");
    assert_ne!(gap, QUARTERS);
    let report = quarters(&gap, "");
    assert_eq!(report.outcome, CheckOutcome::Incomplete);
    // Six months is still checked and passes; the full year is incomplete.
    assert_eq!(
        failed_periods(&report, "tie_out.ytd.src.income.revenue"),
        ["2025Q4"]
    );
    assert_eq!(
        outcome(&report, "tie_out.ltm.src.income.revenue"),
        CheckOutcome::Incomplete
    );
}

/// The tolerance is one reported unit unless the mapping states another,
/// and is applied after the scale.
#[test]
fn the_tolerance_is_one_reported_unit_unless_stated() {
    let off_by_one = QUARTERS.replace("| 150 | 220 |", "| 150 | 221 |");
    let off_by_two = QUARTERS.replace("| 150 | 220 |", "| 150 | 222 |");
    let id = "tie_out.ytd.src.income.revenue";
    assert_eq!(outcome(&quarters(&off_by_one, ""), id), CheckOutcome::Pass);
    assert_eq!(outcome(&quarters(&off_by_two, ""), id), CheckOutcome::Fail);
    let scaled = r#", "scale": 1000"#;
    assert_eq!(
        outcome(&quarters(&off_by_one, scaled), id),
        CheckOutcome::Pass
    );
    assert_eq!(
        outcome(&quarters(&off_by_two, scaled), id),
        CheckOutcome::Fail
    );
    let wide = r#", "scale": 1000, "tie_out_tolerance": 2"#;
    assert_eq!(
        outcome(&quarters(&off_by_two, wide), id),
        CheckOutcome::Pass
    );
    let exact = r#", "tie_out_tolerance": 0"#;
    assert_eq!(
        outcome(&quarters(&off_by_one, exact), id),
        CheckOutcome::Fail
    );
    assert_eq!(outcome(&quarters(QUARTERS, exact), id), CheckOutcome::Pass);
}

fn import_error(rows: &str) -> String {
    let source = SourceTable::from_markdown(
        "## Balance\n\n| | FY2024 |\n|---|---|\n| Cash | 40 |\n| Receivables | 60 |\n\
         | Headcount | 7 |\n| Note | 1 |\n| Total | 100 |\n",
    )
    .expect("markdown");
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", "currency": "USD",
             "columns": [ {{ "header": "FY2024", "period": "2024" }} ],
             "rows": [
               {{ "source": "Cash", "section": "Balance", "to": "cash" }},
               {{ "source": "Receivables", "section": "Balance", "kind": "flow" }},
               {{ "source": "Headcount", "section": "Balance", "kind": "stock", "unit": "scalar" }},
               {{ "source": "Note", "section": "Balance", "ignore": "a footnote" }},
               {rows} ] }}"#
    ))
    .expect("mapping");
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2024..2024", Some("2024"))
        .expect("periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    builder
        .import_mapped(&source, &mapping)
        .expect_err("invalid import")
        .to_string()
}

/// A total's children are checked at import: each is a row of the section
/// that the mapping imports, of the total's unit and kind.
#[test]
fn a_total_row_names_imported_rows_of_its_own_unit_and_kind() {
    let total = |children: &str| {
        import_error(&format!(
            r#"{{ "source": "Total", "section": "Balance", "kind": "stock", "total_of": {children} }}"#
        ))
    };
    assert!(total(r#"["Cash", "Goodwill"]"#).contains(
        "total row 'Total' (section 'Balance') names child 'Goodwill' (section 'Balance'), \
         which is not a row of its section"
    ));
    assert!(total(r#"["Cash", "Note"]"#).contains("which the mapping ignores"));
    assert!(total(r#"["Cash", "Headcount"]"#).contains("differ in unit or in kind"));
    assert!(total(r#"["Cash", "Receivables"]"#).contains(
        "total row 'Total' (section 'Balance') and its child 'Receivables' (section 'Balance') \
         differ in unit or in kind"
    ));
}

/// The mapping rejects a tie-out field that cannot mean anything.
#[test]
fn tie_out_fields_are_validated_with_the_mapping() {
    let error = |row: &str, extra: &str| {
        SourceMapping::from_json_str(&format!(
            r#"{{ "taxonomy": "corporate"{extra},
                 "columns": [ {{ "header": "FY2024", "period": "2024" }} ],
                 "rows": [ {row} ] }}"#
        ))
        .expect_err("invalid mapping")
        .to_string()
    };
    let row = |fields: &str| format!(r#"{{ "source": "Total", "section": "b", {fields} }}"#);
    assert!(
        error(&row(r#""kind": "stock", "total_of": ["Total"]"#), "")
            .contains("is listed as its own total_of child")
    );
    assert!(
        error(&row(r#""kind": "stock", "total_of": ["Cash", "cash"]"#), "")
            .contains("total_of lists child 'cash' more than once")
    );
    assert!(
        error(
            &row(r#""kind": "stock", "total_of": [{ "source": "Cash", "sign": 2 }]"#),
            ""
        )
        .contains("needs an occurrence from 1 and a sign of 1 or -1")
    );
    assert!(
        error(&row(r#""ignore": "a note", "total_of": ["Cash"]"#), "")
            .contains("an ignored row takes no total_of")
    );
    assert!(
        error(&row(r#""kind": "stock", "no_tie_out": "adjusted""#), "")
            .contains("no_tie_out applies only to a mapped row")
    );
    assert!(
        error(&row(r#""to": "cash", "no_tie_out": " ""#), "")
            .contains("the no_tie_out reason is blank")
    );
    assert!(
        error(&row(r#""to": "cash""#), r#", "tie_out_tolerance": -1"#)
            .contains("tie_out_tolerance is not a number of zero or more")
    );
}

/// A child can be subtracted, and named by occurrence.
#[test]
fn a_child_can_be_subtracted_and_named_by_occurrence() {
    let document = "## Balance\n\n| | FY2024 |\n|---|---|\n| Receivables | 70 |\n\
                    | Other | 5 |\n| Other | 10 |\n| Net | 60 |\n";
    let mapping = |sign: i8| {
        format!(
            r#"{{ "taxonomy": "corporate",
                 "columns": [ {{ "header": "FY2024", "period": "2024" }} ],
                 "rows": [
                   {{ "source": "Receivables", "section": "Balance", "kind": "stock" }},
                   {{ "source": "Other", "section": "Balance", "kind": "stock" }},
                   {{ "source": "Other", "section": "Balance", "occurrence": 2, "kind": "stock" }},
                   {{ "source": "Net", "section": "Balance", "kind": "stock",
                      "total_of": ["Receivables",
                                   {{ "source": "Other", "occurrence": 2, "sign": {sign} }}] }} ] }}"#
        )
    };
    let report = |sign| run(&model(document, &mapping(sign), "2024..2024", "2024"));
    let subtracted = report(-1);
    assert_eq!(subtracted.results.len(), 1);
    assert_eq!(
        subtracted.results[0].check_id,
        "tie_out.total.src.balance.net"
    );
    assert_eq!(subtracted.outcome, CheckOutcome::Pass);
    assert_eq!(report(1).outcome, CheckOutcome::Fail);
}

/// A model that was not imported through a mapping has nothing recorded to
/// tie out.
#[test]
fn a_model_with_no_imported_rows_has_no_tie_outs() {
    let mut builder = ModelBuilder::new("plain");
    builder
        .periods("2024..2024", Some("2024"))
        .expect("periods");
    builder.compute("x", "1 + 1").expect("formula");
    let spec = taxonomy_checks(&builder.build().expect("model")).expect("tie-outs");
    assert!(spec.formula_checks.is_empty());
    assert_eq!(
        spec.description.as_deref(),
        Some("0 tie-outs of the figures imported into 'plain'.")
    );
}

/// A recorded row the model no longer defines is an error, not a check
/// that silently reads nothing.
#[test]
fn a_recorded_row_the_model_no_longer_defines_is_an_error() {
    let mut model = fixture(DOCUMENT, MAPPING);
    model.nodes.shift_remove("src.balance.inventories");
    let error = taxonomy_checks(&model).expect_err("stale").to_string();
    assert!(
        error.contains(
            "Tie-out 'tie_out.total.src.balance.total_current_assets' reads \
             'src.balance.inventories', which the model no longer defines"
        ),
        "{error}"
    );
}

/// The tie-out fields survive a round trip through JSON.
#[test]
fn tie_out_fields_round_trip() {
    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    let json = serde_json::to_string(&mapping).expect("json");
    assert_eq!(SourceMapping::from_json_str(&json).expect("again"), mapping);
    assert!(json.contains(r#"{"source":"Other","occurrence":2}"#));
    assert!(json.contains(r#""total_of":["Revenue","Cost of sales"]"#));
}

/// A mapping with no currency imports plain numbers. Its flows are still
/// compared: only a row stated `"unit": "scalar"` is left out.
#[test]
fn cumulative_columns_are_compared_without_a_currency() {
    let mapping = quarters_mapping("").replace(r#""currency": "USD""#, r#""scale": 1"#);
    assert!(!mapping.contains("currency"));
    let run_quarters = |document: &str| run(&model(document, &mapping, "2025Q1..2025Q4", "2025Q4"));
    let report = run_quarters(QUARTERS);
    assert_eq!(report.outcome, CheckOutcome::Pass);
    assert_eq!(report.results.len(), 3);
    let wrong = run_quarters(&QUARTERS.replace("| 150 | 220 |", "| 150 | 250 |"));
    assert_eq!(
        outcome(&wrong, "tie_out.ytd.src.income.revenue"),
        CheckOutcome::Fail
    );
}

/// A total whose child has no cumulative column cannot be compared in that
/// column; the suite says so. The two identities run on actual periods.
#[test]
fn what_is_not_compared_is_listed_and_identities_run_on_actuals() {
    let document = "## Income\n\n| | Q1 2025 | Q2 2025 | 6M 2025 |\n|---|---|---|---|\n\
                    | Revenue | 100 | 120 | 220 |\n| Costs | (60) | (70) | |\n\
                    | Profit | 40 | 50 | 90 |\n";
    let mapping = r#"{ "taxonomy": "corporate", "currency": "USD",
        "columns": [ { "header": "Q1 2025", "period": "2025Q1" },
                     { "header": "Q2 2025", "period": "2025Q2" },
                     { "header": "6M 2025", "period": "2025Q2", "basis": "ytd" } ],
        "rows": [ { "source": "Revenue", "section": "Income", "to": "revenue" },
                  { "source": "Costs", "section": "Income", "to": "cogs", "sign": -1 },
                  { "source": "Profit", "section": "Income", "to": "gross_profit",
                    "total_of": ["Revenue", "Costs"] } ] }"#;
    let spec =
        taxonomy_checks(&model(document, mapping, "2025Q1..2025Q4", "2025Q2")).expect("tie-outs");
    let ids: Vec<_> = spec.formula_checks.iter().map(|c| c.id.as_str()).collect();
    assert!(ids.contains(&"tie_out.total.src.income.profit"));
    assert!(!ids.contains(&"tie_out.total.src.income.profit.ytd"));
    assert!(spec.description.expect("description").contains(
        "Cumulative figures not compared: the ytd figure of total row 'Profit' (section \
         'Income', row 3), a child of which has none."
    ));

    let spec = taxonomy_checks(&fixture(DOCUMENT, MAPPING)).expect("tie-outs");
    for check in &spec.formula_checks {
        let identity = matches!(
            check.id.as_str(),
            "tie_out.balance_sheet" | "tie_out.cash_roll_forward"
        );
        let expected = if identity {
            PeriodScope::ActualsOnly
        } else {
            PeriodScope::AllPeriods
        };
        assert_eq!(check.scope, expected, "{}", check.id);
    }
}
