//! A parsed markdown document imported through a source mapping.
#![allow(clippy::expect_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::registry::Registry;
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::{FinancialModelSpec, RollupMethod};

const DOCUMENT: &str = include_str!("../data/source/three_statements.md");
const MAPPING: &str = include_str!("../data/source/three_statements.mapping.json");

fn quarter(year: i32, n: u8) -> PeriodId {
    PeriodId::quarter(year, n).expect("valid quarter")
}

/// Eight quarters, actual to the second quarter of 2025, with the corporate
/// taxonomy.
fn builder() -> ModelBuilder {
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2024Q1..2025Q4", Some("2025Q2"))
        .expect("valid periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    builder
}

fn import(source: &SourceTable, mapping: &SourceMapping) -> FinancialModelSpec {
    let mut builder = builder();
    builder.import_mapped(source, mapping).expect("import");
    builder.add_available_metrics(&Registry::with_builtins().expect("catalogue"));
    builder.build().expect("model")
}

fn import_error(markdown: &str, mapping: &str) -> String {
    let source = SourceTable::from_markdown(markdown).expect("markdown");
    let mapping = SourceMapping::from_json_str(mapping).expect("mapping");
    builder()
        .import_mapped(&source, &mapping)
        .expect_err("invalid import")
        .to_string()
}

fn close(actual: Option<f64>, expected: f64) {
    let actual = actual.expect("value");
    assert!(
        (actual - expected).abs() < 1e-9 * expected.abs().max(1.0),
        "{actual} is not {expected}"
    );
}

/// The parsed three-statement document imports: headings name the sections,
/// bold totals, parentheses, currency marks, dashes and footnote marks are
/// read, and the figures are the ones on the page times the scale.
#[test]
fn a_parsed_three_statement_document_imports() {
    let source = SourceTable::from_markdown(DOCUMENT).expect("markdown");
    let ids: Vec<_> = source.sections.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "Condensed Consolidated Statements of Operations",
            "Condensed Consolidated Balance Sheets",
            "Condensed Consolidated Statements of Cash Flows",
            "Key metrics",
        ]
    );
    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    let model = import(&source, &mapping);
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    let (q2, q2_prior, q4_prior) = (quarter(2025, 2), quarter(2024, 2), quarter(2024, 4));

    // Income statement, in thousands on the page.
    close(result.get("revenue", &q2), 1_300_000.0);
    close(result.get("cogs", &q2), 730_000.0);
    close(result.get("gross_profit", &q2), 570_000.0);
    close(result.get("opex", &q2), 314_000.0);
    close(result.get("operating_income", &q2), 256_000.0);
    close(result.get("ebit", &q2), 256_000.0);
    close(result.get("interest_expense", &q2_prior), 62_000.0);
    close(result.get("net_income", &q2_prior), 120_000.0);
    close(result.get("ebitda", &q2), 306_000.0);
    close(result.get("fin.gross_margin", &q2), 0.43846153846153846);
    close(
        result.get("fin.ebitda_margin", &q2_prior),
        0.23478260869565218,
    );
    let revenue = result.get_money("revenue", &q2).expect("money");
    assert_eq!(revenue.currency().to_string(), "USD");

    // A dash is the zero the mapping says it is; the two "Other" rows stay
    // apart; a footnote mark is not part of a label.
    close(result.get("src.income.other", &q2_prior), 0.0);
    close(result.get("src.income.other", &q2), -4_000.0);
    close(result.get("src.income.other_2", &q2), 2_000.0);
    close(
        result.get("src.income.research_and_development", &q2),
        -50_000.0,
    );
    let revenue_row = model.get_node("src.income.revenue").expect("row");
    assert_eq!(revenue_row.name.as_deref(), Some("Revenue¹"));
    assert_eq!(
        revenue_row.meta["source"],
        serde_json::json!({
            "label": "Revenue¹", "section": "income", "row": 1, "tolerance": 1000.0
        })
    );

    // Percentages are fractions, unscaled, on rows that state a scalar unit.
    close(result.get("src.income.gross_margin", &q2), 0.438);
    assert_eq!(result.get_money("src.income.gross_margin", &q2), None);
    close(result.get("src.income.headcount_period_end", &q2), 412.0);
    close(result.get("src.metrics.adjusted_ebitda_margin", &q2), 0.235);

    // Balance sheet: two rows sum into debt, on both balance dates.
    close(result.get("total_debt", &q2), 2_000_000.0);
    close(result.get("total_debt", &q4_prior), 2_050_000.0);
    close(result.get("total_assets", &q4_prior), 3_130_000.0);
    close(result.get("total_equity", &q2), 880_000.0);

    // A heading row, a row the mapping ignores and an ignored column leave
    // nothing behind, and their text is never read.
    for absent in [
        "src.income.operating_expenses",
        "src.balance.assets",
        "src.cash_flow.net_income",
        "src.metrics.net_leverage",
    ] {
        assert!(!model.has_node(absent), "{absent}");
    }
}

