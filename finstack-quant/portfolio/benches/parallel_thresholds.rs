//! Benchmarks that scale the historical position-risk tail accumulation.
//!
//! The production decomposer behind `position_risk_report` uses a serial
//! sorted-tail fold. This group still sweeps 400 / 500 / 600 positions so
//! throughput stays visible as `n_tail * n` grows. A historical report also
//! builds the tail stress attribution from the same prepared scenarios.
//!
//! Related thresholds covered by other benchmark paths:
//!
//! * `liquidity::scoring::PARALLEL_SCORING_THRESHOLD` (512) — would need a
//!   built `Portfolio` and per-position `LiquidityProfile` fixture; defer to
//!   portfolio-scale fixture work if the threshold becomes contentious.
//! * The portfolio valuation and selective repricing groups cover scheduling
//!   by the number of distinct instruments needing a new price.
//!
//! The single bench here is intentionally narrow: it isolates the inner
//! work the threshold gates so the criterion output is dominated by the
//! work the threshold is supposed to optimise.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_factor::risk::{PositionRiskRequest, PositionRiskSource, position_risk_report};

fn bench_historical_tail_threshold(c: &mut Criterion) {
    let mut group = c.benchmark_group("historical_decomp_tail");
    group.sample_size(10);

    // Fix scenarios; sweep n (positions) so n_tail * n scales through 80k–120k.
    // confidence = 0.95 => n_tail = 0.05 * n_scenarios.
    let n_scenarios: usize = 4_000; // n_tail = 200
    let confidence = 0.95;

    for n_positions in [400_usize, 500, 600].iter() {
        let n = *n_positions;
        let n_tail_times_n = (n_scenarios as f64 * (1.0 - confidence)) as usize * n;
        group.throughput(Throughput::Elements(n_tail_times_n as u64));

        // Deterministic synthetic P&L matrix: position-major (n, n_scenarios).
        // Mild scenario/position interaction; finite, stable across seeds.
        let pnls: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                (0..n_scenarios)
                    .map(|s| ((s as f64 * 0.013) - (i as f64 * 0.007)).sin() * 1_000.0)
                    .collect()
            })
            .collect();
        let request = PositionRiskRequest {
            position_ids: (0..n).map(|i| format!("P{i}")).collect(),
            confidence,
            source: PositionRiskSource::Historical {
                pnls,
                scenario_ids: None,
            },
            budget: None,
        };
        // Independent sine-series sum by scenario. Sort 4,000 scenarios and
        // retain the 200 worst for expected shortfall and P0's tail share.
        let (var, es, p0) = match n {
            400 => (
                -277862.73151736904,
                -280320.35064093495,
                -171.58684425332896,
            ),
            500 => (-278204.11527881486, -280162.6504389808, 173.15413268049593),
            600 => (-244092.1598190465, -245775.0134786531, 500.0272846633543),
            _ => unreachable!("unknown size"),
        };
        let checked = position_risk_report(&request)
            .expect("historical risk")
            .decomposition;
        assert!((checked.portfolio_var - var).abs() < 1e-7);
        assert!((checked.portfolio_es - es).abs() < 1e-7);
        assert!((checked.es_contributions[0].component_es - p0).abs() < 1e-7);
        group.bench_with_input(
            BenchmarkId::new(
                "historical_position_risk_report",
                format!("{}p_x_{}sc", n, n_scenarios),
            ),
            &n,
            |b, _| {
                b.iter(|| position_risk_report(&request).expect("bench: report should succeed"));
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_historical_tail_threshold);
criterion_main!(benches);
