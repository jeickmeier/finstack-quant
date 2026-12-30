//! Examples of a seeded bootstrap threshold test and a smooth transition fit. The latter
//! supplies a separate driver aligned with the observations for a logistic transition.

pub(super) fn threshold_test() -> crate::ThresholdTestSpec {
    crate::ThresholdTestSpec {
        model: super::series::threshold_example(),
        replications: 99,
        seed: 31,
        level: 0.95,
        bandwidth: None,
        forecast: None,
    }
}
pub(super) fn smooth_transition() -> crate::SmoothTransitionSpec {
    crate::SmoothTransitionSpec {
        y: vec![
            2.0, 0.79052, 0.15417, 1.37112, 0.65125, 1.32149, 0.47906, 1.41385, 0.85043, 0.14722,
            -0.27876, -0.43388, 1.57458, 0.68552, 1.27609, 0.49257, 1.39584, 0.79796, 0.11854,
            -0.31178, -0.44134, 1.58536, 0.71169, 1.23456, 0.41002, 1.48313, 0.80208, 0.12233,
            -0.321, -0.4713, 1.58067, 0.69559, 1.26657, 0.47463, 1.42812, 0.81183, 0.11543,
        ],
        driver: Some(vec![
            0.0, -2.0, -1.0, 1.0, 0.0, 1.5, -0.5, 2.0, 0.5, -1.5, -2.0, -1.0, 1.0, 0.0, 1.5, -0.5,
            2.0, 0.5, -1.5, -2.0, -1.0, 1.0, 0.0, 1.5, -0.5, 2.0, 0.5, -1.5, -2.0, -1.0, 1.0, 0.0,
            1.5, -0.5, 2.0, 0.5, -1.5,
        ]),
        lags: 1,
        delay: None,
        family: crate::TransitionFamily::Lstr1,
        // This grid keeps the example's fitted residuals away from
        // twelve-digit rounding midpoints on native and WASM targets.
        grid: 9,
        forecast: None,
    }
}
