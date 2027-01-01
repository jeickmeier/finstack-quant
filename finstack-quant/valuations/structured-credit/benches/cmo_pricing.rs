//! Agency CMO waterfall pricing benchmarks.
//!
//! Covers sequential and IO/PO waterfalls over monthly collateral cashflow
//! projections. The discount curve has ten knots.

#[path = "support/cmo.rs"]
mod cmo;
#[path = "../../benches/support/mod.rs"]
mod support;

use cmo::{AS_OF, discount_market, sequential_cmo};
use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;
use finstack_quant_valuations_structured_credit::cmo::{
    AgencyCmo, CmoTranche, CmoTrancheType, CmoWaterfall,
};
use std::hint::black_box;
use time::macros::date;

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
        let cmo = sequential_cmo();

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
    let collateral = Box::new(
        finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("FNS-2024-1-POOL"))
            .pool_id("FNS-2024-1-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(finstack_quant_valuations_fixed_income::mbs_passthrough::PoolType::Generic)
            .original_face(face)
            .current_face(face)
            .wac(0.04)
            .coupon(0.035)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(date!(2024 - 01 - 01))
            .issue_loan_age_months(0)
            .maturity(date!(2054 - 01 - 01))
            .prepayment_spec(finstack_quant_cashflows::builder::PrepaymentModelSpec::psa(
                1.0,
            )?)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(finstack_quant_core::dates::DayCount::Thirty360)
            .build()?,
    );
    AgencyCmo::builder()
        .id(InstrumentId::new("FNS-2024-1-IO"))
        .deal_name("FNS 2024-1".into())
        .agency(AgencyProgram::Fnma)
        .issue_date(date!(2024 - 01 - 01))
        .waterfall(CmoWaterfall::new(vec![io, po]))
        .reference_tranche_id("IO".to_string())
        .collateral(collateral)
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
