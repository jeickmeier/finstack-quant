//! Table contracts of the factor and position risk decomposition exports.

use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_factor::risk::{
    FactorContribution, PositionBudgetEntry, PositionEsContribution, PositionFactorContribution,
    PositionResidualContribution, PositionVarContribution, ResidualContributionSource,
    RiskBudgetResult, RiskDecomposition,
};
use finstack_quant_factor::{FactorId, RiskMeasure};

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn data<'a>(table: &'a TableEnvelope, name: &str) -> &'a TableColumnData {
    &table
        .column(name)
        .unwrap_or_else(|| panic!("missing column {name}"))
        .data
}

fn strings(values: &[&str]) -> TableColumnData {
    TableColumnData::String(values.iter().map(|v| (*v).to_owned()).collect())
}

fn factor_rows() -> Vec<FactorContribution> {
    vec![
        FactorContribution {
            factor_id: FactorId::new("rates::usd"),
            absolute_risk: 120.0,
            relative_risk: Some(0.6),
            marginal_risk: Some(0.12),
        },
        FactorContribution {
            factor_id: FactorId::new("credit::ig"),
            absolute_risk: 80.0,
            relative_risk: Some(0.4),
            marginal_risk: Some(0.08),
        },
    ]
}

fn position_factor_rows() -> Vec<PositionFactorContribution> {
    vec![
        PositionFactorContribution {
            position_id: "BOND-A".into(),
            factor_id: FactorId::new("rates::usd"),
            risk_contribution: 70.0,
        },
        PositionFactorContribution {
            position_id: "BOND-B".into(),
            factor_id: FactorId::new("credit::ig"),
            risk_contribution: -5.5,
        },
    ]
}

fn residual_rows() -> Vec<PositionResidualContribution> {
    vec![
        PositionResidualContribution {
            position_id: "BOND-A".into(),
            residual_variance: 4.0,
            source: ResidualContributionSource::FromCreditModel {
                issuer_id: "ACME".into(),
            },
        },
        PositionResidualContribution {
            position_id: "SWAP-1".into(),
            residual_variance: 1.5,
            source: ResidualContributionSource::Other,
        },
    ]
}

fn budget_rows() -> Vec<PositionBudgetEntry> {
    vec![
        PositionBudgetEntry {
            position_id: "BOND-A".into(),
            actual_component_var: 150.0,
            target_component_var: 100.0,
            utilization: 1.5,
            excess: 50.0,
            breach: true,
        },
        PositionBudgetEntry {
            position_id: "BOND-B".into(),
            actual_component_var: 40.0,
            target_component_var: 80.0,
            utilization: 0.5,
            excess: -40.0,
            breach: false,
        },
    ]
}

#[test]
fn factor_contribution_table_keeps_slice_order_and_schema() {
    let rows = factor_rows();
    let table = FactorContribution::table_from_rows(&rows).expect("factor table");

    assert_eq!(
        names(&table),
        [
            "factor_id",
            "absolute_risk",
            "relative_risk",
            "marginal_risk"
        ]
    );
    assert_eq!(table.get_row_count(), 2);
    assert!(table.get_metadata().is_empty());
    assert_eq!(
        data(&table, "factor_id"),
        &strings(&["rates::usd", "credit::ig"])
    );
    assert_eq!(
        data(&table, "absolute_risk"),
        &TableColumnData::Float64(vec![120.0, 80.0])
    );
    assert_eq!(
        data(&table, "relative_risk"),
        &TableColumnData::NullableFloat64(vec![Some(0.6), Some(0.4)])
    );
    assert_eq!(
        data(&table, "marginal_risk"),
        &TableColumnData::NullableFloat64(vec![Some(0.12), Some(0.08)])
    );

    let single = rows[1].to_table().expect("single-row table");
    assert_eq!(single.get_row_count(), 1);
    assert_eq!(names(&single), names(&table));
    assert_eq!(data(&single, "factor_id"), &strings(&["credit::ig"]));

    let empty = FactorContribution::table_from_rows(&[]).expect("empty table");
    assert!(empty.is_empty());
    assert_eq!(names(&empty), names(&table));
}

#[test]
fn position_factor_contribution_table_pairs_positions_with_factors() {
    let rows = position_factor_rows();
    let table = PositionFactorContribution::table_from_rows(&rows).expect("table");

    assert_eq!(
        names(&table),
        ["position_id", "factor_id", "risk_contribution"]
    );
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(data(&table, "position_id"), &strings(&["BOND-A", "BOND-B"]));
    assert_eq!(
        data(&table, "factor_id"),
        &strings(&["rates::usd", "credit::ig"])
    );
    assert_eq!(
        data(&table, "risk_contribution"),
        &TableColumnData::Float64(vec![70.0, -5.5])
    );

    let single = rows[0].to_table().expect("single row");
    assert_eq!(single.get_row_count(), 1);
    assert_eq!(
        data(&single, "risk_contribution"),
        &TableColumnData::Float64(vec![70.0])
    );
    assert!(
        PositionFactorContribution::table_from_rows(&[])
            .expect("empty")
            .is_empty()
    );
}

