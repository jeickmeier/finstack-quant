//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_attribution::{AttributionMethod, PnlAttribution};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use time::macros::date;

#[test]
fn test_residual_tolerance() {
    let total = Money::new(10000.0, Currency::USD).expect("valid money fixture");
    let mut attr = PnlAttribution::new(
        total,
        "BOND-001",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 16),
        AttributionMethod::Parallel,
    );

    attr.carry = Money::new(9990.0, Currency::USD).expect("valid money fixture");
    attr.compute_residual()
        .expect("Residual computation should succeed in test");

    assert!(attr.residual_within_tolerance(Some(0.1), Some(100.0)));
    assert!(!attr.residual_within_tolerance(Some(0.05), Some(5.0)));
    assert!(attr.residual_within_tolerance(Some(0.01), Some(100.0)));
}

#[test]
fn native_and_relative_residual_limits_preserve_the_last_cent() {
    // USD 2e16 total less USD 9999999999999999.99 attributed leaves
    // USD 10000000000000000.01, one cent above both USD 1e16 and 50%.
    // Binary64 rounds these two distinct amounts to the same value.
    let mut pnl = PnlAttribution::new(
        Money::from_decimal_str("20000000000000000", Currency::USD).expect("headline"),
        "USD-BOOK",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 16),
        AttributionMethod::Parallel,
    );
    pnl.carry = Money::from_decimal_str("9999999999999999.99", Currency::USD).expect("carry");
    pnl.compute_residual().expect("same-currency attribution");
    assert_eq!(
        pnl.residual,
        Money::from_decimal_str("10000000000000000.01", Currency::USD).expect("residual")
    );
    assert!(!pnl.residual_within_tolerance(Some(50.0), Some(1e16)));
    pnl.carry = Money::from_decimal_str("10000000000000000", Currency::USD).expect("carry");
    pnl.compute_residual().expect("same-currency attribution");
    assert!(pnl.residual_within_tolerance(Some(50.0), Some(0.0)));
    assert!(pnl.residual_within_tolerance(Some(0.0), Some(1e16)));
}

#[test]
fn test_currency_validation() {
    let total = Money::new(1000.0, Currency::USD).expect("valid money fixture");
    let mut attr = PnlAttribution::new(
        total,
        "BOND-001",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 16),
        AttributionMethod::Parallel,
    );

    assert!(attr.validate_currencies().is_ok());

    attr.fx_pnl = Money::new(100.0, Currency::EUR).expect("valid money fixture");
    assert!(attr.validate_currencies().is_err());

    let result = attr.compute_residual();
    assert!(result.is_err());
    assert!(!attr.meta.notes.is_empty());
    assert_eq!(attr.residual.amount(), 0.0);
}

#[test]
fn test_zero_total_pnl_with_nonzero_factors() {
    let total = Money::new(0.0, Currency::USD).expect("valid money fixture");
    let mut attr = PnlAttribution::new(
        total,
        "BOND-001",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 16),
        AttributionMethod::Parallel,
    );

    attr.carry = Money::new(100.0, Currency::USD).expect("valid money fixture");
    attr.rates_curves_pnl = Money::new(-100.0, Currency::USD).expect("valid money fixture");

    attr.compute_residual()
        .expect("Residual computation should succeed with zero total P&L");

    assert_eq!(attr.residual.amount(), 0.0);
    // A zero total has no share: the residual is judged on its absolute size.
    assert_eq!(attr.meta.residual_pct, None);
    assert!(attr.residual_within_tolerance(Some(0.01), Some(0.01)));
}

#[test]
fn test_zero_total_pnl_with_nonzero_residual() {
    let total = Money::new(0.0, Currency::USD).expect("valid money fixture");
    let mut attr = PnlAttribution::new(
        total,
        "BOND-001",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 16),
        AttributionMethod::Parallel,
    );

    attr.carry = Money::new(100.0, Currency::USD).expect("valid money fixture");
    attr.rates_curves_pnl = Money::new(-50.0, Currency::USD).expect("valid money fixture");

    attr.compute_residual()
        .expect("Residual computation should succeed");

    assert_eq!(attr.residual.amount(), -50.0);
    assert_eq!(attr.meta.residual_pct, None);
    assert!(!attr.residual_within_tolerance(Some(0.01), Some(10.0)));
    assert!(attr.residual_within_tolerance(Some(0.01), Some(100.0)));
}

#[test]
fn test_pnl_attribution_json_envelope_trait() {
    let total = Money::new(1000.0, Currency::USD).expect("valid money fixture");
    let mut attr = PnlAttribution::new(
        total,
        "BOND-001",
        date!(2025 - 01 - 15),
        date!(2025 - 01 - 16),
        AttributionMethod::Parallel,
    );

    assert_eq!(attr.total_pnl, total);
    assert_eq!(attr.carry.amount(), 0.0);
    assert_eq!(attr.residual, total);
    assert_eq!(attr.meta.residual_pct, Some(100.0));

    attr.carry = Money::new(100.0, Currency::USD).expect("valid money fixture");
    attr.rates_curves_pnl = Money::new(500.0, Currency::USD).expect("valid money fixture");
    attr.fx_pnl = Money::new(390.0, Currency::USD).expect("valid money fixture");
    attr.compute_residual()
        .expect("Residual computation should succeed");

    assert_eq!(attr.residual.amount(), 10.0);
    assert!((attr.meta.residual_pct.expect("defined share") - 1.0).abs() < 1e-10);

    let json = serde_json::to_string_pretty(&attr).expect("to_json should succeed");
    assert!(json.contains("BOND-001"));
    assert!(json.contains("\"carry\""));

    let parsed = serde_json::from_str::<PnlAttribution>(&json).expect("from_json should succeed");
    assert_eq!(parsed.total_pnl, attr.total_pnl);
    assert_eq!(parsed.carry, attr.carry);
    assert_eq!(parsed.residual.amount(), attr.residual.amount());

    let reader = std::io::Cursor::new(json.as_bytes());
    let parsed_from_reader =
        serde_json::from_reader::<_, PnlAttribution>(reader).expect("from_reader should succeed");
    assert_eq!(parsed_from_reader.total_pnl, attr.total_pnl);
}
