use super::super::super::process::heston::HestonProcess;
use super::*;
use crate::monte_carlo::process::heston::HestonProcessParams;

#[test]
fn payoff_sees_the_full_qe_cell_variance_in_plain_paired_and_captured_paths() {
    use crate::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::{Payoff, ProcessMetadata};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use finstack_quant_core::money::Money;

    #[derive(Clone)]
    struct CellCheck {
        deterministic: bool,
        left_time: f64,
        left_variance: f64,
    }
    impl Payoff for CellCheck {
        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            let right = state.variance().unwrap();
            let integrated = state.get_key(StateKey::HestonIntegratedVariance);
            if state.step == 0 {
                assert_eq!(integrated, None);
            } else {
                let dt = state.time - self.left_time;
                let expected = if self.deterministic {
                    0.04 * dt + (self.left_variance - 0.04) * (1.0 - (-2.0 * dt).exp()) / 2.0
                } else {
                    0.5 * (self.left_variance + right) * dt
                };
                assert!((integrated.unwrap() - expected).abs() < 1e-14);
                assert_eq!(state.get("heston_integrated_variance"), integrated);
            }
            self.left_time = state.time;
            self.left_variance = right;
            Ok(())
        }
        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            assert_eq!(self.left_time, 1.0);
            Money::new(self.left_variance, currency)
        }
        fn reset(&mut self) {
            self.left_time = 0.0;
            self.left_variance = 0.0;
        }
    }

    let grid = TimeGrid::from_times(vec![0.0, 0.125, 0.7, 1.0]).unwrap();
    let rng = PhiloxRng::new(42);
    let scheme = QeHeston::new();
    for sigma in [0.0, 0.6] {
        let process = HestonProcess::new(
            HestonProcessParams::new(0.03, 0.01, 2.0, 0.04, sigma, -0.7, 0.12).unwrap(),
        );
        let payoff = CellCheck {
            deterministic: sigma == 0.0,
            left_time: 0.0,
            left_variance: 0.0,
        };
        let inputs = || McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &scheme,
            initial_state: &[100.0, 0.12],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        let config = McEngineConfig::new(8, grid.clone()).antithetic(false);
        let plain = McEngine::new(config.clone()).price(inputs()).unwrap();
        McEngine::new(config.clone().antithetic(true))
            .price(inputs())
            .unwrap();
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
        assert_eq!(node.get_key(StateKey::HestonIntegratedVariance), None);
        assert_eq!(state, [100.0, 0.12]);
    }
}

#[test]
fn test_qe_heston_variance_positive() {
    let qe = QeHeston::new();
    let params = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid");

    for z in [-3.0, -1.0, 0.0, 1.0, 3.0] {
        let v_next = qe.step_variance(
            0.04,
            params.model.kappa,
            params.model.theta,
            params.model.vol_of_vol,
            0.01,
            z,
        );
        assert!(v_next >= 0.0, "Variance became negative with z={}", z);
    }
}

#[test]
fn test_qe_heston_mean_reversion() {
    let qe = QeHeston::new();
    let params = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.1, -0.5, 0.04).expect("valid");

    // Starting above theta
    let v_high = qe.step_variance(
        0.08,
        params.model.kappa,
        params.model.theta,
        params.model.vol_of_vol,
        0.1,
        0.0,
    );
    assert!(v_high < 0.08, "Should mean-revert toward theta");

    // Starting below theta
    let v_low = qe.step_variance(
        0.02,
        params.model.kappa,
        params.model.theta,
        params.model.vol_of_vol,
        0.1,
        0.0,
    );
    assert!(v_low > 0.02, "Should mean-revert toward theta");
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
    let lower = v_t.min(v_next) * dt;
    let upper = v_t.max(v_next) * dt;
    assert!(
        int_var >= lower && int_var <= upper,
        "Integrated variance {} out of bounds [{}, {}]",
        int_var,
        lower,
        upper
    );

    let midpoint = (v_t + v_next) / 2.0 * dt;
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
    let expected = v * dt;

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
    for (v, dt) in [(1.0, tiny), (tiny, 1.0), (f64::MAX, 1.0)] {
        assert_eq!(QeHeston::integrated_variance(v, v, dt), v * dt);
    }
}

