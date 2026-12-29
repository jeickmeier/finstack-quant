//! Public analytics workloads. See support/analytics_hot_paths/README.md for
//! fixed independent references, tolerance rationale and sample conventions.

#[path = "support/fixtures.rs"]
mod fixtures;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_analytics::Performance;
use finstack_quant_core::dates::{PeriodKind, parse_iso_date};
use finstack_quant_core::{Error, Result};
use fixtures::{perf_from_returns, perf_panel, synthetic_dates, synthetic_returns};
use std::hint::black_box;
use time::macros::date;

fn checked<T>(c: &mut Criterion, name: &str, operation: impl Fn() -> T, check: impl Fn(&T)) {
    check(&operation());
    c.bench_function(name, |b| b.iter(|| black_box(operation())));
}

fn compare(actual: &[f64], reference: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), reference.len());
    for (i, (&value, &target)) in actual.iter().zip(reference).enumerate() {
        assert!(
            (value - target).abs() <= tolerance,
            "index {i}: got {value:?}, expected {target:?}"
        );
    }
}

fn tail_cases(
    c: &mut Criterion,
    perf: &Performance,
    size: &str,
    confidence: f64,
    var: f64,
    es: f64,
) {
    checked(
        c,
        &format!("Performance::value_at_risk {size}"),
        || perf.value_at_risk(confidence).expect("valid confidence"),
        |result| compare(result, &[var], 2e-16),
    );
    checked(
        c,
        &format!("Performance::expected_shortfall {size}"),
        || {
            perf.expected_shortfall(confidence)
                .expect("valid confidence")
        },
        |result| compare(result, &[es], 2e-16),
    );
}

fn returns(values: &[f64]) -> Performance {
    Performance::new(&fixtures::returns_panel(
        synthetic_dates(values.len() + 1),
        vec![values.to_vec()],
        vec!["X".into()],
        None,
        PeriodKind::Daily,
    ))
    .expect("valid daily returns")
}

fn invalid_confidence(result: &Result<Vec<f64>>) {
    assert!(matches!(result, Err(Error::Validation(reason)) if reason.contains("confidence")));
}

fn bench_tail_risk(c: &mut Criterion) {
    let small = perf_from_returns(2_500, 42);
    let large = perf_from_returns(100_000, 43);
    assert_eq!(small.get_active_dates().len(), 2_500);
    assert_eq!(large.get_active_dates().len(), 100_000);
    tail_cases(
        c,
        &small,
        "2.5k",
        0.95,
        -0.01797081091823853,
        -0.01903867292334977,
    );
    tail_cases(
        c,
        &large,
        "100k",
        0.95,
        -0.017956522189920165,
        -0.01898741615882165,
    );

    let ties = returns(&[
        0.01, -0.06, -0.25, -0.06, 0.12, 0.01, 0.02, 0.02, 0.02, 0.02,
    ]);
    let positive = returns(&[0.02, 0.01, 0.07, 0.09, 0.10, 0.06]);
    let wipeout = returns(&[0.02, 0.01, 0.07, 0.09, 0.10, -1.0]);
    tail_cases(c, &ties, "ties n10", 0.75, -0.0425, -0.136);
    tail_cases(
        c,
        &positive,
        "all gains n6",
        0.75,
        0.03,
        0.013333333333333334,
    );
    tail_cases(
        c,
        &wipeout,
        "terminal n6",
        0.75,
        0.0125,
        -0.6633333333333333,
    );
    tail_cases(c, &returns(&[-0.125]), "singleton", 0.95, -0.125, -0.125);
    checked(
        c,
        "Performance::value_at_risk invalid confidence",
        || large.value_at_risk(0.5),
        invalid_confidence,
    );
    checked(
        c,
        "Performance::expected_shortfall invalid confidence",
        || large.expected_shortfall(f64::NAN),
        invalid_confidence,
    );
    let malformed = fixtures::returns_panel(
        synthetic_dates(5),
        vec![vec![0.01, f64::INFINITY, -1.0, 0.01]],
        vec!["X".into()],
        None,
        PeriodKind::Daily,
    );
    checked(
        c,
        "Performance::new invalid returns",
        || Performance::new(&malformed),
        |result| {
            assert!(matches!(result, Err(Error::Validation(reason))
            if reason.contains("row 1:") && reason.contains("finite")))
        },
    );

    // One stream invocation owns all four production results. Each mix has
    // 50% ordinary, 25% tied and 25% rejecting requests in a fixed order.
    let held = perf_from_returns(2_500, 500_301);
    let normal = (&small, 0.95);
    let unseen = (&held, 0.95);
    let tied = (&ties, 0.75);
    let invalid = (&large, 1.0);
    let ordinary_es = Some(-0.01903867292334977);
    let held_es = Some(-0.019047347347968934);
    for (name, requests, targets) in [
        (
            "Performance::expected_shortfall mixed x4",
            [normal, tied, invalid, normal],
            [ordinary_es, Some(-0.136), None, ordinary_es],
        ),
        (
            "Performance::expected_shortfall held out x4",
            [invalid, unseen, unseen, tied],
            [None, held_es, held_es, Some(-0.136)],
        ),
    ] {
        checked(
            c,
            name,
            || requests.map(|(perf, confidence)| perf.expected_shortfall(confidence)),
            |results| {
                for (result, target) in results.iter().zip(targets) {
                    match target {
                        None => invalid_confidence(result),
                        Some(value) => {
                            compare(result.as_ref().expect("admitted ES"), &[value], 2e-16)
                        }
                    }
                }
            },
        );
    }
}

