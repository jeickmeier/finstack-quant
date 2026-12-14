use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_models::monte_carlo::{
    discretization::{cheyette_rough::CheyetteRoughEuler, rough_bergomi::RoughBergomiEuler},
    process::{
        cheyette_rough::{BaseVolatility, CheyetteRoughVolParams, CheyetteRoughVolProcess},
        rough_bergomi::{RoughBergomiParams, RoughBergomiProcess},
    },
    rng::{fbm::FractionalNoiseGenerator, philox::PhiloxRng, volterra::RiemannLiouvilleVolterra},
    traits::{Discretization, RandomStream},
};

/// Variance-lognormal compensation: `E[σ²(t)] = σ₀²(t)` under simulation.
///
/// The σ reconstruction `σ = σ₀·exp(½η·Ỹ − ¼η²·t^{2H})` makes the
/// variance lognormal with full compensation, so the simulated mean of
/// σ²(t) must pin to σ₀² at every grid time. The pre-fix σ-lognormal
/// convention inflates `E[σ²(t)]` by `exp(η²·t^{2H})` — a factor of
/// ≈2.6 at t=1, η=1.5, H=0.1 — far beyond the MC tolerance here.
#[test]
fn simulated_variance_mean_pins_to_base_variance() {
    let h = 0.1_f64;
    let eta = 1.5_f64;
    let sigma0 = 0.005_f64;
    let t_end = 1.0_f64;
    let n = 50usize;

    let r#gen = RiemannLiouvilleVolterra::new(t_end, n, h).expect("valid generator");
    let dt = r#gen.dt();
    let mut rng = PhiloxRng::new(24680);

    let num_paths = 200_000usize;
    let mut vol_normals = vec![0.0; 2 * n];
    let mut increments = vec![0.0; n];

    // Accumulate σ²(t_k) across paths at a few pinned grid times.
    let check_steps = [10usize, 25, 49];
    let mut sums = [0.0_f64; 3];
    for _ in 0..num_paths {
        rng.fill_std_normals(&mut vol_normals)
            .expect("normal draws");
        r#gen.generate(&vol_normals, &mut increments);

        let mut y_accum = 0.0;
        for (k, &incr) in increments.iter().enumerate() {
            y_accum += incr;
            let t_next = (k + 1) as f64 * dt;
            if let Some(pos) = check_steps.iter().position(|&s| s == k) {
                // σ at the node t_{k+1}, from the accumulated level Ỹ.
                let exponent = 0.5 * eta * y_accum - 0.25 * eta * eta * t_next.powf(2.0 * h);
                let sigma_t = sigma0 * exponent.exp();
                sums[pos] += sigma_t * sigma_t;
            }
        }
    }

    for (pos, &step) in check_steps.iter().enumerate() {
        let mean_var = sums[pos] / num_paths as f64;
        let ratio = mean_var / (sigma0 * sigma0);
        assert!(
            (ratio - 1.0).abs() < 0.05,
            "E[σ²(t)] must pin to σ₀² at step {step}: ratio {ratio}"
        );
    }
}

