//! A borrower's reported table imported through a source mapping.
#![allow(clippy::expect_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::registry::Registry;
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::{ForecastSpec, NodeType, RollupMethod};

fn quarter(n: u8) -> PeriodId {
    PeriodId::quarter(2025, n).expect("valid quarter")
}

/// Two actual quarters and two forecast quarters, with the corporate taxonomy.
fn builder() -> ModelBuilder {
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2025Q1..Q4", Some("2025Q2"))
        .expect("valid periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    builder
}

/// An income statement in thousands, with the borrower's labels and costs
/// reported as negatives. Reported EBITDA differs from the derived figure.
fn income() -> SourceTable {
    SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25"],
        &[
            ("Total net sales", vec![Some(1200.0), Some(1300.0)]),
            ("Product costs", vec![Some(-500.0), Some(-520.0)]),
            ("Service costs", vec![Some(-200.0), Some(-210.0)]),
            ("SG&A", vec![Some(-250.0), Some(-260.0)]),
            (
                "Depreciation and amortisation",
                vec![Some(-50.0), Some(-50.0)],
            ),
            ("Adjusted EBITDA", vec![Some(310.0), Some(320.0)]),
            ("Headcount", vec![Some(0.9), Some(0.95)]),
            ("Memo: bookings", vec![Some(1.0), None]),
        ],
    )
    .expect("valid table")
}

fn income_mapping(extra: &str) -> SourceMapping {
    SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", "scale": 1000, {extra}
              "columns": [ {{ "header": "Q1 25", "period": "2025Q1" }},
                           {{ "header": "Q2 25", "period": "2025Q2" }} ],
              "rows": [
                {{ "source": "Total net sales", "section": "income", "to": "revenue" }},
                {{ "source": "Product costs", "section": "income", "to": "cogs", "sign": -1 }},
                {{ "source": "Service costs", "section": "income", "to": "cogs", "sign": -1 }},
                {{ "source": "SG&A", "section": "income", "to": "opex", "sign": -1 }},
                {{ "source": "Depreciation and amortisation", "section": "income",
                   "to": "depreciation_amortization", "sign": -1 }},
                {{ "source": "Adjusted EBITDA", "section": "income", "to": "ebitda" }},
                {{ "source": "Headcount", "section": "income", "kind": "stock", "scale": 1,
                   "unit": "scalar" }},
                {{ "source": "Memo: bookings", "section": "income", "ignore": "not a statement line" }}
              ] }}"#
    ))
    .expect("valid mapping")
}

fn close(actual: Option<f64>, expected: f64) {
    let actual = actual.expect("value");
    assert!(
        (actual - expected).abs() < 1e-9 * expected.abs().max(1.0),
        "{actual} != {expected}"
    );
}

/// Slice 2 exit evidence: foreign labels, negative costs and a thousands
/// scale build and evaluate the `fin.*` margins.
#[test]
fn a_foreign_table_in_thousands_gives_standard_items_and_margins() {
    let registry = Registry::with_builtins().expect("catalogue");
    let mut builder = builder();
    builder
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    builder.add_available_metrics(&registry);
    let model = builder.build().expect("model");

    let sales = model
        .get_node("src.income.total_net_sales")
        .expect("source row");
    assert_eq!(sales.node_type, NodeType::Value);
    assert_eq!(sales.name.as_deref(), Some("Total net sales"));
    assert_eq!(sales.rollup, Some(RollupMethod::Sum));
    assert_eq!(
        sales.meta.get("source"),
        Some(&serde_json::json!({
            "label": "Total net sales", "section": "income", "row": 1, "tolerance": 1000.0
        }))
    );
    let formula = |node: &str| {
        model
            .get_node(node)
            .and_then(|node| node.formula_text.clone())
    };
    assert_eq!(
        formula("revenue").as_deref(),
        Some("src.income.total_net_sales")
    );
    assert_eq!(
        formula("cogs").as_deref(),
        Some("-src.income.product_costs - src.income.service_costs")
    );
    assert_eq!(
        formula("ebitda").as_deref(),
        Some("coalesce(src.income.adjusted_ebitda, ebit + depreciation_amortization)")
    );
    // A kept row takes its stated kind and its own scale; an ignored row
    // leaves no node.
    let headcount = model.get_node("src.income.headcount").expect("kept row");
    assert_eq!(headcount.rollup, Some(RollupMethod::PeriodEnd));
    assert!(!model.nodes.contains_key("src.income.memo_bookings"));

    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    let q1 = quarter(1);
    // The source row keeps the reported sign; the item is positive.
    close(result.get("src.income.product_costs", &q1), -500_000.0);
    close(result.get("src.income.headcount", &q1), 0.9);
    close(result.get("revenue", &q1), 1_200_000.0);
    close(result.get("cogs", &q1), 700_000.0);
    close(result.get("gross_profit", &q1), 500_000.0);
    close(result.get("operating_income", &q1), 250_000.0);
    close(result.get("fin.gross_margin", &q1), 0.4166666666666667);
    close(result.get("fin.operating_margin", &q1), 0.20833333333333334);
    // The reported EBITDA (310) is used, not the derived 300.
    close(result.get("ebitda", &q1), 310_000.0);
    close(result.get("fin.ebitda_margin", &q1), 0.25833333333333336);
}

