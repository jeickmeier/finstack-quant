//! Hand controls for a dated scalar law and the three-equation policy study.
use finstack_quant_econ::{DynamicsSpec, ModelSpec, PolicySpec, dynamics};

pub(super) fn ar() -> PolicySpec {
    let model:ModelSpec=serde_json::from_str(r#"{"variables":[{"name":"x","initial":0}],"shocks":["e"],"parameters":[{"name":"rho","value":0.8},{"name":"sigma","value":0.3}],"equations":[{"label":"law","residual":[{"current":"x"},{"lag":"x"},{"parameter":"rho"},"mul","sub",{"shock":"e"},{"parameter":"sigma"},"mul","sub"]}]}"#).unwrap();
    PolicySpec::new(model)
}
fn request() -> DynamicsSpec {
    DynamicsSpec {
        policy: ar(),
        initial: Some(vec![1.]),
        dates: Some(vec![2020, 2021, 2022]),
        innovations: vec![vec![1.], vec![0.], vec![0.]],
        horizon: 3,
    }
}

fn close(actual: &[f64], target: &[f64]) {
    assert_eq!(actual.len(), target.len());
    for (&x, &y) in actual.iter().zip(target) {
        assert!((x - y).abs() <= 1e-11, "{x} vs {y}");
    }
}
#[test]
fn propagation_separates_the_initial_state_from_innovation_history() {
    let fit = dynamics(&request()).unwrap();
    close(&fit.responses, &[0.3, 0.24, 0.192]);
    close(&fit.variance, &[0.09, 0.1476, 0.184464]);
    close(&fit.covariance.unwrap(), &[0.25]);
    close(&fit.simulation.concat(), &[1.1, 0.88, 0.704]);
    close(&fit.initial_effect.concat(), &[0.8, 0.64, 0.512]);
    close(&fit.history, &[0.3, 0.24, 0.192]);
    close(&fit.forecast.concat(), &[0.5632, 0.45056, 0.360448]);
    assert_eq!(fit.shares, [Some(1.0); 3]);
    assert_eq!(fit.dates, [2020, 2021, 2022]);
    assert!(fit.reconstruction_error < 1e-12);
}

#[test]
fn nonstationary_variance_is_not_reported() {
    let mut spec = request();
    spec.policy.model.parameters[0].value = 1.;
    let fit = dynamics(&spec).unwrap();
    assert!(fit.covariance.is_none());
    close(&fit.responses, &[0.3, 0.3, 0.3]);
}

#[test]
fn invalid_axes_and_unbounded_output_fail_before_simulation() {
    let mut spec = request();
    spec.dates = Some(vec![2, 1, 3]);
    assert!(dynamics(&spec).is_err());
    spec.dates = None;
    spec.horizon = usize::MAX;
    assert!(dynamics(&spec).is_err());
    spec.horizon = 2;
    spec.innovations[0].push(0.);
    assert!(dynamics(&spec).is_err());
}

// Direct joint Gaussian density and Brent search in reference/2026-12-30-structural.md.
#[test]
fn monetary_rule_estimate_matches_the_joint_density() -> finstack_quant_core::Result<()> {
    use finstack_quant_econ::{
        EstimatedParameter, EstimationMethod, EstimationSpec, ModelObservation, ObservationTerm,
        estimate_model,
    };
    let mut model = super::structural_policy::new_keynesian(1.5).model;
    model.parameters[0].lower = Some(1.05);
    model.parameters[0].upper = Some(3.);
    let spec = EstimationSpec {
        model,
        observables: ["natural", "rate"]
            .into_iter()
            .map(|name| ModelObservation {
                name: name.into(),
                terms: vec![ObservationTerm {
                    variable: name.into(),
                    shift: 0,
                    weight: 1.,
                }],
                error_sd: 0.001,
                ..Default::default()
            })
            .collect(),
        data: vec![
            vec![Some(0.01), Some(0.00625)],
            vec![Some(0.005), Some(0.003125)],
            vec![Some(0.0025), Some(0.0015625)],
        ],
        parameters: vec![EstimatedParameter {
            name: "response".into(),
            prior: None,
        }],
        ..Default::default()
    };
    let fit = estimate_model(&spec)?;
    assert_eq!(fit.identification_rank, 1);
    assert!((fit.log_likelihood - 26.277231963729104).abs() < 1e-10);
    let mle = estimate_model(&EstimationSpec {
        method: EstimationMethod::MaximumLikelihood,
        ..spec
    })?;
    assert!(
        (mle.values[0] - 2.312095222330813).abs() < 1e-4,
        "{:?}",
        mle.values
    );
    assert!((mle.log_likelihood - 26.33122470617059).abs() < 1e-8);
    Ok(())
}
