//! Portfolio cashflow aggregation benchmarks.
//!
//! The full ladder builds a schedule per position, sorts the events and accumulates them
//! by date, currency and kind. The second group converts a ladder to the base currency.

#[path = "bench_common.rs"]
mod bench_common;
#[path = "support/cashflows.rs"]
mod cashflows;

use bench_common::create_market_context;
use cashflows::{cashflow_book, ladder};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::CurveId;
use std::collections::HashMap;
use std::hint::black_box;

fn xl_benchmarks_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_XL").is_ok_and(|value| value == "1")
}

fn bench_aggregate_full_cashflows(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_cashflows_full");
    let market = create_market_context();
    let mut sizes = vec![63_usize, 64, 250];
    if xl_benchmarks_enabled() {
        sizes.push(3_000);
    }
    for num_positions in sizes {
        let portfolio = cashflow_book(num_positions);
        group.bench_function(
            BenchmarkId::from_parameter(format!("{}pos", portfolio.positions().len())),
            |b| {
                b.iter(|| ladder(&portfolio, &market));
            },
        );
    }
    group.finish();
}

fn bench_collapse_cashflows_to_base(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_cashflows_collapse_base");
    let market = create_market_context();
    let portfolio = cashflow_book(250);
    let ladder = ladder(&portfolio, &market);
    let discount_curves = HashMap::from([
        (Currency::USD, CurveId::new("USD-OIS")),
        (Currency::EUR, CurveId::new("EUR-OIS")),
        (Currency::GBP, CurveId::new("GBP-OIS")),
        (Currency::JPY, CurveId::new("JPY-OIS")),
    ]);
    let id = format!("collapse_to_base_{}pos", portfolio.positions().len());
    group.bench_function(id, |b| {
        b.iter(|| {
            ladder
                .collapse_to_base_by_date_kind(
                    black_box(&market),
                    black_box(Currency::USD),
                    black_box(portfolio.as_of),
                    black_box(&discount_curves),
                )
                .expect("base-currency ladder")
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_aggregate_full_cashflows,
    bench_collapse_cashflows_to_base
);
criterion_main!(benches);