/// Slice 2 exit evidence: a reported EBITDA is used in the actuals and the
/// derivation in the forecast periods, where no figure was reported.
#[test]
fn a_reported_subtotal_wins_in_actuals_and_the_derivation_fills_forecasts() {
    for forecast_first in [true, false] {
        let mut builder = builder();
        let forecast = |builder: &mut ModelBuilder| {
            for item in ["revenue", "cogs", "opex", "depreciation_amortization"] {
                builder.forecast(item, ForecastSpec::growth(0.0));
            }
        };
        if forecast_first {
            forecast(&mut builder);
        }
        builder
            .import_mapped(&income(), &income_mapping(""))
            .expect("import");
        if !forecast_first {
            forecast(&mut builder);
        }
        let model = builder.build().expect("model");
        let revenue = model.get_node("revenue").expect("mapped item");
        assert_eq!(revenue.node_type, NodeType::Mixed);
        assert_eq!(
            revenue.formula_text.as_deref(),
            Some("src.income.total_net_sales")
        );

        let result = Evaluator::new().evaluate(&model).expect("evaluation");
        close(result.get("ebitda", &quarter(2)), 320_000.0);
        // A source row has no observation past the last actual.
        assert_eq!(result.get("src.income.adjusted_ebitda", &quarter(3)), None);
        // Flat forecasts: 1300 - 730 - 260 = 310 of EBIT, plus 50 of D&A.
        close(result.get("revenue", &quarter(3)), 1_300_000.0);
        close(result.get("ebit", &quarter(3)), 310_000.0);
        close(result.get("ebitda", &quarter(3)), 360_000.0);
        close(result.get("ebitda", &quarter(4)), 360_000.0);
    }
}

