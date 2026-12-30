//! Panel inference, bootstrap regression, wide factors and forecast kernels.
//! Keep the synthetic designs in sync with the WASM Econ benchmarks.

#[path = "econ/empirical.rs"]
mod empirical;
#[path = "econ/estimation.rs"]
mod estimation;
#[path = "econ/quantile_prediction.rs"]
mod quantile_prediction;
#[path = "econ/research.rs"]
mod research;
#[path = "econ/shared.rs"]
mod shared;
#[path = "econ/sparse_io.rs"]
mod sparse_io;
#[path = "econ/structural.rs"]
mod structural;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_econ::{
    ArdlOrder, ArdlSimulationSpec, ArdlSpec, BridgeRule, ConditionalVarSpec, Covariance, FeSpec,
    FiscalPeriod, InitialMoments, MonthlyRelease, NowcastSpec, PanelIndex, PcaSpec, Release,
    Scenario, SimulationSpec, WildClusterSpec, WildWeights, ardl, conditional_var, fixed_effects,
    nowcast, pca, quantile, robust, simulate_ardl, wild_cluster,
};
use serde::Deserialize;
use std::hint::black_box;

fn panels(c: &mut Criterion) {
    for (name, balanced, covariance) in [
        ("balanced_fe", true, Covariance::Cr1),
        ("unbalanced_fe", false, Covariance::Cr1),
        ("two_way_fe", true, Covariance::Cr1TwoWay),
    ] {
        let mut index = PanelIndex {
            entities: vec![],
            periods: vec![],
            time_effects: true,
        };
        let mut x = Vec::new();
        let mut y = Vec::new();
        for i in 0..5000 {
            for t in 0..20 {
                if !balanced && (i + 3 * t) % 11 == 0 {
                    continue;
                }
                index.entities.push(i);
                index.periods.push(t);
                let phase = f64::from(i * 20 + t + 1);
                let mut value = f64::from(i % 9 + t) + (phase * 0.25).cos();
                for j in 1..=10 {
                    let loading = (phase * f64::from(j)).sin();
                    x.push(loading);
                    if covariance == Covariance::Cr1TwoWay {
                        // Exposure shocks shared within each issuer and each period.
                        value +=
                            loading * (f64::from((i + 1) * j).sin() + f64::from((t + 1) * j).cos());
                    }
                }
                y.push(value);
            }
        }
        let spec = FeSpec {
            names: (0..10).map(|j| format!("x{j}")).collect(),
            covariance,
            level: 0.95,
            panel: index,
        };
        c.bench_function(name, |b| {
            b.iter(|| {
                fixed_effects(black_box(&x), black_box(&y), black_box(&spec))
                    .expect("valid panel benchmark")
            })
        });
    }
}

#[path = "../tests/data/bootstrap_controls.rs"]
mod bootstrap_controls;

fn bootstrap(c: &mut Criterion) {
    for case in bootstrap_controls::cases() {
        case.verify();
        if case.name == "bootstrap_scale/groups12" {
            let design = case.huber();
            let spec = WildClusterSpec {
                names: design.names,
                intercept: true,
                clusters: design
                    .bootstrap
                    .and_then(|b| b.clusters)
                    .expect("12 issuer groups"),
                term: "growth".into(),
                nulls: vec![0.],
                restricted: true,
                weights: WildWeights::Exact,
                seed: None,
                replications: None,
                draws: vec![],
                level: 0.95,
            };
            let run = || {
                wild_cluster(black_box(&case.x), black_box(&case.y), black_box(&spec))
                    .expect("valid restricted wild bootstrap")
            };
            // Independent offset regression and dense CR1 in 2026-12-29-inference.md.
            let fit = run();
            assert_eq!(fit.replications, 4096);
            assert_eq!(fit.exceedances, [2]);
            assert!((fit.std_error - 0.0936453349667582).abs() < 2e-12);
            c.bench_function("wild_cluster", |b| b.iter(run));
        }
        if case.name == "quantile_bootstrap" {
            let spec = case.tail();
            c.bench_function(&case.name, |b| {
                b.iter(|| {
                    quantile(black_box(&case.x), black_box(&case.y), black_box(&spec))
                        .expect("valid row bootstrap")
                })
            });
        } else {
            let spec = case.huber();
            c.bench_function(&case.name, |b| {
                b.iter(|| {
                    robust(black_box(&case.x), black_box(&case.y), black_box(&spec))
                        .expect("valid clustered bootstrap")
                })
            });
        }
    }
}

fn wide_pca(c: &mut Criterion) {
    let mut x = Vec::with_capacity(120 * 512);
    for month in 1..=120 {
        let t = f64::from(month);
        for series in 1..=512 {
            let j = f64::from(series);
            x.push(
                (t * 0.11).sin() * (j * 0.37).sin()
                    + (t * 0.22).cos() * (j * 0.13).cos()
                    + 0.5 * (t * 0.05).sin() * (j * 0.21).cos()
                    + 0.2 * (t * j * 0.52).sin(),
            );
        }
    }
    let spec = PcaSpec {
        names: (0..512).map(|j| format!("series{j}")).collect(),
        standardize: true,
        components: Some(3),
        threshold: None,
    };
    c.bench_function("wide_pca", |b| {
        b.iter(|| pca(black_box(&x), black_box(&spec)).expect("three principal components"))
    });
}