/// Year-to-date and LTM columns land on sibling nodes at the period they end
/// on. A row reported only that way has no discrete figure, and neither has
/// the item it maps to.
#[test]
fn cumulative_columns_land_on_sibling_nodes() {
    let source = SourceTable::from_markdown(DOCUMENT).expect("markdown");
    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    let model = import(&source, &mapping);
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    let (q2, q2_prior) = (quarter(2025, 2), quarter(2024, 2));

    close(result.get("src.income.revenue.ytd", &q2), 2_500_000.0);
    close(result.get("src.income.revenue.ltm", &q2), 4_900_000.0);
    close(
        result.get("src.income.cost_of_sales.ytd", &q2),
        -1_430_000.0,
    );
    close(result.get("src.income.gross_margin.ltm", &q2), 0.431);
    close(
        result.get("src.metrics.adjusted_ebitda.ltm", &q2),
        1_100_000.0,
    );
    assert_eq!(result.get("src.income.revenue.ytd", &q2_prior), None);
    // The cumulative figure is not the quarter's.
    close(result.get("revenue", &q2), 1_300_000.0);

    let ytd = model.get_node("src.income.revenue.ytd").expect("sibling");
    assert_eq!(ytd.name.as_deref(), Some("Revenue¹ (YTD)"));
    assert_eq!(ytd.rollup, Some(RollupMethod::PeriodEnd));
    assert_eq!(
        ytd.meta["source"],
        serde_json::json!({
            "label": "Revenue¹", "section": "income", "row": 1, "basis": "ytd", "tolerance": 1000.0
        })
    );
    // No empty sibling: headcount has no cumulative cell.
    assert!(!model.has_node("src.income.headcount_period_end.ytd"));
    assert!(!model.has_node("src.balance.cash_and_cash_equivalents.ytd"));

    // The cash flow statement is reported year to date only.
    let capex = model
        .get_node("src.cash_flow.capital_expenditures")
        .expect("row");
    assert!(capex.values.as_ref().is_none_or(|values| values.is_empty()));
    close(
        result.get("src.cash_flow.capital_expenditures.ytd", &q2),
        -120_000.0,
    );
    close(
        result.get("src.cash_flow.capital_expenditures.ytd", &q2_prior),
        -110_000.0,
    );
    assert_eq!(result.get("capex", &q2), None);
    assert_eq!(result.get("cfo", &q2), None);
    close(
        result.get(
            "src.cash_flow.net_cash_provided_by_operating_activities.ytd",
            &q2,
        ),
        323_000.0,
    );

    // A model reads a sibling node by its four-part id.
    let mut builder = builder();
    builder.import_mapped(&source, &mapping).expect("import");
    builder
        .compute(
            "first_half_margin",
            "src.income.gross_profit.ytd / src.income.revenue.ytd",
        )
        .expect("formula");
    let model = builder.build().expect("model");
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    close(result.get("first_half_margin", &q2), 0.428);
}

