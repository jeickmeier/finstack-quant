//! Diagnostic request examples. Durbin–Watson takes residuals directly, normality uses a
//! one-column sample and the exponential goodness-of-fit test supplies a parameter and
//! seed.

pub(super) fn regression_diagnostic() -> crate::DiagnosticSpec {
    crate::DiagnosticSpec {
        test: crate::DiagnosticTest::DurbinWatson,
        y: vec![1., -1., 1., -1.],
        x: None,
        additions: None,
        volatility: None,
        order: None,
        fit_df: None,
        epsilon: None,
    }
}
pub(super) fn normality() -> crate::NormalitySpec {
    crate::NormalitySpec {
        rows: vec![
            vec![-5.],
            vec![-4.],
            vec![-3.],
            vec![-2.],
            vec![-1.],
            vec![0.],
            vec![1.],
            vec![2.],
            vec![3.],
            vec![4.],
            vec![5.],
        ],
    }
}
pub(super) fn goodness_of_fit() -> crate::GoodnessSpec {
    crate::GoodnessSpec {
        sample: vec![0.1, 0.5, 1., 2., 3.],
        test: crate::GoodnessTest::KolmogorovSmirnov,
        distribution: crate::GoodnessDistribution::Exponential,
        parameters: Some(vec![1.]),
        simulations: 19,
        seed: 5,
    }
}
