//! Portfolio cashflow aggregation benchmarks.
//!
//! Measures the full cashflow ladder pipeline for realistic institutional portfolios.
//! Cashflow aggregation touches per-position schedule generation, O(E log E) event
//! sort, nested IndexMap accumulation, and (optionally) FX conversion of every
//! distinct payment date.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{base_date, create_cashflow_portfolio, create_market_context};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::CurveId;
use finstack_quant_portfolio::cashflows::aggregate_full_cashflows;
use std::collections::HashMap;
use std::hint::black_box;

fn collapse_discount_curves() -> HashMap<Currency, CurveId> {
    let mut curves = HashMap::new();
    curves.insert(Currency::USD, CurveId::new("USD-OIS"));
    curves.insert(Currency::EUR, CurveId::new("EUR-OIS"));
    curves.insert(Currency::GBP, CurveId::new("GBP-OIS"));
    curves.insert(Currency::JPY, CurveId::new("JPY-OIS"));
    curves
}

fn xl_benchmarks_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_XL").is_ok_and(|value| value == "1")
}

// aggregate_full_cashflows — date × currency × CFKind ladder

fn bench_aggregate_full_cashflows(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_cashflows_full");
    let market = create_market_context();
    let mut sizes = vec![63_usize, 64, 250];
    if xl_benchmarks_enabled() {
        sizes.push(3_000);
    }

    for num_positions in sizes {
        let portfolio = create_cashflow_portfolio(num_positions);
        let ladder = aggregate_full_cashflows(
            &portfolio,
            &market,
            portfolio.as_of,
            true,
            &Default::default(),
        )
        .expect("native ladder");
        assert!(ladder.issues.is_empty());
        assert_eq!(ladder.position_summaries.len(), num_positions);
        // Independent 60-digit decimal log-return reference on official raw
        // AAPL closes of 149.98 and 149.99. Receive 252 samples/year against
        // strike .0625 on USD 100k. Allow one micro-dollar for binary rounding.
        let settlements: Vec<_> = ladder
            .events
            .iter()
            .filter(|event| event.instrument_id.starts_with("VARSWAP_"))
            .collect();
        assert_eq!(settlements.len(), 2);
        for event in settlements {
            assert_eq!(event.kind, CFKind::DerivativeSettlement);
            assert_eq!(event.date, time::macros::date!(2025 - 01 - 02));
            assert_eq!(event.amount.currency(), Currency::USD);
            assert!((event.amount.amount() + 6_249.887_977_596_557).abs() < 1e-6);
        }
        // EUR 2mm ACT/360 for 730 days at 4%. Half-cent settlement tolerance.
        let rows = &ladder.by_position["POS_1"];
        for (kind, target) in [
            (CFKind::Fixed, 162_222.222_222_222),
            (CFKind::Notional, 2_000_000.),
        ] {
            let event = rows
                .iter()
                .find(|entry| {
                    entry.kind == kind && entry.date == time::macros::date!(2027 - 01 - 01)
                })
                .expect("redemption");
            assert_eq!(event.amount.currency(), Currency::EUR);
            assert!((event.amount.amount() - target).abs() < 0.005);
        }
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}pos", num_positions)),
            &num_positions,
            |b, _| {
                b.iter(|| {
                    aggregate_full_cashflows(
                        black_box(&portfolio),
                        black_box(&market),
                        portfolio.as_of,
                        true,
                        &Default::default(),
                    )
                    .unwrap()
                });
            },
        );
    }
    group.finish();
}

fn bench_collapse_cashflows_to_base(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_cashflows_collapse_base");
    let market = create_market_context();
    let as_of = base_date();
    let portfolio = create_cashflow_portfolio(250);
    let ladder = aggregate_full_cashflows(
        &portfolio,
        &market,
        portfolio.as_of,
        true,
        &Default::default(),
    )
    .unwrap();
    let discount_curves = collapse_discount_curves();
    // Isolate the EUR deposit to check both date/kind aggregation
    // and CIP conversion. Two-year DFs EUR .9325, USD .915, spot 1.10.
    let mut deposit = portfolio.clone();
    deposit
        .set_positions(vec![portfolio.positions()[1].clone()])
        .expect("EUR lot");
    let native =
        aggregate_full_cashflows(&deposit, &market, deposit.as_of, true, &Default::default())
            .expect("native");
    let date = time::macros::date!(2027 - 01 - 01);
    let usd = native
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &discount_curves)
        .expect("USD ladder");
    for (kind, eur, dollars) in [
        (CFKind::Fixed, 162_222.222_222_222, 181_857.316_332_726),
        (CFKind::Notional, 2_000_000., 2_242_076.502_732_24),
    ] {
        assert!((native.by_date[&date][&Currency::EUR][&kind].amount() - eur).abs() < 0.005);
        assert_eq!(usd[&date][&kind].currency(), Currency::USD);
        assert!((usd[&date][&kind].amount() - dollars).abs() < 0.005);
    }
    let collapsed = ladder
        .collapse_to_base_by_date_kind(&market, Currency::USD, as_of, &discount_curves)
        .expect("full USD ladder");
    assert!(collapsed[&date].contains_key(&CFKind::Fixed));
    assert!(collapsed[&date].contains_key(&CFKind::Notional));
    group.bench_function("collapse_to_base_250pos", |b| {
        b.iter(|| {
            ladder
                .collapse_to_base_by_date_kind(
                    black_box(&market),
                    black_box(Currency::USD),
                    black_box(as_of),
                    black_box(&discount_curves),
                )
                .unwrap()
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
