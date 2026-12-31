//! Weighted Average Life (WAL) metric tests for bonds.
//!
//! `MetricId::WAL` (`BondWalCalculator`) is registered but was previously
//! unexercised. WAL = Σ(Principalᵢ·tᵢ)/Σ(Principalᵢ) using ACT/365F year
//! fractions from the valuation date. For a bullet bond (single principal flow
//! at maturity) WAL equals the time to maturity, and it shrinks as the
//! valuation date advances toward maturity.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

fn flat_curve(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.60)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn wal(bond: &Bond, market: &MarketContext, as_of: Date) -> f64 {
    *bond
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::WAL],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("wal")
        .unwrap()
}

#[test]
fn test_wal_bullet_equals_time_to_maturity() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let bond = Bond::fixed(
        "WAL-BULLET",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();

    let market = flat_curve(as_of);
    let w = wal(&bond, &market, as_of);

    // Bullet bond: the only principal flow is at maturity, so WAL equals the
    // ACT/365F time to maturity (1826 days / 365 ≈ 5.0027 years).
    assert!(
        (w - 5.0027).abs() < 0.05,
        "Bullet WAL should equal time to maturity (~5.0), got {w}"
    );
}

#[test]
fn test_wal_decreases_as_valuation_date_advances() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let bond = Bond::fixed(
        "WAL-ADVANCE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();

    let later = date!(2028 - 01 - 01);
    let wal_issue = wal(&bond, &flat_curve(issue), issue);
    let wal_later = wal(&bond, &flat_curve(later), later);

    assert!(
        wal_later < wal_issue,
        "WAL should shrink as the valuation date advances: at issue {wal_issue}, later {wal_later}"
    );
    // At 2028 there are ~2 years to the 2030 maturity.
    assert!(
        (wal_later - 2.0).abs() < 0.05,
        "WAL at 2028 should be ~2.0 years to maturity, got {wal_later}"
    );
}

#[test]
fn supplied_schedule_weights_par_on_the_actual_payment_date() {
    use finstack_quant_cashflows::builder::{
        CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
    };
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    let issue = date!(2025 - 02 - 12);
    let first = date!(2026 - 02 - 12);
    let maturity = date!(2027 - 02 - 12);
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let schedule = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(first, None, usd(40), CFKind::Amortization, 0.0, None)
                .with_principal(usd(-40), date!(2026 - 02 - 11))
                .build()
                .expect("lagged amortization"),
            CashFlowParams::new(maturity, None, usd(66), CFKind::Notional, 0.0, None)
                .with_principal(usd(-60), maturity)
                .build()
                .expect("premium redemption"),
        ],
        Some(Opening {
            opening_date: issue,
            balance: usd(100),
            through_date: maturity,
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(maturity),
            ..CashFlowMeta::new(CashflowRepresentation::Contractual)
        },
    )
    .expect("supplied two-payment schedule");
    let bond = Bond::fixed(
        "WAL-PREMIUM",
        usd(100),
        finstack_quant_core::types::Rate::from_decimal(0.0).expect("zero coupon"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond")
    .with_custom_cashflows(schedule);
    // 40% of par pays on day 365 and 60% on day 730. Neither the
    // one-day balance lag nor the six-unit redemption premium affects WAL.
    assert_eq!(wal(&bond, &flat_curve(issue), issue), 1.6);
}