fn bench_return_based(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 7);
    checked(
        c,
        "Performance::volatility 2.5k",
        || perf.volatility(true).expect("valid volatility"),
        |result| compare(result, &[0.18150588100818044], 1e-14),
    );
    checked(
        c,
        "Performance::sharpe 2.5k",
        || perf.sharpe(0.02).expect("valid Sharpe"),
        |result| compare(result, &[-0.3923843819434724], 1e-12),
    );
    let cancellation = Performance::new(&fixtures::returns_panel(
        vec![
            date!(2024 - 12 - 31),
            date!(2025 - 01 - 02),
            date!(2025 - 01 - 03),
            date!(2025 - 01 - 06),
        ],
        vec![vec![0.01, -0.01, 1e-20]],
        vec!["X".into()],
        None,
        PeriodKind::Daily,
    ))
    .expect("dated cancellation panel");
    checked(
        c,
        "Performance::sharpe cancellation n3",
        || cancellation.sharpe(0.0).expect("valid Sharpe"),
        |result| compare(result, &[5.291502622129181e-18], 2e-32),
    );
}

fn number(s: &str) -> f64 {
    s.parse().expect("frozen binary64 reference")
}

fn bench_drawdown(c: &mut Criterion) {
    // Performance caches paths at construction. Exercise the complete
    // validated reduction separately from copying the stored path.
    let history = synthetic_returns(10_000, 11);
    checked(
        c,
        "max_drawdown 10k",
        || finstack_quant_analytics::max_drawdown(black_box(&history)).unwrap(),
        |result| compare(&[*result], &[-0.9549462716478364], 1e-12),
    );
    let perf = perf_from_returns(10_000, 11);
    let reference: Vec<_> = include_str!("support/analytics_hot_paths/drawdown.csv")
        .lines()
        .map(number)
        .collect();
    assert_eq!(reference.len(), 10_000);
    checked(
        c,
        "Performance::get_drawdown_series 10k",
        || perf.get_drawdown_series(),
        |result| {
            assert_eq!(result.len(), 1);
            compare(&result[0], &reference, 1e-12);
        },
    );
}

fn bench_performance(c: &mut Criterion) {
    let n = 750;
    let dates = synthetic_dates(n);
    let prices_a: Vec<f64> = (0..n).map(|i| 100.0 + i as f64 * 0.02).collect();
    let prices_b: Vec<f64> = (0..n).map(|i| 50.0 - i as f64 * 0.005).collect();
    let make = || {
        Performance::new(&fixtures::prices_panel(
            dates.clone(),
            vec![prices_a.clone(), prices_b.clone()],
            vec!["A".to_string(), "B".to_string()],
            Some("B"),
            PeriodKind::Daily,
        ))
        .expect("perf")
    };

    let mut endpoints = Vec::new();
    let mut columns = [const { Vec::new() }; 4];
    for row in include_str!("support/analytics_hot_paths/prices.csv").lines() {
        let (date, values) = row.split_once(',').expect("date and values");
        endpoints.push(parse_iso_date(date).expect("price endpoint"));
        let mut values = values.split(',');
        for column in &mut columns {
            column.push(number(values.next().expect("reference column")));
        }
        assert!(values.next().is_none());
    }
    assert_eq!(endpoints.len(), 749);
    checked(c, "Performance::new 750x2 daily", make, |perf| {
        assert_eq!(perf.get_ticker_names(), ["A", "B"]);
        assert_eq!(perf.get_benchmark_idx(), Some(1));
        assert_eq!(perf.get_frequency(), Some(PeriodKind::Daily));
        assert_eq!(perf.get_active_dates(), endpoints);
        let returns = perf.get_returns();
        let drawdowns = perf.get_drawdown_series();
        assert_eq!(returns.len(), 2);
        assert_eq!(drawdowns.len(), 2);
        compare(&returns[0], &columns[0], 0.0);
        compare(&returns[1], &columns[1], 0.0);
        compare(&drawdowns[0], &columns[2], 1e-13);
        compare(&drawdowns[1], &columns[3], 1e-13);
    });

    let perf = make();
    checked(
        c,
        "Performance::sharpe 750x2",
        || perf.sharpe(0.02).expect("valid Sharpe"),
        |result| compare(result, &[227.6022154245848, -1239.497339283191], 1e-12),
    );
    checked(
        c,
        "Performance::value_at_risk 750x2",
        || perf.value_at_risk(0.95).expect("valid confidence"),
        |result| {
            compare(
                result,
                &[0.00017511294914011655, -0.00010764957938959194],
                2e-18,
            )
        },
    );
}

