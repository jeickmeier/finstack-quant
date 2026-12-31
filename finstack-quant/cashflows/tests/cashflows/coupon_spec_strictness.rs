//! Regression tests for strict coupon-spec deserialization.
//!
//! These specs previously combined `deny_unknown_fields` with `flatten`, making
//! unknown-field rejection a silent no-op.

use finstack_quant_cashflows::builder::{FixedCouponSpec, FloatingCouponSpec, StepUpCouponSpec};

#[test]
fn fixed_coupon_spec_accepts_known_fields() {
    let json = r#"{
        "rate": "0.05",
        "coupon_type": "cash",
        "schedule": {
          "frequency": {"count": 6, "unit": "months"},
          "day_count": "30_360",
          "business_day_convention": "following",
          "calendar_id": "weekends_only",
          "stub": "none",
          "grid": "natural",
          "payment_lag_days": 0,
          "adjust_accrual_dates": false
        }
    }"#;
    let spec: FixedCouponSpec = serde_json::from_str(json).expect("known fields must deserialize");
    assert_eq!(
        spec.schedule.get_calendar_id().map(|id| id.as_str()),
        Some("weekends_only")
    );
}

#[test]
fn fixed_coupon_spec_rejects_unknown_field() {
    let json = r#"{
        "rate": "0.05",
        "coupon_type": "cash",
        "schedule": {
            "frequency": {"count": 6, "unit": "months"},
            "day_count": "30_360",
            "business_day_convention": "modified_following",
            "calendar_id": "weekends_only",
            "adjust_accrual_dates": false,
            "grid": "natural", "stub": "none"
        },
        "totally_bogus_field": 42
    }"#;
    let error =
        serde_json::from_str::<FixedCouponSpec>(json).expect_err("unknown fields must be rejected");
    assert!(
        error.to_string().contains("totally_bogus_field"),
        "error must name the offending key: {error}"
    );
}

#[test]
fn floating_coupon_spec_rejects_misspelled_schedule_field() {
    let json = r#"{
        "rate_spec": {
            "index_id": "TERM", "forward_curve_id": "TERM",
            "spread_bp": "10",
            "gearing": "1", "gearing_includes_spread": true, "compounding": "simple",
            "reset_lag_days": 0
        },
        "coupon_type": "cash",
        "schedule": {
            "frequency": {"count": 3, "unit": "months"},
            "day_count": "act_360",
            "business_day_convention": "following",
            "adjust_accrual_dates": false, "grid": "natural", "stub": "none",
            "calendar_id": "weekends_only",
            "calender_id": "weekends_only"
        }
    }"#;
    let result = serde_json::from_str::<FloatingCouponSpec>(json);
    assert!(
        result.is_err(),
        "a misspelled schedule field must be rejected"
    );
}

#[test]
fn floating_coupon_spec_rejects_obsolete_fallback_field() {
    let json = r#"{
        "rate_spec": {
            "index_id": "TERM", "forward_curve_id": "TERM",
            "spread_bp": "10",
            "gearing": "1", "gearing_includes_spread": true, "compounding": "simple",
            "reset_lag_days": 0,
            "fallback": "spread_only"
        },
        "coupon_type": "cash",
        "schedule": {
          "frequency": {"count": 3, "unit": "months"},
          "day_count": "act_360",
          "business_day_convention": "following",
          "calendar_id": "weekends_only",
          "stub": "none",
          "grid": "natural",
          "adjust_accrual_dates": false
        }
    }"#;
    let error = serde_json::from_str::<FloatingCouponSpec>(json)
        .expect_err("the obsolete fallback field must be rejected");
    assert!(error.to_string().contains("fallback"));
}

#[test]
fn step_up_coupon_spec_rejects_unknown_field() {
    let json = r#"{
        "initial_rate": "0.03",
        "step_schedule": [],
        "coupon_type": "cash",
        "schedule": {
            "frequency": {"count": 6, "unit": "months"},
            "day_count": "30_360",
            "business_day_convention": "modified_following",
            "calendar_id": "weekends_only",
            "adjust_accrual_dates": false,
            "grid": "natural", "stub": "none"
        },
        "nope": true
    }"#;
    let error = serde_json::from_str::<StepUpCouponSpec>(json)
        .expect_err("unknown fields must be rejected");
    assert!(
        error.to_string().contains("nope"),
        "error must name the offending key: {error}"
    );
}

// Credit-model specs (prepayment / default / recovery) must be closed inbound
// types: a typo'd key silently deserializing to defaults changes cashflows.

#[test]
fn prepayment_model_spec_rejects_unknown_field() {
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;

    let error = serde_json::from_str::<PrepaymentModelSpec>(
        r#"{"curve": "psa", "speed_multiplier": 1.0, "speed_multipler": 2.0}"#,
    )
    .expect_err("unknown fields must be rejected");
    assert!(
        error.to_string().contains("speed_multipler"),
        "error must name the offending key: {error}"
    );
}

#[test]
fn default_model_spec_rejects_unknown_field() {
    use finstack_quant_cashflows::builder::DefaultModelSpec;

    let error = serde_json::from_str::<DefaultModelSpec>(
        r#"{"curve": "constant", "cdr": 0.02, "sda_multiplier": 1.5}"#,
    )
    .expect_err("unknown fields must be rejected");
    assert!(
        error.to_string().contains("sda_multiplier"),
        "error must name the offending key: {error}"
    );
}

#[test]
fn recovery_model_spec_rejects_unknown_field() {
    use finstack_quant_cashflows::builder::RecoveryModelSpec;

    let error = serde_json::from_str::<RecoveryModelSpec>(
        r#"{"curve": "constant", "rate": 0.40, "lag_months": 12, "recovery_lag_months": 12}"#,
    )
    .expect_err("unknown fields must be rejected");
    assert!(
        error.to_string().contains("recovery_lag_months"),
        "error must name the offending key: {error}"
    );
}
