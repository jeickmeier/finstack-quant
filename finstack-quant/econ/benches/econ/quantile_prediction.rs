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
    for (case, intercept) in [("augmented", true), ("borrowed", false)] {
        let spec = QuantileSpec {
            names: names.clone(),
            intercept,
            quantiles: (1..10).map(|i| f64::from(i) / 10.0).collect(),
            bootstrap: None,
        };
        // One indicator per group. The all-zero reference group is added only when
        // fitting a constant.
        let mut x = Vec::new();
        let mut y = Vec::new();
        for g in 0..WIDTH + usize::from(intercept) {
            for i in 0..11 {
                x.extend((0..WIDTH).map(|j| f64::from(j == g)));
                y.push(g as f64 + f64::from(i));
            }
        }
        let fit = quantile(&x, &y, &spec).expect("full rank grouped deciles");
        group.bench_function(case, |b| {
            b.iter(|| {
                predict_quantile(black_box(&fit), black_box(&holdout), black_box(&names))
                    .expect("valid wide quantile prediction")
            })
        });
    }
    group.finish();
}
