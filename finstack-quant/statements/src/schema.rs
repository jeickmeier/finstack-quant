//! Canonical JSON Schema registry owned by the statements crate.

use serde_json::Value;

use crate::adjustments::{NormalizationConfig, NormalizationResult};
use crate::checks::CheckSuiteSpec;
use crate::coverage::MappingReport;
use crate::evaluator::{
    DatedCell, MonteCarloBreachResult, MonteCarloBreachSpec, MonteCarloConfig, MonteCarloResults,
    PricingFlowSelection, RollupSpec, StatementResult,
};
use crate::registry::MetricRegistry;
use crate::source::{MappingDiff, RowDecision, RowSuggestion, SourceMapping, SourceTable};
use crate::taxonomy::Taxonomy;
use crate::types::{FinancialModelSpec, ForecastMethod, ForecastSpec, ModelEdit};

/// Canonical `$id` of a statements-owned schema file, as a `&'static str`
/// usable in `const` contexts.
///
/// # Arguments
///
/// * `$file` - Schema file name literal, e.g. `"statement_result.schema.json"`.
///
/// # Examples
///
/// ```
/// assert_eq!(
///     finstack_quant_statements::statements_schema_id!("statement_result.schema.json"),
///     "https://finstack_quant.dev/schemas/statements/1/statement_result.schema.json"
/// );
/// ```
#[macro_export]
macro_rules! statements_schema_id {
    ($file:literal) => {
        concat!("https://finstack_quant.dev/schemas/statements/1/", $file)
    };
}

/// Stable base URI for statements-owned schemas.
pub const STATEMENTS_SCHEMA_BASE: &str = statements_schema_id!("");

/// A runnable two-quarter model with one value node and one formula node.
///
/// Built with the model builder, so the published example is a model the
/// loader admits and the evaluator runs.
fn financial_model_examples() -> finstack_quant_core::Result<Vec<Value>> {
    use finstack_quant_core::dates::PeriodId;

    let mut builder = crate::builder::ModelBuilder::new("example_model");
    builder.periods("2024Q1..Q2", None)?;
    builder.value(
        "revenue",
        &[
            (PeriodId::quarter(2024, 1)?, 100.0.into()),
            (PeriodId::quarter(2024, 2)?, 110.0.into()),
        ],
    );
    builder.compute("gross_profit", "revenue * 0.4")?;
    let model = builder.build()?;

    let value = finstack_quant_core::schema::example_value(&model).map_err(|error| {
        finstack_quant_core::Error::Internal(format!("serialize financial model example: {error}"))
    })?;
    Ok(vec![value])
}

/// A canonical EBITDA add-back configuration.
///
/// Built from the public types rather than hand-written JSON so the published
/// example cannot drift from the contract it illustrates.
fn normalization_examples() -> finstack_quant_core::Result<Vec<Value>> {
    use crate::adjustments::{Adjustment, AdjustmentValue};

    let mut amounts = indexmap::IndexMap::new();
    for (label, amount) in [("2024Q1", 1_500_000.0), ("2024Q2", 1_250_000.0)] {
        let period: finstack_quant_core::dates::PeriodId = label.parse().map_err(|error| {
            finstack_quant_core::Error::Internal(format!("parse example period {label}: {error}"))
        })?;
        amounts.insert(
            period,
            crate::types::AmountOrScalar::amount(
                amount,
                finstack_quant_core::currency::Currency::USD,
            )?,
        );
    }

    let config = NormalizationConfig {
        target_node: "ebitda".to_string(),
        output_node: "adjusted_ebitda".to_string(),
        adjustments: vec![
            Adjustment {
                id: "restructuring".to_string(),
                name: "Restructuring charges".to_string(),
                category: Some("non_recurring".to_string()),
                value: AdjustmentValue::Fixed { amounts },
                cap: None,
            },
            Adjustment {
                id: "run_rate_synergies".to_string(),
                name: "Run-rate cost synergies".to_string(),
                category: Some("synergies".to_string()),
                value: AdjustmentValue::FractionOfNode {
                    node_id: "revenue".to_string(),
                    fraction: 0.02,
                },
                cap: None,
            },
        ],
        basket_caps: Vec::new(),
    };

    let value = finstack_quant_core::schema::example_value(&config).map_err(|error| {
        finstack_quant_core::Error::Internal(format!("serialize normalization example: {error}"))
    })?;
    Ok(vec![value])
}

