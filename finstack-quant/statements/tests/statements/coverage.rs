//! The coverage report of a model built from mapped source rows.
#![allow(clippy::expect_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::coverage::{
    FindingCode, ItemCoverage, ItemStatus, MappingReport, MetricCoverage, MetricStatus,
};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::registry::Registry;
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::ForecastSpec;

const DOCUMENT: &str = include_str!("../data/source/three_statements.md");
const MAPPING: &str = include_str!("../data/source/three_statements.mapping.json");

fn quarter(n: u8) -> PeriodId {
    PeriodId::quarter(2025, n).expect("valid quarter")
}

fn registry() -> Registry {
    Registry::with_builtins().expect("catalogue")
}

/// Four quarters of 2025, the first two actual, with the corporate taxonomy.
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

/// A borrower that reports revenue, EBITDA and debt but no cost split.
/// Combined D&A is reported in the first quarter only; its two parts in both.
fn no_cost_split() -> ModelBuilder {
    let source = SourceTable::from_rows(
        "income",
        &["Q1", "Q2"],
        &[
            ("Revenue", vec![Some(1000.0), Some(1100.0)]),
            ("EBITDA", vec![Some(80.0), Some(100.0)]),
            ("D&A", vec![Some(10.0), None]),
            ("Depreciation", vec![Some(8.0), Some(9.0)]),
            ("Amortisation", vec![Some(2.0), Some(3.0)]),
            ("Total borrowings", vec![Some(400.0), Some(450.0)]),
            ("Headcount", vec![Some(12.0), Some(13.0)]),
        ],
    )
    .expect("table");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "currency": "USD",
             "columns": [ { "header": "Q1", "period": "2025Q1" },
                          { "header": "Q2", "period": "2025Q2" } ],
             "rows": [
               { "source": "Revenue", "section": "income", "to": "revenue" },
               { "source": "EBITDA", "section": "income", "to": "ebitda" },
               { "source": "D&A", "section": "income", "to": "depreciation_amortization" },
               { "source": "Depreciation", "section": "income", "to": "depreciation" },
               { "source": "Amortisation", "section": "income", "to": "amortization" },
               { "source": "Total borrowings", "section": "income", "to": "total_debt" },
               { "source": "Headcount", "section": "income", "kind": "stock",
                 "unit": "scalar" } ] }"#,
    )
    .expect("mapping");
    let mut builder = builder();
    builder.import_mapped(&source, &mapping).expect("import");
    builder
}

fn item<'a>(report: &'a MappingReport, id: &str) -> &'a ItemCoverage {
    report
        .items
        .iter()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("no item '{id}'"))
}

fn metric<'a>(report: &'a MappingReport, id: &str) -> &'a MetricCoverage {
    report
        .metrics
        .iter()
        .find(|metric| metric.id == id)
        .unwrap_or_else(|| panic!("no metric '{id}'"))
}