fn forecast_kernels(c: &mut Criterion) {
    #[derive(Deserialize)]
    struct Bridge {
        monthly: Vec<MonthlyRelease>,
        rules: Vec<BridgeRule>,
        min_history: usize,
        min_errors: usize,
    }
    #[derive(Deserialize)]
    struct Fixture {
        calendar: Vec<FiscalPeriod>,
        releases: Vec<Release>,
        scenarios: Vec<Scenario>,
        nowcast: Bridge,
        max_lags: usize,
    }
    let fixture: Fixture =
        serde_json::from_str(include_str!("../examples/quarterly_borrower.json"))
            .expect("quarterly borrower fixture");
    let cutoff = 20360;
    let bridge = NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into(), "cost".into(), "rate".into()],
        releases: fixture.releases.clone(),
        monthly: fixture.nowcast.monthly,
        rules: fixture.nowcast.rules,
        calendar: fixture.calendar,
        first: 8102,
        last: 8102,
        period_end: 20361,
        cutoff,
        previous_cutoff: None,
        window: None,
        min_history: fixture.nowcast.min_history,
        min_errors: fixture.nowcast.min_errors,
        factor: None,
    };
    let bridge_fit = nowcast(&bridge).expect("bridge fit");

    // Complete as-of September panel (8040..8101) shared with
    // the Juniper holdout. SVD and block Gaussian worksheet controls.
    #[derive(Deserialize)]
    struct Panel {
        history: Vec<(i32, Vec<f64>)>,
        fcf: Vec<(i32, f64)>,
    }
    let panel: Panel =
        serde_json::from_str(include_str!("../tests/data/quarterly_borrower_inputs.json")).unwrap();
    let macro_history = panel.history;
    assert_eq!(macro_history.len(), 62);
    assert_eq!(panel.fcf.len(), 62);
    // Expanding QR bridge mean for output at cutoff 20360 (tests/reference/bridge.R,
    // cross-checked to 1e-16 against 60-digit Python Decimal OLS on n=61 rows).
    assert!((bridge_fit.means[0].unwrap() - 0.02172721031300204).abs() < 1e-11);
    let var_spec = ConditionalVarSpec {
        names: vec!["output".into(), "cost".into(), "rate".into()],
        history: macro_history.clone(),
        initial: Some(InitialMoments {
            mean: bridge_fit.means.iter().map(|v| v.expect("mean")).collect(),
            covariance: bridge_fit.covariance.expect("covariance"),
        }),
        current: 8102,
        end: 8106,
        max_lags: fixture.max_lags,
        scenarios: fixture.scenarios,
    };
    let var_fit = conditional_var(&var_spec).expect("conditional var");

    // Downside VAR(1) output mean at period 8103 (base -3.55800969504e-5 minus 0.02
    // shock; verified to 1e-16 by 60-digit Python Decimal OLS on quarterly_borrower_inputs.json).
    assert!((var_fit.paths[1].mean[3] + 0.02003558009695039).abs() < 1e-11);
    let periods: Vec<i32> = macro_history.iter().map(|(p, _)| *p).collect();
    let x_flat: Vec<f64> = macro_history
        .iter()
        .flat_map(|(_, v)| v.iter().copied())
        .collect();
    let y_vec: Vec<_> = panel.fcf.iter().map(|(_, v)| Some(*v)).collect();
    let ardl_spec = ArdlSpec {
        names: vec!["output".into(), "cost".into(), "rate".into()],
        orders: vec![ArdlOrder { p: 1, q: 0 }, ArdlOrder { p: 1, q: 1 }],
        seasonal: true,
        start: None,
    };
    let ardl_fit = ardl(&x_flat, &y_vec, &periods, &ardl_spec).expect("ardl fit");
    assert_eq!(panel.fcf.last().unwrap().0, 8101);
    // Selected ARDL(1,0) AR(1) coefficient for FCF (verified to 3e-16 by 60-digit
    // Python Decimal OLS on 61 common rows with seasonal=true).
    assert!((ardl_fit.coefficients[1] - 0.02956051950363587).abs() < 1e-10);
    let sim_spec = ArdlSimulationSpec {
        fit: ardl_fit.clone(),
        history: panel.fcf,
        drivers: macro_history,
        path: var_fit.paths[1].clone(),
        end: 8106,
        macro_innovations: None,
        simulation: SimulationSpec {
            seed: 20261214,
            replications: 49,
            retain_draws: false,
        },
    };
    // NumPy PCG64, 49 draws with a four-quarter block, cents in USD.
    let sim = simulate_ardl(&sim_spec).expect("ardl simulation");
    assert!((sim.steps[1].p50.unwrap() - 864983.0050045522).abs() < 0.01);

    let mut group = c.benchmark_group("forecast_kernels");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }
    group.bench_function("nowcast", |b| {
        b.iter(|| nowcast(black_box(&bridge)).expect("bridge"))
    });
    group.bench_function("conditional_var", |b| {
        b.iter(|| conditional_var(black_box(&var_spec)).expect("conditional_var"))
    });
    group.bench_function("ardl", |b| {
        b.iter(|| {
            ardl(
                black_box(&x_flat),
                black_box(&y_vec),
                black_box(&periods),
                black_box(&ardl_spec),
            )
            .expect("ardl")
        })
    });
    group.bench_function("simulate_ardl", |b| {
        b.iter(|| simulate_ardl(black_box(&sim_spec)).expect("simulate_ardl"))
    });
    group.finish();
}

criterion_group!(
    benches,
    panels,
    bootstrap,
    wide_pca,
    forecast_kernels,
    empirical::studies,
    estimation::checks,
    quantile_prediction::wide,
    research::stages,
    shared::studies,
    sparse_io::systems,
    structural::systems
);
criterion_main!(benches);