fn bench_rolling_greeks(c: &mut Criterion) {
    let perf = perf_panel(2_500, 2, 17);
    let mut dates = Vec::new();
    let mut alphas = Vec::new();
    let mut betas = Vec::new();
    for row in include_str!("support/analytics_hot_paths/rolling.csv").lines() {
        let (date, values) = row.split_once(',').expect("dated estimate");
        let (alpha, beta) = values.split_once(',').expect("alpha and beta");
        dates.push(parse_iso_date(date).expect("rolling endpoint"));
        alphas.push(number(alpha));
        betas.push(number(beta));
    }
    assert_eq!(dates.len(), 2438);
    checked(
        c,
        "Performance::rolling_greeks 2.5k window=63",
        || {
            perf.rolling_greeks(1, 63, 0.0)
                .expect("rolling greeks bench input")
        },
        |result| {
            assert_eq!(result.dates, dates);
            compare(&result.alphas, &alphas, 1e-12);
            compare(&result.betas, &betas, 1e-12);
        },
    );
}

fn bench_multi_factor_greeks(c: &mut Criterion) {
    let perf = perf_panel(2_500, 4, 23);
    let factor_a = synthetic_returns(2_500, 23);
    let factor_b = synthetic_returns(2_500, 24);
    let factor_c = synthetic_returns(2_500, 25);
    checked(
        c,
        "Performance::multi_factor_greeks 2.5k k=3",
        || {
            let factors: [&[f64]; 3] = [&factor_a, &factor_b, &factor_c];
            perf.multi_factor_greeks(3, &factors, 0.0)
                .expect("multi factor regression")
        },
        |r| {
            assert_eq!(r.n_obs, 2500);
            compare(
                &r.betas,
                &[
                    -0.007513730579249448,
                    0.005772150293007085,
                    0.010923925237135,
                ],
                1e-12,
            );
            compare(
                &[r.alpha, r.r_squared, r.adjusted_r_squared, r.residual_vol],
                &[
                    -0.06273895274661578,
                    0.00020856258026621577,
                    -0.0009931098204786566,
                    0.18185008615623469,
                ],
                1e-12,
            );
        },
    );
}

fn bench_correlation_matrix(c: &mut Criterion) {
    let perf = perf_panel(1_000, 50, 31);
    let matrix: Vec<Vec<_>> = include_str!("support/analytics_hot_paths/correlation.csv")
        .lines()
        .map(|row| row.split(',').map(number).collect())
        .collect();
    let labels: Vec<_> = (0..50).map(|i| format!("T{i}")).collect();
    assert_eq!(matrix.len(), 50);
    assert!(matrix.iter().all(|row| row.len() == 50));
    checked(
        c,
        "Performance::correlation_matrix 1k x 50",
        || {
            perf.correlation_matrix()
                .expect("valid common-sample correlation")
        },
        |r| {
            assert_eq!(r.n_obs, 1000);
            assert_eq!(r.tickers, labels);
            assert_eq!(r.start_date, date!(2020 - 01 - 02));
            assert_eq!(r.end_date, date!(2022 - 09 - 27));
            assert_eq!(r.matrix.len(), 50);
            for (row, reference) in r.matrix.iter().zip(&matrix) {
                compare(row, reference, 1e-12);
            }
        },
    );
}

fn bench_period_stats(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 47);
    checked(
        c,
        "Performance::period_stats 2.5k monthly",
        || {
            perf.period_stats(0, PeriodKind::Monthly, None)
                .expect("period stats bench")
        },
        |r| {
            assert_eq!(
                [
                    r.n_obs,
                    r.wins,
                    r.losses,
                    r.consecutive_wins,
                    r.consecutive_losses
                ],
                [83, 38, 45, 5, 4]
            );
            compare(
                &[
                    r.best,
                    r.worst,
                    r.win_rate,
                    r.avg_return,
                    r.avg_win,
                    r.avg_loss,
                    r.payoff_ratio,
                    r.profit_factor,
                    r.cpc_index,
                    r.kelly_risk_fraction,
                ],
                &[
                    0.1679171526782619,
                    -0.2068666787474503,
                    0.4578313253012048,
                    -0.005456882249388701,
                    0.05200817896841998,
                    -0.05398293394442714,
                    0.9634189023879273,
                    0.8135537397942497,
                    0.358845011313186,
                    -0.10492354005900088,
                ],
                1e-12,
            );
        },
    );
}

criterion_group!(
    benches,
    bench_tail_risk,
    bench_return_based,
    bench_drawdown,
    bench_performance,
    bench_rolling_greeks,
    bench_multi_factor_greeks,
    bench_correlation_matrix,
    bench_period_stats,
);
criterion_main!(benches);
