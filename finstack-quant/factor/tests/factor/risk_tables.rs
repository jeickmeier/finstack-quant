//! Table contracts of the factor and position risk decomposition exports.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_factor::risk::{
    FactorContribution, PositionBudgetEntry, PositionEsContribution, PositionFactorContribution,
    PositionResidualContribution, PositionRiskDecomposition, PositionRiskRequest,
    PositionRiskSource, PositionVarContribution, ResidualContributionSource, evaluate_risk_budget,
    parametric_var_decomposition, position_risk_report,
};
use finstack_quant_factor::risk::{
    ResidualAllocation, ResidualOverlay, ResidualSource, VarianceAmount,
    apply_residual_contributions, decompose_factors,
};
use finstack_quant_factor::{
    FactorBasis, FactorCoordinate, FactorCovarianceMatrix, FactorId, RiskMeasure, SensitivityMatrix,
};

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
            variance_contribution: VarianceAmount::Finite(120.0),
            variance_derivative: VarianceAmount::Finite(0.12),
            absolute_risk: 120.0,
            relative_risk: Some(0.6),
            marginal_risk: Some(0.12),
        },
        FactorContribution {
            factor_id: FactorId::new("credit::ig"),
            variance_contribution: VarianceAmount::Finite(80.0),
            variance_derivative: VarianceAmount::Finite(0.08),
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
            variance_contribution: VarianceAmount::Finite(70.0),
            risk_contribution: 70.0,
        },
        PositionFactorContribution {
            position_id: "BOND-B".into(),
            factor_id: FactorId::new("credit::ig"),
            variance_contribution: VarianceAmount::Finite(-5.5),
            risk_contribution: -5.5,
        },
    ]
}

fn residual_rows() -> Vec<PositionResidualContribution> {
    vec![
        PositionResidualContribution {
            position_id: "BOND-A".into(),
            risk_contribution: 4.0,
            residual_variance: 4.0,
            source: ResidualContributionSource::FromCreditModel {
                issuer_id: "ACME".into(),
            },
        },
        PositionResidualContribution {
            position_id: "SWAP-1".into(),
            risk_contribution: 1.5,
            residual_variance: 1.5,
            source: ResidualContributionSource::Other,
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
            "marginal_risk",
            "variance_contribution",
            "variance_derivative"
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
        [
            "position_id",
            "factor_id",
            "risk_contribution",
            "variance_contribution"
        ]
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
            "source_issuer_id",
            "risk_contribution"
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
    assert_eq!(empty.get_columns().len(), 5);
}

#[test]
fn risk_decomposition_tables_export_each_contribution_list() {
    // One factor and two holdings give the full two-row grid. Unit
    // covariance and deltas 7 and 3 give 100 USD² plus 5.5 USD² residual.
    let ids = vec![FactorId::new("rates::usd")];
    let covariance = FactorCovarianceMatrix::new(ids.clone(), vec![1.]).unwrap();
    let matrix = SensitivityMatrix::from_rows(
        vec!["BOND-A".into(), "BOND-B".into()],
        ids,
        vec![vec![7.], vec![3.]],
    )
    .unwrap();
    let basis = FactorBasis {
        reporting_currency: Currency::USD,
        horizon_years: 1.,
        sensitivity_units: vec![FactorCoordinate::RatesBp],
        covariance_units: vec![FactorCoordinate::RatesBp],
    };
    let mut decomposition =
        decompose_factors(&matrix, &covariance, &RiskMeasure::Variance, &basis).unwrap();
    let credit = ResidualContributionSource::FromCreditModel {
        issuer_id: "ACME".into(),
    };
    apply_residual_contributions(
        &mut decomposition,
        ResidualOverlay {
            reporting_currency: Currency::USD,
            horizon_years: 1.,
            zero_cross_covariance: true,
            sources: vec![
                ResidualSource {
                    source: credit.clone(),
                    variance: 4.,
                },
                ResidualSource {
                    source: ResidualContributionSource::Other,
                    variance: 1.5,
                },
            ],
            allocations: vec![
                ResidualAllocation {
                    position_id: "BOND-A".into(),
                    source: credit,
                    residual_variance: 4.,
                },
                ResidualAllocation {
                    position_id: "BOND-B".into(),
                    source: ResidualContributionSource::Other,
                    residual_variance: 1.5,
                },
            ],
        },
    )
    .unwrap();
    assert_eq!(decomposition.total_risk, 105.5);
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
        data(&position_factor, "variance_contribution"),
        &TableColumnData::NullableFloat64(vec![Some(70.), Some(30.)])
    );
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

fn historical_rows() -> PositionRiskDecomposition {
    // Worst two portfolio outcomes are -260 and -140. Their mean is -200.
    // The hedge rows average +60 each. The consuming rows average -50,
    // -60 and -210, with respective loss shares 1/4, 3/10 and 21/20.
    position_risk_report(&PositionRiskRequest {
        position_ids: vec![
            "BOND-A".into(),
            "SWAP-1".into(),
            "C".into(),
            "D".into(),
            "E".into(),
        ],
        confidence: 0.75,
        horizon_years: 1.,
        units: "USD".into(),
        source: PositionRiskSource::Historical {
            pnls: vec![
                vec![70., 50., 0., 1., 2., 3., 4., 5.],
                vec![80., 40., 0., 1., 2., 3., 4., 5.],
                vec![-57., -43., 0., 1., 2., 3., 4., 5.],
                vec![-70., -50., 0., 1., 2., 3., 4., 5.],
                vec![-283., -137., 0., 1., 2., 3., 4., 5.],
            ],
            scenario_ids: None,
        },
        budget: None,
    })
    .expect("historical tail")
    .decomposition
}

#[test]
fn normal_short_position_tables_have_positive_marginals() {
    // Unit volatility on a short unit gives the 95% normal quantile and
    // density divided by .05 (independent statistics.NormalDist values).
    let normal =
        parametric_var_decomposition(&["Short".into()], &[-1.], &[1.], 0.95, false).unwrap();
    for (table, column, expected) in [
        (
            normal.var_contributions[0].to_table().unwrap(),
            "marginal_var",
            1.6448536269514724,
        ),
        (
            normal.es_contributions[0].to_table().unwrap(),
            "marginal_es",
            2.062712807507425,
        ),
    ] {
        let TableColumnData::NullableFloat64(values) = data(&table, column) else {
            panic!("expected nullable marginal")
        };
        assert_eq!(values.len(), 1);
        assert!((values[0].unwrap() - expected).abs() < 1e-14);
    }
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
    assert!(contribution.to_table().is_err());
    let risk = historical_rows();
    assert_eq!(risk.portfolio_var, -140.);
    let table = risk.var_contributions[0].to_table().expect("var table");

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
        &TableColumnData::NullableFloat64(vec![Some(-0.3)])
    );
    assert_eq!(
        data(
            &risk.var_contributions[2].to_table().unwrap(),
            "relative_var"
        ),
        &TableColumnData::NullableFloat64(vec![Some(0.25)])
    );
    assert_eq!(
        data(&table, "marginal_var"),
        &TableColumnData::NullableFloat64(vec![None])
    );
    assert_eq!(
        data(&table, "incremental_var"),
        &TableColumnData::NullableFloat64(vec![None])
    );
}

#[test]
fn position_es_contribution_table_keeps_marginal_es_nullable() {
    let contribution = PositionEsContribution {
        position_id: "SWAP-1".into(),
        component_es: 60.0,
        relative_es: Some(0.3),
        marginal_es: None,
    };
    assert!(contribution.to_table().is_err());
    let risk = historical_rows();
    assert_eq!(risk.portfolio_es, -200.);
    let table = risk.es_contributions[1].to_table().expect("es table");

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
        &TableColumnData::NullableFloat64(vec![Some(-0.3)])
    );
    assert_eq!(
        data(&risk.es_contributions[3].to_table().unwrap(), "relative_es"),
        &TableColumnData::NullableFloat64(vec![Some(0.3)])
    );
    assert_eq!(
        data(&table, "marginal_es"),
        &TableColumnData::NullableFloat64(vec![None])
    );

    assert!(
        PositionEsContribution {
            marginal_es: Some(1.2),
            ..contribution
        }
        .to_table()
        .is_err()
    );
}

