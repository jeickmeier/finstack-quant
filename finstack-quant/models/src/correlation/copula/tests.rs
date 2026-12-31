use super::*;
use crate::correlation::error::Error;
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;

#[test]
fn tranche_fingerprints_include_the_validated_copula_parameters()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    // Independent hashlib SHA-256 vectors for the finstack-canon/c2 NUL prefix
    // followed by {"type":"gaussian"} or {"degrees_of_freedom":6.0,"type":"student_t"}.
    assert_eq!(
        CopulaSpec::gaussian().fingerprint()?,
        "sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f"
    );
    assert_eq!(
        CopulaSpec::student_t(6.0)?.fingerprint()?,
        "sha256:25724f7828056f42f989b1dc217a65c40699e7e69291e0b0244c0aca6582b3b8"
    );
    assert!(
        CopulaSpec::StudentT {
            degrees_of_freedom: f64::NAN,
        }
        .fingerprint()
        .is_err()
    );
    Ok(())
}

fn student_t(degrees_of_freedom: f64) -> Copula {
    CopulaSpec::StudentT { degrees_of_freedom }
        .build()
        .expect("valid df")
}

fn two_factor(sector_share: f64) -> Copula {
    CopulaSpec::TwoFactorGaussian { sector_share }
        .build()
        .expect("valid share")
}

#[test]
fn mixing_draws_reject_invalid_uniforms_for_every_sampling_family() {
    for spec in [
        CopulaSpec::Gaussian,
        CopulaSpec::student_t(5.0).expect("valid df"),
        CopulaSpec::random_factor_loading(0.1).expect("valid loading vol"),
    ] {
        let copula = spec.build().expect("valid copula");
        for u in [0.0, 1.0, -0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert!(
                copula.sample_mixing(u).is_err(),
                "{}: u={u}",
                copula.model_name()
            );
        }
        assert!(copula.sample_mixing(0.5).expect("valid draw").is_finite());
    }
}

#[test]
fn test_copula_spec_builders() {
    let gaussian = CopulaSpec::gaussian();
    assert!(matches!(gaussian, CopulaSpec::Gaussian));

    let student_t = CopulaSpec::student_t(5.0).expect("valid Student-t df");
    assert!(matches!(
        student_t,
        CopulaSpec::StudentT {
            degrees_of_freedom: df
        } if (df - 5.0).abs() < 1e-10
    ));

    let rfl = CopulaSpec::random_factor_loading(0.15).unwrap();
    assert!(matches!(
        rfl,
        CopulaSpec::RandomFactorLoading {
            loading_volatility: v
        } if (v - 0.15).abs() < 1e-10
    ));
}

#[test]
fn test_student_t_invalid_df_is_rejected() {
    assert!(matches!(
        CopulaSpec::student_t(2.0),
        Err(Error::InvalidStudentTDegreesOfFreedom { .. })
    ));
}

#[test]
fn test_copula_build() {
    let gaussian = CopulaSpec::gaussian();
    assert!(gaussian.is_gaussian());
    let g_copula = gaussian.build().expect("Gaussian copula should build");
    assert_eq!(g_copula.num_factors(), 1);

    let student_t = CopulaSpec::student_t(5.0).expect("valid Student-t df");
    assert!(student_t.is_student_t());
    let t_copula = student_t.build().expect("Student-t copula should build");
    // [Z, W]: Gaussian systematic factor plus the shared mixing variable.
    assert_eq!(t_copula.num_factors(), 2);

    let rfl = CopulaSpec::random_factor_loading(0.1).unwrap();
    assert!(rfl.is_rfl());
    let rfl_copula = rfl.build().expect("RFL copula should build");
    assert_eq!(rfl_copula.num_factors(), 2);

    let mf = CopulaSpec::two_factor_gaussian(0.4).unwrap();
    assert!(mf.is_two_factor_gaussian());
    let mf_copula = mf.build().expect("multi-factor copula should build");
    assert_eq!(mf_copula.num_factors(), 2);
}

