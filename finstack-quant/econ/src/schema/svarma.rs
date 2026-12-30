//! Structural VARMA examples. A scalar filter uses a single moving average coefficient and
//! unit impact. The fundamentalness test takes innovations directly.

pub(super) fn svarma() -> crate::SvarmaSpec {
    crate::SvarmaSpec {
        y: vec![
            vec![1.],
            vec![0.],
            vec![-1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![-1.],
            vec![0.],
        ],
        ar: vec![],
        ma: vec![vec![vec![0.5]]],
        impact: vec![vec![1.]],
        method: crate::SvarmaMethod::Filter,
        degrees_of_freedom: 6.,
        root_tolerance: 1e-6,
        max_regimes: 2,
        trim: 1,
    }
}
pub(super) fn fundamentalness() -> crate::FundamentalnessSpec {
    crate::FundamentalnessSpec {
        innovations: vec![
            vec![1.],
            vec![-1.],
            vec![1.],
            vec![-1.],
            vec![1.],
            vec![-1.],
            vec![1.],
            vec![-1.],
        ],
        bandwidth: 2,
        lags: 0,
        factors: None,
    }
}