fn missing(metric: &MetricCoverage) -> Vec<(&str, Vec<&str>)> {
    metric
        .missing
        .iter()
        .map(|input| {
            (
                input.id.as_str(),
                input.needs.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

/// Slice 3 exit evidence: a borrower with no cost split builds, and the
/// report names every blocked metric with all of its inputs and the periods
/// each derivation filled.
#[test]
fn a_borrower_without_a_cost_split_builds_and_is_reported() {
    let mut builder = no_cost_split();
    let registry = registry();
    let report = builder.coverage(&registry).expect("report");
    assert_eq!(report.taxonomy.as_deref(), Some("corporate"));
    assert_eq!(report.items.len(), 48);
    assert_eq!(report.metrics.len(), registry.len());

    // Every input is listed, and what each would resolve from.
    let gross_margin = metric(&report, "fin.gross_margin");
    assert_eq!(gross_margin.status, MetricStatus::Blocked);
    assert_eq!(missing(gross_margin), [("gross_profit", vec!["cogs"])]);
    assert_eq!(
        missing(metric(&report, "fin.operating_margin")),
        [("operating_income", vec!["cogs", "opex"])]
    );
    // A metric that reads blocked metrics names them and what they lack.
    assert_eq!(
        missing(metric(&report, "fin.cash_conversion_cycle")),
        [
            ("fin.dso", vec!["accounts_receivable"]),
            ("fin.dio", vec!["inventory", "cogs"]),
            ("fin.dpo", vec!["accounts_payable", "cogs"]),
        ]
    );
    assert_eq!(
        metric(&report, "fin.ebitda_margin").status,
        MetricStatus::Available
    );
    assert_eq!(
        metric(&report, "fin.debt_to_ebitda").status,
        MetricStatus::Available
    );

    // A missing item names what it needs and the metrics waiting on it.
    let gross_profit = item(&report, "gross_profit");
    assert_eq!(gross_profit.status, ItemStatus::Missing);
    assert_eq!(gross_profit.needs, ["cogs"]);
    assert!(
        gross_profit
            .blocks
            .contains(&"fin.gross_margin".to_string())
    );
    let cogs = item(&report, "cogs");
    assert_eq!(cogs.status, ItemStatus::Missing);
    assert!(cogs.needs.is_empty());
    for blocked in ["fin.gross_margin", "fin.operating_margin", "fin.dio"] {
        assert!(cogs.blocks.contains(&blocked.to_string()), "{blocked}");
    }

    // EBITDA is reported; its derivation is not attached, because `ebit`
    // does not exist.
    let ebitda = item(&report, "ebitda");
    assert_eq!(ebitda.status, ItemStatus::Reported);
    assert_eq!(ebitda.rows[0].node, "src.income.ebitda");
    assert_eq!(
        (ebitda.rows[0].label.as_str(), ebitda.rows[0].row),
        ("EBITDA", 2)
    );
    assert_eq!(ebitda.reported_periods, [quarter(1), quarter(2)]);
    assert_eq!(ebitda.derivation, None);
    assert!(ebitda.derived_periods.is_empty());

    // Combined D&A is reported in the first quarter and derived after it.
    let da = item(&report, "depreciation_amortization");
    assert_eq!(da.status, ItemStatus::Reported);
    assert_eq!(da.reported_periods, [quarter(1)]);
    assert_eq!(
        da.derivation.as_deref(),
        Some("depreciation + amortization")
    );
    assert_eq!(da.derived_periods, [quarter(2), quarter(3), quarter(4)]);
    let derived: Vec<&str> = report.derived().map(|item| item.id.as_str()).collect();
    assert_eq!(derived, ["depreciation_amortization"]);

    assert_eq!(report.unmapped.len(), 1);
    assert_eq!(report.unmapped[0].node, "src.income.headcount");
    assert_eq!(report.unmapped[0].row, 7);
    assert!(report.findings.is_empty());

    // The model builds, with exactly the metrics the report does not block.
    builder.add_available_metrics(&registry);
    let model = builder.build().expect("model");
    for metric in &report.metrics {
        assert_eq!(
            model.nodes.contains_key(metric.id.as_str()),
            metric.status != MetricStatus::Blocked,
            "{}",
            metric.id
        );
    }
    for item in &report.items {
        assert_eq!(
            model.nodes.contains_key(item.id.as_str()),
            item.status != ItemStatus::Missing,
            "{}",
            item.id
        );
    }
    // The figures are the reported one where reported, the derivation after.
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    assert_eq!(
        result.get("depreciation_amortization", &quarter(1)),
        Some(10.0)
    );
    assert_eq!(
        result.get("depreciation_amortization", &quarter(2)),
        Some(12.0)
    );
    assert_eq!(result.get("depreciation_amortization", &quarter(3)), None);
}

/// A forecast on the item takes the forecast periods, so the derivation
/// fills only the actual period that was not reported.
#[test]
fn a_forecast_period_is_not_a_derived_period() {
    let mut builder = no_cost_split();
    builder.forecast("depreciation_amortization", ForecastSpec::growth(0.0));
    let report = builder.coverage(&registry()).expect("report");
    let da = item(&report, "depreciation_amortization");
    assert_eq!(da.reported_periods, [quarter(1)]);
    assert_eq!(da.derived_periods, [quarter(2)]);

    let model = builder.build().expect("model");
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    assert_eq!(
        result.get("depreciation_amortization", &quarter(2)),
        Some(12.0)
    );
    assert_eq!(
        result.get("depreciation_amortization", &quarter(4)),
        Some(12.0)
    );
}

/// The parsed three-statement document: the cash flow statement is reported
/// year to date only, so its items resolve and hold nothing, and the metrics
/// over them say so instead of reading as available.
#[test]
fn a_row_reported_only_year_to_date_gives_no_data() {
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2024Q1..2025Q4", Some("2025Q2"))
        .expect("periods");
    builder
        .taxonomy(Taxonomy::load("corporate").expect("taxonomy"))
        .expect("taxonomy");
    builder
        .import_mapped(
            &SourceTable::from_markdown(DOCUMENT).expect("markdown"),
            &SourceMapping::from_json_str(MAPPING).expect("mapping"),
        )
        .expect("import");
    let registry = registry();
    let report = builder.coverage(&registry).expect("report");

    let cfo = item(&report, "cfo");
    assert_eq!(cfo.status, ItemStatus::NoData);
    assert!(cfo.reported_periods.is_empty());
    assert_eq!(
        cfo.cumulative,
        ["src.cash_flow.net_cash_provided_by_operating_activities.ytd"]
    );
    // Derived from items that hold nothing, so it holds nothing either.
    let fcf = item(&report, "free_cash_flow");
    assert_eq!(fcf.status, ItemStatus::NoData);
    assert!(fcf.derived_periods.is_empty());
    // Reported in the two second quarters, derived in the other six periods.
    let gross_profit = item(&report, "gross_profit");
    assert_eq!(gross_profit.status, ItemStatus::Reported);
    assert_eq!(gross_profit.reported_periods.len(), 2);
    assert_eq!(gross_profit.derived_periods.len(), 6);
    assert_eq!(
        gross_profit.cumulative,
        ["src.income.gross_profit.ytd", "src.income.gross_profit.ltm"]
    );
    // Not mapped and derivable: every period is the derivation.
    let ebit = item(&report, "ebit");
    assert_eq!(ebit.status, ItemStatus::Derived);
    assert_eq!(ebit.derived_periods.len(), 8);

    let no_data: Vec<(&str, &[String])> = report
        .metrics
        .iter()
        .filter(|metric| metric.status == MetricStatus::NoData)
        .map(|metric| (metric.id.as_str(), metric.no_data.as_slice()))
        .collect();
    let named = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
    assert_eq!(
        no_data,
        [
            ("fin.fcf_conversion", named(&["cfo", "capex"]).as_slice()),
            (
                "fin.ffo_to_debt",
                named(&["cfo", "change_in_working_capital"]).as_slice()
            ),
            ("fin.fcf_to_debt", named(&["cfo", "capex"]).as_slice()),
        ]
    );
    assert_eq!(report.blocked().count(), 6);

    // The statuses agree with an evaluation: a metric with no data has no
    // value in any period, and a blocked one is not in the model.
    builder.add_available_metrics(&registry);
    let model = builder.build().expect("model");
    let result = Evaluator::new().evaluate(&model).expect("evaluation");
    let mut with_values = 0;
    for metric in &report.metrics {
        let values = model
            .periods
            .iter()
            .filter(|period| result.get(&metric.id, &period.get_id()).is_some())
            .count();
        match metric.status {
            MetricStatus::Blocked => assert!(!model.nodes.contains_key(metric.id.as_str())),
            MetricStatus::NoData => assert_eq!(values, 0, "{}", metric.id),
            MetricStatus::Available => with_values += usize::from(values > 0),
        }
    }
    assert_eq!(with_values, 10);
}

/// The report answers when `build` fails on a metric added by name, and on
/// a builder with no taxonomy.
#[test]
fn coverage_answers_when_the_build_would_fail() {
    let registry = registry();
    let mut builder = ModelBuilder::new("borrower");
    builder.periods("2025Q1..Q2", None).expect("periods");
    builder.value_scalar("revenue", &[(quarter(1), 100.0)]);
    builder
        .add_metric_from_registry("fin.gross_margin", &registry)
        .expect("metric");
    builder
        .add_metric_from_registry("fin.cash_conversion_cycle", &registry)
        .expect("metric");
    assert!(builder.clone().build().is_err());

    let report = builder.coverage(&registry).expect("report");
    assert_eq!(report.taxonomy, None);
    assert!(report.items.is_empty());
    let gross_margin = metric(&report, "fin.gross_margin");
    assert_eq!(gross_margin.status, MetricStatus::Blocked);
    // With no taxonomy there is no derivation to fall back on.
    assert_eq!(missing(gross_margin), [("gross_profit", vec![])]);
    // A metric added by name brings the metrics it reads; all are blocked.
    for id in ["fin.dso", "fin.dio", "fin.dpo", "fin.cash_conversion_cycle"] {
        assert_eq!(metric(&report, id).status, MetricStatus::Blocked, "{id}");
    }
    assert_eq!(
        missing(metric(&report, "fin.cash_conversion_cycle")),
        [
            ("fin.dso", vec!["accounts_receivable"]),
            ("fin.dio", vec!["inventory", "cogs"]),
            ("fin.dpo", vec!["accounts_payable", "cogs"]),
        ]
    );
}

/// A builder rebuilt from the built model, given the taxonomy again, reports
/// the same coverage: the record of what was mapped and derived travels on
/// the nodes.
#[test]
fn a_rebuilt_builder_reports_the_same_coverage() {
    let registry = registry();
    let mut builder = no_cost_split();
    builder.add_available_metrics(&registry);
    let report = builder.coverage(&registry).expect("report");
    let model = builder.build().expect("model");
    // A built model does not carry its taxonomy; the caller states it again.
    let mut rebuilt = ModelBuilder::from_spec(model).expect("builder");
    rebuilt
        .taxonomy(Taxonomy::load("corporate").expect("taxonomy"))
        .expect("taxonomy");
    assert_eq!(rebuilt.coverage(&registry).expect("report"), report);
}

/// A cost mapped without its sign flip and a row repeated by the parser are
/// warned of; neither changes a number.
#[test]
fn a_missed_sign_and_a_repeated_row_are_findings() {
    let source = SourceTable::from_rows(
        "income",
        &["Q1", "Q2"],
        &[
            ("Revenue", vec![Some(1000.0), Some(1100.0)]),
            ("Cost of sales", vec![Some(-600.0), Some(-650.0)]),
            ("Other", vec![Some(5.0), Some(6.0)]),
            ("Other", vec![Some(5.0), Some(6.0)]),
            ("Other", vec![Some(0.0), Some(0.0)]),
            ("Other", vec![Some(0.0), Some(0.0)]),
        ],
    )
    .expect("table")
    .append(
        // The same line on a second statement is not a repeat.
        SourceTable::from_rows(
            "cash_flow",
            &["Q1", "Q2"],
            &[("Revenue", vec![Some(1000.0), Some(1100.0)])],
        )
        .expect("table"),
    )
    .expect("distinct sections");
    let other = |occurrence: u8| {
        format!(
            r#"{{ "source": "Other", "section": "income", "occurrence": {occurrence},
                  "kind": "flow" }}"#
        )
    };
    let mapping = SourceMapping::from_json_str(&format!(
        r#"{{ "taxonomy": "corporate",
              "columns": [ {{ "header": "Q1", "period": "2025Q1" }},
                           {{ "header": "Q2", "period": "2025Q2" }} ],
              "rows": [
                {{ "source": "Revenue", "section": "income", "to": "revenue" }},
                {{ "source": "Cost of sales", "section": "income", "to": "cogs" }},
                {{ "source": "Revenue", "section": "cash_flow", "kind": "flow" }},
                {}, {}, {}, {} ] }}"#,
        other(1),
        other(2),
        other(3),
        other(4)
    ))
    .expect("mapping");
    let mut builder = builder();
    builder.import_mapped(&source, &mapping).expect("import");
    let report = builder.coverage(&registry()).expect("report");

    assert_eq!(report.findings.len(), 2);
    let sign = &report.findings[0];
    assert_eq!(sign.code, FindingCode::NegativeItem);
    assert_eq!(sign.item.as_deref(), Some("cogs"));
    assert_eq!(sign.rows[0].node, "src.income.cost_of_sales");
    // Two rows of zeros are not a repeat worth a warning.
    let repeat = &report.findings[1];
    assert_eq!(repeat.code, FindingCode::RepeatedRow);
    let rows: Vec<(&str, usize)> = repeat
        .rows
        .iter()
        .map(|row| (row.node.as_str(), row.row))
        .collect();
    assert_eq!(rows, [("src.income.other", 3), ("src.income.other_2", 4)]);
    assert_eq!(report.unmapped.len(), 5);
}