/// The same figures typed into numeric frames, under the same mapping, give
/// the same model: nodes, values, formulas and provenance.
#[test]
fn a_numeric_frame_of_the_same_figures_gives_the_same_model() {
    let n = Some;
    let frame = SourceTable::from_rows(
        "Condensed Consolidated Statements of Operations",
        &["Q2 2025", "Q2 2024", "% change", "6M 2025", "LTM Jun-25"],
        &[
            (
                "Revenue¹",
                vec![n(1300.0), n(1150.0), None, n(2500.0), n(4900.0)],
            ),
            (
                "Cost of sales",
                vec![n(-730.0), n(-640.0), None, n(-1430.0), n(-2790.0)],
            ),
            (
                "Gross profit",
                vec![n(570.0), n(510.0), None, n(1070.0), n(2110.0)],
            ),
            ("Operating expenses:", vec![None; 5]),
            (
                "Selling, general and administrative",
                vec![n(-260.0), n(-240.0), None, n(-510.0), n(-1000.0)],
            ),
            (
                "Research and development (2)",
                vec![n(-50.0), n(-48.0), None, n(-100.0), n(-196.0)],
            ),
            ("Other", vec![n(-4.0), n(0.0), None, n(-4.0), n(-10.0)]),
            (
                "Operating income",
                vec![n(256.0), n(222.0), None, n(456.0), n(904.0)],
            ),
            (
                "Interest expense",
                vec![n(-60.0), n(-62.0), None, n(-121.0), n(-245.0)],
            ),
            ("Other", vec![n(2.0), n(0.0), None, n(3.0), n(5.0)]),
            (
                "Income before taxes",
                vec![n(198.0), n(160.0), None, n(338.0), n(664.0)],
            ),
            (
                "Income tax expense",
                vec![n(-50.0), n(-40.0), None, n(-85.0), n(-166.0)],
            ),
            (
                "Net income",
                vec![n(148.0), n(120.0), None, n(253.0), n(498.0)],
            ),
            (
                "Gross margin",
                vec![n(0.438), n(0.443), None, n(0.428), n(0.431)],
            ),
            (
                "Headcount (period end)",
                vec![n(412.0), n(390.0), None, None, None],
            ),
        ],
    )
    .expect("income")
    .append(
        SourceTable::from_rows(
            "Condensed Consolidated Balance Sheets",
            &["June 30, 2025", "December 31, 2024"],
            &[
                ("Assets", vec![None, None]),
                ("Cash and cash equivalents", vec![n(420.0), n(380.0)]),
                ("Accounts receivable, net", vec![n(610.0), n(560.0)]),
                ("Inventories", vec![n(300.0), n(310.0)]),
                ("Total current assets", vec![n(1330.0), n(1250.0)]),
                ("Property and equipment, net", vec![n(1900.0), n(1880.0)]),
                ("Total assets", vec![n(3230.0), n(3130.0)]),
                ("Liabilities and equity", vec![None, None]),
                ("Accounts payable", vec![n(350.0), n(340.0)]),
                (
                    "Current portion of long-term debt",
                    vec![n(100.0), n(100.0)],
                ),
                ("Long-term debt", vec![n(1900.0), n(1950.0)]),
                ("Total liabilities", vec![n(2350.0), n(2390.0)]),
                ("Total equity", vec![n(880.0), n(740.0)]),
                ("Total liabilities and equity", vec![n(3230.0), n(3130.0)]),
            ],
        )
        .expect("balance"),
    )
    .expect("distinct sections")
    .append(
        SourceTable::from_rows(
            "Condensed Consolidated Statements of Cash Flows",
            &[
                "Six months ended June 30, 2025",
                "Six months ended June 30, 2024",
            ],
            &[
                ("Net income", vec![n(253.0), n(215.0)]),
                ("Depreciation and amortization", vec![n(100.0), n(95.0)]),
                ("Changes in working capital", vec![n(-30.0), n(-12.0)]),
                (
                    "Net cash provided by operating activities",
                    vec![n(323.0), n(298.0)],
                ),
                ("Capital expenditures", vec![n(-120.0), n(-110.0)]),
                (
                    "Net cash used in investing activities",
                    vec![n(-120.0), n(-110.0)],
                ),
                ("Repayment of long-term debt", vec![n(-50.0), n(-50.0)]),
                ("Dividends paid", vec![n(-113.0), n(-100.0)]),
                (
                    "Net cash used in financing activities",
                    vec![n(-163.0), n(-150.0)],
                ),
                ("Net increase in cash", vec![n(40.0), n(38.0)]),
            ],
        )
        .expect("cash flow"),
    )
    .expect("distinct sections")
    .append(
        SourceTable::from_rows(
            "Key metrics",
            &["Q2 2025", "Q2 2024", "LTM Jun-25"],
            &[
                ("Adjusted EBITDA", vec![n(306.0), n(270.0), n(1100.0)]),
                ("Adjusted EBITDA margin", vec![n(0.235), n(0.235), n(0.224)]),
                ("Net leverage", vec![None, None, None]),
            ],
        )
        .expect("metrics"),
    )
    .expect("distinct sections");

    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    let from_frame = import(&frame, &mapping);
    let from_markdown = import(
        &SourceTable::from_markdown(DOCUMENT).expect("markdown"),
        &mapping,
    );
    assert_eq!(from_markdown.nodes.len(), from_frame.nodes.len());
    for (id, node) in &from_markdown.nodes {
        assert_eq!(Some(node), from_frame.nodes.get(id), "{id}");
    }
}