#[test]
fn test_integrated_variance_various_dt() {
    let v_t = 0.04;
    let v_next = 0.05;

    for dt in [0.001, 0.01, 0.1, 0.25, 1.0] {
        let int_var = QeHeston::integrated_variance(v_t, v_next, dt);
        let midpoint = (v_t + v_next) / 2.0 * dt;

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
fn test_with_psi_c() {
    let qe = QeHeston::with_psi_c(2.0).expect("psi_c = 2.0 is the Andersen upper bound");
    let params = HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid");

    for z in [-2.0, 0.0, 2.0] {
        let v = qe.step_variance(
            0.04,
            params.model.kappa,
            params.model.theta,
            params.model.vol_of_vol,
            0.1,
            z,
        );
        assert!(v >= 0.0);
    }
}

#[test]
fn test_with_psi_c_rejects_out_of_band_threshold() {
    // ψ_c > 2 would let ψ ∈ (2, ψ_c] reach Case A's sqrt of a negative
    // argument and silently propagate NaN through the path.
    assert!(QeHeston::with_psi_c(3.0).is_err());
    assert!(QeHeston::with_psi_c(0.5).is_err());
    assert!(QeHeston::with_psi_c(f64::NAN).is_err());
    assert!(QeHeston::with_psi_c(1.0).is_ok());
    assert!(QeHeston::with_psi_c(1.5).is_ok());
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

    // Reconstruct the expected Andersen §4.2 K0* update independently.
    let params = heston.params();
    let s_t = x[0];
    let v_t = x[1];
    let regime = qe_regime(
        v_t,
        params.model.kappa,
        params.model.theta,
        params.model.vol_of_vol,
        dt,
        1.5,
    );
    let v_next = regime.sample(z[1]).expect("QE sample");
    let (c0, c1, c2) = (0.0, 0.5 * dt, 0.5 * dt); // trapezoidal γ1=γ2=½
    let int_var = c0 + c1 * v_t + c2 * v_next;
    let rho = params.model.rho;
    let one_minus_rho2 = 1.0 - rho * rho;
    let a_pre = -0.5 * c2 + rho / params.model.vol_of_vol * (params.model.kappa * c2 + 1.0);
    let a_coeff = a_pre + 0.5 * one_minus_rho2 * c2;
    let mgf = regime.exp_moment(a_coeff).expect("finite MGF");
    let k0_star = -mgf.ln() - 0.5 * one_minus_rho2 * (c0 + c1 * v_t);
    let expected_log_return = (params.r - params.q) * dt
        + k0_star
        + a_pre * v_next
        + one_minus_rho2.sqrt() * int_var.sqrt() * z[0];
    let expected_spot = s_t * expected_log_return.exp();

    qe.step(&heston, 0.0, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");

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
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::RandomStream;

    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        0.05, 0.0, 0.5, 0.04, 1.0, -0.9, 0.04,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let qe = QeHeston::new();
    let dt = 0.25; // coarse quarterly step
    let params = heston.params();

    let mut rng = PhiloxRng::new(0xA11D_0001);
    let n = 400_000usize;
    let mut zs = vec![0.0; 2 * n];
    rng.fill_std_normals(&mut zs).expect("normal draws");

    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    let mut work = vec![];
    for i in 0..n {
        let mut x = vec![1.0, 0.04];
        let z = [zs[2 * i], zs[2 * i + 1]];
        qe.step(&heston, 0.0, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");
        sum += x[0];
        sum_sq += x[0] * x[0];
    }
    let npf = n as f64;
    let mean = sum / npf;
    let var = (sum_sq / npf - mean * mean).max(0.0);
    let se = (var / npf).sqrt();
    let target = ((params.r - params.q) * dt).exp();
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
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::RandomStream;

    let r = 0.05;
    let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
        r, 0.0, 0.5, 0.04, 1.0, -0.9, 0.04,
    )
    .map(HestonProcess::new)
    .expect("valid");
    let qe = QeHeston::new();
    let t_end = 1.0;
    let n_steps = 12usize; // coarse monthly grid
    let dt = t_end / n_steps as f64;

    let mut rng = PhiloxRng::new(0xA11D_0002);
    let n_paths = 200_000usize;
    let mut zs = vec![0.0; 2 * n_steps];

    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    let mut work = vec![];
    for _ in 0..n_paths {
        rng.fill_std_normals(&mut zs).expect("normal draws");
        let mut x = vec![1.0, 0.04];
        for k in 0..n_steps {
            let z = [zs[2 * k], zs[2 * k + 1]];
            qe.step(&heston, k as f64 * dt, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");
        }
        sum += x[0];
        sum_sq += x[0] * x[0];
    }
    let npf = n_paths as f64;
    let mean = sum / npf;
    let var = (sum_sq / npf - mean * mean).max(0.0);
    let se = (var / npf).sqrt();
    let target = (r * t_end).exp();
    assert!(
        (mean - target).abs() < 4.0 * se,
        "E[S_T]={mean} must equal S_0·e^{{rT}}={target} within 4·SE={:.2e}",
        4.0 * se
    );
}

#[test]
fn test_qe_heston_rejects_invalid_correlation() {
    let heston = HestonProcess::new(HestonProcessParams {
        r: 0.03,
        q: 0.01,
        model: crate::volatility::heston::HestonParams {
            kappa: 1.5,
            theta: 0.04,
            vol_of_vol: 1.0e-16,
            rho: 1.0 + 1.0e-12,
            v0: 0.04,
        },
    });
    let qe = QeHeston::new();
    let mut x = vec![100.0, 0.04];
    let z = vec![0.2, -0.1];
    let mut work = vec![];

    assert!(qe.step(&heston, 0.0, 0.25, &mut x, &z, &mut work).is_err());
}

#[test]
fn centered_leverage_survives_underflow_and_vanishing_variance_noise() {
    for (sigma, kappa, theta, v, dt, z, target) in [
        (1e-100, 1.0, 0.04, 0.04, 1.0, [0.0, 1.0], 85.40102373),
        (0.0, 2.0_f64.ln(), 0.08, 0.0, 1.0, [1.0, 0.0], 118.31254484),
    ] {
        let rate = if sigma == 0.0 { 0.03 } else { 0.0 };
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
                t: grid.time(index),
                dt: grid.dt(index),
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
        t: grid.time(0),
        dt: grid.dt(0),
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