/// Canonical `StatementResult`: an empty evaluation envelope.
///
/// Minimal on purpose - its job is to show the envelope shape and the policy
/// stamps a caller reads back, not to carry a worked model.
/// One node over two periods: a monetary value cell and a missing cell.
fn statement_result_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::evaluator::StatementResult>(
        serde_json::json!({
            "schema_version": 1,
            "cells": {
                "revenue": {
                    "2025Q1": {
                        "status": "value",
                        "value": { "amount": "125.01", "currency": "USD" },
                        "source": "value"
                    },
                    "2025Q2": { "status": "missing" }
                }
            },
            "node_value_types": { "revenue": { "type": "monetary", "currency": "USD" } },
            "meta": { "num_nodes": 1, "num_periods": 2 }
        }),
    )
}

/// The method tag on its own.
fn forecast_method_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<ForecastMethod>(serde_json::json!(
        "growth_pct"
    ))
}

/// Fade a line to a target level, the shape every parameterized method takes.
fn forecast_spec_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<ForecastSpec>(serde_json::json!({
        "method": "fade_to_target",
        "params": { "target": 0.35, "shape": "linear" }
    }))
}

fn pricing_flow_selection_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<PricingFlowSelection>(serde_json::json!({
        "node_id": "capex",
        "currency": "USD",
        "sign": "outflow_magnitude",
        "periods": ["2025M03", "2025M05"],
        "date_convention": "end"
    }))
}

fn dated_cell_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<DatedCell>(serde_json::json!({
        "date": "2025-03-31",
        "period_id": "2025M03",
        "cell": {
            "status": "value",
            "value": { "amount": "125.01", "currency": "USD" },
            "source": "value"
        }
    }))
}

fn model_edit_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<ModelEdit>(serde_json::json!({
        "edit": "set_observation",
        "node_id": "revenue",
        "period": "2025Q1",
        "value": 110.0,
        "availability_date": "2025-05-15"
    }))
}

fn check_suite_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::checks::CheckSuiteSpec>(
        serde_json::json!({
            "name": "three_statement_integrity",
            "description": "Balance sheet articulation and a leverage sanity bound.",
            "builtin_checks": [{
                "type": "balance_sheet_articulation",
                "assets_nodes": ["total_assets"],
                "liabilities_nodes": ["total_liabilities"],
                "equity_nodes": ["total_equity"]
            }],
            "formula_checks": [{
                "id": "leverage_bound",
                "name": "Net leverage below 8x",
                "category": "credit_reasonableness",
                "severity": "warning",
                "mode": "predicate",
                "scope": "all_periods",
                "formula": "net_debt / ebitda < 8",
                "message_template": "Net leverage exceeds 8x"
            }]
        }),
    )
}

/// A one-metric registry in the `fin` namespace.
fn metric_registry_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::registry::MetricRegistry>(
        serde_json::json!({
            "namespace": "fin",
            "schema_version": 1,
            "metrics": [{
                "id": "gross_margin",
                "name": "Gross Margin",
                "formula": "gross_profit / revenue",
                "description": "Gross profit as a share of revenue.",
                "category": "margins",
                "unit_type": "percentage",
                "requires": ["gross_profit", "revenue"]
            }]
        }),
    )
}

/// One income-statement section in thousands from a numeric frame, with a
/// missing cell, and one section of text cells as a parsed document has them.
fn source_table_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<SourceTable>(serde_json::json!({
        "sections": [{
            "id": "income",
            "headers": ["FY2023", "FY2024"],
            "rows": [
                { "label": "Total net sales", "cells": [1100.0, 1200.0] },
                { "label": "Product costs", "cells": [-640.0, -700.0] },
                { "label": "Adjusted EBITDA", "cells": [null, 310.0] }
            ]
        }, {
            "id": "Consolidated Balance Sheets",
            "headers": ["June 30, 2025", "December 31, 2024"],
            "rows": [
                { "label": "Current assets:", "cells": [null, null] },
                { "label": "Cash and cash equivalents", "cells": ["$ 420", "$ 380"] },
                { "label": "Bank overdraft", "cells": ["(12)", "-"] }
            ]
        }]
    }))
}

