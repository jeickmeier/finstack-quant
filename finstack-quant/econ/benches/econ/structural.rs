//! Structural model solution and scaling. See tests/reference/structural_bench.md.
//! Time the public calls separately. Dynamics includes one policy solve per
//! history. All input is built before the measured calls.

#[path = "../../tests/data/structural_controls.rs"]
mod models;

use crate::households::households;
use criterion::{BatchSize, Criterion};
use finstack_quant_econ::{DynamicsSpec, ModelOp, dynamics, household, solve_policy, steady_state};
use std::{hint::black_box, time::Duration};

pub(super) fn systems(c: &mut Criterion) {
    let mut group = c.benchmark_group("structural");
    group
        .sample_size(20)
        .warm_up_time(Duration::from_millis(300))
        .measurement_time(Duration::from_secs(1));
    for (name, policy, row) in [
        (
            "scalar",
            models::scalar(ModelOp::Lag("x".into()), 0.8),
            vec![1.],
        ),
        ("nk", models::new_keynesian(1.5), vec![1., 0.]),
    ] {
        group.bench_function(format!("{name}/compile"), |b| {
            b.iter_batched(
                || policy.model.clone(),
                |model| black_box(model).build().expect("declared inputs"),
                BatchSize::PerIteration,
            )
        });
        group.bench_function(format!("{name}/equilibrium"), |b| {
            b.iter(|| steady_state(black_box(&policy.model)).expect("zero equilibrium"))
        });
        group.bench_function(format!("{name}/policy"), |b| {
            b.iter(|| solve_policy(black_box(&policy)).expect("determinate system"))
        });
        let spec = DynamicsSpec {
            policy,
            horizon: 32,
            initial: None,
            innovations: vec![row; 512],
            dates: None,
        };
        group.bench_function(format!("{name}/history_512"), |b| {
            b.iter(|| dynamics(black_box(&spec)).expect("simulated history"))
        });
    }
    for intervals in [32, 128, 512] {
        for (stage, dates) in [("solve", 0), ("news_24", 24)] {
            let spec = households(intervals, dates);
            group.bench_function(format!("household/{stage}_{}", spec.grid.len()), |b| {
                b.iter(|| household(black_box(&spec)).expect("constant income economy"))
            });
        }
    }
    group.finish();
}
