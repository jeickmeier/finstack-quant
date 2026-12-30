//! Scalar lower bound examples. A negative demand shock activates the floor at the first
//! date, while the static problem constrains the minimizer of a quadratic.

use crate::{
    MinimumBound, MinimumSpec, ModelEquation, ModelOp, ModelSpec, ModelVariable, TransitionBound,
    TransitionMethod, TransitionShock, TransitionSpec,
};

pub(super) fn spec() -> TransitionSpec {
    use ModelOp::*;
    TransitionSpec {
        model: ModelSpec {
            variables: vec![ModelVariable {
                name: "x".into(),
                initial: 0.,
                ..Default::default()
            }],
            shocks: vec!["e".into()],
            equations: vec![ModelEquation {
                label: "law".into(),
                residual: vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
                ..Default::default()
            }],
            ..Default::default()
        },
        method: TransitionMethod::OccBin,
        horizon: 3,
        shocks: vec![TransitionShock {
            shock: "e".into(),
            date: 0,
            announced: 0,
            value: -2.,
        }],
        bounds: vec![TransitionBound {
            variable: "x".into(),
            equation: "law".into(),
            lower: Some(-1.),
            upper: None,
        }],
        ..Default::default()
    }
}

pub(super) fn minimum() -> MinimumSpec {
    use ModelOp::*;
    MinimumSpec {
        variables: vec!["x".into()],
        initial: vec![1.],
        objective: vec![
            Current("x".into()),
            Constant(2.),
            Add,
            Pow(2.),
            Constant(0.5),
            Mul,
        ],
        bounds: vec![MinimumBound {
            variable: "x".into(),
            lower: Some(0.),
            upper: None,
        }],
        ..Default::default()
    }
}
