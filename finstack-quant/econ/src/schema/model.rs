//! Structural autoregression reused by the policy and estimation examples. The law of
//! motion is a postfix residual with persistence rho and innovation scale sigma.

use crate::{ModelEquation, ModelOp, ModelParameter, ModelSpec, ModelVariable};

pub(super) fn spec() -> ModelSpec {
    use ModelOp::{Current, Lag, Mul, Parameter, Shock, Sub};
    ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .shock("e")
        .parameter(ModelParameter {
            name: "rho".into(),
            value: 0.8,
            ..Default::default()
        })
        .parameter(ModelParameter {
            name: "sigma".into(),
            value: 0.3,
            ..Default::default()
        })
        .equation(ModelEquation {
            label: "law".into(),
            residual: vec![
                Current("x".into()),
                Lag("x".into()),
                Parameter("rho".into()),
                Mul,
                Sub,
                Shock("e".into()),
                Parameter("sigma".into()),
                Mul,
                Sub,
            ],
            ..Default::default()
        })
}