/// Slice 2 exit evidence: four quarters of EBITDA and D&A with no cost split
/// build and give leverage. The derivation is not attached, because `ebit` does not exist
/// and a build checks every identifier of a formula.
#[test]
fn a_borrower_without_a_cost_split_builds_and_gets_leverage() {
    let source = SourceTable::from_rows(
        "income",
        &["Q1", "Q2", "Q3", "Q4"],
        &[
            (
                "EBITDA",
                vec![Some(80.0), Some(100.0), Some(110.0), Some(110.0)],
            ),
            ("D&A", vec![Some(10.0), Some(12.0), Some(12.0), Some(12.0)]),
        ],
    )
    .expect("income")
    .append(
        SourceTable::from_rows(
            "balance",
            &["Q1", "Q2", "Q3", "Q4"],
            &[(
                "Total borrowings",
                vec![Some(400.0), Some(450.0), Some(500.0), Some(600.0)],
            )],
        )
        .expect("balance"),
    )
    .expect("distinct sections");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "currency": "USD",
             "columns": [ { "header": "Q1", "period": "2025Q1" }, { "header": "Q2", "period": "2025Q2" },
                          { "header": "Q3", "period": "2025Q3" }, { "header": "Q4", "period": "2025Q4" } ],
             "rows": [
               { "source": "ebitda", "section": "income", "to": "ebitda" },
               { "source": "D & A", "section": "income", "to": "depreciation_amortization" },
               { "source": "Total borrowings", "section": "balance", "to": "total_debt" } ] }"#,
    )
    .expect("mapping");
    let registry = Registry::with_builtins().expect("catalogue");
    let mut builder = ModelBuilder::new("no-cost-split");
    builder
        .periods("2025Q1..Q4", Some("2025Q4"))
        .expect("valid periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    builder.import_mapped(&source, &mapping).expect("import");
    builder
        .add_metric_from_registry("fin.debt_to_ebitda", &registry)
        .expect("metric");
    let model = builder.build().expect("model");

    assert!(!model.nodes.contains_key("ebit"));
    assert_eq!(
        model
            .get_node("ebitda")
            .and_then(|node| node.formula_text.as_deref()),
        Some("src.income.ebitda")
    );
    assert_eq!(
        model
            .get_node("src.balance.total_borrowings")
            .and_then(|node| node.rollup),
        Some(RollupMethod::PeriodEnd)
    );
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    // Period-end debt of 600 over trailing EBITDA of 80 + 100 + 110 + 110.
    close(result.get("fin.debt_to_ebitda", &quarter(4)), 1.5);
    let debt = result
        .get_money("total_debt", &quarter(4))
        .expect("money item");
    assert_eq!(debt.currency(), Currency::USD);
}

/// Money rows negate and sum as money.
#[test]
fn a_currency_makes_every_observation_money() {
    let mut builder = builder();
    builder
        .import_mapped(&income(), &income_mapping(r#""currency": "EUR","#))
        .expect("import");
    let model = builder.build().expect("model");
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    let cogs = result.get_money("cogs", &quarter(1)).expect("money item");
    assert_eq!(cogs.currency(), Currency::EUR);
    close(Some(cogs.amount()), 700_000.0);
    let ebitda = result.get_money("ebitda", &quarter(2)).expect("money item");
    close(Some(ebitda.amount()), 320_000.0);
    // A row that states `"unit": "scalar"` stays a plain number.
    assert_eq!(result.get_money("src.income.headcount", &quarter(1)), None);
    close(result.get("src.income.headcount", &quarter(1)), 0.9);
}

/// The section is part of a row's id, so one label in two sections is two
/// nodes.
#[test]
fn one_label_in_two_sections_is_two_nodes() {
    let source = SourceTable::from_rows("income", &["Q1 25"], &[("Other", vec![Some(5.0)])])
        .expect("income")
        .append(
            SourceTable::from_rows("Balance Sheet", &["Q1 25"], &[("Other", vec![Some(7.0)])])
                .expect("balance"),
        )
        .expect("distinct sections");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "columns": [ { "header": "Q1 25", "period": "2025Q1" } ],
             "rows": [
               { "source": "Other", "section": "income", "kind": "flow" },
               { "source": "Other", "section": "Balance Sheet", "kind": "stock" } ] }"#,
    )
    .expect("mapping");
    let mut builder = builder();
    builder.import_mapped(&source, &mapping).expect("import");
    let model = builder.build().expect("model");
    assert_eq!(
        model
            .get_node("src.income.other")
            .and_then(|node| node.rollup),
        Some(RollupMethod::Sum)
    );
    assert_eq!(
        model
            .get_node("src.balance_sheet.other")
            .and_then(|node| node.rollup),
        Some(RollupMethod::PeriodEnd)
    );
}

/// A model that defines `ebit` from the reported EBITDA cannot also derive
/// EBITDA from `ebit`: the derivation is left off and the model builds.
#[test]
fn a_derivation_that_would_read_its_own_item_is_not_attached() {
    let mut builder = builder();
    builder
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    builder
        .compute("ebit", "ebitda - depreciation_amortization")
        .expect("formula");
    let model = builder.build().expect("model");
    assert_eq!(
        model
            .get_node("ebitda")
            .and_then(|node| node.formula_text.as_deref()),
        Some("src.income.adjusted_ebitda")
    );
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    close(result.get("ebit", &quarter(1)), 260_000.0);
}

