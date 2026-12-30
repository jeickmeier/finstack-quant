//! Local projection examples. The dated study uses horizons zero and one on a single series
//! and the structural case requests only the impact response.

pub(super) fn projections() -> crate::ProjectionStudySpec {
    crate::ProjectionStudySpec {
        rows: [
            (0, 2., 0.),
            (1, 4., 1.),
            (2, 3., 0.),
            (3, 5., 1.),
            (4, 4., 0.),
            (5, 7., 1.),
        ]
        .into_iter()
        .map(|(period, outcome, shock)| crate::ProjectionRow {
            period,
            outcome,
            shock,
            controls: vec![],
            state: None,
            instrument: None,
        })
        .collect(),
        entities: None,
        horizons: vec![0, 1],
        lags: 0,
        cumulative: false,
        level: 0.95,
        inference: crate::ProjectionInference::White,
        method: crate::ProjectionMethod::Linear,
    }
}

pub(super) fn structural_projection() -> crate::StructuralProjectionSpec {
    crate::StructuralProjectionSpec {
        data: vec![
            vec![1.],
            vec![3.],
            vec![2.],
            vec![4.],
            vec![3.],
            vec![5.],
            vec![2.],
            vec![7.],
            vec![1.],
        ],
        names: vec!["output".into()],
        lags: 1,
        max_horizon: 0,
        bandwidth: 0,
        level: 0.95,
        shocks: None,
        scenario: None,
    }
}
