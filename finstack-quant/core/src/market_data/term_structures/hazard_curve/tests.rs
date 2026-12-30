use super::*;
use crate::dates::{Date, DayCount};
use crate::market_data::bumps::{BumpSpec, Bumpable};
use crate::market_data::term_structures::{HazardCalibrationInput, HazardCalibrationRecipe};
use time::{Duration, Month};

fn test_hazard_recipe(base: Date) -> HazardCalibrationRecipe {
    let input = HazardCalibrationInput {
        quote: serde_json::json!({
            "type": "cds_par_spread",
            "id": "CDS-1Y", "entity":"ACME", "convention":{"currency":"USD","doc_clause":"isda_na"}, "recovery_rate":0.4, "spread_bp":120.0, "pillar":{"date":base + Duration::days(365)}
        }),
        pillar_date: base + Duration::days(365),
        pillar_time: 1.0,
    };
    HazardCalibrationRecipe::new(
        crate::market_data::term_structures::HazardCalibrationOrigin::Benchmark,
        serde_json::json!({"curve_id": "RECIPE"}),
        vec![input.clone()],
        vec![input],
        serde_json::json!({"fail_on_bad_fit": true}),
    )
    .expect("valid hazard calibration recipe")
}

#[test]
fn hazard_history_survives_shocks_recovery_and_conditioning() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let source = HazardCurve::builder("RECIPE")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.01), (5.0, 0.02), (10.0, 0.03)])
        .hazard_calibration(test_hazard_recipe(base))
        .build()
        .expect("recipe-backed curve");

    let unchanged_rec = source
        .with_recovery_rate(0.4)
        .expect("exact recovery preserves calibration");
    assert_eq!(
        unchanged_rec.hazard_calibration(),
        source.hazard_calibration()
    );

    let recovery = source.with_recovery_rate(0.35).expect("recovery override");
    assert_eq!(recovery.hazard_calibration(), source.hazard_calibration());

    let zero_parallel = source
        .with_parallel_hazard_rate_bump_bp(0.0)
        .expect("zero bump");
    assert_eq!(
        zero_parallel.hazard_calibration(),
        source.hazard_calibration()
    );

    let parallel = source
        .with_parallel_hazard_rate_bump_bp(1.0)
        .expect("parallel bump");
    assert_eq!(parallel.hazard_calibration(), source.hazard_calibration());

    let zero_tenor = source
        .with_tenor_hazard_rate_bumps_bp(&[(5.0, 0.0)])
        .expect("zero exact tenor bump");
    assert_eq!(zero_tenor.hazard_calibration(), source.hazard_calibration());

    let rolled = source
        .condition(base + Duration::days(30))
        .expect("curve condition");
    assert_eq!(rolled.hazard_calibration(), source.hazard_calibration());

    let rebuilt = source
        .to_builder_with_id("REBUILT")
        .build()
        .expect("generic rebuild");
    assert_eq!(rebuilt.hazard_calibration(), source.hazard_calibration());

    let mut in_place = source.clone();
    in_place
        .bump_in_place(&BumpSpec::parallel_bp(1.0))
        .expect("in-place bump");
    assert_eq!(in_place.hazard_calibration(), source.hazard_calibration());
}

#[test]
fn dates_before_base_date_and_invalid_numeric_queries_are_rejected() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let curve = HazardCurve::builder("HZ")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.02), (5.0, 0.03)])
        .recovery_rate(0.4)
        .build()
        .expect("valid hazard curve");

    let pre = base - Duration::days(1);
    assert!(curve.sp_on_date(pre).is_err());
    assert!(curve.hazard_rate_on_date(pre).is_err());
    assert!(curve.conditional_default_prob_on_dates(pre, base).is_err());
    assert!(curve.integrated_hazard_between_dates(pre, base).is_err());
    assert!(curve.survival_at_dates(&[pre, base]).is_err());

    assert!(curve.sp(-0.1).is_err());
    assert!(curve.sp(f64::NAN).is_err());
    assert!(curve.sp(f64::INFINITY).is_err());
    assert!(curve.hazard_rate(-1.0).is_err());
    assert!(curve.hazard_rate(f64::NAN).is_err());
    assert!(curve.hazard_rate(f64::INFINITY).is_err());
    assert!(curve.default_prob(-0.1, 1.0).is_err());
    assert!(curve.default_prob(2.0, 1.0).is_err());
}

