//! Portfolio cashflow aggregation benchmarks.
//!
//! The full ladder builds a schedule per position, sorts the events and accumulates them
//! by date, currency and kind. The second group converts a ladder to the base currency.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{BookTerms, create_market_context, create_portfolio};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::cashflows::{PortfolioCashflows, aggregate_full_cashflows};
use std::collections::HashMap;
use std::hint::black_box;
use time::macros::date;

fn xl_benchmarks_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_XL").is_ok_and(|value| value == "1")
}

/// Mixed book without options, which have no cashflow schedule. Its variance swaps have
/// fixed and wait for payment, so that their cash is known.
fn cashflow_book(num_positions: usize) -> Portfolio {
    create_portfolio(
        num_positions,
        &BookTerms {
            variance_start: date!(2024 - 12 - 30),
            variance_end: date!(2024 - 12 - 31),
            variance_payment: date!(2025 - 01 - 02),
            excluded: &["OPTION_", "SWAPTION_", "FXOPTION_", "CDSOPTION_"],
        },
    )
}

fn ladder(portfolio: &Portfolio, market: &MarketContext) -> PortfolioCashflows {
    aggregate_full_cashflows(
        black_box(portfolio),
        black_box(market),
        portfolio.as_of,
        true,
        &Default::default(),
    )
    .expect("cashflow ladder")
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
