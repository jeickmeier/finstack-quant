//! Tests for HazardCurve functionality.
//!
//! This module covers:
//! - Builder validation and construction
//! - Survival and default probability calculations
//! - Hazard rate shifts
//! - Metadata preservation
//! - Analytical verification

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::{HazardCurve, Seniority};
use time::{Date, Month};

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

// Convenience constructors

#[test]
fn flat_hazard_curve_has_constant_intensity() {
    let curve = HazardCurve::flat("FLAT", base_date(), 0.02, 0.4, DayCount::Act365F)
        .expect("valid flat curve");
    assert!((curve.sp(3.0).unwrap() - 0.9417645335842487).abs() < 1e-12);
    assert!((curve.hazard_rate(0.5).unwrap() - 0.02).abs() < 1e-12);
    assert!((curve.hazard_rate(7.0).unwrap() - 0.02).abs() < 1e-12);
    assert!((curve.recovery_rate() - 0.4).abs() < 1e-12);
    assert!(HazardCurve::flat("NAN", base_date(), f64::NAN, 0.4, DayCount::Act365F).is_err());
    assert!(HazardCurve::flat("NEG", base_date(), -0.01, 0.4, DayCount::Act365F).is_err());
    let err = HazardCurve::flat("RR", base_date(), 0.02, 1.5, DayCount::Act365F)
        .expect_err("recovery > 1");
    assert!(err.to_string().contains("recovery_rate"), "{err}");
}

#[test]
fn from_survival_probs_reproduces_pillars() {
    let pillars = [(0.0, 1.0), (1.0, 0.98), (3.0, 0.93), (5.0, 0.85)];
    let curve =
        HazardCurve::from_survival_probs("SP", base_date(), &pillars, 0.4, DayCount::Act365F)
            .expect("valid survival pillars");
    for &(t, sp) in &pillars {
        let actual = curve.sp(t).unwrap();
        assert!((actual - sp).abs() < 1e-12, "S({t}) = {actual}");
    }
    assert_eq!(curve.iter_knots().count(), 3);

    // Unsorted and increasing survival are rejected.
    assert!(
        HazardCurve::from_survival_probs(
            "UNSORTED",
            base_date(),
            &[(3.0, 0.93), (1.0, 0.98)],
            0.4,
            DayCount::Act365F,
        )
        .is_err()
    );
    assert!(
        HazardCurve::from_survival_probs(
            "UP",
            base_date(),
            &[(1.0, 0.9), (2.0, 0.95)],
            0.4,
            DayCount::Act365F,
        )
        .is_err()
    );
    assert!(
        HazardCurve::from_survival_probs(
            "ZERO",
            base_date(),
            &[(0.0, 0.9)],
            0.4,
            DayCount::Act365F
        )
        .is_err()
    );
    assert!(
        HazardCurve::from_survival_probs("EMPTY", base_date(), &[], 0.4, DayCount::Act365F)
            .is_err()
    );
}

#[test]
fn nan_knots_carry_context() {
    let err = HazardCurve::builder("NAN")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, f64::NAN)])
        .build()
        .expect_err("NaN hazard rate must be rejected");
    assert!(err.to_string().contains("finite"), "{err}");
}

// Builder Validation Tests

#[test]
fn builder_requires_explicit_recovery_rate() {
    let err = HazardCurve::builder("MISSING-RECOVERY")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01)])
        .build()
        .expect_err("missing recovery rate must fail");
    assert!(err.to_string().contains("explicit recovery_rate"));
}

#[test]
fn builder_rejects_empty_knots() {
    let err = HazardCurve::builder("BAD")
        .recovery_rate(0.40)
        .build()
        .expect_err("no points should fail");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "{err}"
    );
}

#[test]
fn builder_rejects_negative_hazard_rate() {
    let err = HazardCurve::builder("NEG")
        .knots([(1.0, -0.01), (2.0, 0.02)])
        .recovery_rate(0.40)
        .build()
        .expect_err("negative lambda should fail");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "{err}"
    );
}

// Survival and Default Probability Tests

#[test]
fn survival_and_default_probabilities() {
    let curve = HazardCurve::builder("HC")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (2.0, 0.015), (5.0, 0.02)])
        .recovery_rate(0.40)
        .build()
        .unwrap();

    assert!((curve.sp(0.0).unwrap() - 1.0).abs() < 1e-12);
    assert!(curve.sp(4.0).unwrap() < curve.sp(1.0).unwrap());
    assert!(curve.default_prob(1.0, 3.0).unwrap() > 0.0);
}