#[test]
fn construction_rejects_zero_time_unsorted_and_missing_clock_without_cap() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    // t = 0 rejected
    assert!(
        HazardCurve::builder("ZERO-KNOT")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(0.0, 0.01), (5.0, 0.02)])
            .build()
            .is_err()
    );
    // Unsorted rejected (no silent sort)
    assert!(
        HazardCurve::builder("UNSORTED")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(5.0, 0.02), (1.0, 0.01)])
            .build()
            .is_err()
    );
    // Missing day_count rejected
    assert!(
        HazardCurve::builder("NO-DC")
            .base_date(base)
            .recovery_rate(0.4)
            .knots([(1.0, 0.01)])
            .build()
            .is_err()
    );
    // Calendarless Bus252 rejected
    assert!(
        HazardCurve::builder("NO-CAL")
            .base_date(base)
            .day_count(DayCount::Bus252)
            .recovery_rate(0.4)
            .knots([(1.0, 0.01)])
            .build()
            .is_err()
    );

    // High intensity without artificial cap succeeds and round-trips via JSON
    let high = HazardCurve::builder("HIGH")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(1.0)
        .knots([(1.0, 40.0), (5.0, 50.0)])
        .build()
        .expect("unbounded finite intensity and R=1.0 accepted");
    let json = serde_json::to_string(&high).expect("serialize");
    assert!(!json.contains("max_hazard_rate"));
    let restored: HazardCurve = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored.recovery_rate(), 1.0);
    assert_eq!(restored.hazard_rate(1.0).expect("rate"), 40.0);
}

#[test]
fn left_continuous_intervals_and_origin_right_limit() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let curve = HazardCurve::builder("BOUNDARY")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (2.0, 0.02), (3.0, 0.03)])
        .recovery_rate(0.40)
        .build()
        .expect("valid hazard curve");

    assert_eq!(curve.hazard_rate(0.0).expect("t=0"), 0.01);
    assert_eq!(curve.hazard_rate(0.5).expect("0.5"), 0.01);
    assert_eq!(curve.hazard_rate(1.0).expect("1.0"), 0.01);
    assert_eq!(curve.hazard_rate(1.0 + 1e-12).expect("1+eps"), 0.02);
    assert_eq!(curve.hazard_rate(2.0).expect("2.0"), 0.02);
    assert_eq!(curve.hazard_rate(3.0).expect("3.0"), 0.03);
    assert_eq!(curve.hazard_rate(10.0).expect("tail"), 0.03);
}

#[test]
fn conditioning_preserves_conditional_survival_and_handles_exact_and_tail_horizons() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let curve = HazardCurve::builder("ROLL")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.01), (5.0, 0.02), (10.0, 0.03)])
        .recovery_rate(0.40)
        .build()
        .expect("valid hazard curve");

    let rolled_1y = curve
        .condition(base + Duration::days(365))
        .expect("exact-pillar conditioning succeeds");
    // Exact pillar conditioning at t_1 = 1.0 transitions immediately to lambda_2 = 0.02.
    assert_eq!(rolled_1y.hazard_rate(0.0).expect("t=0"), 0.02);
    // Conditional survival from the first pillar, four years at 2%
    // then a 3% tail on an ACT/365F clock. Decimal worksheet references.
    for (days, expected) in [
        (180_i64, 0.9901854663037541),
        (365_i64, 0.9801986733067553),
        (1460_i64, 0.9231163463866358),
        (3285_i64, 0.794533602503334),
        (4000_i64, 0.7491866532141856),
    ] {
        let target = rolled_1y.base_date() + Duration::days(days);
        assert!(
            (rolled_1y.sp_on_date(target).expect("rolled") - expected).abs() < 1e-12,
            "days={days}"
        );
    }

    // Multi-knot conditioning past t_last retains constant tail
    let beyond = base + Duration::days(4380);
    let rolled_tail = curve
        .condition(beyond)
        .expect("conditioning past final knot succeeds");
    let target = beyond + Duration::days(730);
    assert!((rolled_tail.sp_on_date(target).expect("tail sp") - 0.9417645335842487).abs() < 1e-12);
    // Re-conditioning retains the original source timeline without offset drift
    let back_within = rolled_tail
        .condition(base + Duration::days(730))
        .expect("backward condition in original domain");
    assert_eq!(back_within.hazard_rate(0.0).expect("rate"), 0.02);
}

