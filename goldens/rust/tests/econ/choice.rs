//! Discrete choice tests cover fitted probabilities, likelihoods and effects across binary
//! and multicategory outcomes.
//! Independent package estimates and hand-solvable choice designs.

use finstack_quant_core::Result;
use finstack_quant_econ::{ChoiceModel, ChoiceSpec, choice};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Diagnostic {
    name: String,
    df: usize,
    statistic: f64,
    probability: f64,
}

#[derive(Deserialize)]
struct Case {
    spec: ChoiceSpec,
    coefficients: Vec<f64>,
    log_likelihood: f64,
    probabilities: Vec<Vec<f64>>,
    classification: Vec<usize>,
    marginal_effects: Vec<f64>,
    effect_std_errors: Option<Vec<f64>>,
    diagnostic: Option<Diagnostic>,
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected} (absolute tolerance {tolerance})"
    );
}

fn compare(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b, tolerance);
    }
}

#[test]
fn likelihoods_effects_and_diagnostics_match_glm_mass_and_nnet() -> Result<()> {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/choice.json")).unwrap();
    assert_eq!(suite.cases.len(), 6);
    for case in suite.cases {
        let fit = choice(&case.spec)?;
        let tolerance = match fit.model {
            ChoiceModel::BinaryLogit | ChoiceModel::BinaryProbit => 2e-7,
            _ => 2e-5,
        };
        assert_eq!(fit.categories, case.spec.categories);
        assert_eq!(fit.names, case.spec.names);
        assert_eq!(fit.effects, case.spec.effects);
        compare(&fit.coefficients, &case.coefficients, tolerance);
        close(fit.log_likelihood, case.log_likelihood, tolerance);
        assert_eq!(fit.classification, case.classification);
        assert_eq!(fit.probabilities.len(), case.probabilities.len());
        for (actual, expected) in fit.probabilities.iter().zip(case.probabilities) {
            compare(actual, &expected, tolerance);
        }
        assert_eq!(fit.marginal_effects.len(), case.marginal_effects.len());
        for (i, expected) in case.marginal_effects.iter().enumerate() {
            compare(&fit.marginal_effects[i], &[*expected], tolerance);
            if let Some(errors) = &case.effect_std_errors {
                compare(&fit.effect_std_errors[i], &[errors[i]], tolerance);
            }
        }
        if let Some(test) = case.diagnostic {
            let result = fit.diagnostic.unwrap();
            assert_eq!(result.test, test.name);
            assert_eq!(result.df, test.df);
            assert_eq!(result.unavailable, None);
            close(result.statistic.unwrap(), test.statistic, tolerance);
            close(result.p_value.unwrap(), test.probability, tolerance);
        } else {
            assert_eq!(fit.diagnostic, None);
        }
    }
    Ok(())
}

#[test]
fn ordered_location_scores_and_rebased_hausman_match_package_contrasts() -> Result<()> {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/choice.json")).unwrap();
    let logistic = choice(&suite.cases[3].spec)?;
    let probit = choice(&suite.cases[4].spec)?;
    assert_eq!(logistic.terms, ["x", "cut[1]", "cut[2]"]);
    compare(
        &logistic.generalized_residuals[0],
        &[-0.3307633414939559],
        2e-5,
    );
    compare(
        &logistic.generalized_residuals[4],
        &[0.5840340658869181],
        2e-5,
    );
    compare(
        &logistic.generalized_residuals[5],
        &[0.914797407380874],
        2e-5,
    );
    compare(
        &probit.generalized_residuals[0],
        &[-0.5705158361568596],
        2e-5,
    );
    compare(
        &probit.generalized_residuals[4],
        &[0.8091035577084682],
        2e-5,
    );
    compare(
        &probit.generalized_residuals[5],
        &[1.8289292054163298],
        2e-5,
    );
    let mut spec = suite.cases[5].spec.clone();
    spec.omit = Some(0);
    let test = choice(&spec)?.diagnostic.unwrap();
    assert_eq!(test.df, 2);
    close(test.statistic.unwrap(), 0.03404177034071815, 2e-5);
    Ok(())
}
