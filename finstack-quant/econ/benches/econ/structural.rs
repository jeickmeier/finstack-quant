//! Structural convergence and scaling. See tests/reference/structural_bench.md.
//! Time the public calls separately. Dynamics includes one policy solve per
//! history. Diagnostics and all input construction precede measured calls.

#[path = "../../tests/data/structural_controls.rs"]
mod controls;

use criterion::{BatchSize, Criterion};
use finstack_quant_econ::{
    DynamicsSpec, HouseholdShock, HouseholdSpec, ModelOp, dynamics, household, solve_policy,
    steady_state,
};
use std::{hint::black_box, sync::Once, time::Duration};

fn households(intervals: u32, dates: usize) -> HouseholdSpec {
    HouseholdSpec {
        grid: (0..=intervals)
            .map(|i| 4. * f64::from(i) / f64::from(intervals))
            .collect(),
        income: vec![1., 1.],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.9,
        risk_aversion: 1.,
        rate: 0.,
        initial: None,
        market: None,
        search: None,
        refinements: 0,
        horizon: 0,
        inputs: vec![],
        shocks: vec![
            HouseholdShock {
                transfer: 0.01,
                ..Default::default()
            };
            dates
        ],
        step: None,
        curvature_step: None,
    }
}

pub(super) fn systems(c: &mut Criterion) {
    let mut group = c.benchmark_group("structural");
    group
        .sample_size(20)
        .warm_up_time(Duration::from_millis(300))
        .measurement_time(Duration::from_secs(1));
    for (name, policy, row, target) in [
        (
            "scalar",
            controls::scalar(ModelOp::Lag("x".into()), 0.8),
            vec![1.],
            0.3,
        ),
        ("nk", controls::new_keynesian(1.5), vec![1., 0.], 0.01),
    ] {
        group.bench_function(format!("{name}/compile"), |b| {
            b.iter_batched(
                || policy.model.clone(),
                |model| black_box(model).build().expect("declared inputs"),
                BatchSize::PerIteration,
            )
        });
        let report = Once::new();
        group.bench_function(format!("{name}/equilibrium"), |b| {
            let run = || steady_state(black_box(&policy.model)).expect("zero equilibrium");
            report.call_once(|| {
                let fit = run();
                assert_eq!(fit.max_residual, 0.);
                eprintln!(
                    "{name} equilibrium workspace_bytes={} iterations={} residual={}",
                    fit.workspace_bytes, fit.iterations, fit.max_residual
                );
            });
            b.iter(run)
        });
        let report = Once::new();
        group.bench_function(format!("{name}/policy"), |b| {
            let run = || solve_policy(black_box(&policy)).expect("determinate system");
            report.call_once(|| {
                let fit = run();
                assert!(fit.stationary);
                assert!((fit.impact.expect("impact")[0] - target).abs() < 2e-11);
                eprintln!(
                    "{name} policy dimension={} residual={} schur={}",
                    fit.reduced_order,
                    fit.residual.expect("equations"),
                    fit.schur_residual.expect("decomposition")
                );
            });
            b.iter(run)
        });
        let spec = DynamicsSpec {
            policy,
            horizon: 32,
            initial: None,
            innovations: vec![row; 512],
            dates: None,
        };
        let report = Once::new();
        group.bench_function(format!("{name}/history_512"), |b| {
            let run = || dynamics(black_box(&spec)).expect("checked shock path");
            report.call_once(|| {
                let fit = run();
                assert!((fit.simulation[0][0] - target).abs() < 2e-11);
                assert!(fit.reconstruction_error < 2e-11);
                eprintln!(
                    "{name} dynamics dates={} reconstruction={}",
                    fit.dates.len(),
                    fit.reconstruction_error
                );
            });
            b.iter(run)
        });
    }
    for intervals in [32, 128, 512] {
        for (stage, dates) in [("solve", 0), ("news_24", 24)] {
            let spec = households(intervals, dates);
            let report = Once::new();
            group.bench_function(format!("household/{stage}_{}",spec.grid.len()),|b|{
                let run=||household(black_box(&spec)).expect("constant income economy");
                report.call_once(||{
                    let fit=run();
                    assert!((fit.consumption-1.).abs()<1e-8);
                    assert!(fit.assets.abs()<1e-8);
                    assert_eq!(fit.path.len(),dates);
                    if dates!=0{
                        assert!((fit.path[0].consumption-1.01).abs()<1e-8);
                    }
                    let grid=fit.refinement.last().expect("final grid");
                    eprintln!("household nodes={} dates={dates} policy_iterations={} distribution_iterations={} policy_error={} distribution_error={} euler={} resources={}",grid.nodes,fit.policy_iterations,fit.distribution_iterations,fit.policy_error,fit.distribution_error,grid.euler_error,grid.resource_error);
                });
                b.iter(run)
            });
        }
    }
    group.finish();
}