#[test]
fn bumps_apply_direct_intensity_atomically_and_require_exact_knots() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let curve = HazardCurve::builder("DIRECT")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(1.0, 0.010), (3.0, 0.015), (5.0, 0.020), (10.0, 0.025)])
        .build()
        .expect("valid hazard curve");

    // Direct parallel apply_bump shifts intensity directly without 1 / (1 - R)
    let parallel = curve
        .apply_bump(BumpSpec::parallel_bp(10.0))
        .expect("parallel direct shift");
    let rates: Vec<_> = parallel.iter_knots().map(|(_, rate)| rate).collect();
    assert_eq!(rates.len(), 4);
    for (actual, expected) in rates.into_iter().zip([0.011, 0.016, 0.021, 0.026]) {
        assert!((actual - expected).abs() < 1e-15);
    }

    // Exact tenor targeting succeeds for valid unique knots and rejects off-grid/duplicates
    let tenor_bumped = curve
        .with_tenor_hazard_rate_bumps_bp(&[(3.0, 2.0), (5.0, 8.0)])
        .expect("exact unique knots");
    let rates: Vec<f64> = tenor_bumped.iter_knots().map(|(_, r)| r).collect();
    assert!((rates[0] - 0.010).abs() < 1e-15);
    assert!((rates[1] - 0.0152).abs() < 1e-15);
    assert!((rates[2] - 0.0208).abs() < 1e-15);
    assert!((rates[3] - 0.025).abs() < 1e-15);

    assert!(
        curve
            .with_tenor_hazard_rate_bumps_bp(&[(4.0, 5.0)])
            .is_err(),
        "off-grid tenor must error"
    );
    assert!(
        curve
            .with_tenor_hazard_rate_bumps_bp(&[(3.0, 2.0), (3.0, 3.0)])
            .is_err(),
        "duplicate tenor must error"
    );
    assert!(
        curve
            .with_tenor_hazard_rate_bumps_bp(&[(0.0, 1.0)])
            .is_err()
    );
    assert!(
        curve
            .with_tenor_hazard_rate_bumps_bp(&[(12.0, 1.0)])
            .is_err()
    );

    // Atomic failed bump
    let mut attempted = curve.clone();
    let err = attempted
        .bump_in_place(&BumpSpec::parallel_bp(-150.0))
        .expect_err("negative shifted hazard rate must fail");
    assert!(err.to_string().contains("negative hazard rate after bump"));
    assert_eq!(
        attempted.iter_knots().collect::<Vec<_>>(),
        curve.iter_knots().collect::<Vec<_>>()
    );
}

