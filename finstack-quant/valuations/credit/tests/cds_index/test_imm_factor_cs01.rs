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
use finstack_quant_valuations_credit::cds_index::{CdsIndex, CdsIndexConstituent, CdsIndexParams};
use time::Month;

use finstack_quant_valuations_test_support::test_helpers::flat_discount_curve;

fn flat_discount(
    id: &'static str,
    base: Date,
) -> finstack_quant_core::market_data::term_structures::DiscountCurve {
    // Use a very small rate to create a nearly flat but valid (decreasing) curve
    flat_discount_curve(0.0001, base, id)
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
    let schedule_dates: Vec<Date> = finstack_quant_cashflows::CashflowProvider::dated_cashflows(
        &cds,
        &MarketContext::new(),
        as_of,
    )
    .unwrap()
    .into_iter()
    .map(|(date, _)| date)
    .collect();
    // Internal coupon dates (excluding first and last) should be near the 20th.
    for d in schedule_dates
        .iter()
        .skip(1)
        .take(schedule_dates.len().saturating_sub(2))
    {
        assert!(
            (18..=23).contains(&d.day()),
            "ISDA coupon dates should be near the 20th (got day {})",
            d.day()
        );
    }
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
        .map(|(n, hid)| CdsIndexConstituent::active(CreditParams::new(*n, 0.40, *hid), 1.0 / 5.0))
        .collect();

    let preset = CdsIndexParams::cdx_na_ig(42, 1, 100.0);

    let idx_base = CdsIndex::from_preset(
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

    let idx_scaled = CdsIndex::from_preset(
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
    .with_constituents(cons);

    let pv_base = idx_base.value(&ctx, as_of).unwrap().amount();
    let pv_scaled = idx_scaled.value(&ctx, as_of).unwrap().amount();
    // PV should scale approximately with index_factor. Allow small numerical tolerance.
    let ratio = pv_scaled / (pv_base * 0.8);
    assert!((ratio - 1.0).abs() < 5e-6);
}
