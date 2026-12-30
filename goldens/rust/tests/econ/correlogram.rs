//! Correlogram and long-run covariance tests distinguish exact calendar pairs from adjacent
//! rows. The kernel bandwidth may exceed the last reported lag.

use finstack_quant_econ::{CorrelogramSpec, HacKernel, correlogram};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct SeriesFixture {
    correlograms: Vec<CorrelogramReference>,
}

#[derive(Deserialize)]
struct CorrelogramReference {
    kernel: HacKernel,
    periods: Vec<i32>,
    y: Vec<f64>,
    other: Vec<f64>,
    max_lag: usize,
    fit_df: usize,
    bandwidth: usize,
    pair_counts: Vec<usize>,
    autocovariance: Vec<f64>,
    acf: Vec<f64>,
    pacf: Vec<f64>,
    cross_correlation: Vec<f64>,
    ljung_box: Option<f64>,
    p_value: Option<f64>,
    unavailable: Option<String>,
    long_run_covariance: Vec<Vec<f64>>,
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() <= 1e-13 * b.abs().max(1.0), "{a} vs {b}");
    }
}

#[test]
fn gap_aware_correlograms_match_base_r_for_both_kernels() {
    let fixture =
        load_suite_from_str::<SeriesFixture>(include_str!("../../../data/econ/series.json"))
            .expect("base R series fixture");
    assert_eq!(fixture.cases.len(), 1);
    assert_eq!(fixture.cases[0].correlograms.len(), 2);
    for reference in &fixture.cases[0].correlograms {
        let fit = correlogram(
            &reference.y,
            &CorrelogramSpec {
                periods: Some(reference.periods.clone()),
                other: Some(reference.other.clone()),
                max_lag: reference.max_lag,
                fit_df: reference.fit_df,
                bandwidth: reference.bandwidth,
                kernel: reference.kernel,
                demean: true,
            },
        )
        .expect("gap-aware correlogram");
        assert_eq!(fit.n_obs, reference.y.len());
        assert_eq!(fit.pair_counts, reference.pair_counts);
        assert_eq!(fit.kernel, reference.kernel);
        close(&fit.autocovariance, &reference.autocovariance);
        close(&fit.acf, &reference.acf);
        close(&fit.pacf, &reference.pacf);
        close(
            fit.cross_correlation.as_deref().expect("cross correlation"),
            &reference.cross_correlation,
        );
        assert_eq!(fit.ljung_box, reference.ljung_box);
        assert_eq!(fit.p_value, reference.p_value);
        assert_eq!(fit.unavailable, reference.unavailable);
        for (actual, expected) in fit
            .long_run_covariance
            .iter()
            .zip(&reference.long_run_covariance)
        {
            close(actual, expected);
        }
    }
}
