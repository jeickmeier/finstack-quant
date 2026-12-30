//! Counterfactual gap example over two dates. A single rate instrument is measured in
//! percentage points and its response path determines the effect on the gap.

pub(super) fn spec() -> crate::CounterfactualSpec {
    crate::CounterfactualSpec {
        dates: vec![1, 2],
        outcomes: vec!["gap".into()],
        instruments: vec!["rate".into()],
        units: vec!["pp".into()],
        baseline: vec![1., 2.],
        responses: vec![vec![1.], vec![1.]],
        ..Default::default()
    }
}
