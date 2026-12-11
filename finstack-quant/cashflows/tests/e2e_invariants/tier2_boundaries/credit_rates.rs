//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 9:
//! Credit-Rate Specs (`PrepaymentModelSpec`, `DefaultModelSpec`, `RecoveryModelSpec`, `credit_rates`).

use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec, abs_to_smm, annual_to_monthly,
    monthly_to_annual, psa_cpr,
};
use proptest::prelude::*;

use super::super::support::{
    assert_validation_err_contains, exact_timing_cdf_oracle, exact_timing_mdr_oracle,
};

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
    assert_validation_err_contains(psa_cpr(1.0, 0), "seasoning_months must be >= 1");
    assert_validation_err_contains(psa_cpr(-0.1, 1), "psa");
    assert_validation_err_contains(psa_cpr(f64::NAN, 1), "psa");
    assert_validation_err_contains(psa_cpr(f64::INFINITY, 1), "psa");

    assert_eq!(abs_to_smm(0.0, 1).expect("0 m1"), 0.0);
    assert_eq!(abs_to_smm(0.0, u32::MAX).expect("0 u32::MAX"), 0.0);
    assert_eq!(abs_to_smm(1.0, 1).expect("1 m1"), 1.0);
}

#[test]
fn tier2_default_timing_bigrational_extreme_scales_and_underflow() {
    // 1. f64::MAX weights overflow naive f64 sum -> BigRational yields exact 0.5 / 0.5!
    let huge = DefaultModelSpec::timing(0.20, vec![f64::MAX, f64::MAX]);
    huge.validate().expect("huge weights validate");
    assert_eq!(
        huge.cumulative_default_fraction(12)
            .expect("m12")
            .expect("some")
            .to_bits(),
        exact_timing_cdf_oracle(0.20, &[f64::MAX, f64::MAX], 12).to_bits()
    );
    assert_eq!(
        huge.cumulative_default_fraction(24)
            .expect("m24")
            .expect("some")
            .to_bits(),
        exact_timing_cdf_oracle(0.20, &[f64::MAX, f64::MAX], 24).to_bits()
    );

    // 2. Tiny 1e-300 weights preserve exact 0.25 / 0.75 ratio without underflow!
    let tiny = DefaultModelSpec::timing(0.40, vec![1e-300, 3e-300]);
    tiny.validate().expect("tiny weights validate");
    assert_eq!(
        tiny.cumulative_default_fraction(12)
            .expect("m12")
            .expect("some")
            .to_bits(),
        exact_timing_cdf_oracle(0.40, &[1e-300, 3e-300], 12).to_bits()
    );
    assert_eq!(
        tiny.cumulative_default_fraction(24)
            .expect("m24")
            .expect("some")
            .to_bits(),
        exact_timing_cdf_oracle(0.40, &[1e-300, 3e-300], 24).to_bits()
    );

    // 3. Normal non-dyadic weights [0.1, 0.2, 0.3] checked bit-for-bit (.to_bits()) against
    //    independent BigRational + rational_to_f64 oracle across all 36 months!
    let non_dyadic_weights = [0.1, 0.2, 0.3];
    let non_dyadic = DefaultModelSpec::timing(0.35, non_dyadic_weights.to_vec());
    non_dyadic.validate().expect("non-dyadic validate");
    for m in 1..=36_u32 {
        let got_cdf = non_dyadic
            .cumulative_default_fraction(m)
            .expect("cdf")
            .expect("some");
        let exp_cdf = exact_timing_cdf_oracle(0.35, &non_dyadic_weights, m);
        assert_eq!(
            got_cdf.to_bits(),
            exp_cdf.to_bits(),
            "non-dyadic CDF bit mismatch at month {m}"
        );
        let got_mdr = non_dyadic.mdr(m).expect("mdr");
        let exp_mdr = exact_timing_mdr_oracle(0.35, &non_dyadic_weights, m, None);
        assert_eq!(
            got_mdr.to_bits(),
            exp_mdr.to_bits(),
            "non-dyadic MDR bit mismatch at month {m}"
        );
    }

    // 4. Catastrophic absorption guard: lifetime = 1.0, weights = [1e16, 1.0].
    //    Naive f64 computes 1e16 + 1.0 == 1e16 -> year-1 consumes 100% -> capacity == 0.0 -> spurious Err!
    //    Exact BigRational preserves the residual 1/(1e16 + 1) capacity and yields exact 1/12 at month 13!
    let absorb = DefaultModelSpec::timing(1.0, vec![1e16, 1.0]);
    absorb.validate().expect("absorb validate");
    let got_m13 = absorb
        .mdr(13)
        .expect("BigRational must not suffer 1e16+1 absorption");
    assert_eq!(
        got_m13.to_bits(),
        (1.0_f64 / 12.0).to_bits(),
        "month 13 MDR must be exact 1/12"
    );
    assert_eq!(
        got_m13.to_bits(),
        exact_timing_mdr_oracle(1.0, &[1e16, 1.0], 13, None).to_bits()
    );

    // 5. Mixed 30-order-of-magnitude weights exact bit-identity against BigRational oracle.
    let mixed_w = [1e15, 1.0, 1e-15];
    let mixed = DefaultModelSpec::timing(0.10, mixed_w.to_vec());
    mixed.validate().expect("mixed weights");
    let got_mixed = mixed.mdr(25).expect("y3 m1");
    assert!(got_mixed > 0.0);
    assert_eq!(
        got_mixed.to_bits(),
        exact_timing_mdr_oracle(0.10, &mixed_w, 25, None).to_bits()
    );

    // 6. Subnormal underflow error on cumulative_default_fraction vs exact rational division on mdr_with_survival.
    let subnormal = f64::from_bits(1);
    let sub_spec = DefaultModelSpec::timing(subnormal, vec![1.0]);
    assert_validation_err_contains(sub_spec.cumulative_default_fraction(1), "binary64");
    let exact_ratio = sub_spec
        .mdr_with_survival(1, subnormal)
        .expect("subnormal / (12 * subnormal) == 1/12 exact");
    assert_eq!(exact_ratio.to_bits(), (1.0_f64 / 12.0).to_bits());

    // 7. Strict capacity check: demand > capacity errors; demand == 0 with capacity == 0.0 -> Ok(0.0).
    let cap_spec = DefaultModelSpec::timing(0.24, vec![1.0, 0.0]);
    assert_validation_err_contains(cap_spec.mdr_with_survival(1, 0.005), "exceeds surviving");
    assert_eq!(
        cap_spec
            .mdr_with_survival(13, 0.0)
            .expect("0 demand at 0 cap"),
        0.0
    );
}

