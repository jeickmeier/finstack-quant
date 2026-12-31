use super::super::super::process::heston::HestonProcess;
use super::*;
use crate::monte_carlo::process::heston::HestonProcessParams;
use crate::monte_carlo::{
    engine::{McEngine, McEngineConfig, McPricingInputs},
    payoff::vanilla::Forward,
    rng::philox::PhiloxRng,
};
use finstack_quant_core::currency::Currency;

#[test]
fn payoff_sees_the_full_qe_cell_variance_in_plain_paired_and_captured_paths() {
    use crate::monte_carlo::payoff::barrier::{
        BarrierBridge, BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
    };
    use crate::monte_carlo::traits::ProcessMetadata;
    use crate::types::OptionType;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use finstack_quant_core::types::BarrierType;

    // Andersen (2008) QE-M, original quadratic/exponential forms, evaluated
    // in Python with erfc and Random123 Philox4x32-10 streams 0..7. Continuous
    // up-and-out survival uses the log-Brownian bridge conditional law.

    let grid = TimeGrid::from_times(vec![0.0, 0.125, 0.7, 1.0]).unwrap();
    let rng = PhiloxRng::with_stream(42, 0);
    let scheme = QeHeston::new();
    for (sigma, cells, plain_price, paired_price) in [
        (
            0.,
            [
                0.013847968677143805,
                0.044288152765191935,
                0.01645046722819975,
            ],
            3.8860913758230797,
            3.1663977041392393,
        ),
        (
            0.6,
            [
                0.01742375658724679,
                0.04633988552886252,
                0.0069426696410508715,
            ],
            7.183932459930613,
            9.127661816418168,
        ),
    ] {
        let process = HestonProcess::new(
            HestonProcessParams::new(0.03, 0.01, 2.0, 0.04, sigma, -0.7, 0.12).unwrap(),
        );
        let mut state = [100., 0.12];
        let shocks = [
            [-0.60765105393352, 0.9461447819697145],
            [-0.5995598696276104, -0.9230151427573763],
            [-1.0808154976343711, 1.0261796967639814],
        ];
        for (index, (&z, expected)) in shocks.iter().zip(cells).enumerate() {
            let interval = StepInterval {
                index,
                t: grid.get_time(index).unwrap(),
                dt: grid.get_dt(index).unwrap(),
            };
            let mut node = PathState::new(index + 1, grid.get_time(index + 1).unwrap());
            scheme
                .step_at_with_state(interval, &process, &mut state, &z, &mut [], &mut node)
                .unwrap();
            let cell = node.get(StateKey::HestonIntegratedVariance);
            assert!((cell.unwrap() - expected).abs() < 1e-14);
        }
        let payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 90.,
            barrier: 130.,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            notional: 1.,
            rebate: None,
            maturity_step: 3,
            bridge: BarrierBridge::Heston,
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        let inputs = || McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &scheme,
            initial_state: &[100.0, 0.12],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        let config = McEngineConfig::new(8, grid.clone(), false, false);
        let plain = McEngine::new(config.clone()).price(inputs()).unwrap();
        let paired = McEngine::new(config.clone().antithetic(true))
            .price(inputs())
            .unwrap();
        assert!(
            (plain.estimate.mean.amount() - plain_price).abs() < 1e-11,
            "{sigma} plain {:?}",
            plain.estimate.mean
        );
        assert!(
            (paired.estimate.mean.amount() - paired_price).abs() < 1e-11,
            "{sigma} paired {:?}",
            paired.estimate.mean
        );
        let captured = McEngine::new(
            config
                .capture(crate::capture::PathRequest::all())
                .process_params(process.metadata()),
        )
        .price(inputs())
        .unwrap();
        assert_eq!(captured.estimate.mean, plain.estimate.mean);
        for path in captured.capture.unwrap().paths.unwrap().paths {
            assert_eq!(path.states.len(), 2 * path.times.len());
        }
    }
}

