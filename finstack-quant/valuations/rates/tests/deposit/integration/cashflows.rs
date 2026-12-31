//! Cashflow generation and validation tests.

use crate::deposit::common::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

#[test]
fn test_cashflow_redemption_amount() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let notional = 1_000_000.0;
    let rate = 0.04;

    let dep = DepositBuilder::new(base)
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .start_date(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(rate)
        .build();

    // Execute
    let flows = dep.get_settlements(&ctx, base, base, true).unwrap();

    // USD simple interest for 181 ACT/360 days at 4% (sub-cent precision).
    assert_eq!(flows.len(), 3);
    assert!((flows[1].1.amount() - 20_111.111_111_111_11).abs() < 1e-6);
    assert_eq!(flows[2].1, dep.notional);
}

#[test]
fn test_cashflow_conservation_of_value() {
    // Setup - sum of discounted cashflows should equal PV
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(base)
        .start_date(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.03)
        .build();

    // Execute - compare against the pricing-view trade NPV (`npv_raw`), which
    // discounts every scheduled flow including the T+0 initial exchange. The
    // holder-view `value` excludes flows on `as_of` and would differ by the
    // initial notional.
    let flows = dep.get_settlements(&ctx, base, base, true).unwrap();

    // Initial principal, maturity interest, and maturity principal.
    assert_eq!(flows.len(), 3, "Expected classified maturity cashflows");

    // First flow (payment at start)
    assert_eq!(flows[0].0, base);
    assert_eq!(flows[0].1.currency(), Currency::USD);
    assert!(
        flows[0].1.amount() < 0.0,
        "First flow should be negative (payment)"
    );

    // Maturity interest precedes principal in the canonical schedule order.
    assert_eq!(flows[1].0, date(2025, 7, 1));
    assert_eq!(flows[1].1.currency(), Currency::USD);
    assert!(
        flows[1].1.amount() > 0.0,
        "Second flow should be positive (receipt)"
    );
    assert_eq!(flows[2].0, date(2025, 7, 1));
    assert_eq!(flows[2].1, dep.notional);

    let npv = dep.npv_raw(&ctx, base).unwrap();

    // Independently integrated the first Hagan-West segment of the standard
    // ACT/365F curve at day 181 (DF 0.9900702447286517). Include the initial
    // exchange. USD 1e-6 allows only numerical rounding on a USD 1m trade.
    assert_eq!(flows[0].1.amount(), -1_000_000.0);
    assert!((flows[1].1.amount() - 15_083.333_333_333_334).abs() < 1e-6);
    assert!((npv - 5_003.804_253_308_917).abs() < 1e-6);
}

#[test]
fn test_cashflow_with_zero_rate() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let notional = 1_000_000.0;

    let dep = DepositBuilder::new(base)
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .start_date(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.0)
        .build();

    // Execute
    let flows = dep.get_settlements(&ctx, base, base, true).unwrap();

    // Validate - with zero rate, redemption = notional
    assert_eq!(flows[1].1.amount(), 0.0);
    assert!((flows[2].1.amount() - notional).abs() < 1e-9);
}

#[test]
fn test_cashflow_dates_ordered() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(base)
        .start_date(base)
        .maturity(date(2025, 7, 1))
        .build();

    // Execute
    let flows = dep.get_settlements(&ctx, base, base, true).unwrap();

    // Validate - dates should be in order
    assert!(flows[0].0 < flows[1].0);
    assert_eq!(flows[1].0, flows[2].0);
}

#[test]
fn test_cashflow_notional_scales() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep_1m = DepositBuilder::new(base)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .fixed_rate(0.03)
        .build();

    let dep_2m = DepositBuilder::new(base)
        .notional(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
        .fixed_rate(0.03)
        .build();

    // Execute
    let flows_1m = dep_1m.get_settlements(&ctx, base, base, true).unwrap();
    let flows_2m = dep_2m.get_settlements(&ctx, base, base, true).unwrap();

    // USD principal and 3% simple interest for 181 ACT/360 days.
    for (flows, funding, interest, principal) in [
        (flows_1m, -1_000_000.0, 15_083.333_333_333_334, 1_000_000.0),
        (flows_2m, -2_000_000.0, 30_166.666_666_666_668, 2_000_000.0),
    ] {
        assert_eq!(flows[0].1.amount(), funding);
        assert!((flows[1].1.amount() - interest).abs() < 1e-6);
        assert_eq!(flows[2].1.amount(), principal);
    }
}

#[test]
fn test_cashflow_currency_consistency() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep = DepositBuilder::new(base)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .discount_curve_id("EUR-OIS")
        .build();

    // Execute
    let flows = dep.get_settlements(&ctx, base, base, true).unwrap();

    // Validate - all flows should be in EUR
    for (_, amount) in flows {
        assert_eq!(amount.currency(), Currency::EUR);
    }
}

#[test]
fn test_raw_cashflow_schedule_rejects_nonpositive_growth_factor() {
    use finstack_quant_cashflows::CashflowScheduleSource;

    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    // 181 ACT/360 = 0.502777..., so r = -2.0 gives 1 + r * alpha = -0.00555... <= 0.
    let dep = DepositBuilder::new(base)
        .start_date(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(-2.0)
        .build();

    let err = dep
        .raw_cashflow_schedule(&ctx, base)
        .expect_err("growth factor 1 + r * alpha <= 0 must be rejected");
    assert!(
        err.to_string().contains("growth factor"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_raw_cashflow_schedule_preserves_tiny_interest_precision() {
    use finstack_quant_cashflows::CashflowScheduleSource;

    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    // N = 1e10, r = 1e-18, 181 ACT/360 days -> 5.027777777777778e-9 USD.
    let dep = DepositBuilder::new(base)
        .notional(Money::new(1e10, Currency::USD).expect("valid money fixture"))
        .start_date(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(1e-18)
        .build();

    let sched = dep
        .raw_cashflow_schedule(&ctx, base)
        .expect("tiny-interest schedule must succeed");
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 3);
    let expected_interest = 5.027_777_777_777_778e-9_f64;
    let interest = flows[1].get_amount().amount();
    assert!(
        interest > 0.0 && (interest - expected_interest).abs() < 1e-18,
        "interest={interest} vs expected {expected_interest}"
    );
}
