//! Discrete choice tests cover fitted probabilities, likelihoods and effects across binary
//! and multicategory outcomes.
//! Independent package estimates and hand-solvable choice designs.

use finstack_quant_core::Result;
use finstack_quant_econ::{ChoiceEffects, ChoiceModel, ChoiceSpec, choice};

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

fn constant() -> ChoiceSpec {
    ChoiceSpec {
        model: ChoiceModel::BinaryLogit,
        names: vec![],
        x: vec![vec![]; 4],
        y: vec![0, 1, 1, 1],
        categories: vec!["no".into(), "yes".into()],
        effects: ChoiceEffects::Average,
        threshold: None,
        brant: false,
        omit: None,
    }
}

#[test]
fn three_successes_in_four_have_known_log_odds_information_and_index_scores() -> Result<()> {
    let fit = choice(&constant())?;
    assert_eq!(fit.terms, ["intercept"]);
    compare(&fit.coefficients, &[1.0986122886681098], 1e-10);
    compare(&fit.std_errors, &[1.1547005383792517], 1e-10);
    compare(&fit.probabilities[0], &[0.25, 0.75], 1e-10);
    compare(&fit.generalized_residuals[0], &[-0.75], 1e-10);
    compare(&fit.generalized_residuals[1], &[0.25], 1e-10);
    assert_eq!(fit.confusion, [vec![0, 1], vec![0, 3]]);
    let probit = choice(&ChoiceSpec {
        model: ChoiceModel::BinaryProbit,
        ..constant()
    })?;
    compare(&probit.coefficients, &[0.6744897501960817], 1e-10);
    assert!(probit.odds_ratios.is_none());
    Ok(())
}

#[test]
fn two_supported_predictor_levels_have_known_event_odds_and_slope() -> Result<()> {
    // At x=1 the success odds are 1:3. At x=2 they are 3:1.
    let fit = choice(&ChoiceSpec {
        names: vec!["x".into()],
        x: vec![
            vec![1.],
            vec![1.],
            vec![1.],
            vec![1.],
            vec![2.],
            vec![2.],
            vec![2.],
            vec![2.],
        ],
        y: vec![0, 0, 0, 1, 0, 1, 1, 1],
        ..constant()
    })?;
    assert_eq!(fit.terms, ["intercept", "x"]);
    compare(
        &fit.coefficients,
        &[-3.295836866004329, 2.1972245773362196],
        1e-10,
    );
    compare(&fit.odds_ratios.unwrap(), &[9.], 1e-10);
    assert_eq!(fit.confusion, [vec![3, 1], vec![1, 3]]);
    Ok(())
}

#[test]
fn hausman_reports_unidentified_or_indefinite_differences() -> Result<()> {
    // Thirty rows, six at each score.
    let spec = ChoiceSpec {
        model: ChoiceModel::MultinomialLogit,
        names: vec!["x".into()],
        categories: vec!["low".into(), "medium".into(), "high".into()],
        x: [-2., -1., 0., 1., 2.]
            .iter()
            .flat_map(|&x| vec![vec![x]; 6])
            .collect(),
        y: vec![
            0, 0, 0, 0, 1, 2, 0, 0, 0, 1, 1, 2, 0, 0, 1, 1, 1, 2, 0, 1, 1, 1, 2, 2, 0, 1, 2, 2, 2,
            2,
        ],
        omit: Some(1),
        ..constant()
    };
    let test = choice(&spec)?.diagnostic.unwrap();
    assert!(test.unavailable.is_some());
    assert!(test.statistic.is_none());
    assert!(test.p_value.is_none());
    let fit = choice(&ChoiceSpec {
        model: ChoiceModel::MultinomialLogit,
        categories: vec!["a".into(), "b".into(), "c".into()],
        x: vec![vec![]; 6],
        y: vec![0, 0, 1, 1, 2, 2],
        omit: Some(0),
        ..constant()
    })?;
    assert!(fit.diagnostic.unwrap().unavailable.is_some());
    Ok(())
}

#[test]
fn rejects_separation_invalid_categories_and_incompatible_requests() {
    for model in [ChoiceModel::BinaryLogit, ChoiceModel::BinaryProbit] {
        let separated = ChoiceSpec {
            model,
            names: vec!["x".into()],
            x: vec![vec![-2.], vec![-1.], vec![1.], vec![2.]],
            y: vec![0, 0, 1, 1],
            ..constant()
        };
        assert!(choice(&separated).is_err());
    }
    for bad in [
        ChoiceSpec {
            y: vec![1; 4],
            ..constant()
        },
        ChoiceSpec {
            y: vec![0, 1, 1, 2],
            ..constant()
        },
        ChoiceSpec {
            brant: true,
            ..constant()
        },
        ChoiceSpec {
            threshold: Some(1.),
            ..constant()
        },
        ChoiceSpec {
            omit: Some(0),
            ..constant()
        },
        ChoiceSpec {
            effects: ChoiceEffects::Profile(vec![1.]),
            ..constant()
        },
        ChoiceSpec {
            model: ChoiceModel::OrderedLogit,
            categories: vec!["a".into(), "b".into(), "c".into()],
            y: vec![0, 2, 0, 2],
            ..constant()
        },
    ] {
        assert!(choice(&bad).is_err());
    }
}