#[test]
fn invalid_cell_does_not_publish_a_variance_or_mutate_the_state() {
    let process = HestonProcess::new(
        HestonProcessParams::new(0.03, 0.01, 2.0, 0.04, 0.3, -0.7, 0.12).unwrap(),
    );
    for dt in [0.0, -0.25, f64::NAN, f64::INFINITY] {
        let mut state = [100.0, 0.12];
        let mut node = PathState::new(1, dt);
        let interval = StepInterval {
            index: 0,
            t: 0.0,
            dt,
        };
        assert!(
            QeHeston::new()
                .step_at_with_state(
                    interval,
                    &process,
                    &mut state,
                    &[0.0; 2],
                    &mut [],
                    &mut node
                )
                .is_err()
        );
        assert_eq!(node.get(StateKey::HestonIntegratedVariance), None);
        assert_eq!(state, [100.0, 0.12]);
    }
}

#[test]
fn test_qe_heston_variance_positive() {
    let qe = QeHeston::new();
    let params = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid");

    let process = HestonProcess::new(params);
    for (z, expected) in [
        (-3., 0.023972596260097585),
        (-1., 0.03406774312231604),
        (0., 0.039778829138356314),
        (1., 0.04593225687768396),
        (3., 0.05956613752620135),
    ] {
        let mut x = [100., 0.04];
        qe.step(&process, 0., 0.01, &mut x, &[0., z], &mut [])
            .unwrap();
        assert!((x[1] - expected).abs() < 1e-14);
    }
}

#[test]
fn test_qe_heston_mean_reversion() {
    let qe = QeHeston::new();
    let params = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.1, -0.5, 0.04).expect("valid");

    let process = HestonProcess::new(params);
    for (v, expected) in [(0.08, 0.07253361575920583), (0.02, 0.023432783683194444)] {
        let mut x = [100., v];
        qe.step(&process, 0., 0.1, &mut x, &[0., 0.], &mut [])
            .unwrap();
        assert!((x[1] - expected).abs() < 1e-14);
    }
}

