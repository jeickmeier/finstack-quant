use super::super::{AssetDynamics, MertonBarrierType, MertonModel};

#[test]
fn large_poisson_mean_preserves_probability_mass_for_tiny_active_jumps() {
    let diffusion = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        crate::credit::MertonBarrierType::Terminal,
        crate::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid diffusion");
    // Independent standard normal and QuantLib put references at one year.
    // With 1e-20 log jumps, even 1,000 jumps shift the log asset by only
    // 1e-17 before compensation, below binary64 resolution here.
    let pd = 0.102_807_074_402_666_75;
    let spread = 0.009_071_299_585_963_966;
    assert!((diffusion.default_probability(1.0).unwrap() - pd).abs() < 2e-12);
    assert!((diffusion.debt_spread(1.0).unwrap() - spread).abs() < 2e-12);
    // Offline Decimal(80) upper tails place each explicit budget strictly
    // between the two adjacent cutoffs, retaining every published weight.
    for (intensity, omitted_mass_budget, weights) in [
        (700.0, 1.38e-21, include_str!("poisson_700.csv")),
        (746.0, 1.04e-21, include_str!("poisson_746.csv")),
        (1000.0, 5.97e-22, include_str!("poisson_1000.csv")),
    ] {
        let jump_model = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: intensity,
                jump_mean: 1e-20,
                jump_vol: 0.0,
                omitted_mass_budget,
                max_terms: 1_000_000,
            },
        )
        .expect("valid jump model");
        // All weights through the ten-standard-deviation cutoff, evaluated
        // offline with 60-digit Decimal powers and exact integer factorials.
        // Retain the 2e-12 mass accuracy on every component, allowing one
        // subnormal step when the small-count tail underflows.
        let components = jump_model.terminal_log_components(0.05, 1.0).unwrap();
        assert_eq!(components.len(), weights.lines().count());
        for (n, ((weight, _, _), field)) in components.iter().zip(weights.lines()).enumerate() {
            let weight = weight.to_f64().expect("represented weight");
            let expected = field.parse::<f64>().expect("Poisson probability");
            assert!(
                (weight - expected).abs() <= 2e-12 * expected + f64::from_bits(1),
                "intensity {intensity}, {n} jumps: {weight} vs {expected}"
            );
        }
        assert!((jump_model.default_probability(1.0).unwrap() - pd).abs() < 2e-12);
        assert!((jump_model.debt_spread(1.0).unwrap() - spread).abs() < 2e-12);
    }
}

// Jump-diffusion default probability

fn jump_diffusion_model(jump_mean: f64) -> MertonModel {
    MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::JumpDiffusion {
            jump_intensity: 0.5,
            jump_mean,
            jump_vol: 0.15,
            omitted_mass_budget: 1e-16,
            max_terms: 1_000_000,
        },
    )
    .expect("valid")
}

#[test]
fn jump_diffusion_pd_matches_monte_carlo() {
    let m = jump_diffusion_model(-0.30);
    let analytic = m.default_probability(2.0).expect("valid model horizon");

    let paths = m
        .simulate_paths(200_000, 200, 2.0, 7, 0, true)
        .expect("paths");
    // Offline Poisson(1) Gaussian mixture through 39 jumps. Check the
    // quantiles at the same +/- 0.005 sampling limits around the target.
    assert!((analytic - 0.2709902454179288).abs() < 1e-12);
    let mut values = paths.terminal_values();
    use finstack_quant_core::math::stats::quantile;
    assert!(
        quantile(&mut values, 0.2659902454179288)
            .unwrap()
            .expect("nonempty")
            < 80.0
    );
    assert!(
        quantile(&mut values, 0.2759902454179288)
            .unwrap()
            .expect("nonempty")
            > 80.0
    );
}

#[test]
fn jump_diffusion_pd_exceeds_diffusion_only_pd() {
    // Downward jumps add left-tail mass that a pure diffusion of the same
    // sigma cannot produce.
    let jd = jump_diffusion_model(-0.30);
    let gbm = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        crate::credit::MertonBarrierType::Terminal,
        crate::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    assert!((jd.default_probability(2.0).unwrap() - 0.2709902454179288).abs() < 1e-12);
    assert!((gbm.default_probability(2.0).unwrap() - 0.15839802446828508).abs() < 1e-12);
}

#[test]
fn jump_diffusion_pd_collapses_to_gbm_without_jumps() {
    let jd = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::JumpDiffusion {
            jump_intensity: 0.0,
            jump_mean: -0.30,
            jump_vol: 0.15,
            omitted_mass_budget: 1e-16,
            max_terms: 1_000_000,
        },
    )
    .expect("valid");
    let gbm = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        crate::credit::MertonBarrierType::Terminal,
        crate::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    // Three-year terminal lognormal probability from the standard normal CDF.
    for model in [&jd, &gbm] {
        assert!((model.default_probability(3.0).unwrap() - 0.183_006_299_356_421_38).abs() < 1e-12);
    }
}
