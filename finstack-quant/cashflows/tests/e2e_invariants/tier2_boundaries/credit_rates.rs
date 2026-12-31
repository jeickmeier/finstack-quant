//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 9:
//! Credit-Rate Specs (`PrepaymentModelSpec`, `DefaultModelSpec`, `RecoveryModelSpec`, `credit_rates`).

use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec, abs_to_smm, annual_to_monthly,
    monthly_to_annual,
};
use proptest::prelude::*;

use super::super::support::assert_validation_err_contains;

#[test]
fn tier2_credit_rates_signed_zero_endpoints_and_invalid_inputs() {
    // Signed zero canonicalization: -0.0 -> +0.0 (exact bits!), 0.0 -> +0.0, 1.0 -> 1.0.
    assert_eq!(
        annual_to_monthly(-0.0).expect("-0").to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        annual_to_monthly(0.0).expect("0").to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        annual_to_monthly(1.0).expect("1").to_bits(),
        1.0_f64.to_bits()
    );
    assert_eq!(
        monthly_to_annual(-0.0).expect("-0").to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        monthly_to_annual(0.0).expect("0").to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        monthly_to_annual(1.0).expect("1").to_bits(),
        1.0_f64.to_bits()
    );

    for bad in [
        -1e-15,
        -0.5,
        1.0 + 1e-15,
        2.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert_validation_err_contains(annual_to_monthly(bad), "annual");
        assert_validation_err_contains(monthly_to_annual(bad), "monthly");
        assert_validation_err_contains(abs_to_smm(bad, 1), "abs");
    }

    assert_validation_err_contains(abs_to_smm(0.01, 0), "month must be >= 1");
    assert_validation_err_contains(
        PrepaymentModelSpec::psa(1.0).expect("valid speed").smm(0),
        "month must be >= 1",
    );
    assert_validation_err_contains(PrepaymentModelSpec::psa(-0.1), "psa");
    assert_validation_err_contains(PrepaymentModelSpec::psa(f64::NAN), "psa");
    assert_validation_err_contains(PrepaymentModelSpec::psa(f64::INFINITY), "psa");

    assert_eq!(abs_to_smm(0.0, 1).expect("0 m1"), 0.0);
    assert_eq!(abs_to_smm(0.0, u32::MAX).expect("0 u32::MAX"), 0.0);
    assert_eq!(abs_to_smm(1.0, 1).expect("1 m1"), 1.0);
}

