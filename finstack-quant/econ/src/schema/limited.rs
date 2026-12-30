//! Limited outcome examples. Empty predictor rows preserve alignment for intercept-only
//! fits, Poisson exposure is explicit and missing Heckman outcomes indicate unselected
//! rows.

pub(super) fn censored() -> crate::CensoredSpec {
    crate::CensoredSpec {
        y: vec![-2., -1., 0., 1., 2.],
        x: vec![vec![]; 5],
        names: vec![],
        lower: Some(-2.),
        upper: Some(2.),
        model: crate::CensoredModel::Normal,
    }
}
pub(super) fn count_regression() -> crate::CountSpec {
    crate::CountSpec {
        y: vec![0., 1., 2., 5.],
        x: vec![vec![]; 4],
        names: vec![],
        model: crate::CountModel::Poisson,
        offset: None,
        exposure: Some(vec![2.; 4]),
    }
}
pub(super) fn heckman() -> crate::HeckmanSpec {
    crate::HeckmanSpec {
        y: vec![
            Some(1.),
            Some(2.),
            Some(3.),
            None,
            Some(1.),
            Some(2.),
            Some(3.),
            None,
            None,
            None,
        ],
        x: vec![vec![]; 10],
        names: vec![],
        selection: vec![
            vec![0.],
            vec![0.],
            vec![0.],
            vec![0.],
            vec![1.],
            vec![1.],
            vec![1.],
            vec![1.],
            vec![1.],
            vec![1.],
        ],
        selection_names: vec!["z".into()],
        method: crate::HeckmanMethod::TwoStep,
    }
}