/// A mapping with a summed item, a sign flip, a kept line and an ignored one.
fn mapping_report_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<MappingReport>(serde_json::json!({
        "taxonomy": "corporate",
        "items": [
            {
                "id": "ebitda",
                "name": "EBITDA",
                "status": "reported",
                "rows": [{
                    "node": "src.income.adjusted_ebitda",
                    "section": "income",
                    "label": "Adjusted EBITDA",
                    "row": 6
                }],
                "reported_periods": ["2025Q1", "2025Q2"],
                "derivation": "ebit + depreciation_amortization",
                "derived_periods": ["2025Q3", "2025Q4"]
            },
            {
                "id": "cfo",
                "name": "Cash from operations",
                "status": "no_data",
                "rows": [{
                    "node": "src.cash_flow.cash_from_operations",
                    "section": "cash_flow",
                    "label": "Cash from operations",
                    "row": 4
                }],
                "cumulative": ["src.cash_flow.cash_from_operations.ytd"]
            },
            {
                "id": "gross_profit",
                "name": "Gross profit",
                "status": "missing",
                "needs": ["cogs"],
                "blocks": ["fin.gross_margin"]
            }
        ],
        "metrics": [
            { "id": "fin.ebitda_margin", "name": "EBITDA Margin", "status": "available" },
            {
                "id": "fin.gross_margin",
                "name": "Gross Margin",
                "status": "blocked",
                "missing": [{ "id": "gross_profit", "needs": ["cogs"] }]
            },
            {
                "id": "fin.fcf_to_debt",
                "name": "FCF to Debt",
                "status": "no_data",
                "no_data": ["cfo", "capex"]
            }
        ],
        "unmapped": [{
            "node": "src.income.headcount",
            "section": "income",
            "label": "Headcount",
            "row": 7
        }],
        "findings": [{
            "code": "negative_item",
            "message": "'cogs' is negative in every period it is reported; its normal sign is positive, so a mapping row may need \"sign\": -1",
            "item": "cogs",
            "rows": [{
                "node": "src.income.cost_of_sales",
                "section": "income",
                "label": "Cost of sales",
                "row": 2
            }]
        }]
    }))
}

/// An exact proposal and a ranked near miss.
fn row_suggestion_examples() -> finstack_quant_core::Result<Vec<Value>> {
    let mut examples =
        finstack_quant_core::schema::example_from_json::<RowSuggestion>(serde_json::json!({
            "source": "Total net sales",
            "section": "Consolidated Statements of Operations",
            "occurrence": 1,
            "row": 1,
            "status": "exact",
            "to": "revenue",
            "candidates": [{ "item": "revenue", "score": 1.0, "alias": "total net sales" }]
        }))?;
    examples.extend(finstack_quant_core::schema::example_from_json::<
        RowSuggestion,
    >(serde_json::json!({
        "source": "Adjusted EBITDA",
        "section": "Key metrics",
        "occurrence": 1,
        "row": 1,
        "status": "ranked",
        "candidates": [{ "item": "ebitda", "score": 0.5, "alias": "ebitda" }]
    }))?);
    Ok(examples)
}

/// A ranked row given its item, and a reported-negative row given its sign.
fn row_decision_examples() -> finstack_quant_core::Result<Vec<Value>> {
    let mut examples = finstack_quant_core::schema::example_from_json::<RowDecision>(
        serde_json::json!({ "to": "ebitda" }),
    )?;
    examples.extend(
        finstack_quant_core::schema::example_from_json::<RowDecision>(
            serde_json::json!({ "to": "capex", "sign": -1 }),
        )?,
    );
    Ok(examples)
}