#[test]
fn test_qe_heston_step() {
    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let qe = QeHeston::new();

    let mut x = vec![100.0, 0.04];
    let z = vec![0.0, 0.0]; // No shocks
    let mut work = vec![];

    qe.step(&heston, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    assert!(x[0] > 0.0);
    assert!(x[1] >= 0.0);

    // With zero shocks and v=theta, variance should stay near theta
    assert!((x[1] - 0.04).abs() < 0.01);
}

#[test]
fn test_qe_heston_correlated_shocks() {
    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let qe = QeHeston::new();

    // Negative variance shock should (with neg correlation) give positive spot shock
    let mut x1 = vec![100.0, 0.04];
    let z_neg_var = vec![0.0, -1.0]; // Negative variance shock
    let mut work = vec![];

    qe.step(&heston, 0.0, 0.01, &mut x1, &z_neg_var, &mut work)
        .expect("valid simulation step");

    // With ρ=-0.7, a negative variance shock contributes positively to spot.
    assert!(x1[0] > 0.0);
    assert!(x1[1] >= 0.0);
}

#[test]
fn test_integrated_variance_bounds() {
    let v_t = 0.04;
    let v_next = 0.05;
    let dt = 0.1;

    let int_var = QeHeston::integrated_variance(v_t, v_next, dt);

    // Integrated variance should be between v_t * dt and v_next * dt
    let lower = 0.004;
    let upper = 0.005;
    assert!(
        int_var >= lower && int_var <= upper,
        "Integrated variance {} out of bounds [{}, {}]",
        int_var,
        lower,
        upper
    );

    let midpoint = 0.0045;
    assert!(
        (int_var - midpoint).abs() < 1e-12,
        "Integrated variance should equal midpoint: got {} vs {}",
        int_var,
        midpoint
    );
}

#[test]
fn test_integrated_variance_symmetric() {
    let v = 0.04;
    let dt = 0.1;

    let int_var = QeHeston::integrated_variance(v, v, dt);
    let expected = 0.004;

    assert!(
        (int_var - expected).abs() < 1e-12,
        "When v_t == v_next, integrated variance should equal v*dt: {} vs {}",
        int_var,
        expected
    );
}

#[test]
fn integrated_variance_preserves_representable_extremes() {
    let tiny = f64::from_bits(1);
    assert_eq!(QeHeston::integrated_variance(tiny, 0., 2.), tiny);
    for (v, dt, expected) in [(1., tiny, tiny), (tiny, 1., tiny), (f64::MAX, 1., f64::MAX)] {
        assert_eq!(QeHeston::integrated_variance(v, v, dt), expected);
    }
}

#[test]
fn test_integrated_variance_various_dt() {
    let v_t = 0.04;
    let v_next = 0.05;

    for (dt, midpoint) in [
        (0.001, 0.000045),
        (0.01, 0.00045),
        (0.1, 0.0045),
        (0.25, 0.01125),
        (1., 0.045),
    ] {
        let int_var = QeHeston::integrated_variance(v_t, v_next, dt);

        assert!(
            (int_var - midpoint).abs() < 1e-12,
            "Integrated variance should equal midpoint for dt={}: got {} vs {}",
            dt,
            int_var,
            midpoint
        );
    }
}

#[test]
fn fixed_quadratic_regime_draws() {
    let qe = QeHeston::new();
    let params = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid");

    let process = HestonProcess::new(params);
    for (z, expected) in [
        (-2., 0.011669534773514595),
        (0., 0.03810044646347386),
        (2., 0.07972778644564225),
    ] {
        let mut x = [100., 0.04];
        qe.step(&process, 0., 0.1, &mut x, &[0., z], &mut [])
            .unwrap();
        assert!((x[1] - expected).abs() < 1e-14);
    }
}

#[test]
fn test_qe_heston_spot_update_uses_k0_star_correction() {
    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        0.03, 0.01, 1.7, 0.04, 0.6, -0.4, 0.05,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let qe = QeHeston::new();
    let dt = 0.1;
    let mut x = vec![100.0, 0.05];
    let z = vec![0.3, -0.2];
    let mut work = vec![];

    // Andersen §4.2, uncentered MGF (Python math).
    let expected_spot = 102.92732141277466;

    qe.step(&heston, 0.0, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");
    assert!((x[1] - 0.03292561243298716).abs() < 1e-14);
    assert!(
        (x[0] - expected_spot).abs() < 1e-12,
        "expected spot {} but got {}",
        expected_spot,
        x[0]
    );
}

/// One-step exact martingale property of the K0* correction: for a fixed
/// `v_t`, `E[S_{t+Δt}/S_t] = e^{(r−q)Δt}` holds exactly (up to MC noise)
/// even at a coarse Δt with high σ_v and strong ρ — the regime where the
/// plain Itô-compensated QE drift is visibly biased.
#[test]
fn k0_star_one_step_martingale() {
    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        0.05, 0.0, 0.5, 0.04, 1.0, -0.9, 0.04,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let engine = McEngine::new(McEngineConfig::uniform(400_000, 0.25, 1, false, false).unwrap());
    let estimate = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(0xA11D_0001, 0),
            process: &heston,
            disc: &QeHeston::new(),
            initial_state: &[1., 0.04],
            payoff: &Forward::new(0., 1., 1).expect("valid payoff"),
            currency: Currency::USD,
            discount_factor: 1.,
        })
        .expect("QE-M forward")
        .estimate;
    let mean = estimate.mean.amount();
    let se = estimate.stderr.unwrap();
    let target = 1.0125784515406344; // 5% continuous carry, Python math.
    assert!(
        (mean - target).abs() < 4.0 * se,
        "one-step E[S]={mean} must equal {target} within 4·SE={:.2e}",
        4.0 * se
    );
}

/// Multi-step martingale test (Andersen §4.2): `E[S_T] = S_0·e^{(r−q)T}`
/// within MC error at high σ_v and strong negative ρ, where plain QE
/// (analytic drift, no K0*) drifts measurably.
#[test]
fn k0_star_multi_step_martingale_at_high_vol_of_vol() {
    let r = 0.05;
    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        r, 0.0, 0.5, 0.04, 1.0, -0.9, 0.04,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let engine = McEngine::new(McEngineConfig::uniform(200_000, 1., 12, false, false).unwrap());
    let estimate = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(0xA11D_0002, 0),
            process: &heston,
            disc: &QeHeston::new(),
            initial_state: &[1., 0.04],
            payoff: &Forward::new(0., 1., 12).expect("valid payoff"),
            currency: Currency::USD,
            discount_factor: 1.,
        })
        .expect("QE-M forward")
        .estimate;
    let mean = estimate.mean.amount();
    let se = estimate.stderr.unwrap();
    let target = 1.0512710963760241; // 5% continuous carry, Python math.
    assert!(
        (mean - target).abs() < 4.0 * se,
        "E[S_T]={mean} must equal S_0·e^{{rT}}={target} within 4·SE={:.2e}",
        4.0 * se
    );
}