#[test]
fn test_deserialized_invalid_student_t_df_is_rejected() {
    // Config file with invalid df <= 2 is rejected at deserialization.
    let err =
        serde_json::from_str::<CopulaSpec>(r#"{"type":"student_t","degrees_of_freedom":1.5}"#)
            .expect_err("invalid Student-t df must be rejected on deserialize");
    assert!(
        err.to_string().contains("degrees of freedom"),
        "unexpected error: {err}"
    );
    // Direct Rust enum construction is still caught by build().
    let direct = CopulaSpec::StudentT {
        degrees_of_freedom: 1.5,
    };
    assert!(matches!(
        direct.build(),
        Err(Error::InvalidStudentTDegreesOfFreedom { .. })
    ));
}

#[test]
fn invalid_rfl_loading_volatility_is_rejected_before_construction() {
    for value in [f64::NAN, f64::INFINITY, -0.1, 0.500_001] {
        let spec = CopulaSpec::RandomFactorLoading {
            loading_volatility: value,
        };
        assert!(matches!(
            spec.build(),
            Err(Error::InvalidLoadingVolatility { .. })
        ));
    }
    let err = serde_json::from_str::<CopulaSpec>(
        r#"{"type":"random_factor_loading","loading_volatility":0.7}"#,
    )
    .expect_err("out-of-range RFL loading_volatility must be rejected on deserialize");
    assert!(
        err.to_string().contains("loading_volatility"),
        "unexpected error: {err}"
    );
}

#[test]
fn checked_copulas_preserve_endpoints_and_require_the_entire_factor_draw() {
    for (spec, extra) in [
        (CopulaSpec::Gaussian, None),
        (CopulaSpec::two_factor_gaussian(0.4).unwrap(), Some(-1.0)),
        (CopulaSpec::student_t(4.0).unwrap(), Some(0.4)),
        (CopulaSpec::random_factor_loading(0.2).unwrap(), Some(0.6)),
    ] {
        let model = spec.build().unwrap();
        for z in [-8.0, 8.0] {
            let mut factors = vec![z];
            factors.extend(extra);
            for pd in [0.0, 1.0] {
                assert_eq!(
                    model.conditional_default_prob(pd, &factors, 0.99).unwrap(),
                    pd
                );
            }
            for bad in [-0.1, 1.1, f64::INFINITY, f64::NAN] {
                assert!(model.conditional_default_prob(bad, &factors, 0.25).is_err());
                assert!(model.conditional_default_prob(0.3, &factors, bad).is_err());
                assert!(model.tail_dependence(bad).is_err());
            }
            assert!(
                model
                    .conditional_default_prob(0.0, &factors[1..], 0.3)
                    .is_err()
            );
            factors[0] = f64::NAN;
            assert!(model.conditional_default_prob(1.0, &factors, 0.3).is_err());
        }
        assert_eq!(model.tail_dependence(1.0).unwrap(), 1.0);
        if spec.is_gaussian() || spec.is_two_factor_gaussian() {
            assert_eq!(model.tail_dependence(1.0_f64.next_down()).unwrap(), 0.0);
        }
    }
    for vol in [-0.1, 0.75, f64::NAN] {
        assert!(CopulaSpec::random_factor_loading(vol).is_err());
    }
    let t = student_t(4.0);
    assert!(t.conditional_default_prob(0.5, &[0.0, 0.0], 0.1).is_err());
}

#[test]
fn prepared_marginal_preserves_independence_and_rejects_wrong_family() {
    let spec = CopulaSpec::Gaussian;
    let model = spec.build().unwrap();
    let pd = 1e-25;
    let marginal = spec.prepare_marginal(pd).unwrap();
    assert_eq!(
        model
            .conditional_default_prob_prepared(marginal, &[-8.0], 0.0)
            .unwrap(),
        pd
    );
    let student = student_t(5.0);
    assert!(
        student
            .conditional_default_prob_prepared(marginal, &[0.2, 1.0], 0.3)
            .is_err()
    );
    let other = CopulaSpec::student_t(4.0)
        .unwrap()
        .prepare_marginal(0.02)
        .unwrap();
    assert!(
        student
            .conditional_default_prob_prepared(other, &[0.2, 1.0], 0.3)
            .is_err()
    );
}

#[test]
fn test_gaussian_copula_creation() {
    let copula = CopulaSpec::Gaussian.build().unwrap();
    assert_eq!(copula.num_factors(), 1);
    assert_eq!(copula.model_name(), "One-Factor Gaussian Copula");
}

#[test]
fn gaussian_conditional_default_prob_increases_with_negative_z() {
    let copula = CopulaSpec::Gaussian.build().unwrap();
    let correlation = 0.30;
    let pd = 0.05;

    let prob_z_neg = copula
        .conditional_default_prob(pd, &[-2.0], correlation)
        .unwrap();
    let prob_z_zero = copula
        .conditional_default_prob(pd, &[0.0], correlation)
        .unwrap();
    let prob_z_pos = copula
        .conditional_default_prob(pd, &[2.0], correlation)
        .unwrap();

    // At Z=0 the conditional probability is Φ(Φ⁻¹(PD) / √(1-ρ)).
    assert!(prob_z_zero > 0.0 && prob_z_zero < 1.0);
    assert!(
        prob_z_zero < pd,
        "conditional PD {prob_z_zero} at Z=0 should be below {pd}"
    );

    // Negative Z (bad market) should increase default probability
    assert!(prob_z_neg > prob_z_zero);
    // Positive Z (good market) should decrease default probability
    assert!(prob_z_pos < prob_z_zero);
}

#[test]
fn conditional_probabilities_match_gaussian_reference() {
    let copula = CopulaSpec::Gaussian.build().unwrap();
    // NormalDist values for 5% one-name probability and 30% correlation.
    for (z, expected) in [
        (-2.0, 0.2556969591566819),
        (0.0, 0.02465068496566722),
        (2.0, 0.0005277800192691668),
    ] {
        assert!(
            (copula.conditional_default_prob(0.05, &[z], 0.30).unwrap() - expected).abs() < 1e-12
        );
    }
}

#[test]
fn gaussian_has_zero_tail_dependence() {
    let copula = CopulaSpec::Gaussian.build().unwrap();
    assert_eq!(copula.tail_dependence(0.5).unwrap(), 0.0);
}

#[test]
fn gaussian_extreme_correlation_handling() {
    let copula = CopulaSpec::Gaussian.build().unwrap();

    // Very low correlation should give near-unconditional probability
    let prob_low = copula
        .conditional_default_prob(0.05, &[0.0], 0.001)
        .unwrap();
    assert!((prob_low - 0.05).abs() < 0.001);

    // Near-perfect correlation should saturate toward the indicator
    // 1{z ≥ -c} (i.e. Aᵢ ≈ Z so default iff Z ≤ c = -1.645).
    let prob_high_neg_z = copula
        .conditional_default_prob(0.05, &[-2.0], 0.99)
        .unwrap();
    let prob_high_pos_z = copula.conditional_default_prob(0.05, &[2.0], 0.99).unwrap();
    assert!(
        prob_high_neg_z > 0.99,
        "ρ=0.99, z=-2 should be near 1 (default virtually certain), got {prob_high_neg_z}"
    );
    assert!(
        prob_high_pos_z < 1e-6,
        "ρ=0.99, z=+2 should be effectively zero, got {prob_high_pos_z}"
    );
}

#[test]
fn gaussian_perfect_correlation_uses_exact_indicator_limit() {
    let threshold = standard_normal_inv_cdf(0.05).expect("valid marginal");
    let copula = CopulaSpec::Gaussian.build().unwrap();
    assert_eq!(
        copula.conditional_default_prob(0.05, &[-2.0], 1.0).unwrap(),
        1.0
    );
    assert_eq!(
        copula.conditional_default_prob(0.05, &[2.0], 1.0).unwrap(),
        0.0
    );
    assert_eq!(
        copula
            .conditional_default_prob(0.05, &[threshold], 1.0)
            .unwrap(),
        1.0
    );
}

#[test]
fn gaussian_latent_variable_marginal_recovers_pd() {
    // Per-name latent draw Aᵢ = √ρ·Z + √(1−ρ)·εᵢ must be marginally
    // N(0,1): the fraction of draws below Φ⁻¹(PD) must equal PD. This is
    // the correctness anchor for finite-pool simulation — without it the
    // realized default count would be biased.
    use crate::correlation::{CreditExposure, PortfolioLossConfig, simulate_portfolio_loss};
    let portfolio = [CreditExposure {
        id: "A".into(),
        notional: 1.0,
        default_probability: 0.05,
        lgd: Some(1.0),
        factor_loadings: vec![0.5477225575051661],
    }];
    let cfg = PortfolioLossConfig {
        num_paths: 400_000,
        seed: 7,
        confidence: 0.99,
        copula: CopulaSpec::Gaussian,
        recovery_factor_index: None,
    };
    let result = simulate_portfolio_loss(&portfolio, &cfg, None).unwrap();
    // Unit severity gives 5% expected loss. The sampling band is
    // approximately three standard errors at 400k paths.
    assert_eq!(result.get_losses().len(), 400_000);
    assert!((result.get_expected_loss() - 0.05).abs() < 0.001);
}

#[test]
fn gaussian_zero_correlation_preserves_independence_exactly() {
    let copula = CopulaSpec::Gaussian.build().unwrap();
    let pd = 0.05;

    for z in [-2.0, 0.0, 2.0] {
        let conditional = copula.conditional_default_prob(0.05, &[z], 0.0).unwrap();
        assert_eq!(conditional, pd);
    }
}

#[test]
fn splitting_subnormal_shared_variance_keeps_both_loadings() {
    let copula = two_factor(0.5);
    let rho = f64::from_bits(1);
    // Each common loading is sqrt(rho) / sqrt(2), though rho/2
    // cannot be represented. Scale the shock to give a unit shift.
    let z = 6.362424904190393e161;
    for factors in [[z, 0.0], [0.0, z]] {
        let pd = copula.conditional_default_prob(0.5, &factors, rho).unwrap();
        assert!((pd - 0.158_655_253_931_457_05).abs() < 1e-15);
    }
}

#[test]
fn deterministic_split_is_inclusive_and_validates_both_factors() {
    for (share, barrier) in [(0.0, -0.5), (0.4, -0.22918445161232273), (1.0, 0.25)] {
        let copula = two_factor(share);

        let conditional = |t| {
            copula
                .spec()
                .prepare(1.0)
                .unwrap()
                .condition(&[-0.5, 0.25])
                .unwrap()
                .conditional_probability(t)
                .unwrap()
        };
        assert_eq!(conditional(barrier), 1.0);
        assert_eq!(conditional(barrier.next_down()), 0.0);
        assert!(copula.conditional_default_prob(0.5, &[0.0], 0.5).is_err());
    }
    for bad in [-0.01, 1.1, f64::NAN] {
        assert!(CopulaSpec::two_factor_gaussian(bad).is_err());
    }
}

#[test]
fn split_factor_probabilities_match_gaussian_reference() {
    let copula = two_factor(0.4);
    // NormalDist worksheet with 40% sector share and 30% common variance.
    for (factors, expected) in [
        ([-2.0, -1.0], 0.2953742504049503),
        ([-1.0, 2.0], 0.011099013844354706),
        ([0.0, 0.0], 0.02465068496566722),
        ([2.0, -1.0], 0.005142134188714074),
        ([2.0, 2.0], 6.997973167630223e-5),
    ] {
        let actual = copula
            .conditional_default_prob(0.05, &factors, 0.30)
            .unwrap();
        assert!((actual - expected).abs() < 1e-12);
    }
}

#[test]
fn copula_grid_checks_empty_inputs_and_retains_the_normal_tail() {
    let gaussian = CopulaSpec::gaussian().build().unwrap();
    assert!(
        gaussian
            .conditional_default_curve(0.5, &[], &[], 0.5)
            .is_err()
    );
    assert!(
        gaussian
            .conditional_default_curve(0.0, &[1.0], &[0.0], 0.5)
            .is_err()
    );
    // CREDIT-09 independent normal score −11, Φ(−11) from the complementary
    // error function. Equal systematic and residual variance, zero threshold.
    let curve = gaussian
        .conditional_default_curve(0.5, &[11.0], &[], 0.5)
        .unwrap();
    assert!((curve[0] - 1.9106595744986757e-28).abs() < 1e-39);
    // CREDIT-09 analytic Student-t upper-tail dependence (ν=3, ρ=1/2).
    assert!((student_t(3.0).tail_dependence(0.5).unwrap() - 0.3125).abs() < 1e-13);
}

#[test]
fn fixed_rule_validates_budget_before_work_and_stops_on_first_failure() {
    let model = CopulaSpec::two_factor_gaussian(0.2)
        .unwrap()
        .prepare(0.4)
        .unwrap();
    let mut calls = 0;
    assert!(
        model
            .integrate(5, None, 24, |_| {
                calls += 1;
                Ok([1.])
            })
            .is_err()
    );
    assert_eq!(calls, 0);
    assert!(
        model
            .integrate(5, None, 25, |_| {
                calls += 1;
                Ok([1., f64::NAN])
            })
            .is_err()
    );
    assert_eq!(calls, 1);
    let result = model
        .integrate(5, None, 25, |_| Ok([1e308, -1e308]))
        .unwrap();
    assert_eq!(result.evaluations, 25);
    assert!((result.values[0] - 1e308).abs() < 1e293);
    assert!((result.values[1] + 1e308).abs() < 1e293);
}

#[test]
fn fixed_rules_match_credit_09_independent_reference_points() {
    let spec = CopulaSpec::student_t(4.).unwrap();
    let marginal = spec.prepare_marginal(0.005).unwrap();
    let law = spec.prepare(0.).unwrap();
    assert!(law.integrate(5, None, 100, |_| Ok([1.])).is_err());
    let result = law
        .integrate(5, Some(20), 100, |node| Ok([node.probability(marginal)?]))
        .unwrap();
    assert_eq!(result.evaluations, 100);
    assert!((result.values[0] - 0.0048739950).abs() < 1e-10);
    let gaussian = CopulaSpec::gaussian();
    let marginal = gaussian.prepare_marginal(0.0009676032).unwrap();
    let law = gaussian.prepare(1.).unwrap();
    let result = law
        .integrate(20, None, 20, |node| Ok([node.probability(marginal)?]))
        .unwrap();
    assert!((result.values[0] - 0.0019633931).abs() < 1e-10);
}

#[test]
fn deterministic_event_uses_the_inclusive_step_and_no_residual() {
    let spec = CopulaSpec::two_factor_gaussian(0.05).unwrap();
    let half = spec.prepare_marginal(0.5).unwrap();
    let node = spec.prepare(1.).unwrap().condition(&[0., 0.]).unwrap();
    assert!(node.default_event(half, None).unwrap());
    assert!(node.default_event(half, Some(0.)).is_err());
}

#[test]
fn clipped_loading_preserves_a_residual_when_the_loading_rounds_to_one() {
    // CREDIT-09: location 3/4 + (1/2)*nextDown(1/2) is 1 - 2^-55.
    // Exercise the clipping primitive with the exact location, independently
    // of how a represented correlation would invert to that location.
    let (beta, residual) = spec::loading_coefficients(0.75, 0.5, 0.5_f64.next_down()).unwrap();
    assert_eq!(beta, 1.0);
    assert_eq!(residual, 7.450_580_596_923_828e-9);
    assert_eq!(
        spec::loading_coefficients(0.75, 0.5, 0.5).unwrap(),
        (1., 0.)
    );
}

#[test]
fn calibrated_loading_matches_independent_clipped_normal_location_and_atom() {
    let spec = CopulaSpec::random_factor_loading(0.20).unwrap();
    let law = spec.prepare(0.30).unwrap();
    assert!((law.get_loading_location().unwrap() - 0.5109263521).abs() < 1e-10);
    assert!((spec.build().unwrap().tail_dependence(0.30).unwrap() - 0.0072352156).abs() < 1e-10);
    let upper = CopulaSpec::random_factor_loading(0.5)
        .unwrap()
        .prepare(1.0_f64.next_down())
        .unwrap();
    let location = upper.get_loading_location().unwrap();
    assert!(location > 4.9577453 && location < 4.9877453);
}