const SMALL_ROWS: &str = r#""rows": [
    { "source": "Sales", "section": "table_1", "to": "revenue" },
    { "source": "Costs", "section": "table_1", "to": "cogs", "sign": -1 } ]"#;

/// A column is found by its position, then by its header within the section,
/// then by its header anywhere; headers compare folded; a column with no
/// cell needs no entry.
#[test]
fn columns_are_named_by_header_or_position() {
    let markdown = "| | Dec-24 | Dec-24 | | $ | Mar 25 |\n\
                    |---|---|---|---|---|---|\n\
                    | Sales | 100 | 90 | 80 | | 70 |\n\
                    | Costs | (60) | (50) | (40) | | (30) |\n\
                    \n\
                    | Segment | Mar 25 |\n\
                    |---|---|\n\
                    | Hardware | 7 |\n";
    let source = SourceTable::from_markdown(markdown).expect("markdown");
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate",
              "columns": [
                {{ "section": "table_1", "column": 1, "period": "2024Q4" }},
                {{ "section": "table_1", "column": 2, "ignore": "restated in column 1" }},
                {{ "section": "table_1", "column": 3, "period": "2024Q3" }},
                {{ "header": "MAR-25", "period": "2025Q1" }},
                {{ "header": "Mar 25", "section": "table_2", "period": "2025Q2" }} ],
              {} }}"#,
        SMALL_ROWS.replace(
            " ]",
            r#", { "source": "Hardware", "section": "table_2", "kind": "flow" } ]"#
        )
    ))
    .expect("mapping");
    let model = import(&source, &mapping);
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    close(result.get("revenue", &quarter(2024, 4)), 100.0);
    close(result.get("revenue", &quarter(2024, 3)), 80.0);
    close(result.get("revenue", &quarter(2025, 1)), 70.0);
    close(result.get("cogs", &quarter(2024, 4)), 60.0);
    // The section's own entry for the header wins over the general one.
    close(result.get("src.table_2.hardware", &quarter(2025, 2)), 7.0);
    assert_eq!(result.get("src.table_2.hardware", &quarter(2025, 1)), None);
}

/// Nothing is coerced and nothing is guessed: each problem names its cell,
/// column or section, and all of them arrive in one error.
#[test]
fn an_import_lists_every_cell_column_and_section_problem() {
    let markdown = "## Income\n\
                    | | FY24 | FY24 | Budget | Q1 25 | Q1 2025 |\n\
                    |---|---|---|---|---|---|\n\
                    | Sales | 1,00 | 5 | 9 | - | 12% |\n\
                    | Costs | 4.5x | 5 | 9 | \u{2014} | (3) |\n";
    let error = import_error(
        markdown,
        r#"{ "taxonomy": "corporate",
             "sections": { "Income": "table_1", "Balance": "balance" },
             "columns": [
               { "header": "FY24", "period": "2025Q1" },
               { "header": "Q1 25", "period": "2025Q2" },
               { "header": "Q1 2025", "period": "2025Q2" },
               { "header": "Forecast", "ignore": "not reported" } ],
             "rows": [
               { "source": "Sales", "section": "table_1", "to": "revenue" },
               { "source": "Costs", "section": "table_1", "to": "cogs", "sign": -1 } ] }"#,
    );
    for message in [
        "mapping section 'Balance' is not in the source table",
        "header 'FY24' names columns 1 and 2 of section 'table_1'; name each by 'section' and \
         'column'",
        "column 3 'Budget' (section 'table_1') has no entry in the mapping",
        "two columns of section 'table_1' map to 2025Q2",
        "mapping column 'Forecast' is not in the source table",
        "cell ('Sales', column 1 'FY24') in section 'table_1' holds '1,00', which is not a \
         number in the mapping's number format",
        "cell ('Costs', column 1 'FY24') in section 'table_1' holds '4.5x'",
        "cell ('Sales', column 5 'Q1 2025') in section 'table_1' is a percentage ('12%'); a \
         row of percentages states \"unit\": \"scalar\"",
        "2 cell(s) hold a dash, the first ('Sales', column 4 'Q1 25') in section 'table_1'; \
         state \"dash\": \"zero\" or \"missing\" in the mapping",
    ] {
        assert!(error.contains(message), "{message}: {error}");
    }

    let error = import_error(
        "## Income\n| | FY24 |\n|---|---|\n| Sales | 1 |\n\n## Results\n| | FY24 |\n|---|---|\n| \
         Sales | 1 |\n",
        r#"{ "taxonomy": "corporate",
             "sections": { "Results": "income" },
             "columns": [ { "header": "FY24", "period": "2025Q1" } ],
             "rows": [ { "source": "Sales", "section": "income", "to": "revenue" } ] }"#,
    );
    assert!(
        error.contains("sections 'Income' and 'Results' would both be 'income'"),
        "{error}"
    );
}

