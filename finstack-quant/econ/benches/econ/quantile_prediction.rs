//! Prediction-only benchmark on a wide holdout and nine fitted deciles.

use criterion::Criterion;
use finstack_quant_econ::{QuantileSpec, predict_quantile, quantile};
use std::hint::black_box;

pub(super) fn wide(c: &mut Criterion) {
    const WIDTH: usize = 64;
    const ROWS: usize = 4096;
    let names: Vec<_> = (0..WIDTH).map(|i| format!("x{i}")).collect();
    let holdout: Vec<_> = (0..ROWS * WIDTH).map(|i| (i as f64 * 0.13).cos()).collect();
    let mut group = c.benchmark_group("quantile_prediction");
    for (case, intercept) in [("augmented", true), ("borrowed", false)] {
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
        group.bench_function(case, |b| b.iter(predict));
    }
    group.finish();
}