#[test]
fn test_qe_heston_rejects_invalid_correlation() {
    assert!(
        HestonProcessParams::new(0.03, 0.01, 1.5, 0.04, 1.0e-16, 1.000000000001, 0.04).is_err()
    );
}

#[test]
fn centered_leverage_survives_underflow_and_vanishing_variance_noise() {
    for (rate, sigma, kappa, theta, v, dt, z, target) in [
        (0., 1e-100, 1., 0.04, 0.04, 1., [0., 1.], 85.40102373),
        (
            0.03,
            0.,
            std::f64::consts::LN_2,
            0.08,
            0.,
            1.,
            [1., 0.],
            118.31254484,
        ),
    ] {
        let process = HestonProcess::new(
            HestonProcessParams::new(rate, 0.0, kappa, theta, sigma, -0.7, v).unwrap(),
        );
        let mut state = [100.0, v];
        QeHeston::new()
            .step(&process, 0.0, dt, &mut state, &z, &mut [])
            .unwrap();
        assert!((state[0] - target).abs() < 2e-8, "{state:?}");
    }
}

#[test]
fn divergent_stock_moment_is_a_pricing_error() {
    let p =
        HestonProcess::new(HestonProcessParams::new(0.0, 0.0, 1.0, 1.0, 1.0, 0.9, 1.0).unwrap());
    assert!(
        QeHeston::new()
            .step(&p, 0.0, 12.0, &mut [100.0, 1.0], &[0.0; 2], &mut [])
            .is_err()
    );
}

#[test]
fn prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change() {
    use crate::monte_carlo::process::gbm::DriftSchedule;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use std::sync::Arc;

    // Include an interval where `t + (t_next - t) != t_next` by 1 ULP to verify exact bit-identity.
    let grid = TimeGrid::from_times(vec![0.0, 0.381887309488307, 0.8920253619671504, 1.5])
        .expect("non-uniform grid");
    let proc_a = HestonProcess::new(
        HestonProcessParams::new(0.05, 0.01, 8.0, 0.04, 0.6, -0.7, 0.12).expect("valid"),
    );
    let sched = Arc::new(
        DriftSchedule::new(vec![0.0, 0.5, 1.0, 1.5], vec![0.0, 0.01, 0.04, 0.09])
            .expect("valid schedule"),
    );
    let proc_sched = proc_a.clone().with_drift_schedule(sched);
    let proc_b = HestonProcess::new(
        HestonProcessParams::new(0.09, 0.0, 2.0, 0.09, 0.4, -0.3, 0.08).expect("valid"),
    );

    let shocks = [[0.8, -0.5], [-1.1, 1.3], [0.4, -0.9]];
    for proc_ref in [&proc_a, &proc_sched] {
        let direct = QeHeston::new();
        let mut prepared = QeHeston::new();
        prepared.prepare(proc_ref, &grid);

        let mut x_prep = [100.0, 0.12];
        let mut x_dir = x_prep;
        for (index, &z) in shocks.iter().enumerate() {
            let iv = StepInterval {
                index,
                t: grid.get_time(index).unwrap(),
                dt: grid.get_dt(index).unwrap(),
            };
            prepared
                .step_at(iv, proc_ref, &mut x_prep, &z, &mut [])
                .expect("prepared step_at");
            direct
                .step(proc_ref, iv.t, iv.dt, &mut x_dir, &z, &mut [])
                .expect("direct step");
            assert_eq!(x_prep[0].to_bits(), x_dir[0].to_bits());
            assert_eq!(x_prep[1].to_bits(), x_dir[1].to_bits());
        }
    }

    let mut prepared = QeHeston::new();
    prepared.prepare(&proc_a, &grid);
    let iv0 = StepInterval {
        index: 0,
        t: grid.get_time(0).unwrap(),
        dt: grid.get_dt(0).unwrap(),
    };

    // 1. Different HestonProcess and with_drift_schedule must invalidate cache.
    let direct_trap = QeHeston::new();
    for swapped in [&proc_b, &proc_sched] {
        let mut x_swap = [100.0, 0.12];
        let mut x_ref = x_swap;
        prepared
            .step_at(iv0, swapped, &mut x_swap, &[0.8, -0.5], &mut [])
            .expect("swapped step_at");
        direct_trap
            .step(swapped, iv0.t, iv0.dt, &mut x_ref, &[0.8, -0.5], &mut [])
            .expect("direct swapped");
        assert_eq!(x_swap[0].to_bits(), x_ref[0].to_bits());
        assert_eq!(x_swap[1].to_bits(), x_ref[1].to_bits());
    }

    // 2. Mismatched interval falls back to direct step bit-for-bit.
    let mut x_mm = [100.0, 0.12];
    let mut x_mm_ref = x_mm;
    prepared
        .step_at(
            StepInterval {
                index: 0,
                t: 0.2,
                dt: 0.35,
            },
            &proc_a,
            &mut x_mm,
            &[0.5, -0.4],
            &mut [],
        )
        .expect("mismatched fallback");
    direct_trap
        .step(&proc_a, 0.2, 0.35, &mut x_mm_ref, &[0.5, -0.4], &mut [])
        .expect("direct mismatched ref");
    assert_eq!(x_mm[0].to_bits(), x_mm_ref[0].to_bits());
    assert_eq!(x_mm[1].to_bits(), x_mm_ref[1].to_bits());

    // 4. Empty-grid prepare clears cached state.
    let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
    prepared.prepare(&proc_a, &empty);
    assert!(prepared.prepared_steps.is_empty());
    assert_eq!(prepared.prepared_process_id, None);
}

