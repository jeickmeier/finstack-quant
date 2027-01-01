//! Signed normal risk and VaR budgets against the 60-digit Gaussian reference.

use std::collections::BTreeMap;

use finstack_quant_factor::risk::{
    PositionRiskBudget, PositionRiskRequest, PositionRiskSource, evaluate_risk_budget,
    evaluate_risk_budget_from_decomposition, position_risk_report,
};
use finstack_quant_goldens::data_path;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    source: String,
    assumptions: String,
    units: String,
    absolute_tolerance: f64,
    portfolio_var: f64,
    portfolio_es: f64,
    positions: Vec<Position>,
    total_overbudget: f64,
    has_breach: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Position {
    position_id: String,
    actual_component_var: f64,
    target_component_var: f64,
    utilization: f64,
    excess: f64,
    breach: bool,
}

#[test]
fn signed_normal_budget_matches_gaussian_integral() -> finstack_quant_core::Result<()> {
    let reference: Reference = serde_json::from_slice(
        &std::fs::read(data_path("models/risk_budget.json")).expect("Gaussian integral reference"),
    )
    .expect("typed budget reference");
    assert!(reference.source.contains("risk_budget_reference.py"));
    assert!(reference.assumptions.contains("signed 5% tail"));
    assert!(reference.units.contains("Returns in decimal units"));
    let close = |actual: f64, expected: f64| {
        assert!(
            (actual - expected).abs() <= reference.absolute_tolerance,
            "{actual} vs {expected}"
        );
    };
    let ids = vec!["A".into(), "B".into()];
    let targets = BTreeMap::from([("A".into(), 0.5), ("B".into(), 0.5)]);
    let request = PositionRiskRequest::new(
        ids.clone(),
        PositionRiskSource::parametric(
            vec![0.6, 0.4],
            vec![vec![0.04, 0.], vec![0., 0.01]],
            false,
        )?,
        0.95,
        1.0,
        "returns".into(),
        Some(PositionRiskBudget::new(targets.clone(), 1.1)?),
    )?;
    let report = position_risk_report(&request)?;
    let risk = report.decomposition;
    close(risk.portfolio_var, reference.portfolio_var);
    close(risk.portfolio_es, reference.portfolio_es);
    let components = [risk.component_var("A")?, risk.component_var("B")?];
    for budget in [
        report.budget.expect("requested"),
        evaluate_risk_budget_from_decomposition(&risk, &targets, 1.2)?,
        evaluate_risk_budget(ids, &components, &[0.5, 0.5], risk.portfolio_var, 1.2)?,
    ] {
        assert_eq!(budget.has_breach, reference.has_breach);
        close(budget.total_overbudget, reference.total_overbudget);
        assert_eq!(budget.positions.len(), reference.positions.len());
        for (actual, expected) in budget.positions.iter().zip(&reference.positions) {
            assert_eq!(actual.position_id, expected.position_id);
            assert_eq!(actual.breach, expected.breach);
            assert_eq!(actual.target_var_share, 0.5);
            close(actual.actual_component_var, expected.actual_component_var);
            close(actual.target_component_var, expected.target_component_var);
            close(actual.utilization, expected.utilization);
            close(actual.excess, expected.excess);
        }
    }
    Ok(())
}