#[test]
fn position_residual_table_splits_source_into_kind_and_nullable_issuer() {
    let rows = residual_rows();
    let table = PositionResidualContribution::table_from_rows(&rows).expect("table");

    assert_eq!(
        names(&table),
        [
            "position_id",
            "residual_variance",
            "source_kind",
            "source_issuer_id"
        ]
    );
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(data(&table, "position_id"), &strings(&["BOND-A", "SWAP-1"]));
    assert_eq!(
        data(&table, "residual_variance"),
        &TableColumnData::Float64(vec![4.0, 1.5])
    );
    assert_eq!(
        data(&table, "source_kind"),
        &strings(&["from_credit_model", "other"])
    );
    assert_eq!(
        data(&table, "source_issuer_id"),
        &TableColumnData::NullableString(vec![Some("ACME".into()), None])
    );

    let single = rows[1].to_table().expect("single row");
    assert_eq!(
        data(&single, "source_issuer_id"),
        &TableColumnData::NullableString(vec![None])
    );
    let empty = PositionResidualContribution::table_from_rows(&[]).expect("empty");
    assert!(empty.is_empty());
    assert_eq!(empty.get_columns().len(), 4);
}

#[test]
fn risk_decomposition_tables_export_each_contribution_list() {
    let decomposition = RiskDecomposition {
        total_risk: 200.0,
        measure: RiskMeasure::Variance,
        factor_contributions: factor_rows(),
        residual_risk: 5.5,
        position_factor_contributions: position_factor_rows(),
        position_residual_contributions: residual_rows(),
        unmodelled_risk: Vec::new(),
    };

    assert_eq!(
        decomposition.to_factor_table().expect("factor table"),
        FactorContribution::table_from_rows(&decomposition.factor_contributions)
            .expect("direct factor table")
    );
    let position_factor = decomposition
        .to_position_factor_table()
        .expect("position factor table");
    assert_eq!(position_factor.get_row_count(), 2);
    assert_eq!(
        data(&position_factor, "position_id"),
        &strings(&["BOND-A", "BOND-B"])
    );
    let residual = decomposition
        .to_position_residual_table()
        .expect("residual table");
    assert_eq!(residual.get_row_count(), 2);
    assert_eq!(
        data(&residual, "source_kind"),
        &strings(&["from_credit_model", "other"])
    );
}

#[test]
fn position_var_contribution_table_keeps_optional_measures_nullable() {
    let contribution = PositionVarContribution {
        position_id: "BOND-A".into(),
        component_var: 42.0,
        relative_var: Some(0.25),
        marginal_var: Some(0.7),
        incremental_var: None,
    };
    let table = contribution.to_table().expect("var table");

    assert_eq!(
        names(&table),
        [
            "position_id",
            "component_var",
            "relative_var",
            "marginal_var",
            "incremental_var"
        ]
    );
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(data(&table, "position_id"), &strings(&["BOND-A"]));
    assert_eq!(
        data(&table, "component_var"),
        &TableColumnData::Float64(vec![42.0])
    );
    assert_eq!(
        data(&table, "relative_var"),
        &TableColumnData::NullableFloat64(vec![Some(0.25)])
    );
    assert_eq!(
        data(&table, "marginal_var"),
        &TableColumnData::NullableFloat64(vec![Some(0.7)])
    );
    assert_eq!(
        data(&table, "incremental_var"),
        &TableColumnData::NullableFloat64(vec![None])
    );
}

#[test]
fn position_es_contribution_table_keeps_marginal_es_nullable() {
    let mut contribution = PositionEsContribution {
        position_id: "SWAP-1".into(),
        component_es: 60.0,
        relative_es: Some(0.3),
        marginal_es: None,
    };
    let table = contribution.to_table().expect("es table");

    assert_eq!(
        names(&table),
        ["position_id", "component_es", "relative_es", "marginal_es"]
    );
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(data(&table, "position_id"), &strings(&["SWAP-1"]));
    assert_eq!(
        data(&table, "component_es"),
        &TableColumnData::Float64(vec![60.0])
    );
    assert_eq!(
        data(&table, "relative_es"),
        &TableColumnData::NullableFloat64(vec![Some(0.3)])
    );
    assert_eq!(
        data(&table, "marginal_es"),
        &TableColumnData::NullableFloat64(vec![None])
    );

    contribution.marginal_es = Some(1.2);
    assert_eq!(
        data(&contribution.to_table().expect("es table"), "marginal_es"),
        &TableColumnData::NullableFloat64(vec![Some(1.2)])
    );
}

#[test]
fn risk_budget_tables_export_utilization_rows() {
    let rows = budget_rows();
    let table = PositionBudgetEntry::table_from_rows(&rows).expect("budget table");

    assert_eq!(
        names(&table),
        [
            "position_id",
            "actual_component_var",
            "target_component_var",
            "utilization",
            "excess",
            "breach"
        ]
    );
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        data(&table, "breach"),
        &TableColumnData::Boolean(rows.iter().map(|row| row.breach).collect())
    );
    assert_eq!(data(&table, "position_id"), &strings(&["BOND-A", "BOND-B"]));
    assert_eq!(
        data(&table, "actual_component_var"),
        &TableColumnData::Float64(vec![150.0, 40.0])
    );
    assert_eq!(
        data(&table, "target_component_var"),
        &TableColumnData::Float64(vec![100.0, 80.0])
    );
    assert_eq!(
        data(&table, "utilization"),
        &TableColumnData::Float64(vec![1.5, 0.5])
    );
    assert_eq!(
        data(&table, "excess"),
        &TableColumnData::Float64(vec![50.0, -40.0])
    );

    let single = rows[0].to_table().expect("single entry");
    assert_eq!(single.get_row_count(), 1);
    assert_eq!(
        data(&single, "excess"),
        &TableColumnData::Float64(vec![50.0])
    );

    let result = RiskBudgetResult {
        positions: rows,
        total_overbudget: 50.0,
        has_breach: true,
        utilization_threshold: 1.1,
    };
    assert_eq!(result.to_table().expect("result table"), table);
    assert!(
        PositionBudgetEntry::table_from_rows(&[])
            .expect("empty")
            .is_empty()
    );
}
