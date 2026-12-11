//! The long table's `level` column marks the additive rows (audit 2026-12-06,
//! O1; decision D7).
//!
//! Rates detail is reported per curve AND per tenor, and carry as a total AND
//! its components, all under the same `factor`. Summing a factor's rows
//! therefore double counted. The `leaf` rows of each factor must sum exactly
//! to the matching aggregate field.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, RatesCurvesAttribution, TaylorAttributionConfig,
    attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use indexmap::IndexMap;
use std::collections::BTreeMap;
use std::sync::Arc;
use time::macros::date;

fn curve(base: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, (-rate).exp()),
            (5.0, (-rate * 5.0).exp()),
            (10.0, (-rate * 10.0).exp()),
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
fn leaf_rows_sum_to_their_factor_fields() {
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
    // Taylor reports carry as a total plus components. No method fills the
    // rates detail today, so give it the shape the long table supports: per
    // curve, per (partial) tenor, and the discount/forward split.
    let mut pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    let rates = pnl.rates_curves_pnl;
    let half = Money::new(rates.amount() / 2.0, Currency::USD).unwrap();
    pnl.rates_detail = Some(RatesCurvesAttribution {
        by_curve: IndexMap::from([(CurveId::new("USD-OIS"), rates)]),
        by_tenor: IndexMap::from([((CurveId::new("USD-OIS"), "5Y".to_string()), half)]),
        discount_total: rates,
        forward_total: Money::new(0.0, Currency::USD).unwrap(),
    });
    let table = pnl.to_long_table().unwrap();
    let factors = text_column(&table, "factor");
    let levels = text_column(&table, "level");
    let Some(TableColumnData::NullableFloat64(amounts)) =
        table.column("amount").map(|column| &column.data)
    else {
        panic!("amount column must be nullable float");
    };
    let mut leaf: BTreeMap<&str, f64> = BTreeMap::new();
    let mut all: BTreeMap<&str, f64> = BTreeMap::new();
    for ((factor, level), amount) in factors.iter().zip(&levels).zip(amounts) {
        let amount = amount.expect("long-table amounts are populated");
        *all.entry(factor).or_default() += amount;
        if *level == "leaf" {
            *leaf.entry(factor).or_default() += amount;
        }
    }
    for (factor, field) in [
        ("rates", pnl.rates_curves_pnl.amount()),
        ("carry", pnl.carry.amount()),
    ] {
        let leaf_sum = leaf.get(factor).copied().unwrap_or_default();
        assert!(
            (leaf_sum - field).abs() < 1e-6,
            "{factor}: leaf rows sum to {leaf_sum}, field is {field}"
        );
        // Every row of the factor, totals and breakdowns together, double counts.
        assert!(
            (all[factor] - field).abs() > 1.0,
            "{factor}: the fixture must have breakdown rows"
        );
    }
}