#[test]
fn hazard_shift_rejects_negative_rates() {
    let curve = HazardCurve::builder("HC")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .build()
        .unwrap();

    let err = curve.with_parallel_hazard_rate_bump_bp(-200.0).unwrap_err();
    assert!(err.to_string().contains("negative hazard rate after bump"));
}

// Metadata Preservation Tests

#[test]
fn to_builder_preserves_metadata() {
    let curve = HazardCurve::builder("HC")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .recovery_rate(0.35)
        .issuer("ACME Corp")
        .seniority(Seniority::Senior)
        .currency(Currency::USD)
        .knots([(1.0, 0.01), (3.0, 0.02)])
        .build()
        .unwrap();

    let rebuilt = curve
        .to_builder_with_id("HC-NEW")
        .build()
        .expect("builder should succeed");

    assert_eq!(rebuilt.recovery_rate(), curve.recovery_rate());
    assert_eq!(rebuilt.seniority(), Some(Seniority::Senior));
    assert_eq!(
        rebuilt.iter_knots().collect::<Vec<_>>(),
        curve.iter_knots().collect::<Vec<_>>()
    );
}

// Analytical Verification Tests

#[test]
fn sp_analytical_verification_constant_hazard() {
    // Constant hazard rate for simple verification
    let curve = HazardCurve::builder("SP-VERIFY")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.02), (5.0, 0.02), (10.0, 0.02)])
        .recovery_rate(0.40)
        .build()
        .unwrap();

    // S(t) = exp(-λ*t) for constant λ
    for (t, expected) in [
        (1.0, 0.9801986733067553),
        (2.5, 0.951229424500714),
        (5.0, 0.9048374180359596),
        (7.5, 0.8607079764250578),
        (10.0, 0.8187307530779818),
    ] {
        let actual = curve.sp(t).unwrap();
        assert!(
            (actual - expected).abs() < 1e-12,
            "SP at t={}: got {}, expected {}",
            t,
            actual,
            expected
        );
    }
}

#[test]
fn sp_piecewise_verification() {
    // Piecewise hazard curve: knots define λ at each point
    // Implementation uses the first lambda on [0, first_knot], then λ[i] on (knot[i-1], knot[i]].
    let curve = HazardCurve::builder("SP-PIECEWISE")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (2.0, 0.015), (5.0, 0.02)])
        .recovery_rate(0.40)
        .build()
        .unwrap();

    // S(1) = exp(-0.01*1) - first lambda applies through the first pillar
    let expected_1 = 0.9900498337491681;
    assert!(
        (curve.sp(1.0).unwrap() - expected_1).abs() < 1e-12,
        "SP at t=1: got {}, expected {}",
        curve.sp(1.0).unwrap(),
        expected_1
    );

    // S(3) = exp(-(0.01*1 + 0.015*1 + 0.02*1))
    let expected_3 = 0.9559974818331;
    assert!(
        (curve.sp(3.0).unwrap() - expected_3).abs() < 1e-12,
        "SP at t=3: got {}, expected {}",
        curve.sp(3.0).unwrap(),
        expected_3
    );

    // Default prob P(1,3) = S(1) - S(3)
    let expected_dp = 0.034052351916068146;
    assert!(
        (curve.default_prob(1.0, 3.0).unwrap() - expected_dp).abs() < 1e-12,
        "Default prob 1-3: got {}, expected {}",
        curve.default_prob(1.0, 3.0).unwrap(),
        expected_dp
    );
}

#[test]
fn zero_time_knot_is_rejected() {
    let err = HazardCurve::builder("SP-ZERO-KNOT")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .build()
        .expect_err("t = 0 knot must be rejected");
    assert!(!err.to_string().is_empty());
}

// Additional hazard curve behavior

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

#[test]
fn test_hazard_curve_sp() {
    let curve = HazardCurve::builder("CDS-TEST")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (2.0, 0.012), (5.0, 0.015)])
        .recovery_rate(0.4)
        .build()
        .unwrap();

    // Survival probability at t=0 should be 1.0
    let surv_0 = curve.sp(0.0).unwrap();
    assert!((surv_0 - 1.0).abs() < 1e-12);

    // Survival should decrease with time
    let surv_1 = curve.sp(1.0).unwrap();
    let surv_5 = curve.sp(5.0).unwrap();

    assert!((surv_1 - 0.9900498337491681).abs() < 1e-14);
    assert!((surv_5 - 0.9351952013367766).abs() < 1e-14);
    assert!(surv_5 < surv_1);
}