/// A dash the mapping reads as missing leaves no observation, a document in
/// another number format is read in it, and a row that is blank in this
/// document does not renumber the rows after it.
#[test]
fn dashes_number_formats_and_blank_rows() {
    let markdown = "| | Q1 25 | Q2 25 |\n\
                    |---|---|---|\n\
                    | Umsatz | 1.234,50 € | - |\n\
                    | Sonstige | | |\n\
                    | Sonstige | (234,50) | 10 |\n";
    let source = SourceTable::from_markdown(markdown).expect("markdown");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "number_format": "dot_comma", "dash": "missing",
             "currency": "EUR",
             "columns": [ { "header": "Q1 25", "period": "2025Q1" },
                          { "header": "Q2 25", "period": "2025Q2" } ],
             "rows": [
               { "source": "Umsatz", "section": "table_1", "to": "revenue" },
               { "source": "Sonstige", "section": "table_1", "occurrence": 2, "to": "cogs",
                 "sign": -1 } ] }"#,
    )
    .expect("mapping");
    let model = import(&source, &mapping);
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    close(result.get("revenue", &quarter(2025, 1)), 1234.5);
    assert_eq!(result.get("revenue", &quarter(2025, 2)), None);
    close(result.get("cogs", &quarter(2025, 1)), 234.5);
    close(
        result.get("src.table_1.sonstige_2", &quarter(2025, 2)),
        10.0,
    );
    assert!(!model.has_node("src.table_1.sonstige"));
}

/// A second header row has no label. It is a row like any other: the
/// mapping names it by its blank label and ignores it.
#[test]
fn a_row_with_a_blank_label_is_named_and_ignored() {
    let markdown = "| | Three months ended | Three months ended |\n\
                    |---|---|---|\n\
                    | | Mar 31, 2025 | Jun 30, 2025 |\n\
                    | Sales | 100 | 110 |\n";
    let source = SourceTable::from_markdown(markdown).expect("markdown");
    let rows = r#""rows": [
        { "source": "", "section": "table_1", "ignore": "second header row" },
        { "source": "Sales", "section": "table_1", "to": "revenue" } ]"#;
    let columns = r#""columns": [
        { "section": "table_1", "column": 1, "period": "2025Q1" },
        { "section": "table_1", "column": 2, "period": "2025Q2" } ]"#;
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", {columns}, {rows} }}"#
    ))
    .expect("mapping");
    let model = import(&source, &mapping);
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    close(result.get("revenue", &quarter(2025, 1)), 100.0);
    close(result.get("revenue", &quarter(2025, 2)), 110.0);

    // Left out of the mapping, the row is reported, not skipped.
    let error = import_error(
        markdown,
        &format!(
            r#"{{ "taxonomy": "corporate", {columns},
                 "rows": [ {{ "source": "Sales", "section": "table_1", "to": "revenue" }} ] }}"#
        ),
    );
    assert!(
        error.contains("source row '' (section 'table_1') is not in the mapping"),
        "{error}"
    );
}

/// A frame holds numbers. Text reaches a table only from markdown or JSON,
/// and a numeric cell is never read through the text grammar.
#[test]
fn numeric_cells_are_taken_as_they_are() {
    let source = SourceTable::from_json_str(
        r#"{ "sections": [ { "id": "table_1", "headers": ["Q1 25"],
             "rows": [ { "label": "Sales", "cells": [1234.5] },
                       { "label": "Costs", "cells": ["(1,000.5)"] } ] } ] }"#,
    )
    .expect("table");
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", "number_format": "dot_comma",
              "columns": [ {{ "header": "Q1 25", "period": "2025Q1" }} ], {SMALL_ROWS} }}"#
    ))
    .expect("mapping");
    let error = builder()
        .import_mapped(&source, &mapping)
        .expect_err("text in another format")
        .to_string();
    assert!(error.contains("holds '(1,000.5)'"), "{error}");
    assert!(!error.contains("'Sales'"), "{error}");
}
