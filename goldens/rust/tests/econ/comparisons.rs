//! Fixed R controls for location, dispersion and association.

use finstack_quant_core::Result;
use finstack_quant_econ::{ComparisonLaw, ComparisonMethod, ComparisonSpec, compare_groups};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: ComparisonSpec,
    law: ComparisonLaw,
    statistic: f64,
    p_value: f64,
    df: Option<f64>,
    denominator_df: Option<f64>,
    interval: Option<[f64; 2]>,
    ties: Vec<Vec<usize>>,
    excluded: usize,
    continuity_correction: bool,
}

fn close(method: ComparisonMethod, actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 2e-12,
        "{method:?} {actual} vs {expected}"
    );
}

#[test]
fn comparisons_match_r_reference_distributions_and_ties() -> Result<()> {
    let suite = load_suite_from_str::<Case>(include_str!("../../../data/econ/comparisons.json"))
        .expect("offline R controls");
    assert_eq!(suite.cases.len(), 31);
    for case in suite.cases {
        let fit = compare_groups(&case.spec)?;
        let method = case.spec.method;
        assert_eq!(fit.method, method);
        assert_eq!(fit.alternative, case.spec.alternative);
        assert_eq!(fit.law, case.law, "{method:?}");
        assert_eq!(fit.ties, case.ties, "{method:?}");
        assert_eq!(fit.excluded, case.excluded);
        assert_eq!(fit.continuity_correction, case.continuity_correction);
        close(method, fit.statistic, case.statistic);
        close(method, fit.p_value, case.p_value);
        for (actual, expected) in [(fit.df, case.df), (fit.denominator_df, case.denominator_df)] {
            assert_eq!(actual.is_some(), expected.is_some(), "{method:?}");
            if let Some(df) = expected {
                close(method, actual.unwrap(), df);
            }
        }
        if let Some(bounds) = case.interval {
            let [low, high] = fit.interval.expect("interval");
            close(method, low, bounds[0]);
            close(method, high, bounds[1]);
        }
    }
    Ok(())
}
