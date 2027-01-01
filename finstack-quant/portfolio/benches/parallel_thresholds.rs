//! Historical position-risk report at 400, 500 and 600 positions.
//!
//! The report folds the sorted loss tail and builds the stress attribution from the same
//! scenarios. 200 of the 4,000 scenarios are in the tail, so the fold visits 80,000 to
//! 120,000 cells.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_factor::risk::{PositionRiskRequest, PositionRiskSource, position_risk_report};
use std::hint::black_box;

fn bench_historical_tail_threshold(c: &mut Criterion) {
    let mut group = c.benchmark_group("historical_decomp_tail");
    group.sample_size(10);
    let n_scenarios = 4_000_usize;
    let n_tail = 200;

    for n in [400_usize, 500, 600] {
        group.throughput(Throughput::Elements((n_tail * n) as u64));
        let pnls = (0..n)
            .map(|i| {
                (0..n_scenarios)
                    .map(|s| ((s as f64 * 0.013) - (i as f64 * 0.007)).sin() * 1_000.0)
                    .collect()
            })
            .collect();
        let request = PositionRiskRequest {
            position_ids: (0..n).map(|i| format!("P{i}")).collect(),
            confidence: 0.95,
            horizon_years: 1.0,
            units: "USD".into(),
            source: PositionRiskSource::Historical {
                pnls,
                scenario_ids: None,
            },
            budget: None,
        };
        group.bench_function(
            BenchmarkId::new(
                "historical_position_risk_report",
                format!("{n}p_x_{n_scenarios}sc"),
            ),
            |b| b.iter(|| position_risk_report(black_box(&request)).expect("risk report")),
        );
    }
    group.finish();
}

criterion_group!(benches, bench_historical_tail_threshold);
criterion_main!(benches);
