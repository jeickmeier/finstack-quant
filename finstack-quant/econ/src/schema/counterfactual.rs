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
