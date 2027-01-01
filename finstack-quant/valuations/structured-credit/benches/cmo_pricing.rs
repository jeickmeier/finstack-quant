//! Agency CMO waterfall pricing benchmarks.
//!
//! Covers sequential and IO/PO collateralized mortgage obligation waterfalls
//! across monthly collateral cashflow projections.

#![allow(clippy::unwrap_used)]

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, PoolType,
};
use finstack_quant_valuations_structured_credit::cmo::{
    AgencyCmo, CmoTranche, CmoTrancheType, CmoWaterfall,
};
use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;
use std::hint::black_box;
use time::Month;
use time::macros::date;

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn check_money(value: &Money, currency: Currency) {
    assert_eq!(value.currency(), currency);
    assert!(value.amount().is_finite());
}

/// Five-tranche sequential CMO waterfall allocation.
///
/// Measures the sequential/PAC waterfall distribution over a monthly cashflow
/// projection horizon for the five-tranche fixture.
fn bench_cmo_waterfall_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cmo_waterfall_pv");
    group.bench_function("5t", |b| {
        let as_of = as_of();
        let market = MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount(
                "USD-OIS",
                as_of,
                0.05,
                finstack_quant_core::dates::DayCount::Act365F,
            ))
            .expect("insert market curve");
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

        let collateral = Box::new(
            AgencyMbsPassthrough::builder()
                .id(InstrumentId::new("CMO-BENCH-POOL"))
                .pool_id("BENCH-POOL".into())
                .agency(AgencyProgram::Fnma)
                .pool_type(PoolType::Generic)
                .original_face(Money::from((50_000_000_i64, Currency::USD)))
                .current_face(Money::from((50_000_000_i64, Currency::USD)))
                .wac(0.045)
                .coupon(0.04)
                .servicing_fee_bp(25.0)
                .guarantee_fee_bp(25.0)
                .wam_months(360)
                .issue_date(date!(2024 - 01 - 01))
                .issue_loan_age_months(0)
                .maturity(date!(2054 - 01 - 01))
                .prepayment_spec(PrepaymentModelSpec::psa(1.0).unwrap())
                .discount_curve_id(CurveId::new("USD-OIS"))
                .day_count(DayCount::Thirty360)
                .build()
                .unwrap(),
        );
        let cmo = AgencyCmo::builder()
            .id(InstrumentId::new("CMO-BENCH"))
            .deal_name("BENCH-CMO".into())
            .agency(AgencyProgram::Fnma)
            .issue_date(date!(2024 - 01 - 01))
            .waterfall(CmoWaterfall::new(tranches))
            .reference_tranche_id("T0".to_string())
            .collateral(collateral)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .unwrap();

        assert_eq!(cmo.waterfall.tranches.len(), 5);
        support::bench(
            b,
            || {
                cmo.value(black_box(&market), black_box(as_of))
                    .expect("CMO waterfall PV")
            },
            |value| check_money(value, Currency::USD),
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
        AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("FNS-2024-1-POOL"))
            .pool_id("FNS-2024-1-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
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
            .prepayment_spec(PrepaymentModelSpec::psa(1.0)?)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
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
            let as_of = as_of();
            let market = MarketContext::new()
                .insert(discount_forward_curve_support::flat_discount(
                    "USD-OIS",
                    as_of,
                    0.05,
                    finstack_quant_core::dates::DayCount::Act365F,
                ))
                .expect("insert market curve");
            let cmo = fixture().expect("CMO fixture");
            assert!(!cmo.waterfall.tranches.is_empty());
            support::bench(
                b,
                || {
                    cmo.value(black_box(&market), black_box(as_of))
                        .expect(label)
                },
                |value| check_money(value, Currency::USD),
            );
        });
    }
    group.finish();
}

criterion_group!(benches, bench_cmo_waterfall_pv, bench_cmo_structure_type);
criterion_main!(benches);