#[test]
fn triangular_key_rate_bumps_partition_the_parallel_hazard_shift() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let curve = HazardCurve::builder("KR")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.010), (2.0, 0.012), (5.0, 0.015), (10.0, 0.020)])
        .recovery_rate(0.40)
        .build()
        .expect("valid hazard curve");
    let buckets = [
        BumpSpec::triangular_key_rate_bucket_bp(None, 1., Some(3.), 10.),
        BumpSpec::triangular_key_rate_bucket_bp(Some(1.), 3., Some(5.), 10.),
        BumpSpec::triangular_key_rate_bucket_bp(Some(3.), 5., Some(10.), 10.),
        BumpSpec::triangular_key_rate_bucket_bp(Some(5.), 10., None, 10.),
    ];
    let scenarios = [
        buckets[0],
        buckets[1],
        buckets[2],
        buckets[3],
        BumpSpec::parallel_bp(10.),
    ]
    .map(|spec| curve.apply_bump(spec).expect("hazard shock"));
    // Offline piecewise integration of constant hazard plus 10 bp
    // triangular shifts. Each row gives time, intensities and integrals.
    // Columns are the 1y, 3y, 5y, 10y buckets and the parallel shock.
    // Tolerances cover binary rounding over the integration intervals.
    for (t, rates, integrals) in [
        (0.0, [0.011, 0.01, 0.01, 0.01, 0.011], [0.0; 5]),
        (
            0.5,
            [0.011, 0.01, 0.01, 0.01, 0.011],
            [0.0055, 0.005, 0.005, 0.005, 0.0055],
        ),
        (
            1.0,
            [0.011, 0.01, 0.01, 0.01, 0.011],
            [0.011, 0.01, 0.01, 0.01, 0.011],
        ),
        (
            2.0,
            [0.0125, 0.0125, 0.012, 0.012, 0.013],
            [0.02375, 0.02225, 0.022, 0.022, 0.024],
        ),
        (
            3.0,
            [0.015, 0.016, 0.015, 0.015, 0.016],
            [0.039, 0.038, 0.037, 0.037, 0.04],
        ),
        (
            4.0,
            [0.015, 0.0155, 0.0155, 0.015, 0.016],
            [0.054, 0.05375, 0.05225, 0.052, 0.056],
        ),
        (
            5.0,
            [0.015, 0.015, 0.016, 0.015, 0.016],
            [0.069, 0.069, 0.068, 0.067, 0.072],
        ),
        (
            7.5,
            [0.02, 0.02, 0.0205, 0.0205, 0.021],
            [0.119, 0.119, 0.119875, 0.117625, 0.1245],
        ),
        (
            10.0,
            [0.02, 0.02, 0.02, 0.021, 0.021],
            [0.169, 0.169, 0.1705, 0.1695, 0.177],
        ),
        (
            12.0,
            [0.02, 0.02, 0.02, 0.021, 0.021],
            [0.209, 0.209, 0.2105, 0.2115, 0.219],
        ),
    ] {
        for ((scenario, rate), integral) in scenarios.iter().zip(rates).zip(integrals) {
            assert!(
                (scenario.hazard_rate(t).unwrap() - rate).abs() < 1e-15,
                "rate at {t}"
            );
            assert!(
                (scenario.integrated_hazard(0., t).unwrap() - integral).abs() < 1e-14,
                "integral at {t}"
            );
        }
    }
    let flat = HazardCurve::flat("FLAT-KR", base, 0.02, 0.4, DayCount::Act365F).unwrap();
    let flat_parallel = flat.apply_bump(BumpSpec::parallel_bp(10.)).unwrap();
    assert!((flat_parallel.integrated_hazard(0., 10.).unwrap() - 0.21).abs() < 1e-14);
    // The four triangle areas are 2, 2, 3.5 and 2.5 years.
    for (spec, (integral, survival)) in buckets.into_iter().zip([
        (0.202, 0.8170949279422367),
        (0.202, 0.8170949279422367),
        (0.2035, 0.8158702043226737),
        (0.2025, 0.8166864825981108),
    ]) {
        let bumped = flat.apply_bump(spec).unwrap();
        assert!((bumped.integrated_hazard(0., 10.).unwrap() - integral).abs() < 1e-14);
        let json = serde_json::to_string(&bumped).unwrap();
        let restored: HazardCurve = serde_json::from_str(&json).unwrap();
        for c in [&bumped, &restored] {
            assert!((c.sp(10.).unwrap() - survival).abs() < 1e-15);
        }
    }
}

