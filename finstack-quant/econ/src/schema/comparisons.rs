//! Two-sided Welch comparison of independent samples. The request tests a zero difference
//! in means at 95% confidence while allowing unequal variances.

pub(super) fn compare_groups() -> crate::ComparisonSpec {
    crate::ComparisonSpec {
        method: crate::ComparisonMethod::WelchT,
        groups: vec![vec![1., 2., 4., 5., 8.], vec![2., 4., 6., 9., 13.]],
        alternative: crate::Alternative::TwoSided,
        null: 0.0,
        level: 0.95,
        median_ties: crate::MedianTies::Below,
    }
}
