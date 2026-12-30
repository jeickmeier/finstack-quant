//! Integration tests for results export functionality.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, ForecastMethod, ForecastSpec};
use indexmap::indexmap;
use serde_json::json;

fn string_column<'a>(
    table: &'a finstack_quant_core::table::TableEnvelope,
    name: &str,
) -> &'a [String] {
    match &table.column(name).unwrap().data {
        finstack_quant_core::table::TableColumnData::String(values) => values,
        other => panic!("expected string column, got {other:?}"),
    }
}

fn float_column(table: &finstack_quant_core::table::TableEnvelope, name: &str) -> Vec<f64> {
    match &table.column(name).unwrap().data {
        finstack_quant_core::table::TableColumnData::NullableFloat64(values) => values
            .iter()
            .map(|value| value.expect("every cell of this fixture has a value"))
            .collect(),
        other => panic!("expected nullable float column, got {other:?}"),
    }
}

#[test]
fn test_export_to_table_long() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let table = results.to_table_long().unwrap();

    // Should have 3 nodes × 2 periods = 6 rows
    assert_eq!(table.get_row_count(), 6);
    assert_eq!(
        table
            .get_columns()
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        [
            "node_id",
            "period_id",
            "status",
            "value",
            "amount",
            "currency",
            "value_type",
            "reason",
            "source"
        ]
    );
}

#[test]
fn test_export_to_table_wide() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let table = results.to_table_wide().unwrap();

    // Should have 2 periods (rows)
    assert_eq!(table.get_row_count(), 2);
    // Should have 4 columns: period_id + 3 nodes
    assert_eq!(table.get_columns().len(), 4);

    // Check column names
    let col_names: Vec<String> = table.get_columns().iter().map(|c| c.name.clone()).collect();
    assert!(col_names.contains(&"period_id".to_string()));
    assert!(col_names.contains(&"revenue".to_string()));
    assert!(col_names.contains(&"cogs".to_string()));
    assert!(col_names.contains(&"gross_profit".to_string()));

    // Check first row values
    let revenue = float_column(&table, "revenue");
    assert_eq!(revenue[0], 100_000.0);
    assert_eq!(revenue[1], 110_000.0);

    let cogs = float_column(&table, "cogs");
    assert_eq!(cogs[0], 60_000.0);
    assert_eq!(cogs[1], 66_000.0);
}

#[test]
fn test_export_complete_pl_model() {
    let model = {
        let mut model_builder = ModelBuilder::new("Complete P&L");
        model_builder
            .periods("2025Q1..2025Q4", Some("2025Q1"))
            .unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => json!(0.05) },
            )
            .unwrap(),
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder.value(
            "opex",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(20_000.0),
            )],
        );
        model_builder.forecast(
            "opex",
            ForecastSpec::from_params(ForecastMethod::ForwardFill, indexmap! {}).unwrap(),
        );
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder
            .compute("operating_income", "gross_profit - opex")
            .unwrap();
        model_builder
            .compute("gross_margin", "gross_profit / revenue")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Test long format
    let table_long = results.to_table_long().unwrap();
    assert_eq!(table_long.get_row_count(), 24); // 6 nodes × 4 periods

    // Test wide format
    let table_wide = results.to_table_wide().unwrap();
    assert_eq!(table_wide.get_row_count(), 4); // 4 periods
    assert_eq!(table_wide.get_columns().len(), 7); // period_id + 6 nodes

    // Verify some calculated values
    let gross_margin = float_column(&table_wide, "gross_margin");
    // All quarters should have ~0.4 gross margin (40%)
    assert_eq!(
        string_column(&table_wide, "period_id"),
        ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    );
    assert_eq!(gross_margin.len(), 4);
    for margin in gross_margin {
        assert!((margin - 0.4).abs() < 0.001);
    }
}

#[test]
fn test_export_with_multiple_periods() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..2025Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder.compute("doubled", "revenue * 2").unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Test long format
    let table_long = results.to_table_long().unwrap();
    assert_eq!(table_long.get_row_count(), 8); // 2 nodes × 4 periods

    // Test wide format
    let table_wide = results.to_table_wide().unwrap();
    assert_eq!(table_wide.get_row_count(), 4); // 4 periods
    assert_eq!(table_wide.get_columns().len(), 3); // period_id + 2 nodes

    // Verify period ordering in wide format
    let period_ids = string_column(&table_wide, "period_id");
    assert_eq!(period_ids[0], "2025Q1");
    assert_eq!(period_ids[1], "2025Q2");
    assert_eq!(period_ids[2], "2025Q3");
    assert_eq!(period_ids[3], "2025Q4");
}

#[test]
fn test_export_with_calculated_metrics() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(60_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(66_000.0),
                ),
            ],
        );
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder
            .compute("gross_margin", "gross_profit / revenue")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let table_wide = results.to_table_wide().unwrap();

    // Should include revenue, cogs, and all calculated metrics
    assert!(table_wide.get_row_count() > 0);
    let col_names: Vec<String> = table_wide
        .get_columns()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert!(col_names.contains(&"revenue".to_string()));
    assert!(col_names.contains(&"cogs".to_string()));
    assert!(col_names.contains(&"gross_profit".to_string()));
    assert!(col_names.contains(&"gross_margin".to_string()));
}

#[test]
fn test_empty_results_export() {
    let results = StatementResult::default();

    let table_long = results.to_table_long().unwrap();
    assert_eq!(table_long.get_row_count(), 0);
    assert_eq!(table_long.get_columns().len(), 9);

    let table_wide = results.to_table_wide().unwrap();
    assert_eq!(table_wide.get_row_count(), 0);
    assert_eq!(table_wide.get_columns().len(), 1); // Just period_id column
}

#[test]
fn test_export_preserves_period_order() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..2025Q4", None).unwrap();
        model_builder.value(
            "value",
            &[
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(4.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(2.0),
                ),
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(3.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let table_wide = results.to_table_wide().unwrap();

    // Periods should be sorted in chronological order
    let period_ids = string_column(&table_wide, "period_id");
    assert_eq!(period_ids[0], "2025Q1");
    assert_eq!(period_ids[1], "2025Q2");
    assert_eq!(period_ids[2], "2025Q3");
    assert_eq!(period_ids[3], "2025Q4");

    // Values should match the sorted order
    let values = float_column(&table_wide, "value");
    assert_eq!(values[0], 1.0);
    assert_eq!(values[1], 2.0);
    assert_eq!(values[2], 3.0);
    assert_eq!(values[3], 4.0);
}
