//! Wild cluster inference tests compare restricted refits and cluster covariance estimates
//! under explicit offsets.
//! Fixed comparisons from the offline R offset regressions in goldens/data/econ/wild.R.

use finstack_quant_core::Result;
use finstack_quant_econ::{WildClusterSpec, WildWeights, wild_cluster};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    x: Vec<f64>,
    y: Vec<f64>,
    spec: WildClusterSpec,
    estimate: f64,
    std_error: f64,
    statistics: Vec<f64>,
    exceedances: Vec<usize>,
    p_values: Vec<f64>,
    accepted: Vec<bool>,
}

fn cases() -> Vec<Case> {
    load_suite_from_str::<Case>(include_str!("../../../data/econ/wild.json"))
        .expect("R controls")
        .cases
}

#[test]
fn wild_cluster_matches_offset_refits_and_dense_cr1() -> Result<()> {
    let controls = cases();
    assert_eq!(controls.len(), 6);
    for case in controls {
        let fit = wild_cluster(&case.x, &case.y, &case.spec)?;
        assert_eq!(fit.term, "x");
        assert_eq!(fit.cluster_count, 4);
        assert_eq!(
            fit.replications,
            if case.spec.weights == WildWeights::Exact {
                16
            } else {
                6
            }
        );
        assert_eq!(fit.nulls, case.spec.nulls);
        assert_eq!(fit.restricted, case.spec.restricted);
        assert_eq!(fit.weights, case.spec.weights);
        assert_eq!(fit.level, 0.75);
        assert!((fit.estimate - case.estimate).abs() < 2e-12);
        assert!((fit.std_error - case.std_error).abs() < 2e-12);
        assert_eq!(fit.statistics.len(), case.statistics.len());
        for (actual, expected) in fit.statistics.iter().zip(case.statistics) {
            assert!((actual - expected).abs() < 2e-12);
        }
        assert_eq!(fit.exceedances, case.exceedances);
        assert_eq!(fit.p_values.len(), case.p_values.len());
        for (actual, expected) in fit.p_values.iter().zip(case.p_values) {
            assert!((actual - expected).abs() < 2e-12);
        }
        assert_eq!(fit.accepted, case.accepted);
    }
    Ok(())
}
