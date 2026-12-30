//! Seemingly unrelated regressions for demand and supply. Both equations use the same four
//! row labels and each has its own intercept-only design.

use crate::{SystemEquation, SystemMethod, SystemSpec};

pub(super) fn systems() -> SystemSpec {
    let equation = |name: &str, y| SystemEquation {
        name: name.to_owned(),
        names: vec!["mean".into()],
        x: vec![vec![1.]; 4],
        y,
    };
    SystemSpec {
        rows: ["a", "b", "c", "d"].map(String::from).to_vec(),
        equations: vec![
            equation("demand", vec![1., 2., 3., 4.]),
            equation("supply", vec![2., 4., 1., 3.]),
        ],
        method: SystemMethod::Sur,
        restrictions: vec![],
        instruments: vec![],
        tolerance: 1e-8,
        max_iterations: 100,
    }
}
