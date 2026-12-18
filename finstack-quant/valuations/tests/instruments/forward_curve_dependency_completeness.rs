//! Forward curve dependency completeness tests.
//!
//! Ensures instruments declare complete forward curves via `MarketDependencies`
//! can be priced with only those curves in the market context.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::rates::fra::ForwardRateAgreement;
use time::macros::date;

fn build_discount_curve(id: &str, rate: f64) -> DiscountCurve {
    let as_of = date!(2025 - 01 - 01);
    DiscountCurve::builder(id)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0f64, 1.0f64),
            (
                1.0f64,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 1.0)
                    .expect("continuous zero rate"),
            ),
            (
                5.0f64,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 5.0)
                    .expect("continuous zero rate"),
            ),
            (
                10.0f64,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 10.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Discount curve construction should succeed")
}

fn build_forward_curve(id: &str, _tenor_years: f64, rate: f64) -> ForwardCurve {
    let as_of = date!(2025 - 01 - 01);
    ForwardCurve::from_zero_rates(
        id,
        as_of,
        &[(0.0, rate), (1.0, rate + 0.0025), (5.0, rate + 0.0050)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("Forward curve construction should succeed")
}

fn build_minimal_market(discount_ids: &[&str], forward_ids: &[&str]) -> MarketContext {
    let mut market = MarketContext::new();
    for &id in discount_ids {
        market = market
            .insert(build_discount_curve(id, 0.03))
            .expect("insert market curve");
    }
    for &id in forward_ids {
        market = market
            .insert(build_forward_curve(id, 0.25, 0.035))
            .expect("insert market curve");
    }
    market
}

#[test]
fn test_fra_forward_dependencies_complete() {
    let as_of = date!(2025 - 01 - 01);
    let start = as_of.add_months(3).expect("valid date shift");
    let end = as_of.add_months(6).expect("valid date shift");

    let fra = ForwardRateAgreement::builder()
        .id(InstrumentId::new("FRA-FWD-DEPS"))
        .notional(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .fixing_date(start)
        .start_date(start)
        .maturity(end)
        .fixed_rate(rust_decimal::Decimal::try_from(0.0325).expect("valid decimal"))
        .day_count(DayCount::Act360)
        .reset_lag_days(2)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .side(PayReceive::Receive)
        .build()
        .expect("FRA construction should succeed");

    let deps = fra
        .market_dependencies()
        .expect("market_dependencies")
        .curves;
    let discount_ids: Vec<&str> = deps.discount_curves.iter().map(|id| id.as_str()).collect();
    let forward_ids: Vec<&str> = deps.forward_curves.iter().map(|id| id.as_str()).collect();

    let market = build_minimal_market(&discount_ids, &forward_ids);
    let result = fra.value(&market, as_of);
    assert!(
        result.is_ok(),
        "FRA pricing with minimal market should succeed, got: {:?}",
        result.err()
    );
}

#[test]
fn test_missing_forward_curve_fails() {
    let as_of = date!(2025 - 01 - 01);
    let start = as_of.add_months(3).expect("valid date shift");
    let end = as_of.add_months(6).expect("valid date shift");

    let fra = ForwardRateAgreement::builder()
        .id(InstrumentId::new("FRA-FWD-MISSING"))
        .notional(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .fixing_date(start)
        .start_date(start)
        .maturity(end)
        .fixed_rate(rust_decimal::Decimal::try_from(0.0325).expect("valid decimal"))
        .day_count(DayCount::Act360)
        .reset_lag_days(2)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .side(PayReceive::Receive)
        .build()
        .expect("FRA construction should succeed");

    let market = build_minimal_market(&["USD-OIS"], &[]);
    let result = fra.value(&market, as_of);
    assert!(
        result.is_err(),
        "FRA pricing should fail when the forward curve is missing"
    );
}