#[test]
fn a_built_model_rebuilds_unchanged() {
    let mut first = builder();
    first
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    let model = first.build().expect("model");
    let mut again = ModelBuilder::from_spec(model.clone()).expect("builder");
    again
        .taxonomy(Taxonomy::load("corporate").expect("bundled taxonomy"))
        .expect("taxonomy");
    assert_eq!(again.build().expect("rebuilt").nodes, model.nodes);
}

#[test]
fn an_item_the_model_also_defines_is_a_conflict() {
    let mut builder = builder();
    builder
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    builder.value_scalar("revenue", &[(quarter(1), 1.0)]);
    let error = builder.build().expect_err("two definitions").to_string();
    assert!(
        error.contains("'revenue' is mapped from src.income.total_net_sales and also defined"),
        "{error}"
    );
}

#[test]
fn an_import_lists_every_problem_and_changes_nothing() {
    let source = income()
        .append(
            SourceTable::from_rows(
                "notes",
                &["FY24"],
                &[
                    ("Total net sales", vec![Some(1.0)]),
                    ("Other", vec![Some(2.0)]),
                    ("Other", vec![Some(3.0)]),
                    ("Other 2", vec![Some(4.0)]),
                ],
            )
            .expect("notes"),
        )
        .expect("distinct sections");
    let mut mapping = income_mapping("");
    mapping.rows[0].to = Some("turnover".to_string());
    mapping.rows.pop();
    mapping.rows.extend(
        SourceMapping::from_json_str(
            r#"{ "taxonomy": "corporate", "columns": [ { "header": "FY24", "period": "2024" } ],
                 "rows": [
                   { "source": "Total net sales", "section": "notes", "kind": "flow" },
                   { "source": "Other", "section": "notes", "kind": "flow" },
                   { "source": "Other", "section": "notes", "occurrence": 2, "kind": "flow" },
                   { "source": "Other 2", "section": "notes", "kind": "flow" },
                   { "source": "Gone", "section": "notes", "kind": "flow" } ] }"#,
        )
        .expect("mapping")
        .rows,
    );
    mapping.columns.extend(
        SourceMapping::from_json_str(
            r#"{ "taxonomy": "corporate", "rows": [],
                 "columns": [ { "header": "FY24", "period": "2024" },
                              { "header": "Budget", "ignore": "not reported" } ] }"#,
        )
        .expect("mapping")
        .columns,
    );

    let mut builder = builder();
    builder.value_scalar("cash", &[(quarter(1), 5.0)]);
    let error = builder
        .import_mapped(&source, &mapping)
        .expect_err("invalid import")
        .to_string();
    for message in [
        "'Total net sales' (section 'income') maps to 'turnover', which is not an item",
        "source row 'Memo: bookings' (section 'income') is not in the mapping",
        "column 1 'FY24' (section 'notes') maps to 2024, which is not in the model timeline",
        "mapping column 'Budget' is not in the source table",
        "rows 'Other' (section 'notes', occurrence 2) and 'Other 2' (section 'notes') would \
         both be node 'src.notes.other_2'",
        "mapping row 'Gone' (section 'notes') is not in the source table",
    ] {
        assert!(error.contains(message), "{message}: {error}");
    }
    let model = builder.build().expect("unchanged builder");
    assert_eq!(model.nodes.len(), 1);
}

#[test]
fn an_import_needs_the_mapping_s_taxonomy_and_one_import_per_item() {
    let mut bare = ModelBuilder::new("bare");
    bare.periods("2025Q1..Q4", None).expect("valid periods");
    let error = bare
        .import_mapped(&income(), &income_mapping(""))
        .expect_err("no taxonomy")
        .to_string();
    assert!(error.contains("the builder has no taxonomy"), "{error}");

    let mut builder = builder();
    builder
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    let again = SourceTable::from_rows("restated", &["Q1 25"], &[("Revenues", vec![Some(1.0)])])
        .expect("table");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "columns": [ { "header": "Q1 25", "period": "2025Q1" } ],
             "rows": [{ "source": "Revenues", "section": "restated", "to": "revenue" }] }"#,
    )
    .expect("mapping");
    let error = builder
        .import_mapped(&again, &mapping)
        .expect_err("item mapped twice")
        .to_string();
    assert!(
        error.contains("'revenue' is already mapped by an earlier import"),
        "{error}"
    );
}

