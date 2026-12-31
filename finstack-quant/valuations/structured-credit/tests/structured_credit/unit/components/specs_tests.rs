//! Unit tests for behavioral model specifications.
//!
//! Tests cover:
//! - Prepayment model spec calculations
//! - Default model spec calculations
//! - Recovery model spec calculations
//! - JSON serialization/deserialization
//!
//! Note: Behavioral model specs are now unified in the cashflow builder
//! and re-exported from structured_credit. Core functionality is tested
//! in the builder module tests.

use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};

// Monthly decimal rates were computed offline as the complements of
// monthly survival, retaining the original absolute rate tolerances.

#[test]
fn test_prepayment_spec_psa() {
    let spec = PrepaymentModelSpec::psa(1.5).expect("valid model");

    // Month 30: 150% PSA = 9% CPR
    let smm = spec.smm(30).expect("valid CPR");
    let expected_smm = 0.007_828_420_342_483;
    assert!((smm - expected_smm).abs() < 0.001);
}

#[test]
fn test_prepayment_spec_constant_cpr() {
    let spec = PrepaymentModelSpec::constant_cpr(0.12).expect("valid model");

    let smm = spec.smm(12).expect("valid CPR");
    let expected_smm = 0.010_596_241_035_319;
    assert!((smm - expected_smm).abs() < 0.0001);
}

// Default Model Spec Tests

#[test]
fn test_default_spec_sda() {
    let spec = DefaultModelSpec::sda_age(2.0).expect("valid model"); // 200% SDA

    // Should have ramp up and decline pattern
    let month_10 = spec.mdr(10, None).expect("valid CDR");
    let month_30 = spec.mdr(30, None).expect("valid CDR"); // Peak
    let month_70 = spec.mdr(70, None).expect("valid CDR"); // Terminal

    assert!(month_30 > month_10);
    assert!(month_30 > month_70);
}

#[test]
fn test_default_spec_constant_cdr() {
    let spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");

    let mdr = spec.mdr(12, None).expect("valid CDR");
    let expected_mdr = 0.001_682_142_552_740;
    assert!((mdr - expected_mdr).abs() < 0.0001);
}

// Recovery Model Spec Tests

#[test]
fn test_recovery_spec() {
    let spec = RecoveryModelSpec::constant(0.40, 12).expect("valid model");

    assert_eq!(spec.get_rate(1).unwrap(), 0.40);
    assert_eq!(spec.get_lag_months(), 12);
}
