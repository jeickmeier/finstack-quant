//! Robust and quantile regression examples. An intercept-only median request includes an
//! extreme outcome so the central quantile is distinct from the sample mean.

pub(super) fn quantile_inference() -> crate::QuantileInferenceSpec {
    crate::QuantileInferenceSpec {
        x: vec![],
        y: vec![0., 1., 3., 5., 100.],
        names: vec![],
        intercept: true,
        quantiles: vec![0.5],
        solver: crate::QuantileSolver::InteriorPoint,
        inference: crate::QuantileInference::Powell { bandwidth: 2. },
    }
}

pub(super) fn resistant() -> crate::ResistantSpec {
    crate::ResistantSpec {
        x: vec![],
        y: vec![-4., -3., -2., -1., 1., 2., 3., 4.],
        names: vec![],
        intercept: true,
        method: crate::ResistantMethod::Bisquare,
        tolerance: 1e-8,
        max_iterations: 100,
    }
}
