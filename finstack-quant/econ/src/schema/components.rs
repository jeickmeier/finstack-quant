//! Local level example with a scalar measurement stream. The state starts at mean zero with
//! unit variance and the forecast extends two steps past the observations.

pub(super) fn components() -> crate::ComponentsSpec {
    crate::ComponentsSpec {
        model: crate::ComponentModel::Level {
            data: crate::ComponentData {
                y: vec![
                    Some(0.1),
                    Some(1.4),
                    Some(-0.2),
                    Some(2.8),
                    Some(1.9),
                    Some(3.2),
                    Some(4.3),
                    Some(2.6),
                    Some(4.1),
                    Some(4.4),
                    Some(6.3),
                    Some(4.2),
                    Some(5.9),
                    Some(6.7),
                ],
                initial_mean: vec![0.],
                initial_covariance: vec![1.],
                process_variance: vec![0.5],
                measurement_variance: 1.,
                horizon: 2,
                initialization: None,
            },
        },
        parameters: vec![],
    }
}
