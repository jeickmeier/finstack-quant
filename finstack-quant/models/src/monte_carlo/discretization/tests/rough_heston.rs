use super::super::super::process::rough_heston::{RoughHestonParams, RoughHestonProcess};
use super::*;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::math::fractional::HurstExponent;

fn make_process() -> RoughHestonProcess {
    let hurst = HurstExponent::new(0.1).expect("valid hurst");
    let params = RoughHestonParams {
        r: 0.05,
        q: 0.02,
        hurst,
        model: HestonParams {
            v0: 0.04,
            kappa: 2.0,
            theta: 0.04,
            vol_of_vol: 0.3,
            rho: -0.7,
        },
    };
    RoughHestonProcess::new(params)
}

fn uniform_grid(n: usize, t_max: f64) -> Vec<f64> {
    (0..=n).map(|i| t_max * i as f64 / n as f64).collect()
}

#[test]
fn test_construction_valid() {
    let times = uniform_grid(100, 1.0);
    let disc = RoughHestonHybrid::new(&times, 0.1);
    assert!(disc.is_ok());
}

#[test]
fn test_construction_too_few_points() {
    let res = RoughHestonHybrid::new(&[0.0], 0.1);
    assert!(res.is_err());
}

#[test]
fn test_construction_hurst_out_of_range() {
    let times = uniform_grid(10, 1.0);
    assert!(RoughHestonHybrid::new(&times, 0.0).is_err());
    assert!(RoughHestonHybrid::new(&times, 0.5).is_err());
    assert!(RoughHestonHybrid::new(&times, 0.6).is_err());
}