#[test]
fn conditioned_hazard_bumps_use_live_coordinates_and_leave_expired_knots_untouched() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let curve = HazardCurve::builder("COND-KR")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([
            (1.0, 0.010),
            (3.0, 0.015),
            (5.0, 0.020),
            (7.0, 0.025),
            (10.0, 0.030),
        ])
        .build()
        .unwrap();
    let cond = curve.condition(base + Duration::days(730)).unwrap();
    let bumped = cond
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(3.0),
            5.0,
            Some(7.0),
            10.0,
        ))
        .unwrap();

    // Live 5Y (source 7Y) shifts +10bp, live 3Y (source 5Y) unchanged, expired 1Y untouched.
    assert!((bumped.hazard_rate(5.0).unwrap() - 0.0260).abs() < 1e-15);
    assert!((bumped.hazard_rate(3.0).unwrap() - 0.0200).abs() < 1e-15);
    assert!((bumped.source_hazard_rate(1.0).unwrap() - 0.010).abs() < 1e-15);
    let target_5y = cond.base_date() + Duration::days(1825);
    assert!((bumped.hazard_rate_on_date(target_5y).unwrap() - 0.0260).abs() < 1e-15);

    // Downward parallel shock succeeds even when an expired knot is smaller than the shock.
    let low_front = HazardCurve::builder("LOW-FRONT")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(1.0, 0.0005), (5.0, 0.020)])
        .build()
        .unwrap();
    let cond_1y = low_front.condition(base + Duration::days(365)).unwrap();
    let down = cond_1y
        .apply_bump(BumpSpec::parallel_bp(-10.0))
        .expect("expired 5bp knot must not block -10bp live parallel bump");
    assert!((down.hazard_rate(2.0).unwrap() - 0.0190).abs() < 1e-15);
    assert!((down.source_hazard_rate(0.5).unwrap() - 0.0005).abs() < 1e-15);

    // Negative live intensity under a triangular key-rate bump is rejected atomically.
    assert!(
        cond.apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(3.0),
            5.0,
            Some(7.0),
            -300.0
        ))
        .is_err()
    );
}

mod seniority_tests {
    use super::Seniority;

    #[test]
    fn test_seniority_fromstr_display_roundtrip() {
        for (input, expected) in [
            ("senior_secured", Seniority::SeniorSecured),
            ("senior", Seniority::Senior),
            ("subordinated", Seniority::Subordinated),
            ("junior", Seniority::Junior),
        ] {
            assert!(matches!(input.parse::<Seniority>(), Ok(value) if value == expected));
        }
    }

    #[test]
    fn test_seniority_fromstr_rejects_unknown() {
        for rejected in ["sub", "Senior", "senior-secured", " senior"] {
            assert!(rejected.parse::<Seniority>().is_err());
        }
    }
}

#[test]
fn sub_nanosecond_segment_and_subnormal_unconditional_pd_are_preserved() {
    let base = Date::from_calendar_date(1900, Month::January, 1).expect("date");
    let short_front = HazardCurve::builder("SHORT-FRONT")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(1e-10, 0.02), (1.0, 0.01)])
        .recovery_rate(0.4)
        .build()
        .expect("short front knot curve");
    let j = short_front.integrated_hazard(0.0, 5e-11).expect("J");
    assert!((j - 1e-12).abs() < 1e-26);

    let tiny = HazardCurve::builder("TINY")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(100.0, 7.0), (200.0, 1e-18)])
        .recovery_rate(0.4)
        .build()
        .expect("curve");
    let start = base + Duration::days(45625);
    let end = start + Duration::days(365);
    let cond = tiny
        .conditional_default_prob_on_dates(start, end)
        .expect("tiny PD");
    assert!(cond > 0.0 && (cond / 1e-18 - 1.0).abs() < 1e-14);

    let uncond = tiny.default_prob(125.0, 126.0).expect("subnormal PD");
    assert!(uncond > 0.0);

    let overflow_curve =
        HazardCurve::flat("BIG", base, 1e308, 0.4, DayCount::Act365F).expect("flat");
    assert_eq!(overflow_curve.sp(10.0).expect("saturates"), 0.0);
    assert!(overflow_curve.integrated_hazard(0.0, 10.0).is_err());
}