/// A repeated label is told apart by its occurrence, a label in another
/// script keeps its letters, and a sum with a blank row is unavailable in
/// that period: it is never a partial sum.
#[test]
fn repeated_labels_other_scripts_and_blank_cells_import_as_stated() {
    let source = SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25"],
        &[
            ("Umsatzerlöse", vec![Some(100.0), Some(110.0)]),
            ("Other", vec![Some(-30.0), Some(-32.0)]),
            ("Other", vec![Some(-10.0), None]),
        ],
    )
    .expect("valid table");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate",
             "columns": [ { "header": "Q1 25", "period": "2025Q1" },
                          { "header": "Q2 25", "period": "2025Q2" } ],
             "rows": [
               { "source": "Umsatzerlöse", "section": "income", "to": "revenue" },
               { "source": "Other", "section": "income", "to": "cogs", "sign": -1 },
               { "source": "Other", "section": "income", "occurrence": 2, "to": "cogs",
                 "sign": -1 } ] }"#,
    )
    .expect("mapping");
    let mut builder = builder();
    builder.import_mapped(&source, &mapping).expect("import");
    let model = builder.build().expect("model");
    let formula = |node: &str| {
        model
            .get_node(node)
            .and_then(|node| node.formula_text.clone())
    };
    assert_eq!(
        formula("revenue").as_deref(),
        Some("src.income.umsatzerlöse")
    );
    assert_eq!(
        formula("cogs").as_deref(),
        Some("-src.income.other - src.income.other_2")
    );

    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    close(result.get("revenue", &quarter(1)), 100.0);
    close(result.get("cogs", &quarter(1)), 40.0);
    close(result.get("gross_profit", &quarter(1)), 60.0);
    close(result.get("src.income.other", &quarter(2)), -32.0);
    assert_eq!(result.get("cogs", &quarter(2)), None);
    assert_eq!(result.get("gross_profit", &quarter(2)), None);
}

/// The build rule the import relies on: an identifier is checked even in a
/// `coalesce` argument that would never be evaluated.
#[test]
fn a_build_checks_identifiers_in_every_coalesce_argument() {
    let mut builder = ModelBuilder::new("coalesce");
    builder.periods("2025Q1..Q4", None).expect("valid periods");
    builder.value_scalar("reported", &[(quarter(1), 1.0)]);
    builder
        .compute("item", "coalesce(reported, absent)")
        .expect("formula");
    assert!(builder.build().is_err());
}