/// A next-period document with a new column, a renamed row and a row no
/// longer reported.
fn mapping_diff_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<MappingDiff>(serde_json::json!({
        "new_rows": [
            { "source": "Cost of revenue", "section": "income", "occurrence": 1, "row": 2 }
        ],
        "gone_rows": [
            { "source": "Cost of sales", "section": "income", "to": "cogs", "sign": -1 },
            { "source": "Inventories", "section": "balance", "to": "inventory" }
        ],
        "new_columns": [{ "header": "Q3 2025", "section": "income", "column": 1 }],
        "gone_columns": [{ "header": "Q2 2025", "period": "2025Q2" }]
    }))
}

fn source_mapping_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<SourceMapping>(serde_json::json!({
        "taxonomy": "corporate",
        "scale": 1000.0,
        "currency": "USD",
        "dash": "zero",
        "sections": { "Consolidated Statements of Operations": "income" },
        "columns": [
            { "header": "FY2023", "period": "2023" },
            { "header": "FY2024", "period": "2024" },
            { "header": "% change", "ignore": "a comparison, not a period" },
            { "header": "LTM Jun-25", "period": "2025Q2", "basis": "ltm" },
            { "section": "income", "column": 5, "period": "2025Q2" }
        ],
        "rows": [
            { "source": "Total net sales", "section": "income", "to": "revenue" },
            { "source": "Product costs", "section": "income", "to": "cogs", "sign": -1 },
            { "source": "Service costs", "section": "income", "to": "cogs", "sign": -1 },
            { "source": "Other", "section": "income", "occurrence": 2, "kind": "flow" },
            { "source": "Headcount", "section": "income", "kind": "stock", "scale": 1.0, "unit": "scalar" },
            { "source": "Deferred comp", "section": "income", "ignore": "below the line" }
        ]
    }))
}

/// A two-item taxonomy: a reported flow and an item derived from it.
fn taxonomy_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<Taxonomy>(serde_json::json!({
        "id": "corporate",
        "schema_version": 1,
        "items": [{
            "id": "revenue",
            "name": "Revenue",
            "statement": "income",
            "kind": "flow",
            "normal_sign": "positive",
            "description": "Net revenue for the period.",
            "aliases": ["rev", "total revenue", "net sales"]
        }, {
            "id": "gross_profit",
            "name": "Gross profit",
            "statement": "income",
            "kind": "flow",
            "normal_sign": "either",
            "derivation": "revenue - cogs"
        }]
    }))
}

/// A seeded 1,000-path run reporting the 5th, 50th and 95th percentiles of
/// revenue.
fn monte_carlo_config_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::evaluator::MonteCarloConfig>(
        serde_json::json!({
            "n_paths": 1000,
            "seed": "42",
            "metrics": ["revenue"],
            "percentiles": [0.05, 0.5, 0.95]
        }),
    )
}

/// The percentile bands of one metric over two forecast quarters.
fn monte_carlo_results_examples() -> finstack_quant_core::Result<Vec<Value>> {
    use finstack_quant_core::dates::PeriodId;

    let mut builder = crate::builder::ModelBuilder::new("revenue-simulation");
    builder.periods("2025Q1..Q2", None)?;
    builder.source_snapshot("forecast-example");
    builder.value(
        "revenue",
        &[
            (PeriodId::quarter(2025, 1)?, 1_000_000.0.into()),
            (PeriodId::quarter(2025, 2)?, 1_020_000.0.into()),
        ],
    );
    let model = builder.build()?;
    let config = MonteCarloConfig::new(4, 42, ["revenue"]);
    let results = crate::evaluator::Evaluator::new().evaluate_monte_carlo(&model, &config, None)?;
    let value = finstack_quant_core::schema::example_value(results).map_err(|error| {
        finstack_quant_core::Error::Internal(format!(
            "serialize Monte Carlo results example: {error}"
        ))
    })?;
    Ok(vec![value])
}

/// Quarterly results rolled up to annual: cash is a balance, margin a ratio.
fn rollup_spec_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::evaluator::RollupSpec>(
        serde_json::json!({
            "frequency": "annual",
            "methods": {"cash": "period_end", "ebitda_margin": "formula"}
        }),
    )
}

