//! Tests for the surrounding crate component and its documented behavior.
//!
#![cfg(test)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_credit::CreditParams;
use finstack_quant_valuations_credit::cds_index::{
    CdsIndex, CdsIndexConstituent, CdsIndexParams, CdsIndexSettlement, IndexEvent, IndexEventCash,
};
use time::Month;

fn flat_discount(
    id: &'static str,
    base: Date,
) -> finstack_quant_core::market_data::term_structures::DiscountCurve {
    // Flat continuous one-basis-point rate on ACT/360.
    finstack_quant_valuations_test_support::discount_forward_curves::flat_discount(
        id,
        base,
        0.0001,
        finstack_quant_core::dates::DayCount::Act360,
    )
}

fn flat_hazard(
    id: &'static str,
    base: Date,
    rec: f64,
    hz: f64,
) -> finstack_quant_core::market_data::term_structures::HazardCurve {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    HazardCurve::builder(id)
        .base_date(base)
        .recovery_rate(rec)
        .knots(vec![(1.0, hz), (10.0, hz)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

#[test]
fn imm_20th_schedule_for_index_synthetic() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let start = as_of;
    let end = Date::from_calendar_date(2028, Month::January, 1).unwrap();

    let idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations_credit::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-IMM"),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: 0.40,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-IDX"),
        },
    )
    .expect("valid test parameters");
    let cds = idx
        .to_synthetic_cds()
        .expect("valid to_synthetic_cds fixture");
    // Premium-leg payment dates; the CDS schedule needs no market data.
    let schedule_dates: Vec<Date> = finstack_quant_cashflows::CashflowProvider::get_settlements(
        &cds,
        &MarketContext::new(),
        as_of,
        as_of,
        true,
    )
    .unwrap()
    .into_iter()
    .map(|(date, _)| date)
    .collect();
    // QuantLib UnitedStates::FederalReserve schedule, quarterly twentieth rolls and
    // the adjusted short final stub.
    use time::macros::date;
    assert_eq!(
        schedule_dates,
        [
            date!(2025 - 03 - 20),
            date!(2025 - 06 - 20),
            date!(2025 - 09 - 22),
            date!(2025 - 12 - 22),
            date!(2026 - 03 - 20),
            date!(2026 - 06 - 22),
            date!(2026 - 09 - 21),
            date!(2026 - 12 - 21),
            date!(2027 - 03 - 22),
            date!(2027 - 06 - 21),
            date!(2027 - 09 - 20),
            date!(2027 - 12 - 20),
            date!(2028 - 01 - 03)
        ]
    );
}

#[test]
fn index_factor_scales_pv() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let start = as_of;
    let end = Date::from_calendar_date(2028, Month::January, 1).unwrap();

    let disc = flat_discount("USD-OIS", as_of);
    let rec = finstack_quant_valuations_credit::constants::isda::STANDARD_RECOVERY_SENIOR;
    let hz = 0.02;
    let names = [
        ("N1", "HZ1"),
        ("N2", "HZ2"),
        ("N3", "HZ3"),
        ("N4", "HZ4"),
        ("N5", "HZ5"),
    ];
    let mut ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    for (_, hid) in names.iter() {
        ctx = ctx
            .insert(flat_hazard(hid, as_of, rec, hz))
            .expect("insert market curve");
    }

    let cons: Vec<CdsIndexConstituent> = names
        .iter()
        .map(|(n, hid)| CdsIndexConstituent::active(CreditParams::new(*n, 0.40, *hid), 0.2))
        .collect();

    let preset = CdsIndexParams::cdx_na_ig(42, 1, 100.0);

    let mut idx_base = CdsIndex::from_preset(
        &preset,
        finstack_quant_valuations_credit::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-BASE"),
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: rec,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-IDX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(cons.clone());
    idx_base.settlement = Some(CdsIndexSettlement {
        as_of,
        events: vec![],
        earned: vec![],
    });

    // The fifth original name has exited. The remaining four retain their
    // original 20% shares, giving the USD 8m case below.
    let mut surviving = cons;
    surviving[4].defaulted = true;
    let mut idx_scaled = CdsIndex::from_preset(
        &preset,
        finstack_quant_valuations_credit::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-SCALED"),
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: rec,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-IDX"),
        },
    )
    .expect("valid test parameters")
    .with_index_factor(0.8)
    .with_constituents(surviving);
    idx_scaled.settlement = Some(CdsIndexSettlement {
        as_of,
        events: vec![IndexEvent {
            id: "N5-1".into(),
            reference_entity: Some("N5".into()),
            effective: as_of,
            cash: IndexEventCash::Settled,
        }],
        earned: vec![],
    });

    let pv_base = idx_base.value(&ctx, as_of).unwrap().amount();
    let pv_scaled = idx_scaled.value(&ctx, as_of).unwrap().amount();
    // Independent 44-digit Decimal default integration for five equal
    // issuers, 2% ACT/365F hazard, 40% recovery and the schedule above.
    // The two outstanding balances are USD 10m and USD 8m.
    assert!((pv_base - 54_178.843_976_692_11).abs() < 1e-6, "{pv_base}");
    assert!(
        (pv_scaled - 43_343.075_181_353_68).abs() < 1e-6,
        "{pv_scaled}"
    );
}