/// The martingale part of x must have zero mean (prior fixes).
///
/// The stochastic increment of x over a step is `σ(t_k)·√dt·Z_corr_k`.
/// With the left-point σ (independent of this step's shock) and a genuine
/// Brownian rate driver, `E[σ(t_k)·Z_corr_k] = 0` for every step, so the
/// path sum `M_T = Σ_k σ(t_k)√dt·Z_corr_k` has mean 0 even at ρ = ±1.
///
/// The pre-fix scheme failed this in two ways: σ was evaluated *after*
/// adding the step's own ΔỸ (correlating σ with the shock — a spurious
/// ρ-proportional drift), and the rate driver was the rescaled fBM
/// increment (autocorrelated across steps, non-unit variance).
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn stochastic_increment_sum_has_zero_mean() {
    let h = 0.1_f64;
    let eta = 1.5_f64;
    let t_end = 1.0_f64;
    let n = 50usize;

    // ρ = 1 maximizes the bias of the pre-fix look-ahead scheme.
    let sigma_base = BaseVolatility::flat(0.005).expect("valid flat curve");
    let hurst = HurstExponent::new(h).expect("valid hurst");
    let params = CheyetteRoughVolParams::new(0.03, sigma_base, hurst, eta, 1.0, &[(0.0, 0.0)])
        .expect("valid");
    let process = CheyetteRoughVolProcess::new(params);
    let disc = CheyetteRoughEuler::new();
    let p = process.params();

    let r#gen = RiemannLiouvilleVolterra::new(t_end, n, h).expect("valid generator");
    let dt = r#gen.dt();
    let mut rng = PhiloxRng::new(13579);

    let num_paths = 100_000usize;
    let mut vol_normals = vec![0.0; 2 * n];
    let mut rate_normals = vec![0.0; n];
    let mut increments = vec![0.0; n];
    let mut driving = vec![0.0; n];

    let mut sum_m = 0.0; // Σ over paths of M_T
    let mut sum_m_sq = 0.0; // Σ over paths of M_T² (for the MC standard error)
    for _ in 0..num_paths {
        rng.fill_std_normals(&mut vol_normals)
            .expect("normal draws");
        rng.fill_std_normals(&mut rate_normals)
            .expect("normal draws");
        r#gen.generate(&vol_normals, &mut increments);
        r#gen.driving_normals_into(&vol_normals, &mut driving);

        let mut work = [0.0];
        let mut m_t = 0.0;
        for k in 0..n {
            let t = k as f64 * dt;
            // Recompute σ(t_k) exactly as the discretization does, from
            // the pre-step Volterra level (variance-lognormal convention).
            let exponent = 0.5 * eta * work[0] - 0.25 * eta * eta * t.powf(2.0 * h);
            let sigma_t = (p.sigma_base.get_value(t).unwrap() * exponent.exp()).max(0.0);
            // ρ = 1 ⇒ Z_corr = Z̃ (driving normal).
            m_t += sigma_t * dt.sqrt() * driving[k];

            // Advance the Volterra accumulator through the discretization
            // so this test exercises the production step() ordering.
            let mut x = [0.0, 0.0];
            let z = [rate_normals[k], increments[k], driving[k]];
            disc.step(&process, t, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");
        }
        sum_m += m_t;
        sum_m_sq += m_t * m_t;
    }

    let npf = num_paths as f64;
    let mean_m = sum_m / npf;
    let var_m = (sum_m_sq / npf - mean_m * mean_m).max(0.0);
    let std_err = (var_m / npf).sqrt();
    // Statistical zero check: |mean| within 5 standard errors. The
    // pre-fix look-ahead bias is a deterministic O(η·σ·dt^{2H}) drift per
    // unit time — orders of magnitude beyond 5 SE at these parameters.
    assert!(
        mean_m.abs() < 5.0 * std_err,
        "martingale increment sum must have zero mean at ρ=1: \
         E[M_T]={mean_m}, SE={std_err}"
    );
}

/// Spot martingale test: with `r = q = 0` the discounted spot
/// `E[S_T] = S_0` must hold under the rBergomi dynamics, even with a large
/// vol-of-vol `η` and a strong leverage `ρ`.
///
/// This is the guard for the forward-Euler **left-endpoint variance**: the
/// step over `[t_k, t_{k+1}]` must use the variance `V_{t_k}` built from
/// the Volterra level *before* this step's increment, so `V_{t_k}` is
/// independent of the step's own driving shock `Z̃_k`. Using the
/// end-of-step variance `V_{t_{k+1}}` (which depends on `ΔỸ_k`, hence on
/// `Z̃_k`) correlates the variance with the step shock and biases `E[S_T]`
/// well below the forward — this test fails hard on that bug (observed
/// `E[S_T] ≈ 61` instead of `100` at `η = 1.9`).
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn rbergomi_spot_is_a_martingale() {
    let t_end = 1.0_f64;
    let n = 100usize;
    let s0 = 100.0_f64;
    let xi0 = 0.04_f64;

    // Stress the property: large vol-of-vol and strong negative leverage.
    for &(h, eta, rho) in &[(0.1_f64, 1.9_f64, -0.9_f64), (0.07, 2.5, -0.7)] {
        let xi = ForwardVarianceCurve::flat(xi0).expect("valid flat curve");
        let hurst = HurstExponent::new(h).expect("valid hurst");
        // r = q = 0 ⇒ the spot itself must be a martingale.
        let params = RoughBergomiParams::new(0.0, 0.0, hurst, eta, rho, xi).expect("valid params");
        let process = RoughBergomiProcess::new(params);
        let disc = RoughBergomiEuler::new();

        let r#gen = RiemannLiouvilleVolterra::new(t_end, n, h).expect("valid generator");
        let dt = r#gen.dt();
        let mut rng = PhiloxRng::new(424242);

        let num_paths = 200_000usize;
        let mut vol_normals = vec![0.0; 2 * n];
        let mut spot_normals = vec![0.0; n];
        let mut increments = vec![0.0; n];
        let mut driving = vec![0.0; n];

        let mut sum_st = 0.0;
        for _ in 0..num_paths {
            rng.fill_std_normals(&mut vol_normals)
                .expect("normal draws");
            rng.fill_std_normals(&mut spot_normals)
                .expect("normal draws");
            r#gen.generate(&vol_normals, &mut increments);
            r#gen.driving_normals_into(&vol_normals, &mut driving);

            let mut x = [s0];
            let mut work = [0.0];
            for k in 0..n {
                let t = k as f64 * dt;
                let z = [spot_normals[k], increments[k], driving[k]];
                disc.step(&process, t, dt, &mut x, &z, &mut work)
                    .expect("valid simulation step");
            }
            sum_st += x[0];
        }
        let mean_st = sum_st / num_paths as f64;
        let rel = (mean_st - s0).abs() / s0;
        // 1.5% band: MC standard error of S_T plus the small forward-Euler
        // discretization bias. The end-of-step-variance bug would land
        // E[S_T] tens of percent low — far outside this band.
        assert!(
            rel < 1.5e-2,
            "rBergomi spot must be a martingale (H={h}, η={eta}, ρ={rho}): \
             E[S_T]={mean_st} should be ≈ S_0={s0}, rel err {rel}"
        );
    }
}

/// Martingale test: under the rBergomi variance reconstruction
/// `V_t = ξ₀(t)·exp(η·Ỹ_t − ½η²t^{2H})`, the forward-variance property
/// `E[V_t] = ξ₀(t)` must hold, because `Ỹ_t` is a centred Gaussian with
/// `Var(Ỹ_t) = t^{2H}` and so `E[exp(η·Ỹ_t − ½η²t^{2H})] = 1`.
///
/// This drives the [`RiemannLiouvilleVolterra`] generator (via a seeded
/// Philox RNG), accumulates `Ỹ_t` exactly as `RoughBergomiEuler::step`
/// does (`work[0] += ΔỸ`), and checks the Monte Carlo mean of the variance
/// multiplier against 1.
///
/// On the *pre-fix* true-fBM driver this property happened to hold too
/// (true fBM `B_H` also has `Var = t^{2H}`); what the fix changes is the
/// path *autocovariance*. The genuine guard against the pre-fix behavior
/// is `variance_reconstructs_t_pow_2h`
/// and the kernel-weight test, which pin the RL kernel specifically. This
/// test guards that the √(2H) normalisation and the `½η²t^{2H}` convexity
/// term remain mutually consistent after the swap.
#[test]
fn rbergomi_forward_variance_is_martingale() {
    let h = 0.1_f64;
    let eta = 1.9_f64;
    let xi0 = 0.04_f64;
    let t_end = 1.0_f64;
    let n = 100usize;

    let r#gen = RiemannLiouvilleVolterra::new(t_end, n, h).expect("valid generator");
    let dt = r#gen.dt();
    let mut rng = PhiloxRng::new(20240517);

    let num_paths = 200_000usize;
    let mut normals = vec![0.0; 2 * n];
    let mut increments = vec![0.0; n];

    // Accumulate E[V_t / ξ₀(t)] at the terminal time and at a mid-grid time.
    let mid = n / 2;
    let mut sum_mult_terminal = 0.0;
    let mut sum_mult_mid = 0.0;

    for _ in 0..num_paths {
        rng.fill_std_normals(&mut normals).expect("normal draws");
        r#gen.generate(&normals, &mut increments);

        // Ỹ_{t_k} = Σ_{j<k} ΔỸ_j — the same accumulation RoughBergomiEuler does.
        let mut y = 0.0;
        for (k, &d_y) in increments.iter().enumerate() {
            y += d_y;
            let t_next = (k + 1) as f64 * dt;
            let mult = (eta * y - 0.5 * eta * eta * t_next.powf(2.0 * h)).exp();
            if k + 1 == mid {
                sum_mult_mid += mult;
            }
            if k + 1 == n {
                sum_mult_terminal += mult;
            }
        }
    }

    let mean_mult_terminal = sum_mult_terminal / num_paths as f64;
    let mean_mult_mid = sum_mult_mid / num_paths as f64;

    // E[V_t] = ξ₀(t) ⇔ E[exp(η Ỹ_t − ½η²t^{2H})] = 1. The MC standard
    // error of the lognormal multiplier at η=1.9, H=0.1 over 2e5 paths is
    // a few ×1e-3; a 2% band is a safe statistical guard.
    assert!(
        (mean_mult_terminal - 1.0).abs() < 2e-2,
        "terminal forward-variance multiplier {mean_mult_terminal} should be ≈ 1; \
         E[V_T] = {} vs ξ₀ = {xi0}",
        xi0 * mean_mult_terminal
    );
    assert!(
        (mean_mult_mid - 1.0).abs() < 2e-2,
        "mid-grid forward-variance multiplier {mean_mult_mid} should be ≈ 1"
    );
}

/// rBergomi ATM-call convergence to a genuine analytic reference.
///
/// As the vol-of-vol `η → 0` the rBergomi variance `V_t = ξ₀·exp(η·Ỹ_t −
/// ½η²t^{2H})` collapses to the deterministic level `ξ₀`, so the model
/// collapses to Black-Scholes at lognormal volatility `√ξ₀`. The ATM call
/// price simulated through the full generator → discretization → spot path
/// must therefore converge to the closed-form Black-Scholes price — a
/// recognised, non-circular analytic limiting case (no golden fixture is
/// created because a genuine independent published rBergomi price is not
/// available; see the task report).
///
/// All randomness comes from a single advancing seeded Philox stream so
/// the Monte Carlo average is statistically valid: `2n` normals feed the
/// RL Volterra generator, `n` feed the independent spot component.
#[test]
fn rbergomi_small_eta_converges_to_black_scholes_atm_call() {
    let h = 0.1_f64;
    let eta = 1e-3_f64; // near-zero vol-of-vol: rBergomi → Black-Scholes
    let xi0 = 0.04_f64; // flat forward variance ⇒ BS vol √ξ₀ = 20%
    let t_end = 1.0_f64;
    let n = 100usize;
    let s0 = 100.0_f64;
    let strike = 100.0_f64; // at-the-money

    let xi = ForwardVarianceCurve::flat(xi0).expect("valid flat curve");
    let hurst = HurstExponent::new(h).expect("valid hurst");
    // r = q = 0 and ρ = 0: with ρ = 0 the η→0 limit is exactly BS(√ξ₀).
    let params = RoughBergomiParams::new(0.0, 0.0, hurst, eta, 0.0, xi).expect("valid params");
    let process = RoughBergomiProcess::new(params);
    let disc = RoughBergomiEuler::new();

    let r#gen = RiemannLiouvilleVolterra::new(t_end, n, h).expect("valid generator");
    let dt = r#gen.dt();
    let mut rng = PhiloxRng::new(20240517);

    let num_paths = 200_000usize;
    let mut vol_normals = vec![0.0; 2 * n];
    let mut spot_normals = vec![0.0; n];
    let mut increments = vec![0.0; n];
    let mut driving = vec![0.0; n];

    let mut sum_payoff = 0.0;
    for _ in 0..num_paths {
        // Single advancing stream: Volterra normals then spot normals.
        rng.fill_std_normals(&mut vol_normals)
            .expect("normal draws");
        rng.fill_std_normals(&mut spot_normals)
            .expect("normal draws");
        r#gen.generate(&vol_normals, &mut increments);
        r#gen.driving_normals_into(&vol_normals, &mut driving);

        let mut x = [s0];
        let mut work = [0.0];
        for k in 0..n {
            let t = k as f64 * dt;
            // z = [indep spot, ΔỸ Volterra increment, driving normal Z̃].
            let z = [spot_normals[k], increments[k], driving[k]];
            disc.step(&process, t, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");
        }
        sum_payoff += (x[0] - strike).max(0.0);
    }
    let mc_price = sum_payoff / num_paths as f64;

    // Analytic reference: Black-Scholes ATM call at σ = √ξ₀, r = q = 0.
    let bs_price = finstack_quant_models::closed_form::bs_price(
        &finstack_quant_models::types::OptionMarketParams {
            spot: s0,
            strike,
            rate: 0.0,
            dividend_yield: 0.0,
            volatility: xi0.sqrt(),
            time_to_expiry: t_end,
            option_type: finstack_quant_models::types::OptionType::Call,
        },
    )
    .expect("valid Black-Scholes inputs");

    // MC standard error of an ATM call over 2e5 paths is ≈ 0.03 (price
    // units); a 3% relative band comfortably covers MC noise plus the
    // tiny residual η = 1e-3 vol-of-vol bias.
    let rel = (mc_price - bs_price).abs() / bs_price;
    assert!(
        rel < 3e-2,
        "η→0 rBergomi ATM call {mc_price} should converge to Black-Scholes \
         {bs_price} (rel err {rel})"
    );
}