/// The report is a wire type and gives one table per list.
#[test]
fn the_report_round_trips_and_gives_tables() {
    let report = no_cost_split().coverage(&registry()).expect("report");
    let json = serde_json::to_string(&report).expect("json");
    assert!(json.contains(r#""status":"no_data""#) || json.contains(r#""status":"blocked""#));
    let back: MappingReport = serde_json::from_str(&json).expect("report");
    assert_eq!(back, report);

    let names = |table: &finstack_quant_core::table::TableEnvelope| {
        table
            .get_columns()
            .iter()
            .map(|column| column.name.clone())
            .collect::<Vec<_>>()
    };
    let items = report.to_items_table().expect("valid table");
    items.validate().expect("items table");
    assert_eq!(items.get_row_count(), 48);
    assert_eq!(
        names(&items),
        [
            "item",
            "name",
            "status",
            "rows",
            "reported_periods",
            "derivation",
            "derived_periods",
            "cumulative",
            "needs",
            "blocks"
        ]
    );
    let metrics = report.to_metrics_table().expect("valid table");
    metrics.validate().expect("metrics table");
    assert_eq!(metrics.get_row_count(), report.metrics.len());
    assert_eq!(
        names(&metrics),
        ["metric", "name", "status", "missing", "needs", "no_data"]
    );
    let unmapped = report.to_unmapped_table().expect("unmapped table");
    unmapped.validate().expect("unmapped table");
    assert_eq!(names(&unmapped), ["node", "section", "label", "row"]);
    assert_eq!(unmapped.get_row_count(), 1);
    let findings = report.to_findings_table().expect("valid table");
    findings.validate().expect("findings table");
    assert_eq!(names(&findings), ["code", "item", "rows", "message"]);
    assert_eq!(findings.get_row_count(), 0);
}
