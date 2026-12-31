//! Agency CMO waterfall pricing benchmarks.
//!
//! Covers sequential and IO/PO waterfalls over monthly collateral cashflow
//! projections. The discount curve has ten knots.

#[path = "../../benches/support/discount.rs"]
mod discount;
#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;
use finstack_quant_valuations_structured_credit::cmo::{
    AgencyCmo, CmoTranche, CmoTrancheType, CmoWaterfall,
};
use std::hint::black_box;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

fn discount_market() -> MarketContext {
    MarketContext::new()
        .insert(discount::discount_curve(
            "USD-OIS",
            AS_OF,
            InterpStyle::LogLinear,
        ))
        .expect("insert market curve")
}

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
}

/// Five-tranche sequential CMO waterfall allocation.
///
/// Measures the sequential waterfall over a monthly cashflow projection.
fn bench_cmo_waterfall_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cmo_waterfall_pv");
    group.bench_function("5t", |b| {
        let market = discount_market();
        let tranches: Vec<CmoTranche> = [0.03, 0.031, 0.032, 0.033, 0.034]
            .into_iter()
            .enumerate()
            .map(|(i, coupon)| {
                let balance = 10_000_000.0;
                CmoTranche::sequential(
                    format!("T{}", i).as_str(),
                    Money::new(balance, Currency::USD).expect("valid money fixture"),
                    coupon,
                    (i + 1) as u32,
                )
            })
            .collect();

        let cmo = AgencyCmo::builder()
            .id(InstrumentId::new("CMO-BENCH"))
            .deal_name("BENCH-CMO".into())
            .agency(AgencyProgram::Fnma)
            .issue_date(date!(2024 - 01 - 01))
            .waterfall(CmoWaterfall::new(tranches))
            .reference_tranche_id("T0".to_string())
            .collateral_wac(0.045)
            .collateral_wam_months(360)
            .collateral_issue_loan_age_months(0)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect("CMO");

        support::bench(
            b,
            || {
                cmo.value(black_box(&market), black_box(AS_OF))
                    .expect("CMO waterfall PV")
            },
            check_usd,
        );
    });
    group.finish();
}

/// IO/PO strip deal: the IO strips the full 3.5% pass-through (4.0% WAC less
/// 50bp fees) and the PO receives all principal.
fn io_po_cmo() -> finstack_quant_core::Result<AgencyCmo> {
    let face = Money::from((100_000_000_i64, Currency::USD));
    let mut io = CmoTranche::sequential("IO", face, 0.035, 0);
    io.tranche_type = CmoTrancheType::InterestOnly;
    let mut po = CmoTranche::sequential("PO", face, 0.0, 0);
    po.tranche_type = CmoTrancheType::PrincipalOnly;
    AgencyCmo::builder()
        .id(InstrumentId::new("FNS-2024-1-IO"))
        .deal_name("FNS 2024-1".into())
        .agency(AgencyProgram::Fnma)
        .issue_date(date!(2024 - 01 - 01))
        .waterfall(CmoWaterfall::new(vec![io, po]))
        .reference_tranche_id("IO".to_string())
        .collateral_wac(0.04)
        .collateral_wam_months(360)
        .collateral_issue_loan_age_months(0)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
}

/// Compare CMO structure types: sequential and IO/PO.
fn bench_cmo_structure_type(c: &mut Criterion) {
    let mut group = c.benchmark_group("cmo_structure_type");
    for (label, fixture) in [
        (
            "sequential",
            AgencyCmo::example as fn() -> finstack_quant_core::Result<AgencyCmo>,
        ),
        ("io_po", io_po_cmo),
    ] {
        group.bench_function(label, |b| {
            let market = discount_market();
            let cmo = fixture().expect("CMO fixture");
            support::bench(
                b,
                || {
                    cmo.value(black_box(&market), black_box(AS_OF))
                        .expect(label)
                },
                check_usd,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, bench_cmo_waterfall_pv, bench_cmo_structure_type);
criterion_main!(benches);
