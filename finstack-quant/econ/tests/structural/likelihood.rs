//! Direct two-date Gaussian likelihood with a stationary point of the wrong sign.
use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    EstimatedParameter, EstimationMethod, EstimationSpec, InnovationScale, ModelEquation,
    ModelObservation, ModelOp, ModelParameter, ModelSpec, ModelVariable, ObservationTerm,
    estimate_model,
};

// Exact readings at dates 0 and 2 of a stationary AR(1) with unit innovations
// have eigenvariances (1+a²)/(1−a²) and 1. For observations (2,2), write
// r=(1−a²)/(1+a²). The joint log likelihood is −ln(2π)+ln(r)/2−4r.
// At zero its first derivative vanishes and the second is +14. Both maxima
// occur at r=1/8, or a=±sqrt(7)/3. No filtering or optimizer enters the oracle.
fn ar(initial: f64, method: EstimationMethod) -> EstimationSpec {
    EstimationSpec {
        model: ModelSpec {
            variables: vec![ModelVariable {
                name: "x".into(),
                ..Default::default()
            }],
            shocks: vec!["e".into()],
            parameters: vec![ModelParameter {
                name: "a".into(),
                value: initial,
                lower: Some(-1.),
                upper: Some(1.),
            }],
            equations: vec![ModelEquation {
                label: "law".into(),
                residual: vec![
                    ModelOp::Current("x".into()),
                    ModelOp::Lag("x".into()),
                    ModelOp::Parameter("a".into()),
                    ModelOp::Mul,
                    ModelOp::Sub,
                    ModelOp::Shock("e".into()),
                    ModelOp::Sub,
                ],
                ..Default::default()
            }],
            ..Default::default()
        },
        observables: vec![ModelObservation {
            name: "observed".into(),
            terms: vec![ObservationTerm {
                variable: "x".into(),
                shift: 0,
                weight: 1.,
            }],
            ..Default::default()
        }],
        data: vec![vec![Some(2.)], vec![None], vec![Some(2.)]],
        parameters: vec![EstimatedParameter {
            name: "a".into(),
            prior: None,
        }],
        method,
        ..Default::default()
    }
}

#[test]
fn stationary_likelihood_minimum_can_be_evaluated_but_cannot_be_an_estimate() -> Result<()> {
    let fixed = estimate_model(&ar(0., EstimationMethod::Evaluate))?;
    assert!(fixed.score[0].abs() < 1e-10);
    // Central second differences at spacing 1e-4 incur O(step²) truncation
    // and O(epsilon/step²) cancellation in the log density.
    assert!((fixed.curvature[0] + 14.).abs() < 2e-5);
    let result = estimate_model(&ar(0., EstimationMethod::MaximumLikelihood));
    assert!(
        matches!(result,Err(Error::Validation(message)) if message.contains("likelihood curvature"))
    );
    Ok(())
}

#[test]
fn either_well_identified_likelihood_maximum_is_accepted() -> Result<()> {
    for (start, expected) in [(-0.8, -0.8819171036881969), (0.8, 0.8819171036881969)] {
        let fit = estimate_model(&ar(start, EstimationMethod::MaximumLikelihood))?;
        // Allow for finite differences and the optimizer's first-order tolerance.
        assert!((fit.values[0] - expected).abs() < 1e-6);
    }
    Ok(())
}

#[test]
fn changing_state_units_preserves_the_stationary_variance_score() -> Result<()> {
    // With one zero reading and unit effective observation scale, the only
    // parameter-dependent log-density term is ln(1−a²)/2. At a=0.5 its
    // derivative is −2/3. Both sizes use the same independent reference.
    for (sd, weight) in [(1., 1.), (1e-6, 1e6)] {
        let mut spec = ar(0.5, EstimationMethod::Evaluate);
        spec.shock_scales = vec![InnovationScale {
            shock: "e".into(),
            sd,
        }];
        spec.observables[0].terms[0].weight = weight;
        spec.data = vec![vec![Some(0.)]];
        let fit = estimate_model(&spec)?;
        assert!((fit.score[0] + 0.6666666666666666).abs() < 1e-7);
    }
    Ok(())
}
