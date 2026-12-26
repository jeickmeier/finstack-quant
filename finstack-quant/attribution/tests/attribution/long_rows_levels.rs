//! The long table's `level` column marks the additive rows (audit 2026-12-06,
//! O1; decision D7).
//!
//! Carry is reported as a total AND its components, all under the same
//! `factor`. Summing a factor's rows therefore double counted. The `leaf` rows
//! of each factor must sum exactly to the matching aggregate field.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use std::sync::Arc;
use time::macros::date;

fn curve(base: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                5.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 5.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 10.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn text_column<'a>(table: &'a TableEnvelope, name: &str) -> Vec<&'a str> {
    let Some(TableColumnData::NullableString(values)) =
        table.column(name).map(|column| &column.data)
    else {
        panic!("{name} column must be nullable text");
    };
    values
        .iter()
        .map(|value| value.as_deref().expect("long-table text is populated"))
        .collect()
}

#[test]
fn carry_rows_have_independent_amounts_and_levels() {
    let as_of_t0 = date!(2025 - 02 - 03);
    let as_of_t1 = date!(2025 - 03 - 03);
    let bond = Bond::fixed(
        "LEVELS",
        Money::new(10_000_000.0, Currency::USD).unwrap(),
        Rate::from_decimal(0.05).unwrap(),
        date!(2025 - 01 - 01),
        date!(2032 - 01 - 01),
        StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new().insert(curve(as_of_t0, 0.04)).unwrap();
    let market_t1 = MarketContext::new().insert(curve(as_of_t1, 0.045)).unwrap();
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    // Taylor reports carry as a total plus its components.
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    let table = pnl.to_long_table().unwrap();
    let factors = text_column(&table, "factor");
    let levels = text_column(&table, "level");
    let Some(TableColumnData::NullableFloat64(amounts)) =
        table.column("amount").map(|column| &column.data)
    else {
        panic!("amount column must be nullable float");
    };
    // USD 250,000 semiannual coupons, US settlement calendar,
    // ACT/365F at 4%, 30/360 flat T+1 Street yield 4.0423233019% semiannual
    // (4.002014589% continuous). Held for 30/360 days 3 Feb to 3 Mar it
    // returns 35,465.42102117 on the 10,616,547.531772383 opening value.
    // Require every row within a cent of the offline ledger.
    let kinds = text_column(&table, "kind");
    let rows = factors
        .iter()
        .enumerate()
        .filter(|(_, factor)| **factor == "carry")
        .map(|(i, _)| (kinds[i], levels[i], amounts[i].expect("carry amount")))
        .collect::<Vec<_>>();
    let expected = [
        ("carry.total", "leaf", 32_626.8353954),
        ("carry.coupon_income", "breakdown", 41_666.66666667),
        ("carry.pull_to_par", "breakdown", -6_201.24564550),
        ("carry.roll_down", "breakdown", -2_838.58562577),
    ];
    assert!(
        (pnl.carry.amount() - 32_626.8353954).abs() < 0.01,
        "{rows:?}"
    );
    assert_eq!(rows.len(), expected.len(), "{rows:?}");
    for (kind, level, value) in expected {
        let row = rows.iter().find(|row| row.0 == kind).expect("carry row");
        assert_eq!(row.1, level);
        assert!((row.2 - value).abs() < 0.01, "{rows:?}");
    }
}
