//! Fixed R controls for location, dispersion and association.

use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    Alternative, ComparisonMethod, ComparisonSpec, MedianTies, compare_groups,
};

fn close(method: ComparisonMethod, actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 2e-12,
        "{method:?} {actual} vs {expected}"
    );
}

#[test]
fn comparisons_report_welch_estimate_and_central_bounds() -> Result<()> {
    // R stats::t.test on these samples with default settings.
    let spec: ComparisonSpec =
        serde_json::from_str(r#"{"groups":[[1,2,4,5,8],[2,4,6,9,13]],"method":"welch_t"}"#)
            .unwrap();
    let fit = compare_groups(&spec)?;
    assert_eq!(fit.group_sizes, [5, 5]);
    close(spec.method, fit.estimate.unwrap(), -2.8);
    close(spec.method, fit.standard_error.unwrap(), 2.28910462845192);
    let [lower, upper] = fit.interval.unwrap();
    close(spec.method, lower, -8.25140125601354);
    close(spec.method, upper, 2.65140125601354);
    Ok(())
}

fn input(method: ComparisonMethod, groups: Vec<Vec<f64>>) -> ComparisonSpec {
    ComparisonSpec {
        method,
        groups,
        alternative: Alternative::TwoSided,
        null: 0.,
        level: 0.95,
        median_ties: MedianTies::Below,
    }
}

#[test]
fn comparisons_reject_undefined_statistics_and_incompatible_designs() {
    use ComparisonMethod::*;
    for spec in [
        input(Pearson, vec![]),
        input(OneSampleT, vec![vec![]]),
        input(OneSampleT, vec![vec![2., 2., 2.]]),
        input(PairedT, vec![vec![1., 2.], vec![1.]]),
        input(PooledT, vec![vec![1., 2.], vec![1., f64::NAN]]),
        input(WelchT, vec![vec![1., 2.], vec![1.]]),
        input(Wilcoxon, vec![vec![1., 2.], vec![1., 2.]]),
        input(Wilcoxon, vec![vec![1., 2.], vec![1., 2., 3.]]),
        input(KruskalWallis, vec![vec![1., 1.], vec![1.]]),
        input(MannWhitney, vec![vec![1., 1.], vec![1., 1.]]),
        input(WelchAnova, vec![vec![1., 1.], vec![1., 2.]]),
        input(Bartlett, vec![vec![1., 1.], vec![1., 2.]]),
        input(VarianceRatio, vec![vec![1., 2.], vec![1., 1.]]),
        input(Kendall, vec![vec![1., 1., 1.], vec![1., 2., 3.]]),
        input(Spearman, vec![vec![1., 2., 3.], vec![1., 2.]]),
        input(Pearson, vec![vec![1., 2.], vec![1., 2.]]),
        ComparisonSpec {
            level: 1.,
            ..input(OneSampleT, vec![vec![2., 3.]])
        },
        ComparisonSpec {
            null: 2.,
            ..input(Bartlett, vec![vec![1., 2.], vec![2., 5.]])
        },
        ComparisonSpec {
            alternative: Alternative::Greater,
            ..input(Anova, vec![vec![1., 2.], vec![2., 5.]])
        },
        ComparisonSpec {
            median_ties: MedianTies::Discard,
            ..input(Median, vec![vec![1., 1.], vec![0., 3.]])
        },
    ] {
        assert!(
            matches!(compare_groups(&spec), Err(Error::Validation(_))),
            "{spec:?}"
        );
    }
}