#[test]
fn tier2_default_sda_cumulative_loss_and_recovery_validation_errors() {
    // 1. ALL 5 PrepaymentModelSpec variants: BOTH .validate() AND .smm(...) checked!
    let bad_prepays: Vec<(PrepaymentModelSpec, u32, &str)> = vec![
        (PrepaymentModelSpec::constant_cpr(-0.1), 1, "annual"),
        (PrepaymentModelSpec::constant_cpr(1.2), 1, "annual"),
        (PrepaymentModelSpec::constant_cpr(f64::NAN), 1, "annual"),
        (PrepaymentModelSpec::psa(-1.0), 1, "psa"),
        (PrepaymentModelSpec::psa(f64::NAN), 1, "psa"),
        (PrepaymentModelSpec::psa(f64::INFINITY), 1, "psa"),
        (PrepaymentModelSpec::abs(-0.1), 1, "abs"),
        (PrepaymentModelSpec::abs(1.2), 1, "abs"),
        (PrepaymentModelSpec::abs(f64::NAN), 1, "abs"),
        (PrepaymentModelSpec::vector(vec![]), 1, "monthly_cpr"),
        (PrepaymentModelSpec::vector(vec![1.2, 0.05]), 1, "annual"),
        (PrepaymentModelSpec::vector(vec![0.05, 1.2]), 2, "annual"),
        (
            PrepaymentModelSpec::vector(vec![0.05, -0.1]),
            2,
            "monthly_cpr",
        ),
    ];
    for (spec, month, smm_needle) in bad_prepays {
        let val_needle = match &spec {
            PrepaymentModelSpec::Vector { .. } => "monthly_cpr",
            _ => smm_needle,
        };
        assert_validation_err_contains(spec.validate(), val_needle);
        assert_validation_err_contains(spec.smm(month), smm_needle);
    }
    // CmbsLockout invalid post_lockout_cpr caught by validate() even during lockout (lockout_months = u32::MAX)!
    let bad_cmbs = PrepaymentModelSpec::cmbs_with_lockout(u32::MAX, 1.5);
    assert_validation_err_contains(bad_cmbs.validate(), "annual");
    assert_validation_err_contains(
        PrepaymentModelSpec::cmbs_with_lockout(0, 1.5).smm(1),
        "annual",
    );
    assert_validation_err_contains(PrepaymentModelSpec::constant_cpr(0.06).smm(0), "seasoning");

    // 2. ALL 5 DefaultModelSpec variants: BOTH .validate() AND evaluation (.mdr(1), .mdr_with_survival(1, 1.0),
    //    .cumulative_default_fraction(1)) checked! Critically guards removing `self.validate()?` in M5!
    assert!(DefaultModelSpec::sda(166.0).validate().is_ok());
    let sda_over = DefaultModelSpec::sda(167.0);
    assert_validation_err_contains(sda_over.validate(), "cdr");
    // Month 1 CDR is 0.0334 <= 1.0, so ONLY self.validate()? rejects mdr(1) / mdr_with_survival(1, 1.0)!
    assert_validation_err_contains(sda_over.mdr(1), "cdr");
    assert_validation_err_contains(sda_over.mdr_with_survival(1, 1.0), "cdr");
    assert_validation_err_contains(sda_over.mdr(30), "cdr");

    let bad_defaults_rate: Vec<(DefaultModelSpec, &str)> = vec![
        (DefaultModelSpec::constant_cdr(-0.1), "annual"),
        (DefaultModelSpec::constant_cdr(1.2), "annual"),
        (DefaultModelSpec::constant_cdr(f64::NAN), "annual"),
        (DefaultModelSpec::sda(-1.0), "sda"),
        (DefaultModelSpec::sda(f64::NAN), "sda"),
        // Month 1 is valid (0.02), month 2 is invalid (1.5 / -0.1) -> mdr(1) MUST still fail via validate()!
        (DefaultModelSpec::vector(vec![0.02, 1.5]), "monthly_cdr"),
        (DefaultModelSpec::vector(vec![0.02, -0.1]), "monthly_cdr"),
    ];
    for (spec, needle) in bad_defaults_rate {
        assert_validation_err_contains(spec.validate(), needle);
        assert_validation_err_contains(spec.mdr(1), needle);
        assert_validation_err_contains(spec.mdr_with_survival(1, 1.0), needle);
    }
    // Empty DefaultModelSpec::Vector fails mdr(1) & mdr_with_survival(1, 1.0) via vector_at().
    // (Note: pre-existing production gap where DefaultModelSpec::vector(vec![]).validate() returns Ok(())
    //  is flagged separately for the M5 implementation track.)
    let empty_def_vec = DefaultModelSpec::vector(vec![]);
    assert_validation_err_contains(empty_def_vec.mdr(1), "monthly_cdr");
    assert_validation_err_contains(empty_def_vec.mdr_with_survival(1, 1.0), "monthly_cdr");

    // CumulativeLoss & Timing: invalid curves MUST fail validate(), mdr(1), mdr_with_survival(1, 1.0),
    // AND cumulative_default_fraction(1)!
    let bad_cum_or_timing: Vec<(DefaultModelSpec, &str)> = vec![
        (
            DefaultModelSpec::cumulative_loss(vec![], 0.5),
            "cumulative_net_loss_pct",
        ),
        (
            DefaultModelSpec::cumulative_loss(vec![1.0, 2.0, 1.5], 0.5),
            "non-decreasing",
        ),
        (
            DefaultModelSpec::cumulative_loss(vec![-0.1, 1.0], 0.5),
            "non-decreasing",
        ),
        (
            DefaultModelSpec::cumulative_loss(vec![1.0], 0.0),
            "severity",
        ),
        (
            DefaultModelSpec::cumulative_loss(vec![1.0], 1.1),
            "severity",
        ),
        (
            DefaultModelSpec::cumulative_loss(vec![100.0], f64::from_bits(1)),
            "finite",
        ),
        (DefaultModelSpec::timing(-0.1, vec![1.0]), "lifetime"),
        (DefaultModelSpec::timing(1.1, vec![1.0]), "lifetime"),
        (DefaultModelSpec::timing(f64::NAN, vec![1.0]), "lifetime"),
        (DefaultModelSpec::timing(0.1, vec![]), "positive total"),
        (
            DefaultModelSpec::timing(0.1, vec![0.0, 0.0]),
            "positive total",
        ),
        (
            DefaultModelSpec::timing(0.1, vec![1.0, -1.0]),
            "nonnegative",
        ),
        (
            DefaultModelSpec::timing(0.1, vec![1.0, f64::NAN]),
            "nonnegative",
        ),
    ];
    for (spec, needle) in bad_cum_or_timing {
        assert_validation_err_contains(spec.validate(), needle);
        assert_validation_err_contains(spec.mdr(1), needle);
        assert_validation_err_contains(spec.mdr_with_survival(1, 1.0), needle);
        assert_validation_err_contains(spec.cumulative_default_fraction(1), needle);
    }

    let cl = DefaultModelSpec::cumulative_loss(vec![5.0, 10.0], 0.5);
    // Month 1 demand = 0.10 > surviving 0.05 -> error!
    assert_validation_err_contains(cl.mdr_with_survival(1, 0.05), "exceeds surviving");
    assert_validation_err_contains(cl.mdr(0), "seasoning");

    // 3. RecoveryModelSpec validation matrix: BOTH .validate() AND .recovery_rate(1) checked!
    let bad_base = RecoveryModelSpec::with_lag(1.5, 6).with_severity_vector(vec![0.4]);
    assert_validation_err_contains(bad_base.validate(), "recovery");
    assert_validation_err_contains(bad_base.recovery_rate(1), "recovery");

    let empty_sev = RecoveryModelSpec::with_lag(0.4, 6).with_severity_vector(vec![]);
    assert_validation_err_contains(empty_sev.validate(), "severity");
    assert_validation_err_contains(empty_sev.recovery_rate(1), "severity");

    // Month 1 severity (0.3) is valid, month 2 (1.2) is invalid -> recovery_rate(1) MUST still fail!
    let bad_sev = RecoveryModelSpec::with_lag(0.4, 6).with_severity_vector(vec![0.3, 1.2]);
    assert_validation_err_contains(bad_sev.validate(), "severity");
    assert_validation_err_contains(bad_sev.recovery_rate(1), "severity");

    assert_validation_err_contains(
        RecoveryModelSpec::with_lag(0.4, 6).recovery_rate(0),
        "seasoning",
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tier2_proptest_default_timing_bigrational_invariants(
        rate_bps in 0u32..=10_000,
        raw_weights in prop::collection::vec(0u32..=1_000_000, 1..=6),
        scale_exp in -40i32..=40,
    ) {
        let mut weights: Vec<f64> = raw_weights.into_iter().map(f64::from).collect();
        if weights.iter().all(|&w| w == 0.0) {
            weights[0] = 1.0;
        }
        let lifetime = f64::from(rate_bps) / 10_000.0;
        let scale = 2.0_f64.powi(scale_exp);
        let scaled_weights: Vec<f64> = weights.iter().map(|&w| w * scale).collect();

        let spec = DefaultModelSpec::timing(lifetime, weights.clone());
        let scaled = DefaultModelSpec::timing(lifetime, scaled_weights);

        let total_months = (weights.len() * 12) as u32;
        let mut prev_cdf = 0.0_f64;
        let mut balance = 1.0_f64;
        for m in 1..=total_months {
            let f1 = spec.cumulative_default_fraction(m).expect("f1").expect("some");
            let f2 = scaled.cumulative_default_fraction(m).expect("f2").expect("some");
            let oracle_cdf = exact_timing_cdf_oracle(lifetime, &weights, m);
            prop_assert_eq!(
                f1.to_bits(),
                oracle_cdf.to_bits(),
                "CDF oracle bit mismatch at month {}",
                m
            );
            prop_assert_eq!(
                f1.to_bits(),
                f2.to_bits(),
                "dyadic scale invariance broken at month {}",
                m
            );
            prop_assert!(f1 >= prev_cdf - 1e-15 && f1 <= lifetime + 1e-15);
            prev_cdf = f1;

            let r1 = spec.mdr(m).expect("r1");
            let r2 = scaled.mdr(m).expect("r2");
            let oracle_mdr = exact_timing_mdr_oracle(lifetime, &weights, m, None);
            prop_assert_eq!(
                r1.to_bits(),
                oracle_mdr.to_bits(),
                "MDR oracle bit mismatch at month {}",
                m
            );
            prop_assert_eq!(
                r1.to_bits(),
                r2.to_bits(),
                "mdr scale invariance broken at month {}",
                m
            );
            balance *= 1.0 - r1;
        }
        prop_assert!((prev_cdf - lifetime).abs() < 1e-14);
        prop_assert_eq!(spec.mdr(total_months + 1).expect("post horizon"), 0.0);
        prop_assert!(
            ((1.0 - balance) - lifetime).abs() < 1e-11,
            "lifetime survival conservation failed: {} vs {}",
            1.0 - balance,
            lifetime
        );
    }

    #[test]
    fn tier2_proptest_sda_abs_cumulative_loss_and_recovery_properties(
        sda_speed_pct in 0u32..=16_000,
        abs_speed_bps in 0u32..=500,
        loss_increments in prop::collection::vec(0u32..=200, 1..=12),
        sev_bps in 1_000u32..=10_000,
        rec_sevs in prop::collection::vec(0u32..=10_000, 1..=18),
    ) {
        // 1. SDA 4-regime monotonicity.
        let sda = DefaultModelSpec::sda(f64::from(sda_speed_pct) / 100.0);
        let r1 = sda.mdr(1).expect("m1");
        let r15 = sda.mdr(15).expect("m15");
        let r30 = sda.mdr(30).expect("m30");
        let r45 = sda.mdr(45).expect("m45");
        let r60 = sda.mdr(60).expect("m60");
        let r90 = sda.mdr(90).expect("m90");
        let r120 = sda.mdr(120).expect("m120");
        let r121 = sda.mdr(121).expect("m121");
        let r200 = sda.mdr(200).expect("m200");
        prop_assert!(r1 <= r15 + 1e-15 && r15 <= r30 + 1e-15);
        prop_assert_eq!(r30.to_bits(), r45.to_bits());
        prop_assert_eq!(r45.to_bits(), r60.to_bits());
        prop_assert!(r60 >= r90 - 1e-15 && r90 >= r120 - 1e-15);
        prop_assert!((r120 - r200).abs() < 1e-14);
        prop_assert_eq!(r121.to_bits(), r200.to_bits());

        // 2. abs_to_smm monotonicity & Fabozzi identity.
        let abs_speed = f64::from(abs_speed_bps) / 10_000.0;
        let mut prev_smm = 0.0_f64;
        for m in 1..=20u32 {
            let smm = abs_to_smm(abs_speed, m).expect("abs");
            prop_assert!((0.0..=1.0).contains(&smm));
            prop_assert!(smm >= prev_smm - 1e-15);
            prev_smm = smm;
            let remaining = 1.0 - abs_speed * f64::from(m - 1);
            if abs_speed > 0.0 && remaining > abs_speed * 1.1 {
                prop_assert!((smm * remaining - abs_speed).abs() < 1e-12);
            }
        }

        // 3. CumulativeLoss inverse survival scaling & post-tail zero.
        let mut cum = Vec::with_capacity(loss_increments.len());
        let mut acc_loss = 0.0_f64;
        for inc in loss_increments {
            acc_loss += f64::from(inc) / 100.0;
            cum.push(acc_loss);
        }
        let sev = f64::from(sev_bps) / 10_000.0;
        let cl = DefaultModelSpec::cumulative_loss(cum.clone(), sev);
        let tail_m = cum.len() as u32 + 5;
        prop_assert_eq!(cl.mdr(tail_m).expect("post-tail 0"), 0.0);
        let d1 = cl.cumulative_default_fraction(1).expect("d1").expect("some");
        if d1 > 1e-9 && d1 < 0.4 {
            let m_full = cl.mdr_with_survival(1, 1.0).expect("s=1");
            let m_half = cl.mdr_with_survival(1, 0.5).expect("s=0.5");
            prop_assert!((m_half - 2.0 * m_full).abs() < 1e-11);
        }

        // 4. RecoveryModelSpec severity vector 1 - severity & hold-last.
        let sevs: Vec<f64> = rec_sevs.into_iter().map(|s| f64::from(s) / 10_000.0).collect();
        let rec = RecoveryModelSpec::with_lag(0.4, 6).with_severity_vector(sevs.clone());
        for (idx, &sv) in sevs.iter().enumerate() {
            let got = rec.recovery_rate(idx as u32 + 1).expect("rec");
            prop_assert!((got - (1.0 - sv)).abs() < 1e-15);
        }
        let last_expected = 1.0 - *sevs.last().expect("nonempty");
        prop_assert!(
            (rec.recovery_rate(sevs.len() as u32 + 50).expect("hold-last") - last_expected).abs()
                < 1e-15
        );
    }
}
