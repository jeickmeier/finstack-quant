//! Structural estimation example for an AR(1) with a uniform prior on persistence. A
//! missing observation keeps its place in the time grid and the shock and measurement
//! errors have distinct scales.

use crate::{
    EstimatedParameter, EstimationSpec, InnovationScale, ModelEquation, ModelObservation, ModelOp,
    ModelParameter, ModelSpec, ModelVariable, ObservationTerm, StructuralPrior,
};

pub(super) fn spec() -> EstimationSpec {
    EstimationSpec {
        model: ModelSpec {
            variables: vec![ModelVariable {
                name: "x".into(),
                ..Default::default()
            }],
            shocks: vec!["e".into()],
            parameters: vec![ModelParameter {
                name: "rho".into(),
                value: 0.5,
                lower: Some(-1.),
                upper: Some(1.),
            }],
            equations: vec![ModelEquation {
                label: "law".into(),
                residual: vec![
                    ModelOp::Current("x".into()),
                    ModelOp::Lag("x".into()),
                    ModelOp::Parameter("rho".into()),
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
            name: "reading".into(),
            terms: vec![ObservationTerm {
                variable: "x".into(),
                shift: 0,
                weight: 1.,
            }],
            error_sd: 0.1,
            ..Default::default()
        }],
        data: vec![
            vec![Some(0.2)],
            vec![None],
            vec![Some(-0.1)],
            vec![Some(0.4)],
        ],
        parameters: vec![EstimatedParameter {
            name: "rho".into(),
            prior: Some(StructuralPrior::Uniform),
        }],
        shock_scales: vec![InnovationScale {
            shock: "e".into(),
            sd: 0.3,
        }],
        ..Default::default()
    }
}
