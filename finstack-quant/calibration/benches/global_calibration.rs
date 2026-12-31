//! Curves fitted in one global solve, against the sequential bootstrap.
//!
//! - Discount curve fit with a numerical Jacobian for three strip lengths
//! - Both Jacobians, and both methods, on the same 16 quotes
//! - Hazard curve fit to six tenors after an eight-quote discount bootstrap

#[path = "support/cds.rs"]
mod cds;
#[path = "support/discount.rs"]
mod discount;
#[path = "support/global_plan.rs"]
mod global_plan;
#[path = "support/ois_quotes.rs"]
mod ois_quotes;
#[path = "support/plan.rs"]
mod plan;

use cds::{hazard_step, par_spreads};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_calibration::quotes::Pillar;
use finstack_quant_core::dates::Date;
use global_plan::{NUMERICAL, discount_plan, ois_step};
use ois_quotes::{BASE_DATE, discount_quotes};
use plan::{calibrate, plan};
use std::hint::black_box;
use time::Month;

const ANALYTICAL: CalibrationMethod = CalibrationMethod::GlobalSolve {
    use_analytical_jacobian: true,
};

fn hazard_plan(method: CalibrationMethod) -> CalibrationEnvelope {
    let spreads = [
        (1, 80.0),
        (3, 120.0),
        (5, 150.0),
        (7, 170.0),
        (10, 190.0),
        (15, 210.0),
    ]
    .map(|(years, spread_bp)| {
        let maturity = Date::from_calendar_date(2025 + years, Month::March, 20).expect("maturity");
        (Pillar::Date(maturity), spread_bp)
    });
    plan(
        "global_hazard",
        [
            (
                "discount",
                discount_quotes(8),
                ois_step(CalibrationMethod::Bootstrap),
            ),
            (
                "hazard",
                par_spreads("BENCH-ENTITY", spreads),
                hazard_step(
                    "BENCH-ENTITY-HZD",
                    "BENCH-ENTITY",
                    BASE_DATE,
                    "USD-OIS",
                    method,
                ),
            ),
        ],
    )
}

fn bench_global_discount_quote_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_discount_curve");
    for n in [8, 16, 22] {
        let envelope = discount_plan(n, NUMERICAL);
        group.bench_function(BenchmarkId::new("numeric_jac", n), |b| {
            b.iter(|| calibrate(black_box(&envelope)));
        });
    }
    group.finish();
}

fn bench_global_discount_jacobian(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_discount_jacobian");
    for (name, method) in [
        ("numeric_jac_16q", NUMERICAL),
        ("analytical_jac_16q", ANALYTICAL),
    ] {
        let envelope = discount_plan(16, method);
        group.bench_function(name, |b| {
            b.iter(|| calibrate(black_box(&envelope)));
        });
    }
    group.finish();
}

fn bench_global_vs_bootstrap(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_vs_bootstrap");
    for (name, method) in [
        ("bootstrap", CalibrationMethod::Bootstrap),
        ("global_solve", ANALYTICAL),
    ] {
        let envelope = discount_plan(16, method);
        group.bench_function(BenchmarkId::new(name, 16), |b| {
            b.iter(|| calibrate(black_box(&envelope)));
        });
    }
    group.finish();
}

fn bench_global_hazard(c: &mut Criterion) {
    let mut group = c.benchmark_group("global_hazard_curve");
    for (name, method) in [
        ("global_solve", ANALYTICAL),
        ("bootstrap", CalibrationMethod::Bootstrap),
    ] {
        let envelope = hazard_plan(method);
        group.bench_function(BenchmarkId::new(name, 6), |b| {
            b.iter(|| calibrate(black_box(&envelope)));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_global_discount_quote_count,
    bench_global_discount_jacobian,
    bench_global_vs_bootstrap,
    bench_global_hazard,
);
criterion_main!(benches);