#[test]
fn mixture_compensation_includes_the_atom_and_rejects_the_pole() {
    // Independent Andersen mixture quadrature in financial decision MC-09.
    let p = HestonProcess::new(HestonProcessParams::new(0., 0., 1., 0.25, 1., 0.5, 0.).unwrap());
    for (draw, spot, v) in [(-1., 91.80268490, 0.), (0., 94.31231158, 0.05394038858)] {
        let mut x = [100., 0.];
        QeHeston::new()
            .step(&p, 0., std::f64::consts::LN_2, &mut x, &[0., draw], &mut [])
            .unwrap();
        assert!((x[0] - spot).abs() < 1e-8);
        assert!((x[1] - v).abs() < 1e-11);
    }
    let divergent =
        HestonProcess::new(HestonProcessParams::new(0., 0., 1., 0.01, 1., 0.5, 0.).unwrap());
    let mut x = [100., 0.];
    let err = QeHeston::new()
        .step(&divergent, 0., 20., &mut x, &[0., -1.], &mut [])
        .unwrap_err();
    assert!(err.to_string().contains("mixture"));
    assert_eq!(x, [100., 0.]);
}

#[test]
fn scheduled_carry_uses_the_stored_receiving_knot() {
    use crate::monte_carlo::process::gbm::DriftSchedule;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use std::sync::Arc;

    // MC-09. The width rounds to one. Reconstructing the right endpoint
    // loses the final carry segment. Unit carry offsets exactly half the
    // fixed integrated variance, so the zero-noise spot must be unchanged.
    let left = 1.110_223_024_625_156_5e-16;
    let right = 1.000_000_000_000_000_2;
    let grid = TimeGrid::from_times(vec![0., left, right]).unwrap();
    let schedule = DriftSchedule::new(vec![0., 1., right], vec![0., 0., 1.]).unwrap();
    let process = HestonProcess::new(HestonProcessParams::new(0., 0., 1., 2., 0., 0., 2.).unwrap())
        .with_drift_schedule(Arc::new(schedule));
    let mut scheme = QeHeston::new();
    for prepare in [false, true] {
        if prepare {
            scheme.prepare(&process, &grid);
        }
        let mut node = PathState::new(2, right);
        let mut x = [100., 2.];
        scheme
            .step_at_with_state(
                StepInterval {
                    index: 1,
                    t: left,
                    dt: 1.,
                },
                &process,
                &mut x,
                &[0., 0.],
                &mut [],
                &mut node,
            )
            .unwrap();
        assert_eq!(x, [100., 2.]);
        assert_eq!(node.get(StateKey::HestonIntegratedVariance), Some(2.));
    }
}
