//! Explicit structural model inputs shared by benchmark and policy controls.
use finstack_quant_econ::{
    ModelEquation,
    ModelOp::{self, *},
    ModelSpec, ModelVariable, PolicySpec,
};
pub(super) fn variable(name: &str) -> ModelVariable {
    ModelVariable {
        name: name.into(),
        ..Default::default()
    }
}
pub(super) fn equation(label: &str, residual: Vec<ModelOp>) -> ModelEquation {
    ModelEquation {
        label: label.into(),
        residual,
        ..Default::default()
    }
}
pub(super) fn scalar(rhs: ModelOp, coefficient: f64) -> PolicySpec {
    PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("x"))
            .shock("e")
            .equation(equation(
                "law",
                vec![
                    Current("x".into()),
                    rhs,
                    Constant(coefficient),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Constant(0.3),
                    Mul,
                    Sub,
                ],
            )),
    )
}
/// Unconstrained QuantFloor reference from tests/golden/julia/structural_check.jl.
///
/// # Arguments
///
/// * `response` - Dimensionless inflation coefficient in the monetary rule.
pub(crate) fn new_keynesian(response: f64) -> PolicySpec {
    PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("natural"))
            .variable(variable("gap"))
            .variable(variable("inflation"))
            .variable(variable("rate"))
            .shock("demand")
            .shock("policy")
            .parameter(finstack_quant_econ::ModelParameter {
                name: "response".into(),
                value: response,
                ..Default::default()
            })
            .equation(equation(
                "process",
                vec![
                    Current("natural".into()),
                    Lag("natural".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                    Shock("demand".into()),
                    Constant(0.01),
                    Mul,
                    Sub,
                ],
            ))
            .equation(equation(
                "spending",
                vec![
                    Current("gap".into()),
                    Lead("gap".into()),
                    Sub,
                    Current("rate".into()),
                    Add,
                    Lead("inflation".into()),
                    Sub,
                    Current("natural".into()),
                    Sub,
                ],
            ))
            .equation(equation(
                "pricing",
                vec![
                    Current("inflation".into()),
                    Lead("inflation".into()),
                    Constant(0.96),
                    Mul,
                    Sub,
                    Current("gap".into()),
                    Constant(0.13),
                    Mul,
                    Sub,
                ],
            ))
            .equation(equation(
                "policy_rule",
                vec![
                    Current("rate".into()),
                    Current("inflation".into()),
                    Parameter("response".into()),
                    Mul,
                    Sub,
                    Current("gap".into()),
                    Constant(0.25),
                    Mul,
                    Sub,
                    Shock("policy".into()),
                    Constant(0.0025),
                    Mul,
                    Sub,
                ],
            )),
    )
}