/// A mapping with a currency sets the model's currency, and a model already
/// in another currency rejects the import unchanged.
#[test]
fn a_mapping_currency_becomes_the_model_currency() {
    let mut imported = builder();
    imported
        .import_mapped(&income(), &income_mapping(r#""currency": "EUR","#))
        .expect("import");
    let model = imported.build().expect("model");
    assert_eq!(model.meta.get("currency"), Some(&serde_json::json!("EUR")));

    // No currency in the mapping leaves the model's currency alone.
    let mut plain = builder();
    plain.currency(Currency::USD);
    plain
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    let model = plain.build().expect("model");
    assert_eq!(model.meta.get("currency"), Some(&serde_json::json!("USD")));

    let mut other = builder();
    other.currency(Currency::USD);
    let error = other
        .import_mapped(&income(), &income_mapping(r#""currency": "EUR","#))
        .expect_err("another currency")
        .to_string();
    assert!(
        error.contains("the mapping is in EUR and the model's currency is \"USD\""),
        "{error}"
    );
    // The rejected import added no node, so the same table imports afterwards.
    other
        .import_mapped(&income(), &income_mapping(r#""currency": "USD","#))
        .expect("import after the rejection");
}

/// Every figure read is dated at the document's publication date, or at its
/// column's own; a cell with no figure gets no date.
#[test]
fn a_publication_date_dates_every_figure_read() {
    use time::macros::date;

    let source = SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25", "6M 25"],
        &[
            ("Sales", vec![Some(100.0), Some(110.0), Some(210.0)]),
            ("Bookings", vec![Some(90.0), None, None]),
        ],
    )
    .expect("valid table");
    let mapping = |document_date: &str| {
        SourceMapping::from_json_str(&format!(
            r#"{{ "taxonomy": "corporate", {document_date}
                  "columns": [ {{ "header": "Q1 25", "period": "2025Q1", "available_on": "2025-05-10" }},
                               {{ "header": "Q2 25", "period": "2025Q2" }},
                               {{ "header": "6M 25", "period": "2025Q2", "basis": "ytd" }} ],
                  "rows": [ {{ "source": "Sales", "section": "income", "to": "revenue" }},
                            {{ "source": "Bookings", "section": "income", "kind": "flow" }} ] }}"#
        ))
        .expect("valid mapping")
    };
    let dates = |document_date: &str, node: &str| {
        let mut builder = builder();
        builder
            .import_mapped(&source, &mapping(document_date))
            .expect("import");
        let model = builder.build().expect("model");
        let node = model.get_node(node).expect("imported node");
        node.availability_dates
            .iter()
            .map(|(period, date)| (*period, *date))
            .collect::<Vec<_>>()
    };

    let document = r#""available_on": "2025-08-14","#;
    assert_eq!(
        dates(document, "src.income.sales"),
        [
            (quarter(1), date!(2025 - 05 - 10)),
            (quarter(2), date!(2025 - 08 - 14))
        ]
    );
    // The cumulative sibling is dated; the blank cells of a sparse row are not.
    assert_eq!(
        dates(document, "src.income.sales.ytd"),
        [(quarter(2), date!(2025 - 08 - 14))]
    );
    assert_eq!(
        dates(document, "src.income.bookings"),
        [(quarter(1), date!(2025 - 05 - 10))]
    );
    // With no document date, only the column that states one is dated.
    assert_eq!(
        dates("", "src.income.sales"),
        [(quarter(1), date!(2025 - 05 - 10))]
    );

    let error = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate",
             "columns": [ { "header": "Q1 25", "period": "2025Q1" },
                          { "header": "Change", "ignore": "a comparison", "available_on": "2025-05-10" } ],
             "rows": [ { "source": "Sales", "section": "income", "to": "revenue" } ] }"#,
    )
    .expect_err("a date on an ignored column")
    .to_string();
    assert!(
        error.contains("'available_on' applies only to a period"),
        "{error}"
    );
}

fn revenue_table(headers: &[&str]) -> SourceTable {
    SourceTable::from_rows(
        "income",
        headers,
        &[
            ("Product", vec![Some(60.0), Some(50.0)]),
            ("Service", vec![Some(40.0), Some(30.0)]),
            ("Total revenue", vec![Some(100.0), Some(80.0)]),
        ],
    )
    .expect("valid table")
}

fn revenue_mapping(columns: &str, total: &str) -> SourceMapping {
    SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", "columns": [ {columns} ],
              "rows": [
                {{ "source": "Product", "section": "income", "to": "revenue" }},
                {{ "source": "Service", "section": "income", "to": "revenue" }},
                {{ "source": "Total revenue", "section": "income", {total} }} ] }}"#
    ))
    .expect("valid mapping")
}

const BY_HEADER: &str = r#"{ "header": "Q1 25", "period": "2025Q1" },
                           { "header": "Q2 25", "period": "2025Q2" }"#;

#[test]
fn a_total_and_its_children_cannot_map_to_one_item() {
    let mapping = revenue_mapping(
        BY_HEADER,
        r#""to": "revenue", "total_of": ["Product", "Service"]"#,
    );
    let error = builder()
        .import_mapped(&revenue_table(&["Q1 25", "Q2 25"]), &mapping)
        .expect_err("double count")
        .to_string();
    assert!(
        error.contains(
            "total row 'Total revenue' (section 'income') and its child 'Product' (section \
             'income') both map to 'revenue', which would count the child twice"
        ),
        "{error}"
    );
}