#[test]
fn tier2_default_timing_bigrational_extreme_scales_and_underflow() {
    // 1. f64::MAX weights overflow naive f64 sum -> BigRational yields exact 0.5 / 0.5!
    let huge = DefaultModelSpec::timing(0.20, vec![f64::MAX, f64::MAX]).expect("valid model");
    huge.validate().expect("huge weights validate");
    assert_eq!(
        huge.get_target(12).expect("m12").expect("some").to_bits(),
        0.1_f64.to_bits()
    );
    assert_eq!(
        huge.get_target(24).expect("m24").expect("some").to_bits(),
        0.2_f64.to_bits()
    );

    // 2. Tiny 1e-300 weights preserve exact 0.25 / 0.75 ratio without underflow!
    let tiny = DefaultModelSpec::timing(0.40, vec![1e-300, 3e-300]).expect("valid model");
    tiny.validate().expect("tiny weights validate");
    assert_eq!(
        tiny.get_target(12).expect("m12").expect("some").to_bits(),
        0.1_f64.to_bits()
    );
    assert_eq!(
        tiny.get_target(24).expect("m24").expect("some").to_bits(),
        0.4_f64.to_bits()
    );

    // Offline rational weights using the exact binary64 inputs. One final
    // nearest-even conversion for each cumulative and monthly probability.
    let non_dyadic = DefaultModelSpec::timing(0.35, vec![0.1, 0.2, 0.3]).expect("valid model");
    non_dyadic.validate().expect("non-dyadic validate");
    // Each month uses an independently replenished reference fraction of one.
    let ledger = [
        (1, 0.004861111111111111, 0.004861111111111111),
        (2, 0.009722222222222222, 0.004861111111111111),
        (3, 0.014583333333333334, 0.004861111111111111),
        (4, 0.019444444444444445, 0.004861111111111111),
        (5, 0.024305555555555556, 0.004861111111111111),
        (6, 0.029166666666666667, 0.004861111111111111),
        (7, 0.034027777777777775, 0.004861111111111111),
        (8, 0.03888888888888889, 0.004861111111111111),
        (9, 0.04375, 0.004861111111111111),
        (10, 0.04861111111111111, 0.004861111111111111),
        (11, 0.05347222222222222, 0.004861111111111111),
        (12, 0.058333333333333334, 0.004861111111111111),
        (13, 0.06805555555555555, 0.009722222222222222),
        (14, 0.07777777777777778, 0.009722222222222222),
        (15, 0.0875, 0.009722222222222222),
        (16, 0.09722222222222222, 0.009722222222222222),
        (17, 0.10694444444444444, 0.009722222222222222),
        (18, 0.11666666666666667, 0.009722222222222222),
        (19, 0.12638888888888888, 0.009722222222222222),
        (20, 0.1361111111111111, 0.009722222222222222),
        (21, 0.14583333333333334, 0.009722222222222222),
        (22, 0.15555555555555556, 0.009722222222222222),
        (23, 0.16527777777777777, 0.009722222222222222),
        (24, 0.175, 0.009722222222222222),
        (25, 0.18958333333333333, 0.014583333333333332),
        (26, 0.20416666666666666, 0.014583333333333332),
        (27, 0.21875, 0.014583333333333332),
        (28, 0.23333333333333334, 0.014583333333333332),
        (29, 0.24791666666666665, 0.014583333333333332),
        (30, 0.2625, 0.014583333333333332),
        (31, 0.2770833333333333, 0.014583333333333332),
        (32, 0.29166666666666663, 0.014583333333333332),
        (33, 0.30624999999999997, 0.014583333333333332),
        (34, 0.3208333333333333, 0.014583333333333332),
        (35, 0.33541666666666664, 0.014583333333333332),
        (36, 0.35, 0.014583333333333332),
    ];
    for (m, cdf, mdr) in ledger {
        assert_eq!(non_dyadic.get_target(m).expect("cdf"), Some(cdf));
        assert_eq!(non_dyadic.mdr(m, Some(1.0)).expect("mdr"), mdr);
    }

    // The small second weight survives normalization. With capacity 1e-16,
    // month 13 rounds to the binary64 representation of one twelfth.
    let absorb = DefaultModelSpec::timing(1.0, vec![1e16, 1.0]).expect("valid model");
    absorb.validate().expect("absorb validate");
    let got_m13 = absorb
        .mdr(13, Some(1e-16))
        .expect("BigRational must not suffer 1e16+1 absorption");
    assert_eq!(
        got_m13.to_bits(),
        0.083_333_333_333_333_33_f64.to_bits(),
        "month 13 MDR must match the rounded reference"
    );

    // 5. Mixed 30-order-of-magnitude weights exact bit-identity against offline rational values.
    let mixed_w = [1e15, 1.0, 1e-15];
    let mixed = DefaultModelSpec::timing(0.10, mixed_w.to_vec()).expect("valid model");
    mixed.validate().expect("mixed weights");
    let got_mixed = mixed.mdr(25, Some(1.0)).expect("y3 m1");
    assert!(got_mixed > 0.0);
    assert_eq!(got_mixed.to_bits(), 8.333333333333327e-33_f64.to_bits());

    // 6. Subnormal underflow error on get_target vs exact rational division on mdr.
    let subnormal = f64::from_bits(1);
    let sub_spec = DefaultModelSpec::timing(subnormal, vec![1.0]).expect("valid model");
    assert_validation_err_contains(sub_spec.get_target(1), "binary64");
    let exact_ratio = sub_spec
        .mdr(1, Some(subnormal))
        .expect("subnormal / (12 * subnormal) == 1/12 exact");
    assert_eq!(
        exact_ratio.to_bits(),
        0.083_333_333_333_333_33_f64.to_bits()
    );

    // 7. Strict capacity check: demand > capacity errors; demand == 0 with capacity == 0.0 -> Ok(0.0).
    let cap_spec = DefaultModelSpec::timing(0.24, vec![1.0, 0.0]).expect("valid model");
    assert_validation_err_contains(cap_spec.mdr(1, Some(0.005)), "exceeds available_fraction");
    assert_eq!(cap_spec.mdr(13, Some(0.0)).expect("0 demand at 0 cap"), 0.0);
}