/// One quarter of EBITDA with a single restructuring add-back.
fn normalization_result_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::adjustments::NormalizationResult>(
        serde_json::json!({
            "value_type": {"type": "monetary", "currency": "USD"},
            "period": "2024Q1",
            "base_value": {"amount": "12000000", "currency": "USD"},
            "adjustments": [{
                "adjustment_id": "restructuring",
                "name": "Restructuring charges",
                "raw_amount": {"amount": "1500000", "currency": "USD"},
                "capped_amount": {"amount": "1500000", "currency": "USD"},
                "is_capped": false,
                "adjusted_value": {"amount": "13500000", "currency": "USD"}
            }],
            "final_value": {"amount": "13500000", "currency": "USD"}
        }),
    )
}

/// Breach specification testing whether leverage exceeds 5.0x in any forecast period.
fn monte_carlo_breach_spec_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::evaluator::MonteCarloBreachSpec>(
        serde_json::json!({
            "metric": "leverage",
            "direction": "above",
            "threshold": 5.0,
            "count_undefined_base_as_breach": true
        }),
    )
}

/// Breach summary across 1,000 simulated paths.
fn monte_carlo_breach_result_examples() -> finstack_quant_core::Result<Vec<Value>> {
    finstack_quant_core::schema::example_from_json::<crate::evaluator::MonteCarloBreachResult>(
        serde_json::json!({
            "metric": "leverage",
            "overall_probability": 0.12,
            "by_period": { "2025Q1": 0.05, "2025Q2": 0.12 },
            "breached_paths": 120,
            "undefined_base_paths": 8,
            "n_paths": 1000
        }),
    )
}