#[test]
fn test_hazard_curve_default_probability() {
    let curve = HazardCurve::builder("CDS-TEST")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.4)
        .build()
        .unwrap();

    // One-year default at 1% constant intensity. Roundoff in survival
    // must remain well below one part in a trillion in probability units.
    assert!((curve.default_prob(0., 1.).unwrap() - 0.009950166250831947).abs() < 1e-14);
}

#[test]
fn intensity_and_survival_pillars_match_independent_credit_controls() {
    // The core curve takes intensities, not par spreads. CDS quote
    // calibration is covered by calibration's hazard_curve_cds_repricing.
    // Interval ends 1, 3 and 5 give cumulative hazards 0.01, 0.04, 0.08.
    let curve = HazardCurve::builder("INTENSITIES")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1., 0.01), (3., 0.015), (5., 0.02)])
        .recovery_rate(0.4)
        .build()
        .unwrap();
    let inputs = [
        (1., 0.9900498337491681),
        (3., 0.9607894391523232),
        (5., 0.9231163463866358),
    ];
    let implied =
        HazardCurve::from_survival_probs("SURVIVAL", test_date(), &inputs, 0.4, DayCount::Act365F)
            .unwrap();
    for (t, intensity, survival) in [
        (1., 0.01, 0.9900498337491681),
        (3., 0.015, 0.9607894391523232),
        (5., 0.02, 0.9231163463866358),
    ] {
        assert!((curve.sp(t).unwrap() - survival).abs() < 1e-14);
        assert!((implied.hazard_rate(t).unwrap() - intensity).abs() < 1e-14);
    }
}

#[test]
fn test_hazard_curve_recovery_rate_zero() {
    // Zero recovery (harshest case)
    let curve = HazardCurve::builder("ZERO-REC")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.02), (5.0, 0.03)])
        .recovery_rate(0.0)
        .build()
        .unwrap();

    assert_eq!(curve.recovery_rate(), 0.0);
    assert!((curve.sp(1.).unwrap() - 0.9801986733067553).abs() < 1e-14);
}

#[test]
fn test_hazard_curve_recovery_rate_full() {
    // Full recovery (no loss given default)
    let curve = HazardCurve::builder("FULL-REC")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.02), (5.0, 0.03)])
        .recovery_rate(1.0)
        .build()
        .unwrap();

    // Recovery changes the loss severity, not the survival probability.
    assert_eq!(curve.recovery_rate(), 1.0);
    assert!((curve.sp(1.).unwrap() - 0.9801986733067553).abs() < 1e-14);
}

#[test]
fn test_hazard_curve_edge_case_zero_intensity() {
    // Zero hazard rates (no default risk)
    let curve = HazardCurve::builder("RISK-FREE")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.0), (10.0, 0.0)])
        .recovery_rate(0.4)
        .build()
        .unwrap();

    // Survival should remain 1.0
    let surv = curve.sp(5.0).unwrap();
    assert!((surv - 1.0).abs() < 1e-10);
}

#[test]
fn test_hazard_curve_very_long_tenor() {
    // Very long dated CDS
    let curve = HazardCurve::builder("LONG")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (30.0, 0.02)])
        .recovery_rate(0.4)
        .build()
        .unwrap();

    let surv_30y = curve.sp(30.0).unwrap();
    assert!((surv_30y - 0.554327284734507).abs() < 1e-14);
}

#[test]
fn test_hazard_curve_interpolation() {
    let curve = HazardCurve::builder("INTERP")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.4)
        .build()
        .unwrap();

    // Piecewise constant intensities, with 1% through year one and 2% thereafter.
    assert_eq!(curve.hazard_rate(3.).unwrap(), 0.02);
    let surv_3 = curve.sp(3.0).unwrap();
    let surv_1 = curve.sp(1.0).unwrap();
    let surv_5 = curve.sp(5.0).unwrap();

    assert!((surv_3 - 0.951229424500714).abs() < 1e-14);
    // Should be between the pillars
    assert!(surv_3 < surv_1 && surv_3 > surv_5);
}

#[test]
fn test_hazard_curve_serde_round_trip() {
    let original = HazardCurve::builder("SERDE-TEST")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (2.0, 0.015), (5.0, 0.02)])
        .recovery_rate(0.4)
        .build()
        .unwrap();

    let json = serde_json::to_string(&original).unwrap();
    let deserialized: HazardCurve = serde_json::from_str(&json).unwrap();

    assert_eq!(original.id(), deserialized.id());

    // Verify survival probabilities match
    for t in [0.0, 1.0, 3.0, 5.0] {
        let orig_surv = original.sp(t).unwrap();
        let deser_surv = deserialized.sp(t).unwrap();
        assert!((orig_surv - deser_surv).abs() < 1e-12);
    }
}
