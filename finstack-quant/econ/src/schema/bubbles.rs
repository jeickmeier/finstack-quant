//! Examples of dated bubble scans and variance tests. Each supplies its own first period
//! and seed. The small wild bootstrap budgets keep example evaluation inexpensive.

pub(super) fn bubble_scan() -> crate::BubbleSpec {
    crate::BubbleSpec {
        y: vec![0., 2., -1., 3., 2., 5., 3., 7., 11., 19., 32., 53., 89.],
        first: 2001,
        min_window: 6,
        duration: 2,
        lags: 0,
        level: 0.95,
        calibration: crate::BubbleCalibration::WildNormal,
        replications: 39,
        seed: 421,
    }
}
pub(super) fn variance_tests() -> crate::VarianceTestsSpec {
    crate::VarianceTestsSpec {
        y: vec![1., 3., 2., 5., 4., 8., 2., 6., 7., 4., 9.],
        first: 20,
        horizons: vec![2, 3],
        level: 0.95,
        wild: Some(crate::VarianceWild::Normal),
        replications: 39,
        seed: 901,
    }
}
