//! Quarterly forecast steps for one borrower: a macro nowcast from monthly
//! indicators, a scenario-conditioned VAR, a cash flow regression and its simulation.
//!
//! The archive holds 68 quarters from Q1 2010. Decisions are taken one day before
//! the close of Q3 2025, when two of its three months are published.

use crate::empirical::noise;
use criterion::Criterion;
use finstack_quant_econ::{
    Aggregation, ArdlOrder, ArdlSimulationSpec, ArdlSpec, BridgeRule, ConditionalVarSpec,
    FiscalPeriod, InitialMoments, MonthlyRelease, NowcastSpec, Release, Restriction, Scenario,
    SimulationSpec, ardl, conditional_var, nowcast, simulate_ardl,
};
use std::hint::black_box;

const DRIVERS: [&str; 3] = ["output", "cost", "rate"];
const QUARTERS: i32 = 68;
/// Fiscal quarter ordinal of Q1 2010, four times the year.
const FIRST: i32 = 8040;
const CURRENT: i32 = FIRST + 62;
/// Filed statement lines of 11 peers over 68 quarters, and part of a twelfth peer.
const PEER_ROWS: i32 = 3032;

/// Closing day of a quarter, in days since 1970, at 1,461 days per 16 quarters.
fn close(period: i32) -> i32 {
    14_699 + (period - FIRST) * 1461 / 16
}

fn names() -> Vec<String> {
    DRIVERS.map(String::from).to_vec()
}

/// Quarterly output growth, cost growth and policy rate in decimals.
fn drivers() -> Vec<[f64; 3]> {
    let mut previous = [0.005, 0.005, 0.045];
    (0..QUARTERS as usize)
        .map(|q| {
            let shock = |j| noise(3 * q + j);
            previous = [
                0.003 + 0.3 * previous[0] + 0.03 * shock(0),
                0.004 + 0.2 * previous[1] + 0.1 * previous[0] + 0.03 * shock(1),
                0.018 + 0.6 * previous[2] + 0.015 * shock(2),
            ];
            previous
        })
        .collect()
}

fn release(entity: &str, name: &str, period: i32, lag: i32, value: f64) -> Release {
    Release {
        id: format!("{entity}.{name}.{period}.{lag}"),
        entity: entity.into(),
        name: name.into(),
        period,
        period_end: close(period),
        available: close(period) + lag,
        value,
    }
}

/// First releases 23 days after each close, one later revision, and the peer filings.
fn releases(drivers: &[[f64; 3]]) -> Vec<Release> {
    let mut rows = vec![];
    for (period, values) in (FIRST..).zip(drivers) {
        for (name, &value) in DRIVERS.iter().zip(values) {
            rows.push(release("macro", name, period, 23, value));
        }
    }
    rows.push(release("macro", "output", CURRENT, 33, 0.022));
    for i in 0..PEER_ROWS {
        let (series, quarter) = (i / QUARTERS, i % QUARTERS);
        let line = ["revenue", "ebitda", "debt", "fcf"][(series % 4) as usize];
        let entity = format!("Peer {}", series / 4);
        let value = 1e8 * (1.0 + 0.01 * f64::from(quarter) + 0.1 * noise(i as usize));
        rows.push(release(&entity, line, FIRST + quarter, 45, value));
    }
    rows
}

/// Monthly order and input price levels that grow with the quarterly drivers, and
/// the monthly fixing of the policy rate.
fn monthly(drivers: &[[f64; 3]]) -> Vec<MonthlyRelease> {
    let mut levels = [100.0; 2];
    let mut rows = vec![];
    for (q, (period, values)) in (FIRST..).zip(drivers).enumerate() {
        for (level, growth) in levels.iter_mut().zip(values) {
            *level *= 1.0 + growth;
        }
        for month in 1..=3u8 {
            let shock = |j| noise(9 * q + 3 * usize::from(month) + j);
            for (name, value) in [
                ("orders", levels[0] * (1.0 + 0.01 * shock(0))),
                ("inputs", levels[1] * (1.0 + 0.01 * shock(1))),
                ("fixing", values[2] + 0.001 * shock(2)),
            ] {
                rows.push(MonthlyRelease {
                    id: format!("{name}.{period}.{month}"),
                    name: name.into(),
                    period,
                    month,
                    available: close(period) + 12 - 30 * (3 - i32::from(month)),
                    value,
                });
            }
        }
    }
    // One fixing is first published as a preliminary value.
    let last = rows
        .iter()
        .find(|row| row.name == "fixing" && row.period == CURRENT + 1)
        .expect("fixing of the next quarter");
    rows.push(MonthlyRelease {
        id: format!("{}.preliminary", last.id),
        available: last.available - 23,
        value: last.value - 0.001,
        ..last.clone()
    });
    rows
}

