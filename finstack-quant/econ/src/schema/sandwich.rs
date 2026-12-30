//! Spatial sandwich covariance example. Each regression row has a point on a line and the
//! Bartlett weights use a Euclidean cutoff of two coordinate units.

use crate::{Conley, CustomCovarianceSpec, DistanceMetric, SandwichSpec};
pub(super) fn sandwich() -> SandwichSpec {
    SandwichSpec {
        regression: CustomCovarianceSpec {
            names: vec!["x".into()],
            intercept: true,
            x: (1..=8).map(|i| vec![f64::from(i)]).collect(),
            y: vec![1., 4., 3., 8., 9., 8., 10., 13.],
            groups: vec![],
            weights: None,
        },
        conley: Some(Conley {
            coordinates: (1..=8).map(|i| [f64::from(i), 0.]).collect(),
            metric: DistanceMetric::Euclidean,
            bartlett: true,
            cutoff: 2.,
            periods: None,
            max_lag: None,
        }),
        adjust: false,
        project: false,
    }
}
