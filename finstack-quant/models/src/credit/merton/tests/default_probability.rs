use super::super::{AssetDynamics, MertonBarrierType, MertonModel};

#[test]
fn large_poisson_mean_preserves_probability_mass_for_tiny_active_jumps() {
    let diffusion =
        MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid diffusion");
    for intensity in [700.0, 746.0, 1000.0] {
        let jump_model = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            Some(0.0),
            Some(MertonBarrierType::Terminal),
            Some(AssetDynamics::JumpDiffusion {
                jump_intensity: intensity,
                jump_mean: 1e-20,
                jump_vol: 0.0,
            }),
        )
        .expect("valid jump model");
        let mass: f64 = jump_model
            .terminal_log_components(jump_model.log_drift(0.05).unwrap(), 1.0)
            .unwrap()
            .iter()
            .map(|(weight, _, _)| weight)
            .sum();
        assert!(
            (mass - 1.0).abs() < 2e-12,
            "intensity {intensity}: mass {mass}"
        );
        assert!(
            (jump_model
                .default_probability(1.0)
                .expect("valid model horizon")
                - diffusion
                    .default_probability(1.0)
                    .expect("valid model horizon"))
            .abs()
                < 2e-12
        );
        assert!(
            (jump_model.debt_spread(1.0).expect("jump debt spread")
                - diffusion.debt_spread(1.0).expect("diffusion debt spread"))
            .abs()
                < 2e-12
        );
    }
}

// Jump-diffusion default probability

fn jump_diffusion_model(jump_mean: f64) -> MertonModel {
    MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        Some(0.0),
        Some(MertonBarrierType::Terminal),
        Some(AssetDynamics::JumpDiffusion {
            jump_intensity: 0.5,
            jump_mean,
            jump_vol: 0.15,
        }),
    )
    .expect("valid")
}

#[test]
fn jump_diffusion_pd_matches_monte_carlo() {
    let m = jump_diffusion_model(-0.30);
    let analytic = m.default_probability(2.0).expect("valid model horizon");

    let paths = m.simulate_paths(200_000, 200, 2.0, 7, true).expect("paths");
    let defaults = paths
        .iter_paths()
        .filter(|p| *p.last().expect("non-empty") < m.debt_barrier())
        .count();
    let empirical = defaults as f64 / paths.num_paths as f64;

    assert!(
        (analytic - empirical).abs() < 0.005,
        "Merton-1976 mixture PD {analytic} should match simulated terminal PD {empirical}"
    );
}

#[test]
fn jump_diffusion_pd_exceeds_diffusion_only_pd() {
    // Downward jumps add left-tail mass that a pure diffusion of the same
    // sigma cannot produce.
    let jd = jump_diffusion_model(-0.30);
    let gbm = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid");
    assert!(
        jd.default_probability(2.0).expect("valid model horizon")
            > gbm.default_probability(2.0).expect("valid model horizon") * 1.5,
        "jump PD {} should materially exceed GBM PD {}",
        jd.default_probability(2.0).expect("valid model horizon"),
        gbm.default_probability(2.0).expect("valid model horizon")
    );
}

#[test]
fn jump_diffusion_pd_collapses_to_gbm_without_jumps() {
    let jd = MertonModel::new(
        100.0,
        0.20,
        80.0,
        0.05,
        Some(0.0),
        Some(MertonBarrierType::Terminal),
        Some(AssetDynamics::JumpDiffusion {
            jump_intensity: 0.0,
            jump_mean: -0.30,
            jump_vol: 0.15,
        }),
    )
    .expect("valid");
    let gbm = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None).expect("valid");
    assert!(
        (jd.default_probability(3.0).expect("valid model horizon")
            - gbm.default_probability(3.0).expect("valid model horizon"))
        .abs()
            < 1e-12
    );
}