#[test]
fn a_total_and_a_row_beneath_its_subtotal_cannot_map_to_one_item() {
    let table = SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25"],
        &[
            ("Product", vec![Some(60.0), Some(50.0)]),
            ("Service", vec![Some(40.0), Some(30.0)]),
            ("Net sales", vec![Some(100.0), Some(80.0)]),
            ("Total revenue", vec![Some(100.0), Some(80.0)]),
        ],
    )
    .expect("valid table");
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", "columns": [ {BY_HEADER} ],
              "rows": [
                {{ "source": "Product", "section": "income", "to": "revenue" }},
                {{ "source": "Service", "section": "income", "to": "revenue" }},
                {{ "source": "Net sales", "section": "income", "kind": "flow",
                   "total_of": ["Product", "Service"] }},
                {{ "source": "Total revenue", "section": "income", "to": "revenue",
                   "total_of": ["Net sales"] }} ] }}"#
    ))
    .expect("valid mapping");
    let error = builder()
        .import_mapped(&table, &mapping)
        .expect_err("double count through the subtotal")
        .to_string();
    assert!(
        error.contains(
            "total row 'Total revenue' (section 'income') and row 'Product' (section 'income'), \
             which it totals through 'Net sales' (section 'income'), both map to 'revenue'"
        ),
        "{error}"
    );
}

#[test]
fn a_total_mapped_beside_its_lines_is_a_coverage_finding() {
    // No `total_of`, so the import cannot see the total; coverage does.
    let mapping = revenue_mapping(BY_HEADER, r#""to": "revenue""#);
    let mut builder = builder();
    builder
        .import_mapped(&revenue_table(&["Q1 25", "Q2 25"]), &mapping)
        .expect("import");
    let report = builder
        .coverage(&Registry::with_builtins().expect("catalogue"))
        .expect("report");
    let finding = report
        .findings
        .iter()
        .find(|finding| finding.item.as_deref() == Some("revenue"))
        .expect("a finding on revenue");
    assert!(
        finding.message.contains(
            "row 'Total revenue' (section 'income') equals the sum of the other rows mapped to \
             'revenue' in every period"
        ),
        "{}",
        finding.message
    );
    assert_eq!(finding.rows.len(), 3);

    // The total may report a period its lines do not; the item is doubled
    // in the periods they share.
    let longer = SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25", "Q3 25"],
        &[
            ("Product", vec![Some(60.0), Some(50.0), None]),
            ("Service", vec![Some(40.0), Some(30.0), None]),
            ("Total revenue", vec![Some(100.0), Some(80.0), Some(90.0)]),
        ],
    )
    .expect("valid table");
    let three = revenue_mapping(
        &format!(r#"{BY_HEADER}, {{ "header": "Q3 25", "period": "2025Q3" }}"#),
        r#""to": "revenue""#,
    );
    let mut builder = self::builder();
    builder.import_mapped(&longer, &three).expect("import");
    let report = builder
        .coverage(&Registry::with_builtins().expect("catalogue"))
        .expect("report");
    assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
    assert_eq!(report.findings[0].item.as_deref(), Some("revenue"));

    // Three lines of one item that do not sum to one another raise nothing.
    let lines = SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25"],
        &[
            ("Product", vec![Some(60.0), Some(50.0)]),
            ("Service", vec![Some(40.0), Some(30.0)]),
            ("Total revenue", vec![Some(25.0), Some(80.0)]),
        ],
    )
    .expect("valid table");
    let mut builder = self::builder();
    builder.import_mapped(&lines, &mapping).expect("import");
    let report = builder
        .coverage(&Registry::with_builtins().expect("catalogue"))
        .expect("report");
    assert!(report.findings.is_empty(), "{:?}", report.findings);
}

#[test]
fn an_unknown_field_in_a_total_child_is_refused() {
    let error = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "columns": [ { "header": "Q1 25", "period": "2025Q1" } ],
             "rows": [ { "source": "Total revenue", "section": "income", "to": "revenue",
                         "total_of": [ { "source": "Product", "occurence": 2 } ] } ] }"#,
    );
    assert!(error.is_err());
}

