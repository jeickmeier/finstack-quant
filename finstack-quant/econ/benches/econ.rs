//! Panel inference, bootstrap regression, wide factors and forecast kernels.
//! Keep the synthetic designs in sync with the WASM Econ benchmarks.

#[path = "econ/quantile_prediction.rs"]
mod quantile_prediction;
#[path = "econ/research.rs"]
mod research;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_econ::{
    ArdlOrder, ArdlSimulationSpec, ArdlSpec, BootstrapSpec, BridgeRule, ConditionalVarSpec,
    Covariance, FeSpec, FiscalPeriod, InitialMoments, MonthlyRelease, NowcastSpec, PanelIndex,
    PcaSpec, QuantileSpec, Release, RobustSpec, Scenario, SimulationSpec, ardl, conditional_var,
    fixed_effects, nowcast, pca, quantile, robust, simulate_ardl,
};
use serde::Deserialize;
use std::collections::BTreeMap;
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

fn bootstrap(c: &mut Criterion) {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut issuers = Vec::new();
    for i in 0..144 {
        let row = f64::from(i + 1);
        let issuer = i / 3;
        let a = (row * 0.29).sin();
        let b = (row * 0.41).cos();
        let shock = 0.4 * (f64::from(issuer) * 0.37).sin() + 0.24 * (row * 0.74).cos();
        x.extend([a, b]);
        y.push(0.9 + 0.7 * a - 0.45 * b + shock + if i % 17 == 0 { 2.0 } else { 0.0 });
        issuers.push(issuer);
    }
    let names = vec!["growth".into(), "margin".into()];
    let rows = BootstrapSpec {
        seed: 42,
        replications: 99,
        level: 0.95,
        clusters: None,
    };
    let tail = QuantileSpec {
        names: names.clone(),
        intercept: true,
        quantiles: vec![0.10],
        bootstrap: Some(rows.clone()),
    };
    let huber = RobustSpec {
        names,
        intercept: true,
        tuning: 1.345,
        tolerance: 1e-8,
        max_iterations: 100,
        bootstrap: Some(BootstrapSpec {
            clusters: Some(issuers),
            ..rows
        }),
    };
    let fit_tail = || {
        quantile(black_box(&x), black_box(&y), black_box(&tail)).expect("valid quantile bootstrap")
    };
    let fit_huber = || {
        robust(black_box(&x), black_box(&y), black_box(&huber)).expect("valid clustered bootstrap")
    };
    // A failed resample can shorten the work. Check usable intervals before timing.
    for uncertainty in [fit_tail().uncertainty, fit_huber().uncertainty] {
        let summary = uncertainty.expect("requested bootstrap");
        assert_eq!(summary.replications, 99);
        assert_eq!(summary.std_errors.expect("estimable errors").len(), 3);
    }
    c.bench_function("quantile_bootstrap", |b| b.iter(fit_tail));
    c.bench_function("robust_bootstrap", |b| b.iter(fit_huber));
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

    let mut macro_rows: BTreeMap<i32, [Option<f64>; 3]> = BTreeMap::new();
    for r in &fixture.releases {
        if r.entity == "macro"
            && r.period <= 8101
            && r.available <= cutoff
            && let Some(idx) = ["output", "cost", "rate"].iter().position(|k| *k == r.name)
        {
            macro_rows.entry(r.period).or_default()[idx] = Some(r.value);
        }
    }
    let macro_history: Vec<(i32, Vec<f64>)> = macro_rows
        .iter()
        .filter_map(|(&p, row)| Some((p, vec![row[0]?, row[1]?, row[2]?])))
        .collect();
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

    let mut fcf_by_period: BTreeMap<i32, f64> = BTreeMap::new();
    for r in &fixture.releases {
        if r.entity == "Juniper Packaging" && r.name == "fcf" && r.available <= cutoff {
            fcf_by_period.insert(r.period, r.value);
        }
    }
    let periods: Vec<i32> = macro_history.iter().map(|(p, _)| *p).collect();
    let x_flat: Vec<f64> = macro_history
        .iter()
        .flat_map(|(_, v)| v.iter().copied())
        .collect();
    let y_vec: Vec<Option<f64>> = periods
        .iter()
        .map(|p| fcf_by_period.get(p).copied())
        .collect();
    let ardl_spec = ArdlSpec {
        names: vec!["output".into(), "cost".into(), "rate".into()],
        orders: vec![ArdlOrder { p: 1, q: 0 }, ArdlOrder { p: 1, q: 1 }],
        seasonal: true,
        start: None,
    };
    let ardl_fit = ardl(&x_flat, &y_vec, &periods, &ardl_spec).expect("ardl fit");
    let last_fcf = *fcf_by_period.last_key_value().expect("last fcf").0;
    let sim_spec = ArdlSimulationSpec {
        fit: ardl_fit.clone(),
        history: fcf_by_period.into_iter().collect(),
        drivers: macro_history
            .into_iter()
            .filter(|(p, _)| *p < var_fit.paths[0].first)
            .collect(),
        path: var_fit.paths[1].clone(),
        end: 8106,
        macro_innovations: None,
        simulation: SimulationSpec {
            seed: 20261214,
            replications: 49,
            retain_draws: false,
        },
    };
    assert_eq!(last_fcf, 8101);
    let _ = simulate_ardl(&sim_spec).expect("ardl simulation");

    let mut group = c.benchmark_group("forecast_kernels");
    group.sample_size(10);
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
    quantile_prediction::wide,
    research::stages
);
criterion_main!(benches);