#[test]
fn from_survival_probs_validates_strict_order_and_reproduces_pillars() {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    assert!(
        HazardCurve::from_survival_probs(
            "BAD",
            base,
            &[(2.0, 0.96), (1.0, 0.98)],
            0.4,
            DayCount::Act365F,
        )
        .is_err()
    );
    assert!(
        HazardCurve::from_survival_probs("ZERO-SP", base, &[(1.0, 0.0)], 0.4, DayCount::Act365F,)
            .is_err()
    );
    let hc = HazardCurve::from_survival_probs(
        "OK",
        base,
        &[
            (0.0, 1.0),
            (1.0, 0.9801986733067553),
            (3.0, 0.8869204367171575),
        ],
        0.4,
        DayCount::Act365F,
    )
    .expect("valid survival curve");
    assert_eq!(hc.len(), 2);
    assert!((hc.hazard_rate(1.0).expect("r1") - 0.02).abs() < 1e-14);
    assert!((hc.hazard_rate(3.0).expect("r2") - 0.05).abs() < 1e-14);
}

#[test]
fn default_probabilities_agree_in_years_and_dates() {
    // A flat 2% intensity: one year conditional on survival is 1 - exp(-0.02),
    // and the second year seen from today is exp(-0.02) * (1 - exp(-0.02)).
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let curve = HazardCurve::flat("FLAT", base, 0.02, 0.4, DayCount::Act365F).expect("flat");
    let one_year = base + Duration::days(365);
    let two_years = one_year + Duration::days(365);

    let conditional = curve.conditional_default_prob(1.0, 2.0).expect("years");
    let conditional_dates = curve
        .conditional_default_prob_on_dates(one_year, two_years)
        .expect("dates");
    let unconditional_dates = curve
        .default_prob_on_dates(one_year, two_years)
        .expect("dates");

    assert!((conditional - 0.019_801_326_693_244_7).abs() < 1e-15);
    assert!((conditional_dates - 0.019_801_326_693_244_7).abs() < 1e-15);
    assert!((unconditional_dates - 0.019_409_234_154_432_14).abs() < 1e-15);
    assert!(
        (curve.default_prob(1.0, 2.0).expect("years") - 0.019_409_234_154_432_14).abs() < 1e-15
    );
    assert!(curve.conditional_default_prob(2.0, 1.0).is_err());
    assert!(curve.default_prob_on_dates(two_years, one_year).is_err());
}

#[test]
fn rate_change_table_reports_hazard_moves_in_bp() {
    use crate::table::TableColumnData;
    let base = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let before = HazardCurve::flat("ACME", base, 0.02, 0.4, DayCount::Act365F).expect("flat");
    let after = HazardCurve::flat("ACME", base, 0.021, 0.4, DayCount::Act365F).expect("flat");
    // A flat 2% intensity moved to 2.1% is +10 bp at every time.
    let table = before
        .rate_change_table(&after, &[0.0, 1.0, 5.0])
        .expect("change table");
    let Some(TableColumnData::Float64(values)) = table
        .get_columns()
        .iter()
        .find(|c| c.name == "hazard_rate_change_bp")
        .map(|c| &c.data)
    else {
        panic!("missing column");
    };
    for value in values {
        assert!((value - 10.0).abs() < 1e-9, "{value}");
    }
    for invalid in [&[1.0, 1.0][..], &[-1.0], &[f64::NAN]] {
        before
            .rate_change_table(&after, invalid)
            .expect_err("times must be non-negative and increasing");
    }
}