#[test]
fn tier2_default_sda_cumulative_loss_and_recovery_validation_errors() {
    // Construction checks future vector entries and post-lockout terms.
    for value in [-0.1, 1.2, f64::NAN] {
        assert_validation_err_contains(PrepaymentModelSpec::constant_cpr(value), "annual");
        assert_validation_err_contains(PrepaymentModelSpec::abs(value), "abs");
        assert_validation_err_contains(PrepaymentModelSpec::lockout(u32::MAX, value), "annual");
        assert_validation_err_contains(
            PrepaymentModelSpec::vector(vec![value, 0.05]),
            "annual_cpr[0]",
        );
        assert_validation_err_contains(
            PrepaymentModelSpec::vector(vec![0.05, value]),
            "annual_cpr[1]",
        );
    }
    assert_validation_err_contains(PrepaymentModelSpec::vector(vec![]), "annual_cpr");
    assert_validation_err_contains(
        PrepaymentModelSpec::constant_cpr(0.06)
            .expect("valid model")
            .smm(0),
        "month",
    );
    assert_validation_err_contains(DefaultModelSpec::constant_cdr(-0.1), "annual");
    assert_validation_err_contains(DefaultModelSpec::sda_age(167.0), "cdr");
    assert_validation_err_contains(RecoveryModelSpec::constant(1.5, 6), "recovery");

    // All five variants reject invalid future months before publication.
    use finstack_quant_cashflows::builder::DefaultCurve;
    assert!(DefaultModelSpec::sda_age(166.0).is_ok());

    let bad_defaults_rate: Vec<(DefaultCurve, &str)> = vec![
        (DefaultCurve::Constant { cdr: -0.1 }, "annual"),
        (DefaultCurve::Constant { cdr: 1.2 }, "annual"),
        (DefaultCurve::Constant { cdr: f64::NAN }, "annual"),
        (
            DefaultCurve::SdaAge {
                speed_multiplier: -1.0,
            },
            "sda",
        ),
        (
            DefaultCurve::SdaAge {
                speed_multiplier: f64::NAN,
            },
            "sda",
        ),
        (DefaultCurve::Vector { annual_cdr: vec![] }, "annual_cdr"),
        // A valid first quote cannot mask a bad future month.
        (
            DefaultCurve::Vector {
                annual_cdr: vec![0.02, 1.5],
            },
            "annual_cdr",
        ),
        (
            DefaultCurve::Vector {
                annual_cdr: vec![0.02, -0.1],
            },
            "annual_cdr",
        ),
    ];
    for (spec, needle) in bad_defaults_rate {
        assert_validation_err_contains(DefaultModelSpec::try_from(spec), needle);
    }

    let bad_cum_or_timing: Vec<(DefaultCurve, &str)> = vec![
        (
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: vec![],
                severity: 0.5,
            },
            "cumulative_net_loss_pct",
        ),
        (
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: vec![1.0, 2.0, 1.5],
                severity: 0.5,
            },
            "non-decreasing",
        ),
        (
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: vec![-0.1, 1.0],
                severity: 0.5,
            },
            "non-decreasing",
        ),
        (
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: vec![1.0],
                severity: 0.0,
            },
            "severity",
        ),
        (
            DefaultCurve::CumulativeLoss {
                cumulative_net_loss_pct: vec![1.0],
                severity: 1.1,
            },
            "severity",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: -0.1,
                annual_weights: vec![1.0],
            },
            "lifetime",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: 1.1,
                annual_weights: vec![1.0],
            },
            "lifetime",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: f64::NAN,
                annual_weights: vec![1.0],
            },
            "lifetime",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: 0.1,
                annual_weights: vec![],
            },
            "positive total",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: 0.1,
                annual_weights: vec![0.0, 0.0],
            },
            "positive total",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: 0.1,
                annual_weights: vec![1.0, -1.0],
            },
            "nonnegative",
        ),
        (
            DefaultCurve::Timing {
                cumulative_default_rate: 0.1,
                annual_weights: vec![1.0, f64::NAN],
            },
            "nonnegative",
        ),
    ];
    for (spec, needle) in bad_cum_or_timing {
        assert_validation_err_contains(DefaultModelSpec::try_from(spec), needle);
    }

    let cl = DefaultModelSpec::cumulative_loss(vec![5.0, 10.0], 0.5).expect("valid model");
    // Month 1 demand = 0.10 > surviving 0.05 -> error!
    assert_validation_err_contains(cl.mdr(1, Some(0.05)), "exceeds available_fraction");
    assert_validation_err_contains(cl.mdr(0, None), "month");

    assert_validation_err_contains(RecoveryModelSpec::vector(vec![], 6), "severity");
    assert_validation_err_contains(RecoveryModelSpec::vector(vec![0.3, 1.2], 6), "severity");
    assert_validation_err_contains(
        RecoveryModelSpec::constant(0.4, 6)
            .expect("valid model")
            .get_rate(0),
        "month",
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tier2_proptest_default_timing_scale_and_target_invariants(
        lifetime in 0.0_f64..=1.0,
        raw_weights in prop::collection::vec(0u32..=1_000_000, 1..=6),
        scale_exp in -40i32..=40,
    ) {
        prop_assume!(raw_weights.iter().any(|&w| w > 0));
        let weights: Vec<f64> = raw_weights.into_iter().map(f64::from).collect();
        let scale = 2.0_f64.powi(scale_exp);
        let scaled_weights: Vec<f64> = weights.iter().map(|&w| w * scale).collect();

        let spec = DefaultModelSpec::timing(lifetime, weights.clone()).expect("valid model");
        let scaled = DefaultModelSpec::timing(lifetime, scaled_weights).expect("valid model");

        let total_months = (weights.len() * 12) as u32;
        let mut prev_cdf = 0.0_f64;
        // The eligible balance is replenished to original par for each query.
        for m in 1..=total_months {
            let f1 = spec.get_target(m).expect("f1").expect("some");
            let f2 = scaled.get_target(m).expect("f2").expect("some");
            prop_assert_eq!(
                f1.to_bits(),
                f2.to_bits(),
                "dyadic scale invariance broken at month {}",
                m
            );
            prop_assert!(f1 >= prev_cdf - 1e-15 && f1 <= lifetime + 1e-15);
            prev_cdf = f1;

            let r1 = spec.mdr(m, Some(1.0)).expect("r1");
            let r2 = scaled.mdr(m, Some(1.0)).expect("r2");
            prop_assert_eq!(
                r1.to_bits(),
                r2.to_bits(),
                "mdr scale invariance broken at month {}",
                m
            );
            prop_assert!((0.0..=1.0).contains(&r1));
        }
        prop_assert!((prev_cdf - lifetime).abs() < 1e-14);
        prop_assert_eq!(spec.mdr(total_months + 1, Some(0.0)).expect("post horizon"), 0.0);
        // The lifetime amount is a cumulative original-par target. Its endpoint
        // must be attained exactly even with zero-weight years.
        prop_assert_eq!(spec.get_target(total_months).expect("terminal"),Some(lifetime));
    }

    #[test]
    fn tier2_proptest_sda_abs_cumulative_loss_and_recovery_properties(
        sda_speed in 0.0f64..=160.0,
        abs_speed in 0.0f64..=0.05,
        mut cum in prop::collection::vec(0.0f64..=2.0, 1..=12),
        sev in 0.1f64..=1.0,
        sevs in prop::collection::vec(0.0f64..=1.0, 1..=18),
    ) {
        let sda = DefaultModelSpec::sda_age(sda_speed).expect("valid model");
        let r1 = sda.mdr(1, None).expect("m1");
        let r15 = sda.mdr(15, None).expect("m15");
        let r30 = sda.mdr(30, None).expect("m30");
        let r45 = sda.mdr(45, None).expect("m45");
        let r60 = sda.mdr(60, None).expect("m60");
        let r90 = sda.mdr(90, None).expect("m90");
        let r120 = sda.mdr(120, None).expect("m120");
        let r121 = sda.mdr(121, None).expect("m121");
        let r200 = sda.mdr(200, None).expect("m200");
        prop_assert!(r1 <= r15 + 1e-15 && r15 <= r30 + 1e-15);
        prop_assert_eq!(r30.to_bits(), r45.to_bits());
        prop_assert_eq!(r45.to_bits(), r60.to_bits());
        prop_assert!(r60 >= r90 - 1e-15 && r90 >= r120 - 1e-15);
        prop_assert!((r120 - r200).abs() < 1e-14);
        prop_assert_eq!(r121.to_bits(), r200.to_bits());

        // Monthly prepayment monotonicity.
        let mut prev_smm = 0.0_f64;
        for m in 1..=20u32 {
            let smm = abs_to_smm(abs_speed, m).expect("abs");
            prop_assert!((0.0..=1.0).contains(&smm));
            prop_assert!(smm >= prev_smm - 1e-15);
            prev_smm = smm;

        }

        cum.sort_by(f64::total_cmp);
        let cl = DefaultModelSpec::cumulative_loss(cum.clone(), sev).expect("valid model");
        let tail_m = cum.len() as u32 + 5;
        prop_assert_eq!(cl.mdr(tail_m, Some(0.0)).expect("post-tail 0"), 0.0);
        let m_full = cl.mdr(1, Some(1.0)).expect("full survival");
        let m_half = cl.mdr(1, Some(0.5)).expect("half survival");
        prop_assert!(m_full <= m_half);
        prop_assert!(m_half <= 1.0);

        let n = sevs.len() as u32;
        let rec = RecoveryModelSpec::vector(sevs.clone(), 6).expect("valid model");
        for (month, sv) in (1..=n).zip(sevs) {
            prop_assert_eq!(rec.get_severity(month).expect("severity"), sv);
            prop_assert!((0.0..=1.0).contains(&rec.get_rate(month).expect("recovery")));
        }
        prop_assert_eq!(
            rec.get_rate(n).expect("last"),
            rec.get_rate(n + 50).expect("held")
        );
    }
}

