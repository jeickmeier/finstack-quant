//! Taylor carry detail uses the same repricing carry inputs as the other
//! methods (audit 2026-12-06, Q6).
//!
//! Over a month with no coupon payment a fixed bond earns accrued interest.
//! Before the fix Taylor passed no ΔAccrued to the carry split, so its
//! `coupon_income` was only the cash paid (zero) and the whole carry was
//! reported as roll-down; the credit carry split built on it then gave credit
//! nothing.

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
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use std::sync::Arc;
use time::macros::date;

fn flat(base: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.04_f64).exp()),
            (10.0, (-0.4_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

#[test]
fn taylor_carry_detail_reports_accrued_income_like_parallel() {
    let as_of_t0 = date!(2025 - 02 - 03);
    let as_of_t1 = date!(2025 - 03 - 03);
    let bond = Bond::fixed(
        "ACCRUING",
        Money::new(10_000_000.0, Currency::USD).unwrap(),
        Rate::from_decimal(0.06).unwrap(),
        date!(2025 - 01 - 01),
        date!(2030 - 01 - 01),
        StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new().insert(flat(as_of_t0)).unwrap();
    let market_t1 = market_t0.condition(as_of_t1).unwrap();
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let income = |method: AttributionMethod| {
        let pnl = attribute_pnl(&method, &request).unwrap();
        pnl.carry_detail
            .expect("carry detail")
            .coupon_income
            .expect("coupon income")
            .total
            .amount()
    };
    let parallel = income(AttributionMethod::Parallel);
    let taylor = income(AttributionMethod::Taylor(TaylorAttributionConfig::default()));
    // 6% on $10mm for 28 days of accrual is about $46.7k.
    assert!(parallel > 40_000.0, "parallel coupon income {parallel}");
    assert!(
        (taylor - parallel).abs() < 1e-6,
        "Taylor coupon income {taylor} vs Parallel {parallel}"
    );
}
