//! Portfolio P&L attribution benchmarks.
//!
//! `attribute_portfolio_pnl` reprices each position under both markets, or more often,
//! depending on the method. It then converts and aggregates the factor contributions. The
//! closing market has forward rates 10 bp higher, discount factors 0.001 lower and
//! different FX rates.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{
    BookTerms, base_date, build_market_context, create_market_context, create_portfolio,
};
use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, criterion_group, criterion_main, measurement::WallTime,
};
use finstack_quant_attribution::{
    AttributionMethod, TaylorAttributionConfig, default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::attribution::attribute_portfolio_pnl;
use std::cell::LazyCell;
use std::hint::black_box;
use time::macros::date;

/// Mixed book without credit positions. The hazard curve has no par quotes, which
/// spread risk needs.
fn attribution_book(num_positions: usize) -> Portfolio {
    create_portfolio(
        num_positions,
        &BookTerms {
            // No close is published between the two dates.
            variance_start: date!(2026 - 01 - 02),
            excluded: &["CDS_", "CDSOPTION_", "CDSTRANCHE_"],
            ..Default::default()
        },
    )
}

fn bench_methods(
    mut group: BenchmarkGroup<'_, WallTime>,
    sizes: &[usize],
    methods: &[(Option<&str>, AttributionMethod)],
) {
    let closing_date = date!(2025 - 01 - 02);
    let opening = create_market_context();
    let closing = build_market_context(closing_date, 0.001);
    let config = FinstackConfig::default();
    for num_positions in sizes {
        let portfolio = attribution_book(*num_positions);
        for (label, method) in methods {
            let size = format!("{num_positions}pos");
            let id = match label {
                Some(label) => BenchmarkId::new(*label, size),
                None => BenchmarkId::from_parameter(size),
            };
            let attribute = || {
                attribute_portfolio_pnl(
                    black_box(&portfolio),
                    black_box(&opening),
                    black_box(&closing),
                    black_box(base_date()),
                    black_box(closing_date),
                    black_box(&config),
                    black_box(method.clone()),
                )
                .expect("portfolio attribution")
            };
            // Criterion calls the closure below once per sample. Check only once.
            let valid = LazyCell::new(|| !attribute().result_invalid);
            group.bench_function(id, |b| {
                assert!(*valid);
                b.iter(attribute);
            });
        }
    }
    group.finish();
}

fn bench_attribution_parallel(c: &mut Criterion) {
    bench_methods(
        c.benchmark_group("portfolio_attribution_parallel"),
        &[40, 120, 250],
        &[(None, AttributionMethod::Parallel)],
    );
}

fn bench_attribution_metrics_based(c: &mut Criterion) {
    bench_methods(
        c.benchmark_group("portfolio_attribution_metrics_based"),
        &[40, 120, 250],
        &[(None, AttributionMethod::MetricsBased)],
    );
}

/// Waterfall and Taylor build their own intermediate market states.
fn bench_attribution_method_owned(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_attribution_method_owned_controls");
    group.sample_size(10);
    bench_methods(
        group,
        &[40, 120],
        &[
            (
                Some("waterfall"),
                AttributionMethod::Waterfall(default_waterfall_order()),
            ),
            (
                Some("taylor"),
                AttributionMethod::Taylor(TaylorAttributionConfig::default()),
            ),
        ],
    );
}

criterion_group!(
    benches,
    bench_attribution_parallel,
    bench_attribution_metrics_based,
    bench_attribution_method_owned,
);
criterion_main!(benches);