#[test]
fn risk_budget_tables_export_utilization_rows() {
    // FACTOR-010 requires signed P&L and closure. The old projection carried
    // positive 150 and 40 against target levels 100 and 80, with no common
    // VaR. Confirm rejection on both the sign and closure boundaries.
    for (components, total) in [([150., 40.], 180.), ([-150., -40.], -180.)] {
        assert!(
            evaluate_risk_budget(
                vec!["BOND-A".into(), "BOND-B".into()],
                &components,
                &[0.5555555555555556, 0.4444444444444444],
                total,
                1.1
            )
            .is_err()
        );
    }
    // A third loss of 10 closes a 200 budget, preserving both original
    // target levels and utilization ratios. The third target is 20.
    let result = evaluate_risk_budget(
        vec!["BOND-A".into(), "BOND-B".into(), "BOND-C".into()],
        &[-150., -40., -10.],
        &[0.5, 0.4, 0.1],
        -200.,
        1.1,
    )
    .expect("closed budget");
    let rows = &result.positions;
    let table = PositionBudgetEntry::table_from_rows(rows).expect("budget table");

    assert_eq!(
        names(&table),
        [
            "position_id",
            "actual_component_var",
            "target_var_share",
            "target_component_var",
            "utilization",
            "excess",
            "breach"
        ]
    );
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(
        data(&table, "breach"),
        &TableColumnData::Boolean(vec![true, false, false])
    );
    assert_eq!(
        data(&table, "position_id"),
        &strings(&["BOND-A", "BOND-B", "BOND-C"])
    );
    assert_eq!(
        data(&table, "actual_component_var"),
        &TableColumnData::Float64(vec![-150.0, -40.0, -10.0])
    );
    assert_eq!(
        data(&table, "target_var_share"),
        &TableColumnData::Float64(vec![0.5, 0.4, 0.1])
    );
    assert_eq!(
        data(&table, "target_component_var"),
        &TableColumnData::Float64(vec![100.0, 80.0, 20.0])
    );
    assert_eq!(
        data(&table, "utilization"),
        &TableColumnData::Float64(vec![1.5, 0.5, 0.5])
    );
    assert_eq!(
        data(&table, "excess"),
        &TableColumnData::Float64(vec![50.0, -40.0, -10.0])
    );

    let single = rows[0].to_table().expect("single entry");
    assert_eq!(single.get_row_count(), 1);
    assert_eq!(
        data(&single, "excess"),
        &TableColumnData::Float64(vec![50.0])
    );

    assert_eq!(result.total_overbudget, 50.0);
    assert!(result.has_breach);
    assert_eq!(result.utilization_threshold, 1.1);
    assert_eq!(result.to_table().expect("result table"), table);
    assert!(
        PositionBudgetEntry::table_from_rows(&[])
            .expect("empty")
            .is_empty()
    );
}