/// The crate's complete schema registry, in declaration order.
///
/// The shared renderer owns the order artifacts are published in.
///
/// This lives in the library, not the generator binary, so the generator, the
/// contract tests and the bindings all render from one definition. Render an
/// entry with [`finstack_quant_core::schema::SchemaArtifact::generate`].
pub const ARTIFACTS: &[finstack_quant_core::schema::SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        CheckSuiteSpec,
        "statements",
        "check_suite_spec",
        Input,
        "Serializable check suite: built-in checks, formula checks and filtering configuration."
    )
    .with_examples(check_suite_examples),
    finstack_quant_core::schema_artifact!(
        ForecastSpec,
        "statements",
        "forecast_spec",
        Input,
        "One forecast method with its typed parameters, in the wire shape of ForecastSpec."
    )
    .with_examples(forecast_spec_examples),
    finstack_quant_core::schema_artifact!(
        ForecastMethod,
        "statements",
        "forecast_method",
        Component,
        "The method tag of a forecast specification."
    )
    .with_examples(forecast_method_examples),
    finstack_quant_core::schema_artifact!(
        FinancialModelSpec,
        "statements",
        "financial_model_spec",
        Input,
        "Versioned financial statement model specification."
    )
    .with_summary(
        "Statement model graph: periods, nodes and the Value > Forecast > Formula precedence.",
    )
    .with_examples(financial_model_examples),
    finstack_quant_core::schema_artifact!(
        NormalizationConfig,
        "statements",
        "normalization_config",
        Component,
        "Financial statement normalization policy and adjustment catalog."
    )
    .with_summary("Add-back and deduction catalog applied to a target metric such as EBITDA.")
    .with_examples(normalization_examples),
    finstack_quant_core::schema_artifact!(
        StatementResult,
        "statements",
        "statement_result",
        Output,
        "Versioned financial statement evaluation result."
    )
    .with_summary("Evaluated node values per period, with policy stamps.")
    .with_examples(statement_result_examples),
    finstack_quant_core::schema_artifact!(
        MetricRegistry,
        "statements",
        "metric_registry",
        Input,
        "Namespaced catalog of reusable metric definitions."
    )
    .with_examples(metric_registry_examples),
    finstack_quant_core::schema_artifact!(
        Taxonomy,
        "statements",
        "taxonomy",
        Input,
        "Standard line items of one statement layout: statement, flow or balance, aliases and derivations."
    )
    .with_examples(taxonomy_examples),
    finstack_quant_core::schema_artifact!(
        SourceTable,
        "statements",
        "source_table",
        Input,
        "A borrower's statements as reported: sections of column headers and labelled rows of numbers."
    )
    .with_examples(source_table_examples),
    finstack_quant_core::schema_artifact!(
        SourceMapping,
        "statements",
        "source_mapping",
        Input,
        "How one borrower's reported layout maps onto a taxonomy: column periods, row targets, scale and sign."
    )
    .with_examples(source_mapping_examples),
    finstack_quant_core::schema_artifact!(
        RowSuggestion,
        "statements",
        "row_suggestion",
        Output,
        "The standard item proposed for one reported row, or the ranked candidates when none is certain."
    )
    .with_examples(row_suggestion_examples),
    finstack_quant_core::schema_artifact!(
        RowDecision,
        "statements",
        "row_decision",
        Input,
        "An analyst's decision for every reported row with one label: its item, sign, scale, kind, unit, total or reason to ignore it."
    )
    .with_examples(row_decision_examples),
    finstack_quant_core::schema_artifact!(
        MappingDiff,
        "statements",
        "mapping_diff",
        Output,
        "How a newly reported table differs from a saved mapping: new and gone rows, columns and sections."
    )
    .with_examples(mapping_diff_examples),
    finstack_quant_core::schema_artifact!(
        MappingReport,
        "statements",
        "mapping_report",
        Output,
        "What a model covers: each taxonomy item's source, each metric as available, blocked or without data, unmapped rows and warnings."
    )
    .with_examples(mapping_report_examples),
    finstack_quant_core::schema_artifact!(
        MonteCarloConfig,
        "statements",
        "monte_carlo_config",
        Input,
        "Path count, seed and reported percentiles of a Monte Carlo statement-model evaluation."
    )
    .with_examples(monte_carlo_config_examples),
    finstack_quant_core::schema_artifact!(
        MonteCarloResults,
        "statements",
        "monte_carlo_results",
        Output,
        "Percentile summaries of a Monte Carlo statement-model evaluation."
    )
    .with_examples(monte_carlo_results_examples),
    finstack_quant_core::schema_artifact!(
        MonteCarloBreachSpec,
        "statements",
        "monte_carlo_breach_spec",
        Input,
        "Directional breach test (above or below threshold, optional step-downs and distressed-tail counting) over Monte Carlo paths."
    )
    .with_examples(monte_carlo_breach_spec_examples),
    finstack_quant_core::schema_artifact!(
        MonteCarloBreachResult,
        "statements",
        "monte_carlo_breach_result",
        Output,
        "Overall and per-period breach probabilities, breached path counts, and undefined-base counts from Monte Carlo evaluation."
    )
    .with_examples(monte_carlo_breach_result_examples),
    finstack_quant_core::schema_artifact!(
        NormalizationResult,
        "statements",
        "normalization_result",
        Output,
        "Per-period normalization outcome: base value, applied adjustments and final value."
    )
    .with_examples(normalization_result_examples),
    finstack_quant_core::schema_artifact!(
        RollupSpec,
        "statements",
        "rollup_spec",
        Input,
        "Target frequency and per-node methods for rolling statement results up to coarser periods."
    )
    .with_examples(rollup_spec_examples),
    finstack_quant_core::schema_artifact!(
        PricingFlowSelection,
        "statements",
        "pricing_flow_selection",
        Input,
        "The monetary node, expected currency, sign convention, required periods and anchor date a pricing caller reads."
    )
    .with_examples(pricing_flow_selection_examples),
    finstack_quant_core::schema_artifact!(
        DatedCell,
        "statements",
        "dated_cell",
        Output,
        "One period of a dated statement export: the anchor date, the period and its typed cell."
    )
    .with_examples(dated_cell_examples),
    finstack_quant_core::schema_artifact!(
        ModelEdit,
        "statements",
        "model_edit",
        Input,
        "One named change to a financial model, applied atomically with the others in its batch."
    )
    .with_examples(model_edit_examples),
];