#[test]
fn test_single_step_zero_shocks() {
    let process = make_process();
    let times = uniform_grid(10, 1.0);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

    let mut x = vec![100.0, 0.04];
    let z = vec![0.0, 0.0, 0.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    disc.step(&process, 0.0, 0.1, &mut x, &z, &mut work)
        .expect("valid simulation step");

    assert!(x[0] > 0.0, "Spot must remain positive");
    assert!(
        (x[0] - 100.0).abs() < 5.0,
        "Spot should stay near 100 with zero shocks: got {}",
        x[0]
    );
    assert!(x[1] >= 0.0, "Variance must be non-negative");
}

#[test]
fn test_single_step_deterministic() {
    let process = make_process();
    let p = process.params();
    let h = p.hurst.get_value();
    let alpha = h + 0.5;

    let times = vec![0.0, 0.01];
    let disc = RoughHestonHybrid::new(&times, h).expect("valid");

    let s0 = 100.0;
    let v0 = p.model.v0;
    let dt = 0.01_f64;
    let z_indep = 0.5;
    let z_vol = 0.3;

    let mut x = vec![s0, v0];
    let z = vec![z_indep, z_vol, 0.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // With the bridge normal set to zero, conditioning on ΔW leaves the
    // interval-average kernel weight; the drift integral is exact.
    let dw_tilde = z_vol * dt.sqrt();
    let drift_rate = p.model.kappa * (p.model.theta - v0);
    let noise = p.model.vol_of_vol * v0.sqrt() * dw_tilde;
    let kernel_int = dt.powf(alpha) / alpha;
    let noise_weight = dt.powf(alpha - 1.0) / alpha;
    let inv_gamma = 1.0
        / finstack_quant_core::math::special_functions::ln_gamma(alpha)
            .expect("positive finite shape")
            .exp();
    let expected_v = (v0 + inv_gamma * (drift_rate * kernel_int + noise * noise_weight)).max(0.0);

    assert!(
        (x[1] - expected_v).abs() < 1e-12,
        "Variance mismatch: got {}, expected {}",
        x[1],
        expected_v
    );

    let z_spot = p.model.rho * z_vol + (1.0 - p.model.rho * p.model.rho).max(0.0).sqrt() * z_indep;
    let sqrt_v_dt = (v0 * dt).sqrt();
    let expected_s = s0 * ((p.r - p.q - 0.5 * v0) * dt + sqrt_v_dt * z_spot).exp();

    assert!(
        (x[0] - expected_s).abs() < 1e-10,
        "Spot mismatch: got {}, expected {}",
        x[0],
        expected_s
    );
}

#[test]
fn test_volterra_integral_accumulates_history() {
    let process = make_process();
    let n = 5;
    let times = uniform_grid(n, 0.05);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

    let mut x = vec![100.0, 0.04];
    let z = vec![0.1, 0.1, 0.1]; // Small constant shocks
    let mut work = vec![0.0; disc.work_size(&process)];

    for i in 0..n {
        let t = times[i];
        let dt_step = times[i + 1] - times[i];
        disc.step(&process, t, dt_step, &mut x, &z, &mut work)
            .expect("valid simulation step");
    }

    let step_count = work[2 * n] as usize;
    assert_eq!(step_count, n, "Step counter should track executed steps");

    assert!(x[1] >= 0.0, "Variance must be non-negative");
}

#[test]
fn test_work_buffer_reset_across_paths() {
    // The engine (run_path_loop) is now responsible for zeroing the work
    // buffer at the start of every path; the discretization simply
    // increments the counter. This test verifies that pattern: after path
    // 1, the caller zeros `work` exactly the way the engine does, then
    // path 2 starts cleanly.
    let process = make_process();
    let n = 5;
    let times = uniform_grid(n, 0.05);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

    let mut x = vec![100.0, 0.04];
    let z = vec![0.2, 0.15, -0.1];
    let mut work = vec![0.0; disc.work_size(&process)];

    for i in 0..n {
        disc.step(
            &process,
            times[i],
            times[i + 1] - times[i],
            &mut x,
            &z,
            &mut work,
        )
        .expect("valid simulation step");
    }
    let step_after_p1 = work[2 * n] as usize;
    assert_eq!(step_after_p1, n);

    // Start path 2 — engine resets the work buffer.
    for w in work.iter_mut() {
        *w = 0.0;
    }
    x[0] = 100.0;
    x[1] = 0.04;
    disc.step(&process, 0.0, times[1] - times[0], &mut x, &z, &mut work)
        .expect("valid simulation step");

    assert_eq!(
        work[2 * n] as usize,
        1,
        "Step counter should reset for new path"
    );
}

/// Match both analytic moments of the jointly Gaussian Brownian/kernel
/// integrals. Matching the kernel variance alone overstates leverage.
#[test]
fn near_field_noise_has_exact_variance_and_brownian_covariance() {
    let process = make_process();
    let p = process.params();
    let alpha = p.hurst.get_value() + 0.5;
    let dt = 0.01_f64;
    let disc = RoughHestonHybrid::new(&[0.0, dt], p.hurst.get_value()).expect("valid");
    let run = |z: [f64; 3]| {
        let mut x = [100.0, p.model.v0];
        let mut work = vec![0.0; disc.work_size(&process)];
        disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");
        x
    };
    let base = run([0.0, 0.0, 0.0]);
    let brownian = run([0.0, 1.0, 0.0]);
    let bridge = run([0.0, 0.0, 1.0]);
    let b = brownian[1] - base[1];
    let c = bridge[1] - base[1];
    let scale = p.model.vol_of_vol * p.model.v0.sqrt()
        / finstack_quant_core::math::special_functions::ln_gamma(alpha)
            .expect("positive finite shape")
            .exp();
    let exact_variance = scale * scale * dt.powf(2.0 * alpha - 1.0) / (2.0 * alpha - 1.0);
    let exact_covariance = scale * dt.powf(alpha) / alpha;
    assert!((b * b + c * c - exact_variance).abs() < 1e-14);
    assert!((b * dt.sqrt() - exact_covariance).abs() < 1e-14);
    assert_eq!(
        bridge[0], base[0],
        "bridge does not change the spot Brownian increment"
    );
    let log_spot_coefficient = (brownian[0] / base[0]).ln();
    let exact_leverage = p.model.rho * p.model.v0.sqrt() * exact_covariance;
    assert!((log_spot_coefficient * b - exact_leverage).abs() < 1e-14);
}

/// MC mean of the variance process vs an independent fine-grid
/// product-integration solution of the fractional mean ODE
/// `E[V_t] = v₀ + (1/Γ(α)) ∫₀ᵗ (t−s)^{α−1} κ(θ − E[V_s]) ds`.
/// The drift is linear in V, so the MC mean must track this deterministic
/// solution; the noise terms have zero mean by construction.
#[test]
fn variance_mean_matches_fractional_riccati_mean() {
    use super::super::super::rng::philox::PhiloxRng;
    use super::super::super::traits::RandomStream;
    use finstack_quant_core::math::fractional::HurstExponent;

    // Milder parameters keep the V ≥ 0 floor mostly inactive so the
    // linear mean ODE is the right reference.
    let h = 0.25_f64;
    let (r, q, kappa, theta, vol_of_vol, rho, v0) =
        (0.0, 0.0, 2.0_f64, 0.06_f64, 0.15_f64, -0.5, 0.03_f64);
    let hurst = HurstExponent::new(h).expect("valid hurst");
    let params = RoughHestonParams {
        r,
        q,
        hurst,
        model: HestonParams {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        },
    };
    let process = RoughHestonProcess::new(params);

    let t_end = 1.0_f64;
    let n = 50usize;
    let times = uniform_grid(n, t_end);
    let disc = RoughHestonHybrid::new(&times, h).expect("valid");

    // MC mean of V_T.
    let num_paths = 20_000usize;
    let mut rng = PhiloxRng::new(98765);
    let mut normals = vec![0.0; 3 * n];
    let mut sum_v = 0.0;
    for _ in 0..num_paths {
        rng.fill_std_normals(&mut normals).expect("normal draws");
        let mut x = vec![100.0, v0];
        let mut work = vec![0.0; disc.work_size(&process)];
        for k in 0..n {
            let z = [normals[3 * k], normals[3 * k + 1], normals[3 * k + 2]];
            disc.step(
                &process,
                times[k],
                times[k + 1] - times[k],
                &mut x,
                &z,
                &mut work,
            )
            .expect("valid simulation step");
        }
        sum_v += x[1];
    }
    let mc_mean = sum_v / num_paths as f64;

    // Independent reference: product integration of the mean ODE on a
    // 40× finer grid, with exact per-interval kernel integrals.
    let alpha = h + 0.5;
    let inv_gamma = 1.0
        / finstack_quant_core::math::special_functions::ln_gamma(alpha)
            .expect("positive finite shape")
            .exp();
    let m = 2_000usize;
    let dtf = t_end / m as f64;
    let mut mean_v = vec![v0; m + 1];
    for k in 1..=m {
        let t_k = k as f64 * dtf;
        let mut sum = 0.0;
        for (j, &mean_v_j) in mean_v.iter().enumerate().take(k) {
            let a = t_k - j as f64 * dtf;
            let b = t_k - (j + 1) as f64 * dtf;
            let kernel_int = (a.powf(alpha) - b.powf(alpha)) / alpha;
            sum += kappa * (theta - mean_v_j) * kernel_int;
        }
        mean_v[k] = v0 + inv_gamma * sum;
    }
    let reference = mean_v[m];

    let rel = (mc_mean - reference).abs() / reference;
    assert!(
        rel < 2e-2,
        "MC E[V_T]={mc_mean} must match the fractional mean ODE \
         solution {reference} (rel err {rel})"
    );
}

/// MC ATM call price vs the (post-B1/M7) rough-Heston Fourier pricer.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn mc_atm_price_matches_fourier_pricer() {
    use super::super::super::rng::philox::PhiloxRng;
    use super::super::super::traits::RandomStream;
    use crate::volatility::rough_heston::RoughHestonFourierParams;
    use finstack_quant_core::math::fractional::HurstExponent;

    let h = 0.1_f64;
    let (r, q, kappa, theta, vol_of_vol, rho, v0) =
        (0.0, 0.0, 2.0_f64, 0.04_f64, 0.3_f64, -0.7, 0.04_f64);
    let (s0, strike, t_end) = (100.0_f64, 100.0_f64, 0.5_f64);

    let fourier = RoughHestonFourierParams::new(v0, kappa, theta, vol_of_vol, rho, h)
        .expect("valid fourier params");
    let reference = fourier
        .price_european(
            &crate::types::OptionContractParams {
                spot: s0,
                strike,
                rate: r,
                dividend_yield: q,
                time_to_expiry: t_end,
                option_type: crate::types::OptionType::Call,
            },
            &crate::volatility::rough_heston::RoughHestonControls::new(0.001, 0.001).unwrap(),
        )
        .unwrap();
    assert!(reference.is_finite() && reference > 0.0);

    let hurst = HurstExponent::new(h).expect("valid hurst");
    let params = RoughHestonParams {
        r,
        q,
        hurst,
        model: HestonParams {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        },
    };
    let process = RoughHestonProcess::new(params);

    // Positive-part Euler converges slowly at small H. On this fixture,
    // 200 steps give about 4.5% pricing bias (roughly ten sampling standard
    // errors); the one-step raw variance is negative with probability
    // about 21%, so clipping already raises its mean from 0.04 to 0.04586.
    // Use 1600 steps to resolve that discretization bias, preserving the
    // original price tolerance and plain Monte Carlo estimator. The
    // O(n²) Volterra history makes this deliberately an ignored slow test.
    let num_paths = 100_000usize;
    let mut rel_errs = Vec::new();
    let mut estimates = Vec::new();
    for &n in &[50usize, 1600] {
        let times = uniform_grid(n, t_end);
        let disc = RoughHestonHybrid::new(&times, h).expect("valid");

        const SEED: u64 = 192837;
        const PATHS_PER_BATCH: usize = 32;
        let draws_per_path = 3 * n;
        // Both grids consume whole Box-Muller pairs per path. Position
        // each batch in stream zero at its original serial draw offset,
        // so the path samples do not depend on Rayon scheduling.
        assert!(draws_per_path.is_multiple_of(2));
        let mut payoffs = vec![0.0; num_paths];
        #[cfg(not(target_arch = "wasm32"))]
        use rayon::prelude::*;
        #[cfg(not(target_arch = "wasm32"))]
        let batches = payoffs.par_chunks_mut(PATHS_PER_BATCH).enumerate();
        #[cfg(target_arch = "wasm32")]
        let batches = payoffs.chunks_mut(PATHS_PER_BATCH).enumerate();

        batches.for_each(|(batch, payoffs)| {
            let draw_offset = (batch * PATHS_PER_BATCH * draws_per_path) as u64;
            let mut rng = PhiloxRng::with_stream_u01_offset(SEED, 0, draw_offset);
            let mut normals = vec![0.0; draws_per_path];
            let mut work = vec![0.0; disc.work_size(&process)];
            for payoff in payoffs {
                rng.fill_std_normals(&mut normals).expect("normal draws");
                let mut x = [s0, v0];
                work.fill(0.0);
                for (window, z) in times.windows(2).zip(normals.chunks_exact(3)) {
                    disc.step(
                        &process,
                        window[0],
                        window[1] - window[0],
                        &mut x,
                        z,
                        &mut work,
                    )
                    .expect("valid simulation step");
                }
                *payoff = (x[0] - strike).max(0.0);
            }
        });

        // Keep the original path-order accumulation, including rounding.
        let mut sum_payoff = 0.0;
        let mut sum_payoff_squared = 0.0;
        for payoff in payoffs {
            sum_payoff += payoff;
            sum_payoff_squared += payoff * payoff;
        }
        let mc_price = (sum_payoff / num_paths as f64) * (-r * t_end).exp();
        let mean_payoff = sum_payoff / num_paths as f64;
        let sample_variance = (sum_payoff_squared - num_paths as f64 * mean_payoff * mean_payoff)
            / (num_paths - 1) as f64;
        let stderr = (sample_variance / num_paths as f64).sqrt() * (-r * t_end).exp();
        estimates.push((n, mc_price, stderr));
        rel_errs.push((mc_price - reference).abs() / reference);
        eprintln!(
            "rough Heston MC n={n}, paths={num_paths}: price={mc_price}, stderr={stderr}, Fourier={reference}"
        );
    }

    assert!(
        rel_errs[1] < rel_errs[0],
        "MC error must shrink under step refinement: n=50 → {}, n=1600 → {}; estimates (steps,price,stderr)={estimates:?}",
        rel_errs[0],
        rel_errs[1]
    );
    assert!(
        rel_errs[1] < 3e-2,
        "MC ATM call must match Fourier price {reference} within 3% at \
         n=1600 (rel err {}); estimates (steps,price,stderr)={estimates:?}",
        rel_errs[1]
    );
}

#[test]
fn test_spot_stays_positive_under_large_shocks() {
    let process = make_process();
    let times = uniform_grid(10, 0.1);
    let disc = RoughHestonHybrid::new(&times, 0.1).expect("valid");

    for &z_val in &[-3.0, -2.0, 2.0, 3.0] {
        let mut x = vec![100.0, 0.04];
        let z = vec![z_val, z_val * 0.5, -z_val * 0.25];
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(
            x[0] > 0.0,
            "Spot must remain positive with z={z_val}: got {}",
            x[0]
        );
        assert!(
            x[1] >= 0.0,
            "Variance must be non-negative with z={z_val}: got {}",
            x[1]
        );
    }
}

fn direct_volterra_reference(
    process: &RoughHestonProcess,
    times: &[f64],
    shocks: &[[f64; 3]],
) -> [f64; 2] {
    let p = process.params();
    let h = p.hurst.get_value();
    let alpha = h + 0.5;
    let inv_gamma = 1.0
        / finstack_quant_core::math::special_functions::ln_gamma(alpha)
            .expect("valid alpha")
            .exp();
    let bridge_factor = (0.5 - h) / (alpha * (2.0 * h).sqrt());
    let n = times.len() - 1;
    let mut a_hist = vec![0.0; n];
    let mut n_hist = vec![0.0; n];
    let mut x = [100.0, p.model.v0];
    for step in 0..n {
        let dt = times[step + 1] - times[step];
        let v_cur = x[1].max(0.0);
        let z = shocks[step];
        a_hist[step] = p.model.kappa * (p.model.theta - v_cur);
        n_hist[step] = p.model.vol_of_vol * v_cur.sqrt() * z[1] * dt.sqrt();
        let t_next = times[step] + dt;
        let mut sum = 0.0;
        for j in 0..=step {
            let a = t_next - times[j];
            let b = (t_next - times[j + 1]).max(0.0);
            let ki = (a.powf(alpha) - b.powf(alpha)) / alpha;
            let dt_j = times[j + 1] - times[j];
            sum += a_hist[j] * ki + n_hist[j] * (ki / dt_j);
        }
        let bridge_std = dt.powf(h) * bridge_factor;
        sum += p.model.vol_of_vol * v_cur.sqrt() * bridge_std * z[2];
        let v_next = (p.model.v0 + inv_gamma * sum).max(0.0);
        let z_spot = p.model.rho * z[1] + (1.0 - p.model.rho * p.model.rho).max(0.0).sqrt() * z[0];
        x[0] *= ((p.r - p.q - 0.5 * v_cur) * dt + (v_cur * dt).sqrt() * z_spot).exp();
        x[1] = v_next;
    }
    x
}

#[test]
fn uniform_and_non_uniform_kernels_match_direct_volterra_formula() {
    let process = make_process();
    let h = process.params().hurst.get_value();

    // Uniform n = 1 and n = 16
    for n in [1usize, 16] {
        let times = uniform_grid(n, 1.0);
        let disc = RoughHestonHybrid::new(&times, h).expect("valid uniform grid");
        assert!(matches!(disc.kernel, VolterraKernel::Uniform { .. }));
        let shocks: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let f = (i as f64 + 1.0) * 0.17;
                [f.sin(), (2.0 * f).cos(), (0.5 * f).sin()]
            })
            .collect();
        let mut x = [100.0, process.params().model.v0];
        let mut work = vec![0.0; disc.work_size(&process)];
        for (i, z) in shocks.iter().enumerate() {
            disc.step(
                &process,
                times[i],
                times[i + 1] - times[i],
                &mut x,
                z,
                &mut work,
            )
            .expect("valid step");
        }
        let expected = direct_volterra_reference(&process, &times, &shocks);
        assert!(
            (x[0] - expected[0]).abs() < 1e-12 && (x[1] - expected[1]).abs() < 1e-13,
            "uniform n={n} mismatch: got {x:?} vs {expected:?}"
        );
    }

    // Non-uniform grid (exercises General path)
    let non_uniform = vec![0.0, 0.01, 0.03, 0.08, 0.2, 0.5, 1.0];
    let disc = RoughHestonHybrid::new(&non_uniform, h).expect("valid non-uniform grid");
    assert!(matches!(disc.kernel, VolterraKernel::General { .. }));
    let shocks: Vec<[f64; 3]> = (0..non_uniform.len() - 1)
        .map(|i| {
            let f = (i as f64 + 1.0) * 0.29;
            [f.cos(), f.sin(), -0.5 * f.cos()]
        })
        .collect();
    let mut x = [100.0, process.params().model.v0];
    let mut work = vec![0.0; disc.work_size(&process)];
    for (i, z) in shocks.iter().enumerate() {
        disc.step(
            &process,
            non_uniform[i],
            non_uniform[i + 1] - non_uniform[i],
            &mut x,
            z,
            &mut work,
        )
        .expect("valid step");
    }
    let expected = direct_volterra_reference(&process, &non_uniform, &shocks);
    assert!(
        (x[0] - expected[0]).abs() < 1e-12 && (x[1] - expected[1]).abs() < 1e-13,
        "non-uniform mismatch: got {x:?} vs {expected:?}"
    );
}
