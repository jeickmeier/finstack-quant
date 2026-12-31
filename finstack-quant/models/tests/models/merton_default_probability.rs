use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};

#[test]
fn terminal_probability_keeps_tiny_diffusion_and_adjacent_balance_distance() {
    let tiny = MertonModel::new(
        100.0,
        1e-200,
        100.0,
        1e-201,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let adjacent = MertonModel::new(
        100_f64.next_up(),
        1e-16,
        100.0,
        0.0,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    // Independent normal CDF values. Adjacent balances differ by 2^-46,
    // which must be taken before scaling by the barrier of 100.
    for (model, distance, probability) in [
        (tiny, 0.1, 0.460_172_162_722_971),
        (adjacent, 1.421_085_471_520_200_4, 0.077_645_956_550_080_7),
    ] {
        assert!((model.distance_to_default(1.0).unwrap() - distance).abs() < 1e-14);
        assert!((model.default_probability(1.0).unwrap() - probability).abs() < 1e-14);
    }
}

#[test]
fn active_jump_mixture_retains_subnormal_variance_widths() {
    let model = MertonModel::new(
        100.0,
        1e-200,
        100.0,
        1e-201,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        AssetDynamics::JumpDiffusion {
            jump_intensity: 1.0,
            jump_mean: 0.0,
            jump_vol: 1e-200,
            omitted_mass_budget: 1e-16,
            max_terms: 1_000_000,
        },
    )
    .unwrap();
    // Conditional on n jumps, the standardized distance is 0.1 / sqrt(1+n).
    // Offline NormalDist and Poisson(1) mixture through 39 jumps.
    let expected = 0.4691901102378508;
    assert!((model.default_probability(1.0).unwrap() - expected).abs() < 1e-14);
}

#[test]
fn default_probability_rejects_invalid_horizons() {
    let model = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    for horizon in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(model.default_probability(horizon).is_err());
        assert!(model.default_probabilities(&[1.0, horizon]).is_err());
    }
}

#[test]
fn default_probabilities_match_the_scalar_method_in_order() {
    let m = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let horizons = [5.0, 0.0, 1.0];
    let grid = m
        .default_probabilities(&horizons)
        .expect("valid model horizon");
    let scalar: Vec<f64> = horizons
        .iter()
        .map(|h| m.default_probability(*h).expect("valid model horizon"))
        .collect();
    assert_eq!(grid, scalar);
    assert!(
        m.default_probabilities(&[])
            .expect("valid model horizon")
            .is_empty()
    );
}

#[test]
fn dd_textbook_values() {
    let m = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let dd = m.distance_to_default(1.0).unwrap();
    // DD = (ln(100/80) + (0.05 - 0 - 0.02)*1) / (0.2*1) = (0.22314 + 0.03) / 0.2 = 1.2657
    assert!((dd - 1.2657).abs() < 0.01, "DD={dd}");
}

#[test]
fn pd_textbook_values() {
    let m = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let pd = m.default_probability(1.0).expect("valid model horizon");
    // PD = N(-1.2657) ~ 0.1028
    assert!((pd - 0.1028).abs() < 0.01, "PD={pd}");
}

#[test]
fn zero_vol_means_no_default_when_solvent() {
    let m = MertonModel::new(
        100.0,
        1e-10,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let pd = m.default_probability(1.0).expect("valid model horizon");
    assert!(pd < 1e-6, "Zero vol, solvent -> PD~0, got {pd}");
}

#[test]
fn pd_increases_with_vol() {
    let m_low = MertonModel::new(
        100.0,
        0.10,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let m_high = MertonModel::new(
        100.0,
        0.40,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    assert!(
        m_high
            .default_probability(1.0)
            .expect("valid model horizon")
            > m_low.default_probability(1.0).expect("valid model horizon")
    );
}

#[test]
fn pd_increases_with_leverage() {
    let m_low = MertonModel::new(
        100.0,
        0.20,
        60.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let m_high = MertonModel::new(
        100.0,
        0.20,
        95.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    assert!(
        m_high
            .default_probability(1.0)
            .expect("valid model horizon")
            > m_low.default_probability(1.0).expect("valid model horizon")
    );
}

#[test]
fn first_passage_pd_higher_than_terminal() {
    let m_term = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let m_fp = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.05,
        },
        AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    assert!(
        m_fp.default_probability(5.0).expect("valid model horizon")
            > m_term
                .default_probability(5.0)
                .expect("valid model horizon"),
        "First-passage PD should be higher than terminal PD"
    );
}

#[test]
fn first_passage_retains_reflection_when_normal_tail_underflows() {
    let model = MertonModel::new(
        122.140_275_816_016_98,
        0.01,
        100.0,
        0.05,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.25,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid low-volatility structural model");

    // d+ = -0.005, d- = 40.005, so Phi(-d-) underflows. The
    // reflection term is nevertheless 0.009965966403866: independently
    // integrate exp(-u - u²/(2*d-²))/d- over u >= 0 and multiply by
    // phi(d+), which evaluates the scaled Mills ratio without overflow.
    let expected = 0.511_960_669_494_607;
    let actual = model.default_probability(1.0).expect("valid model horizon");
    assert!(
        (actual - expected).abs() < 5e-12,
        "Black-Cox probability {actual} lost the reflection contribution"
    );
}

#[test]
fn first_passage_is_certain_when_initial_assets_breach_barrier() {
    for asset_value in [80.0, 100.0] {
        let model = MertonModel::new(
            asset_value,
            0.01,
            100.0,
            0.05,
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::GeometricBrownian,
        )
        .expect("an initially defaulted model is supported");
        assert!(
            (model.default_probability(1.0).expect("valid model horizon") - 1.0).abs()
                < f64::EPSILON
        );
    }
}

// Extreme parameter edge cases

#[test]
fn high_vol_pd_approaches_one() {
    // With very high vol and high leverage, PD should approach 1.
    let m = MertonModel::new(
        100.0,
        2.0,
        99.0,
        0.01,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let pd = m.default_probability(10.0).expect("valid model horizon");
    assert!(
        pd > 0.5,
        "High vol + high leverage PD should be > 0.5, got {pd}"
    );
}

#[test]
fn very_low_leverage_pd_near_zero() {
    // V >> B should give near-zero PD.
    let m = MertonModel::new(
        1000.0,
        0.20,
        10.0,
        0.05,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let pd = m.default_probability(1.0).expect("valid model horizon");
    assert!(pd < 1e-6, "Very low leverage PD should be ~0, got {pd}");
}

#[test]
fn first_passage_pd_bounded() {
    let m = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.05,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.02,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");

    for &t in &[0.5, 1.0, 5.0, 10.0, 30.0] {
        let pd = m.default_probability(t).expect("valid model horizon");
        assert!((0.0..=1.0).contains(&pd), "PD({t}) = {pd} out of [0, 1]");
    }
}

#[test]
fn first_passage_pd_finite_under_overflowing_power_term() {
    // P0-2: the Black-Cox first-passage term `(V/H)^(-2*mu/sigma^2) * N(d-)`
    // can overflow. With a large positive risk-neutral drift (low vol,
    // very high rate) the exponent `-2*mu/sigma^2` is a large negative
    // number; for a firm trading below its barrier `(V/H)^exponent`
    // overflows to `+inf` while `N(d-)` underflows to `0`, so the naive
    // product is `inf * 0 = NaN` which survives `clamp(0, 1)`.
    let m = MertonModel::new(
        50.0,
        0.05,
        100.0,
        3.0,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let pd = m.default_probability(1.0).expect("valid model horizon");
    assert!(
        pd.is_finite(),
        "first-passage PD must be finite (not NaN from inf*0), got {pd}"
    );
    assert!(
        (0.0..=1.0).contains(&pd),
        "first-passage PD must lie in [0, 1], got {pd}"
    );
}

#[test]
fn first_passage_pd_finite_under_large_negative_drift() {
    // The mirror case: a strongly negative drift (very high vol) drives
    // a large positive exponent; for a firm above its barrier the power
    // term overflows. PD must still be a finite, clamped value.
    let m = MertonModel::new(
        1.0e6,
        0.05,
        1.0,
        0.0,
        5.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    for &t in &[0.5, 1.0, 5.0, 30.0] {
        let pd = m.default_probability(t).expect("valid model horizon");
        assert!(
            pd.is_finite() && (0.0..=1.0).contains(&pd),
            "first-passage PD({t}) must be finite in [0, 1], got {pd}"
        );
    }
}

#[test]
fn first_passage_higher_barrier_growth_higher_pd() {
    // Higher barrier growth rate should produce higher PD at any given horizon,
    // since the default barrier rises faster.
    let m_low = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.05,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let m_high = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.05,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.05,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");

    let pd_low = m_low.default_probability(5.0).expect("valid model horizon");
    let pd_high = m_high
        .default_probability(5.0)
        .expect("valid model horizon");
    assert!(
        pd_high > pd_low,
        "Higher barrier growth should increase PD: g=0 -> {pd_low}, g=0.05 -> {pd_high}"
    );
}

/// Regression test for the Black-Cox first-passage reflection-term sign.
///
/// When the risk-neutral log-drift mu = r - q - 0.5*sigma^2 is exactly 0,
/// d_plus == d_minus == d = ln(V/H) / (sigma*sqrt(T)), so the correct
/// Black-Cox formula collapses to:
///
///   PD = N(-d) + (V/H)^0 * N(-d) = 2*N(-d)
///
/// With the original buggy code (N(+d_minus) instead of N(-d_minus)) the
/// reflection term becomes N(d) = 1 - N(-d), yielding PD = 1.0 — certain
/// default for a healthy, well-capitalised firm.
#[test]
fn first_passage_zero_drift_reflection_sign() {
    // Parameters chosen so mu = r - q - 0.5*sigma^2 = 0 exactly.
    // r = 0.5 * sigma^2, q = 0.0, sigma = 0.2  =>  r = 0.02.
    let sigma: f64 = 0.2;
    let r = 0.02;
    let t = 3.0_f64;
    let v = 120.0_f64;
    let b = 100.0_f64;

    let model = MertonModel::new(
        v,
        sigma,
        b,
        r,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid model");

    let pd = model.default_probability(t).expect("valid model horizon");

    // When mu = 0, H = B (no barrier growth), d = ln(V/B) / (sigma*sqrt(T)).
    let expected = 0.5986679736904654; // Offline NormalDist reflection law.
    assert!(
        (pd - expected).abs() < 1e-10,
        "Black-Cox zero-drift PD should be 2*N(-d) = {expected:.10}, got {pd:.10}"
    );
    assert!(
        pd < 1.0,
        "Healthy firm (V > B) with zero drift must have PD < 1.0, got {pd}"
    );
}

#[test]
fn first_passage_nonzero_drift_reflection_sign() {
    // Parameters chosen so mu = r - q - 0.5*sigma^2 != 0.
    // r = 0.05, q = 0.01, sigma = 0.20  =>  mu = 0.05 - 0.01 - 0.02 = 0.02 (positive drift).
    let sigma: f64 = 0.20;
    let r = 0.05_f64;
    let q = 0.01_f64;
    let t = 3.0_f64;
    let v = 120.0_f64;
    let b = 100.0_f64;

    let model = MertonModel::new(
        v,
        sigma,
        b,
        r,
        q,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid model");

    let pd = model.default_probability(t).expect("valid model horizon");

    // Closed-form reference (mu != 0, barrier_growth_rate = 0 => H = B).
    let expected = 0.5437814669626494; // Offline NormalDist reflection law.
    assert!(
        (pd - expected).abs() < 1e-10,
        "Black-Cox non-zero-drift PD should be {expected:.10}, got {pd:.10}"
    );
    assert!(
        pd < 1.0,
        "Healthy firm (V > B) with positive drift must have PD < 1.0, got {pd}"
    );
}

// Physical measure (Moody's KMV / EDF)

#[test]
fn physical_dd_matches_risk_neutral_dd_at_the_risk_free_rate() {
    let m = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let physical = m
        .distance_to_default_with_drift(0.04, 3.0)
        .expect("supported");
    assert!((physical - m.distance_to_default(3.0).unwrap()).abs() < 1e-12);
}

#[test]
fn physical_pd_below_risk_neutral_pd_for_a_positive_risk_premium() {
    let m = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let edf = m
        .default_probability_with_drift(0.11, 5.0)
        .expect("supported");
    assert!(
        edf < m.default_probability(5.0).expect("valid model horizon"),
        "EDF {edf} must be below the risk-neutral PD {}",
        m.default_probability(5.0).expect("valid model horizon")
    );
    assert!(edf > 0.0);
}

#[test]
fn physical_measure_rejects_credit_grades() {
    let m = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, 0.40).expect("cg");
    assert!(m.distance_to_default_with_drift(0.09, 1.0).is_err());
    assert!(m.default_probability_with_drift(0.09, 1.0).is_err());
}

#[test]
fn kmv_default_point_is_short_term_plus_half_long_term_debt() {
    let dp = MertonModel::kmv_default_point(40.0, 120.0).expect("valid");
    assert!((dp - 100.0).abs() < 1e-12);
    assert!(MertonModel::kmv_default_point(-1.0, 10.0).is_err());
    assert!(MertonModel::kmv_default_point(0.0, 0.0).is_err());
}

#[test]
fn kmv_edf_workflow_produces_a_plausible_one_year_default_rate() {
    // Textbook KMV setup: equity inversion for (V, sigma_V), the
    // short-term-plus-half-long-term default point, then a physical drift.
    let default_point = MertonModel::kmv_default_point(30.0, 60.0).expect("valid");
    let m = MertonModel::from_equity(
        120.0,
        0.40,
        default_point,
        0.04,
        0.0,
        1.0,
        finstack_quant_models::credit::MertonEquityControls {
            max_iterations: 100,
            value_rel_tol: 1e-11,
            vol_rel_tol: 1e-11,
        },
    )
    .expect("kmv inversion")
    .0;
    let dd = m
        .distance_to_default_with_drift(0.09, 1.0)
        .expect("supported");
    let edf = m
        .default_probability_with_drift(0.09, 1.0)
        .expect("supported");
    assert!(dd > 0.0, "a solvent firm should have positive DD, got {dd}");
    // Independent QuantLib BlackCalculator equity and delta inversion.
    assert!((dd - 4.215205313130878).abs() < 1e-8);
    assert!((edf - 0.000012477552760099541).abs() < 1e-12);
}

#[test]
fn credit_grades_survival_ignores_the_risk_free_rate() {
    // The CreditGrades process is driftless, so the rate must not move PD.
    let low = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.00, 0.30, 0.40).expect("cg");
    let high = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.20, 0.30, 0.40).expect("cg");
    assert!(
        (low.default_probability(5.0).expect("valid model horizon")
            - high.default_probability(5.0).expect("valid model horizon"))
        .abs()
            < 1e-15
    );
}

#[test]
fn credit_grades_retains_origin_default_mass_and_subnormal_horizon() {
    let model = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, 0.40).unwrap();
    // Credit record 04 origin example, evaluated in 65-digit Decimal with
    // the Gaussian erf series. The 1e-320 year change is below binary64
    // precision; the tolerance covers rounding of the Gaussian terms.
    let expected = 0.036_151_774_919_192_28;
    let pd = model.default_probabilities(&[0.0, 1e-320]).unwrap();
    for actual in pd {
        assert!((actual - expected).abs() < 1e-15);
    }
    assert!(model.default_probabilities(&[0.0, -1e-320]).is_err());
}

#[test]
fn credit_grades_zero_uncertainty_includes_initial_barrier_touch() {
    let model = MertonModel::new(
        80.0,
        0.5,
        80.0,
        0.04,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::CreditGrades {
            barrier_uncertainty: 0.0,
            mean_recovery: 0.40,
        },
    )
    .unwrap();
    assert_eq!(
        model.default_probabilities(&[0.0, 1.0]).unwrap(),
        [1.0, 1.0]
    );
    assert!(model.implied_spread(1.0, 0.0).is_err());
    assert!(
        model
            .cds_proxy_spread(
                1.0,
                0.40,
                4,
                finstack_quant_models::credit::SurvivalBasis::Unconditional
            )
            .is_err()
    );
}

#[test]
fn credit_grades_checks_shifted_distance_and_preserves_the_scaled_reflection_tail() {
    let at_origin = |assets, uncertainty| {
        MertonModel::new(
            assets,
            0.25,
            1.0,
            0.04,
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::CreditGrades {
                barrier_uncertainty: uncertainty,
                mean_recovery: 0.40,
            },
        )
    };
    assert!(at_origin(0.5, 0.3).is_err());
    // The fitted shifted distance can be positive even with V < B.
    // Reference from the 65-digit Decimal Gaussian erf series.
    let pd = at_origin(0.95, 0.3)
        .unwrap()
        .default_probability(0.0)
        .unwrap();
    assert!((pd - 0.913_878_157_280_369_9).abs() < 1e-15);
    // Φ(-15) + exp(900)Φ(-45) using an independent Decimal Mills expansion.
    // Both the isolated multiplier and the 45-sigma CDF are outside range.
    let pd = at_origin(1.0, 30.0)
        .unwrap()
        .default_probability(0.0)
        .unwrap();
    assert!((pd - 4.899_406_726_321_506e-51).abs() < 3e-64);
}

/// Black-Cox (1976) growing-barrier regression .
///
/// With V=120, B=80, sigma=0.25, r=0.06, q=0.01, g=0.03, T=5:
///   mu = 0.06 - 0.01 - 0.03125 = 0.01875, nu = mu - g = -0.01125,
///   x0 = ln(1.5) = 0.4054651,
///   d_plus  = (x0 + nu*T)/(sigma*sqrt(T)) =  0.624694,
///   d_minus = (x0 - nu*T)/(sigma*sqrt(T)) =  0.825941,
///   PD = N(-0.624694) + e^{0.1459674} * N(-0.825941) = 0.502635.
#[test]
fn first_passage_growing_barrier_matches_black_cox_1976() {
    let m = MertonModel::new(
        120.0,
        0.25,
        80.0,
        0.06,
        0.01,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.03,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");

    let pd = m.default_probability(5.0).expect("valid model horizon");
    let expected = 0.502635;
    assert!(
        (pd - expected).abs() < 1e-3,
        "growing-barrier Black-Cox PD should be ~{expected}, got {pd}"
    );
}

/// A growing barrier B*e^{g t} only shifts the drift of the distance
/// process: PD(V, B, sigma, r, q, g) == PD(V, B, sigma, r - g, q, 0)
/// exactly. The pre-M4 formula violated this invariance for g != 0.
#[test]
fn first_passage_growing_barrier_equals_drift_shifted_flat_barrier() {
    let (v, sigma, b, r, q, g) = (120.0, 0.25, 80.0, 0.06, 0.01, 0.03);
    let m_growing = MertonModel::new(
        v,
        sigma,
        b,
        r,
        q,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: g,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let m_shifted = MertonModel::new(
        v,
        sigma,
        b,
        r - g,
        q,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid");

    for horizon in [0.5, 1.0, 3.0, 5.0, 10.0] {
        let pd_g = m_growing
            .default_probability(horizon)
            .expect("valid model horizon");
        let pd_s = m_shifted
            .default_probability(horizon)
            .expect("valid model horizon");
        assert!(
            (pd_g - pd_s).abs() < 1e-12,
            "growing-barrier PD must equal drift-shifted flat-barrier PD at T={horizon}: \
                 {pd_g} vs {pd_s}"
        );
    }
}

#[test]
fn jump_budget_bounds_absolute_mass_without_rescaling_weights() {
    let model = |omitted_mass_budget, max_terms| {
        MertonModel::new(
            100.0,
            0.2,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 1.0,
                jump_mean: -0.2,
                jump_vol: 0.1,
                omitted_mass_budget,
                max_terms,
            },
        )
    };
    let resolved = model(0.1, 20).unwrap();
    // Offline Decimal(80): ln(1 - 2.5/e) for Poisson(1). Python NormalDist
    // evaluated on the first three conditional normals, without renormalization.
    let (count, log_tail) = resolved.jump_truncation(1.0).unwrap().unwrap();
    assert_eq!(count, 3);
    assert!((log_tail + 2.5219682600314).abs() < 1e-13);
    assert!((resolved.default_probability(1.0).unwrap() - 0.14443285595395364).abs() < 1e-13);
    assert!(resolved.distance_to_default(1.0).is_err());
    assert_eq!(resolved.jump_truncation(0.0).unwrap(), None);
    let exhausted = model(0.1, 2).unwrap();
    assert!(exhausted.default_probability(1.0).is_err());
    assert!(exhausted.debt_spread(1.0).is_err());
    for (budget, terms) in [
        (0.0, 5),
        (0.5, 5),
        (f64::NAN, 5),
        (0.1, 0),
        (0.1, 1_000_001),
    ] {
        assert!(model(budget, terms).is_err());
    }
}

#[test]
fn initial_touch_depends_on_the_monitoring_law() {
    let model = |barrier| {
        MertonModel::new(
            100.0,
            0.5,
            100.0,
            0.125,
            0.0,
            barrier,
            AssetDynamics::GeometricBrownian,
        )
        .unwrap()
    };
    let terminal = model(MertonBarrierType::Terminal);
    let first = model(MertonBarrierType::FirstPassage {
        barrier_growth_rate: 0.0,
    });
    // Zero log drift with equal initial balances leaves the terminal median at the barrier.
    assert_eq!(
        terminal.default_probabilities(&[1.0, 0.0, 1.0]).unwrap(),
        vec![0.5, 1.0, 0.5]
    );
    assert_eq!(
        first.default_probabilities(&[1.0, 0.0]).unwrap(),
        vec![1.0, 1.0]
    );
    assert!(first.distance_to_default(1.0).is_err());
    assert!(terminal.distance_to_default(0.0).is_err());
}