fn rule(target: &str, indicator: &str, aggregation: Aggregation) -> BridgeRule {
    BridgeRule {
        target: target.into(),
        indicator: indicator.into(),
        aggregation,
        weights: None,
        growth: indicator != "fixing",
    }
}

/// Weaker output for two quarters, with higher costs and rates in the next one.
fn downside() -> Scenario {
    Scenario {
        name: "downside".into(),
        restrictions: [
            ("output", 1, -0.02),
            ("output", 2, -0.02),
            ("cost", 1, 0.01),
            ("rate", 1, 0.02),
        ]
        .map(|(driver, horizon, value)| Restriction {
            driver: driver.into(),
            horizon,
            unit: "decimal".into(),
            value,
            relative: true,
            variance: 0.0,
        })
        .to_vec(),
    }
}

pub(super) fn kernels(c: &mut Criterion) {
    let drivers = drivers();
    let bridge = NowcastSpec {
        entity: "macro".into(),
        targets: names(),
        releases: releases(&drivers),
        monthly: monthly(&drivers),
        rules: vec![
            rule("output", "orders", Aggregation::Sum),
            BridgeRule {
                weights: Some(vec![0.25, 0.5, 0.25]),
                ..rule("cost", "inputs", Aggregation::Average)
            },
            rule("rate", "fixing", Aggregation::Average),
        ],
        calendar: (FIRST..FIRST + QUARTERS)
            .map(|period| FiscalPeriod {
                period,
                period_end: close(period),
            })
            .collect(),
        first: CURRENT,
        last: CURRENT,
        period_end: close(CURRENT),
        cutoff: close(CURRENT) - 1,
        previous_cutoff: None,
        window: None,
        min_history: 12,
        min_errors: 6,
        factor: None,
    };
    let fit = nowcast(&bridge).expect("bridge fit");

    let history: Vec<_> = (FIRST..CURRENT)
        .zip(&drivers)
        .map(|(period, values)| (period, values.to_vec()))
        .collect();
    let var_spec = ConditionalVarSpec {
        names: names(),
        history: history.clone(),
        initial: Some(InitialMoments {
            mean: fit.means.iter().map(|v| v.expect("mean")).collect(),
            covariance: fit.covariance.expect("covariance"),
        }),
        current: CURRENT,
        end: CURRENT + 4,
        max_lags: 2,
        scenarios: vec![downside()],
    };
    let var_fit = conditional_var(&var_spec).expect("conditional VAR");

    // Free cash flow in USD, highest in the fourth fiscal quarter.
    let cash: Vec<_> = history
        .iter()
        .enumerate()
        .map(|(i, (period, values))| {
            let season = f64::from(period % 4);
            let value = 6e6 + 1.5e6 * season + 6e7 * (values[0] - values[1]) + 6e6 * noise(i);
            (*period, value)
        })
        .collect();
    let x: Vec<f64> = history.iter().flat_map(|(_, v)| v).copied().collect();
    let y: Vec<_> = cash.iter().map(|&(_, v)| Some(v)).collect();
    let periods: Vec<_> = history.iter().map(|&(period, _)| period).collect();
    let ardl_spec = ArdlSpec {
        names: names(),
        orders: vec![ArdlOrder { p: 1, q: 0 }, ArdlOrder { p: 1, q: 1 }],
        seasonal: true,
        start: None,
    };
    let ardl_fit = ardl(&x, &y, &periods, &ardl_spec).expect("cash flow regression");
    let sim_spec = ArdlSimulationSpec {
        fit: ardl_fit,
        history: cash,
        drivers: history,
        path: var_fit.paths[1].clone(),
        end: CURRENT + 4,
        macro_innovations: None,
        simulation: SimulationSpec {
            seed: 20261214,
            replications: 49,
            retain_draws: false,
        },
    };

    let mut group = c.benchmark_group("forecast_kernels");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }
    group.bench_function("nowcast", |b| {
        b.iter(|| nowcast(black_box(&bridge)).expect("bridge"))
    });
    group.bench_function("conditional_var", |b| {
        b.iter(|| conditional_var(black_box(&var_spec)).expect("conditional VAR"))
    });
    group.bench_function("ardl", |b| {
        b.iter(|| {
            ardl(
                black_box(&x),
                black_box(&y),
                black_box(&periods),
                black_box(&ardl_spec),
            )
            .expect("cash flow regression")
        })
    });
    group.bench_function("simulate_ardl", |b| {
        b.iter(|| simulate_ardl(black_box(&sim_spec)).expect("simulated cash flow"))
    });
    group.finish();
}