#[test]
fn monthly_credit_anchors() {
    // ABS speed of 1.5% per month. Offline loan count ledger.
    for (month, monthly) in [
        (1, 0.015),
        (2, 0.015228426395939087),
        (3, 0.015463917525773196),
        (4, 0.015706806282722512),
        (5, 0.015957446808510637),
        (6, 0.016216216216216217),
        (7, 0.016483516483516484),
        (8, 0.01675977653631285),
        (9, 0.017045454545454544),
        (10, 0.017341040462427744),
        (11, 0.01764705882352941),
        (12, 0.017964071856287425),
        (13, 0.018292682926829267),
        (14, 0.018633540372670808),
        (15, 0.0189873417721519),
        (16, 0.01935483870967742),
        (17, 0.019736842105263157),
        (18, 0.020134228187919462),
        (19, 0.02054794520547945),
        (20, 0.02097902097902098),
    ] {
        assert!((abs_to_smm(0.015, month).expect("speed") - monthly).abs() < 1e-12);
    }
    let losses = DefaultModelSpec::cumulative_loss(vec![1.0, 2.0], 0.5).expect("valid model");
    assert!((losses.mdr(1, Some(1.0)).expect("full") - 0.02).abs() < 1e-11);
    assert!((losses.mdr(1, Some(0.5)).expect("half") - 0.04).abs() < 1e-11);
    let recovery = RecoveryModelSpec::vector(vec![0.1, 0.5, 0.8], 6).expect("valid model");
    for (month, expected) in [(1, 0.9), (2, 0.5), (3, 0.2), (53, 0.2)] {
        assert!((recovery.get_rate(month).expect("recovery") - expected).abs() < 1e-15);
    }
}
