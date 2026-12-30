//! Prediction timings for nine deciles on 4,096 rows with 64 predictors. Fits with and
//! without an intercept are built before timing the holdout predictions.

use criterion::Criterion;
use finstack_quant_econ::{QuantileSpec, predict_quantile, quantile};
use std::hint::black_box;

pub(super) fn wide(c: &mut Criterion) {
    const WIDTH: usize = 64;
    const ROWS: usize = 4096;
    let names: Vec<_> = (0..WIDTH).map(|i| format!("x{i}")).collect();
    let holdout: Vec<_> = (0..ROWS * WIDTH).map(|i| (i as f64 * 0.13).cos()).collect();
    let mut group = c.benchmark_group("quantile_prediction");
    // Group deciles are the 2nd, 6th and 10th order statistics.
    // NumPy matrix products at the first, middle and final holdout
    // observations. Allow 1e-5 for accumulated LP error over 64 terms.
    for (case, intercept, values) in [
        (
            "augmented",
            true,
            [-52.88021750927925, -287.1200043224276, 264.35714681398855],
        ),
        (
            "borrowed",
            false,
            [375.2760658020319, 503.72226814150235, -488.06088219300364],
        ),
    ] {
        let spec = QuantileSpec {
            names: names.clone(),
            intercept,
            quantiles: (1..10).map(|i| f64::from(i) / 10.0).collect(),
            bootstrap: None,
        };
        // Independent groups with known order statistics. Add the reference
        // group (all zeros) only when fitting a constant.
        let mut x = Vec::new();
        let mut y = Vec::new();
        for g in 0..WIDTH + usize::from(intercept) {
            for i in 0..11 {
                x.extend((0..WIDTH).map(|j| f64::from(j == g)));
                y.push(g as f64 + f64::from(i));
            }
        }
        let fit = quantile(&x, &y, &spec).expect("full rank grouped deciles");
        let predict = || {
            predict_quantile(black_box(&fit), black_box(&holdout), black_box(&names))
                .expect("valid wide quantile prediction")
        };
        let out = predict();
        assert_eq!(out.predictions.len(), spec.quantiles.len());
        assert!(out.predictions.iter().all(|v| v.len() == ROWS));
        for ((q, row), expected) in [(0, 0), (4, 2048), (8, 4095)].into_iter().zip(values) {
            assert!((out.predictions[q][row] - expected).abs() < 1e-5);
        }
        group.bench_function(case, |b| b.iter(predict));
    }
    group.finish();
}