#[test]
fn a_position_entry_that_states_its_header_matches_only_that_column() {
    let columns = r#"{ "section": "income", "column": 1, "header": "Q1 25", "period": "2025Q1" },
                     { "section": "income", "column": 2, "header": "Q2 25", "period": "2025Q2" }"#;
    let mapping = revenue_mapping(columns, r#""ignore": "total""#);
    builder()
        .import_mapped(&revenue_table(&["Q1 25", "Q2 25"]), &mapping)
        .expect("the stated headers are at the stated positions");

    // The next document has other columns at the same positions.
    let next = revenue_table(&["Q2 25", "Q3 25"]);
    let error = builder()
        .import_mapped(&next, &mapping)
        .expect_err("another column sits at the position")
        .to_string();
    assert!(
        error.contains("column 1 'Q2 25' (section 'income') has no entry in the mapping"),
        "{error}"
    );
    assert!(
        error.contains("mapping column 1 'Q1 25' (section 'income') is not in the source table"),
        "{error}"
    );
    let diff = mapping.diff(&next).expect("diff");
    assert_eq!(diff.new_columns.len(), 2);
    assert_eq!(diff.gone_columns.len(), 2);

    // Without a header the position alone names the column.
    let bare = r#"{ "section": "income", "column": 1, "period": "2025Q1" },
                  { "section": "income", "column": 2, "period": "2025Q2" }"#;
    let mapping = revenue_mapping(bare, r#""ignore": "total""#);
    assert!(mapping.diff(&next).expect("diff").new_columns.is_empty());
}

#[test]
fn a_header_entry_dates_one_column_and_may_ignore_several() {
    let table = SourceTable::from_rows(
        "income",
        &["Q1 25", "Note", "Q2 25", "Note"],
        &[(
            "Total revenue",
            vec![Some(100.0), Some(1.0), Some(80.0), Some(2.0)],
        )],
    )
    .expect("valid table");
    let rows = r#""rows": [ { "source": "Total revenue", "section": "income", "to": "revenue" } ]"#;
    let ignored = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate",
              "columns": [ {BY_HEADER}, {{ "header": "Note", "ignore": "footnote marks" }} ],
              {rows} }}"#
    ))
    .expect("valid mapping");
    builder()
        .import_mapped(&table, &ignored)
        .expect("both ignored columns share one entry");

    // One header entry cannot date two columns, and the diff says so too.
    let dated = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate",
              "columns": [ {BY_HEADER}, {{ "header": "Note", "period": "2025Q3" }} ],
              {rows} }}"#
    ))
    .expect("valid mapping");
    assert!(builder().import_mapped(&table, &dated).is_err());
    let diff = dated.diff(&table).expect("diff");
    assert_eq!(diff.new_columns.len(), 1);
    assert_eq!(diff.new_columns[0].column, 4);
}

#[test]
fn one_figure_mapped_twice_to_an_item_is_a_coverage_finding() {
    let table = SourceTable::from_rows(
        "income",
        &["Q1 25", "Q2 25"],
        &[("Net income", vec![Some(10.0), Some(8.0)])],
    )
    .expect("income")
    .append(
        SourceTable::from_rows(
            "cash_flow",
            &["Q1 25", "Q2 25"],
            &[("Net income", vec![Some(10.0), Some(8.0)])],
        )
        .expect("cash flow"),
    )
    .expect("distinct sections");
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate", "columns": [ {BY_HEADER} ],
              "rows": [
                {{ "source": "Net income", "section": "income", "to": "net_income" }},
                {{ "source": "Net income", "section": "cash_flow", "to": "net_income" }} ] }}"#
    ))
    .expect("valid mapping");
    let mut builder = builder();
    builder.import_mapped(&table, &mapping).expect("import");
    let report = builder
        .coverage(&Registry::with_builtins().expect("catalogue"))
        .expect("report");
    let finding = report
        .findings
        .iter()
        .find(|finding| finding.item.as_deref() == Some("net_income"))
        .expect("a finding on net_income");
    assert!(
        finding.message.contains("so the item counts them twice"),
        "{}",
        finding.message
    );
    assert_eq!(finding.rows.len(), 2);
}

#[test]
fn an_empty_placeholder_for_a_mapped_item_is_a_conflict() {
    let mut builder = builder();
    builder.value_scalar("revenue", &[]);
    builder
        .import_mapped(&income(), &income_mapping(""))
        .expect("import");
    let error = builder.build().expect_err("two definitions").to_string();
    assert!(
        error.contains("'revenue' is mapped from src.income.total_net_sales and also defined"),
        "{error}"
    );
}
