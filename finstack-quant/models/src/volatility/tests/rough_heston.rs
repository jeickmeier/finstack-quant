use super::*;
fn price(
    params: &RoughHestonFourierParams,
    spot: f64,
    strike: f64,
    rate: f64,
    dividend_yield: f64,
    time_to_expiry: f64,
    call: bool,
) -> f64 {
    let contract = crate::types::OptionContractParams {
        spot,
        strike,
        rate,
        dividend_yield,
        time_to_expiry,
        option_type: crate::types::OptionType::from(call),
    };
    let controls = RoughHestonControls::new(1e-3, 1e-3).unwrap();
    params.price_european(&contract, &controls).unwrap()
}

#[test]
fn implicit_riccati_is_finite_across_stiff_lewis_contour() {
    let solver = FractionalRiccatiSolver::new(0.1, 10.0, 200).expect("valid Riccati grid");
    for frequency in [0.1, 1.0, 10.0, 50.0, 100.0, 200.0] {
        let trajectory = solver
            .solve_d(Complex64::new(frequency, -0.5), 10.0, 0.3, -0.7)
            .unwrap();
        assert!(trajectory.iter().all(|value| value.is_finite()));
    }
}

#[test]
fn stiff_rough_heston_price_matches_refined_native_solver() {
    let params = RoughHestonFourierParams::new(0.04, 10.0, 0.04, 0.3, -0.7, 0.1)
        .expect("valid stiff parameters");
    let price = price(&params, 100.0, 100.0, 0.0, 0.0, 10.0, true);
    let refined = 100.0 - 100.0 * params.lewis_grid(10.0, 0.0, 1600, 16, 256.0).unwrap().0 / PI;
    assert!(price > 20.0 && price < 30.0, "stiff ATM call: {price}");
    assert!(
        (price - refined).abs() < 1e-3,
        "price={price}, refined={refined}"
    );
}

#[test]
fn deterministic_variance_limit_matches_gaussian_characteristic_and_black_price() {
    let params = RoughHestonFourierParams::new(0.04, 10.0, 0.04, 1e-8, 0.0, 0.1)
        .expect("valid deterministic limit");
    let frequency = Complex64::new(1.0, 0.0);
    let actual = params.char_func(frequency, 0.0, 0.0, 10.0);
    let gaussian =
        (-0.5 * 0.04 * 10.0 * (frequency * frequency + Complex64::i() * frequency)).exp();
    assert!(
        (actual - gaussian).norm() < 2e-6,
        "actual={actual}, gaussian={gaussian}"
    );
    let price = price(&params, 100.0, 100.0, 0.0, 0.0, 10.0, true);
    let black = crate::closed_form::black_call(100.0, 100.0, 0.2, 10.0);
    assert!((price - black).abs() < 1e-4, "rough={price}, Black={black}");
}

#[test]
fn failed_rough_heston_nodes_remain_visible() {
    let base = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1)
        .expect("valid base parameters");
    let params = RoughHestonFourierParams {
        vol_of_vol: f64::INFINITY,
        ..base
    };
    let contract = crate::types::OptionContractParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.0,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: crate::types::OptionType::Call,
    };
    assert!(
        params
            .price_european(&contract, &RoughHestonControls::new(1e-4, 1e-4).unwrap())
            .is_err()
    );
}

#[test]
fn valid_params() {
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).is_ok());
}

#[test]
fn rejects_invalid_v0() {
    assert!(RoughHestonFourierParams::new(0.0, 2.0, 0.04, 0.3, -0.7, 0.1).is_err());
    assert!(RoughHestonFourierParams::new(-0.01, 2.0, 0.04, 0.3, -0.7, 0.1).is_err());
    assert!(RoughHestonFourierParams::new(f64::NAN, 2.0, 0.04, 0.3, -0.7, 0.1).is_err());
}

#[test]
fn rejects_invalid_kappa() {
    assert!(RoughHestonFourierParams::new(0.04, 0.0, 0.04, 0.3, -0.7, 0.1).is_err());
    assert!(RoughHestonFourierParams::new(0.04, -1.0, 0.04, 0.3, -0.7, 0.1).is_err());
}

#[test]
fn rejects_invalid_theta() {
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.0, 0.3, -0.7, 0.1).is_err());
}

#[test]
fn rejects_invalid_sigma() {
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.0, -0.7, 0.1).is_err());
}

#[test]
fn rejects_invalid_rho() {
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -1.0, 0.1).is_err());
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, 1.0, 0.1).is_err());
}

#[test]
fn rejects_invalid_hurst() {
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.0).is_err());
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.5).is_err());
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, -0.1).is_err());
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.6).is_err());
    assert!(RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, f64::NAN).is_err());
}

#[test]
fn rough_heston_params_serde_validates_on_deserialize() {
    // Valid JSON round-trips.
    let p = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let json = serde_json::to_string(&p).expect("serialize");
    let back: RoughHestonFourierParams = serde_json::from_str(&json).expect("round-trip");
    assert_eq!(p, back);

    // Out-of-range rho rejected.
    let bad_rho = r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"sigma":0.3,"rho":1.5,"hurst":0.1}"#;
    assert!(serde_json::from_str::<RoughHestonFourierParams>(bad_rho).is_err());

    // Out-of-range hurst rejected (H must be in (0, 0.5)).
    let bad_hurst = r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"sigma":0.3,"rho":-0.7,"hurst":0.7}"#;
    assert!(serde_json::from_str::<RoughHestonFourierParams>(bad_hurst).is_err());

    // Unknown field rejected.
    let unknown =
        r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"sigma":0.3,"rho":-0.7,"hurst":0.1,"x":1}"#;
    assert!(serde_json::from_str::<RoughHestonFourierParams>(unknown).is_err());
}

#[test]
fn riccati_grid_validates_inputs_and_preserves_positive_integral_order() {
    for hurst in [0.0, 0.5, f64::NAN, f64::INFINITY] {
        assert!(FractionalRiccatiSolver::new(hurst, 1.0, 4).is_err());
    }
    assert!(FractionalRiccatiSolver::new(0.1, 1.0, 0).is_err());
    assert!(FractionalRiccatiSolver::new(0.1, f64::NAN, 4).is_err());
    assert!(FractionalRiccatiSolver::new(0.1, f64::from_bits(1), 4).is_err());
    assert!(FractionalRiccatiSolver::new(0.1, 1.0, usize::MAX).is_err());
    let solver = FractionalRiccatiSolver::new(0.5_f64.next_down(), 1.0, 4)
        .expect("valid near-classical integral order");
    let constant = Complex64::new(1.0, 0.0);
    let integral = solver.fractional_integral_d(&[constant; 5]);
    assert!((integral - constant).norm() < 1e-12);
}

#[test]
fn riccati_initial_condition() {
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, 100).expect("valid Riccati grid");
    let u = Complex64::new(1.0, 0.0);
    let d = solver.solve_d(u, 2.0, 0.3, -0.7).unwrap();
    assert_eq!(d[0], Complex64::new(0.0, 0.0), "D(0) must be zero");
}

#[test]
fn riccati_trajectory_length() {
    let n = 50;
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, n).expect("valid Riccati grid");
    let u = Complex64::new(1.0, 0.0);
    let d = solver.solve_d(u, 2.0, 0.3, -0.7).unwrap();
    assert_eq!(d.len(), n + 1);
}

#[test]
fn riccati_values_finite() {
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, 200).expect("valid Riccati grid");
    let u = Complex64::new(5.0, 0.0);
    let d = solver.solve_d(u, 2.0, 0.3, -0.7).unwrap();
    for (j, val) in d.iter().enumerate() {
        assert!(val.is_finite(), "D[{j}] is not finite: {val}");
    }
}

#[test]
fn riccati_c_zero_for_zero_d() {
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, 100).expect("valid Riccati grid");
    let d_zero = vec![Complex64::new(0.0, 0.0); 101];
    let c = solver.solve_c(&d_zero, 2.0, 0.04);
    assert!(c.norm() < 1e-15, "C should be zero for zero D trajectory");
}

/// Regression: the Riccati constant term must satisfy a(−i) = 0, so
/// D(−i, ·) ≡ 0 along the whole trajectory. This is the martingale
/// condition E[S_T/F] = 1; the old sign error gave a(−i) = 1.
#[test]
fn riccati_martingale_condition_d_at_minus_i_is_zero() {
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, 200).expect("valid Riccati grid");
    let d = solver
        .solve_d(Complex64::new(0.0, -1.0), 2.0, 0.3, -0.7)
        .unwrap();
    for (j, val) in d.iter().enumerate() {
        assert!(
            val.norm() < 1e-12,
            "martingale condition violated: D(−i)[{j}] = {val}"
        );
    }
}

/// `I^{1−α}D` reduces to plain trapezoidal-like integration sanity: for a
/// constant trajectory D ≡ c, I^{1−α}D(T) = c·T^{1−α}/Γ(2−α) exactly.
#[test]
fn fractional_integral_constant_trajectory() {
    let hurst = 0.1;
    let t = 1.5;
    let solver = FractionalRiccatiSolver::new(hurst, t, 200).expect("valid Riccati grid");
    let c = Complex64::new(0.7, -0.3);
    let traj = vec![c; 201];

    let alpha = hurst + 0.5;
    let expected = c * t.powf(1.0 - alpha)
        / ln_gamma(2.0 - alpha)
            .expect("positive Gamma argument")
            .exp();
    let actual = solver.fractional_integral_d(&traj);
    assert!(
        (actual - expected).norm() < 1e-12,
        "I^{{1−α}} of a constant must be exact: got {actual}, expected {expected}"
    );
}

#[test]
fn char_func_at_zero() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let phi_0 = params.char_func(Complex64::new(0.0, 0.0), 0.05, 0.0, 1.0);
    // φ(0) = 1 for characteristic functions
    assert!(
        (phi_0.re - 1.0).abs() < 1e-6,
        "φ(0) should be ~1, got {phi_0}"
    );
    assert!(phi_0.im.abs() < 1e-6, "Im(φ(0)) should be ~0, got {phi_0}");
}

#[test]
fn char_func_real_frequency_converges_to_refined_solution() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1)
        .expect("valid ordinary parameters");
    let frequency = Complex64::new(10.0, 0.0);
    let actual = params.char_func(frequency, 0.05, 0.0, 1.0);
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, 6400).expect("valid Riccati grid");
    let refined = params
        .demeaned_char_func(&solver, frequency)
        .expect("refined characteristic function")
        * (Complex64::i() * frequency * 0.05).exp();
    assert!(actual.is_finite());
    assert!(
        (actual - refined).norm() < CHARACTERISTIC_TOLERANCE,
        "actual={actual}, refined={refined}"
    );
}

#[test]
fn char_func_bounded() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    for u_re in [0.1, 1.0, 5.0, 10.0, 20.0] {
        let phi = params.char_func(Complex64::new(u_re, 0.0), 0.05, 0.0, 1.0);
        // Allow small numerical overshoot from the Adams scheme
        assert!(
            phi.norm() <= 1.0 + 1e-2,
            "|φ({u_re})| should be ≤ 1 (within tolerance), got {:.6}",
            phi.norm()
        );
    }
}

/// Regression: φ(−i, T) = E[S_T/S_0] = e^{(r−q)T} (martingale
/// property of the discounted spot). With the correct Riccati constant
/// term D(−i, ·) ≡ 0 so this holds essentially exactly.
#[test]
fn char_func_martingale_property() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let r = 0.05;
    let q = 0.02;
    let t = 1.0;
    let phi = params.char_func(Complex64::new(0.0, -1.0), r, q, t);
    let expected = ((r - q) * t).exp();
    assert!(
        (phi.re - expected).abs() < 1e-10 && phi.im.abs() < 1e-10,
        "φ(−i) should equal e^{{(r−q)T}} = {expected}, got {phi}"
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn call_price_positive_and_bounded() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let call = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, true);
    assert!(call > 0.0, "Call should be positive, got {call}");
    assert!(call < 100.0, "Call should be < spot, got {call}");
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn put_price_positive_and_bounded() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let put = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, false);
    assert!(put > 0.0, "Put should be positive, got {put}");
    assert!(put < 100.0, "Put should be < strike, got {put}");
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn put_call_parity() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let s = 100.0;
    let k = 100.0;
    let r = 0.05;
    let q = 0.02;
    let t = 1.0;

    let call = price(&params, s, k, r, q, t, true);
    let put = price(&params, s, k, r, q, t, false);

    let lhs = call - put;
    let rhs = s * (-q * t).exp() - k * (-r * t).exp();

    assert!(
        (lhs - rhs).abs() < 0.05,
        "Put-call parity violated: C−P = {lhs:.6}, Se^{{-qT}} − Ke^{{-rT}} = {rhs:.6}"
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn moneyness_ordering() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let itm = price(&params, 100.0, 90.0, 0.05, 0.0, 1.0, true);
    let atm = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, true);
    let otm = price(&params, 100.0, 110.0, 0.05, 0.0, 1.0, true);

    assert!(itm > atm, "ITM > ATM: {itm:.4} vs {atm:.4}");
    assert!(atm > otm, "ATM > OTM: {atm:.4} vs {otm:.4}");
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn prices_non_negative() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    for &k in &[80.0, 90.0, 100.0, 110.0, 120.0] {
        let call = price(&params, 100.0, k, 0.05, 0.0, 1.0, true);
        let put = price(&params, 100.0, k, 0.05, 0.0, 1.0, false);
        assert!(call >= 0.0, "Negative call for K={k}: {call}");
        assert!(put >= 0.0, "Negative put for K={k}: {put}");
    }
}

#[test]
fn expired_option() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let itm_call = price(&params, 100.0, 90.0, 0.05, 0.0, 0.0, true);
    assert!(
        (itm_call - 10.0).abs() < 1e-10,
        "Expired ITM call: {itm_call}"
    );
    let otm_call = price(&params, 100.0, 110.0, 0.05, 0.0, 0.0, true);
    assert!(otm_call.abs() < 1e-10, "Expired OTM call: {otm_call}");
}

// Black-Scholes limit golden values (σ → 0, B1/M7 regression)

/// With vanishing vol-of-vol and v₀ = θ the variance is deterministic at
/// θ, so the model degenerates to Black-Scholes at vol √θ. This is a
/// genuine external reference (no circularity): the pre-fix pricer
/// returned 34.22 / 12.66 / 0.00 against the true 24.59 / 10.45 / 3.25.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bs_limit_call_prices_across_moneyness() {
    let vol = 0.2;
    let params =
        RoughHestonFourierParams::new(vol * vol, 2.0, vol * vol, 1e-3, 0.0, 0.1).expect("valid");
    let spot: f64 = 100.0;
    let r: f64 = 0.05;
    let q: f64 = 0.0;
    let t: f64 = 1.0;
    let forward = spot * ((r - q) * t).exp();
    let df = (-r * t).exp();

    // Bound both absolute and relative error in the deterministic-variance
    // limit. The pre-fix pricer was off by 10-40% here; the implicit time
    // solver and origin-resolved Fourier grid also remove its later bias.
    for &strike in &[80.0, 100.0, 120.0] {
        let rough = price(&params, spot, strike, r, q, t, true);
        let bs = df * crate::closed_form::black_call(forward, strike, vol, t);
        let abs_err = (rough - bs).abs();
        let rel = abs_err / bs;
        assert!(
            abs_err < 1e-2 && rel < 2e-2,
            "σ→0 rough Heston call (K={strike}) must match Black-Scholes: \
             rough={rough:.6}, bs={bs:.6}, abs={abs_err:.2e}, rel={rel:.2e}"
        );
    }
}

/// Direct put pricing against the same Black-Scholes limit — guards the
/// put leg independently rather than only through put-call parity.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bs_limit_put_prices_across_moneyness() {
    let vol = 0.2;
    let params =
        RoughHestonFourierParams::new(vol * vol, 2.0, vol * vol, 1e-3, 0.0, 0.1).expect("valid");
    let spot: f64 = 100.0;
    let r: f64 = 0.05;
    let q: f64 = 0.0;
    let t: f64 = 1.0;
    let forward = spot * ((r - q) * t).exp();
    let df = (-r * t).exp();

    for &strike in &[80.0, 100.0, 120.0] {
        let rough = price(&params, spot, strike, r, q, t, false);
        let bs = df * crate::closed_form::black_put(forward, strike, vol, t);
        let abs_err = (rough - bs).abs();
        let rel = abs_err / bs;
        assert!(
            abs_err < 1e-2 && rel < 2e-2,
            "σ→0 rough Heston put (K={strike}) must match Black-Scholes: \
             rough={rough:.6}, bs={bs:.6}, abs={abs_err:.2e}, rel={rel:.2e}"
        );
    }
}

// Convergence to standard Heston at H → 0.5

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn matches_standard_heston_near_h_half_across_moneyness() {
    // With H close to 0.5 (α → 1) the fractional Riccati reduces to the
    // classical Heston Riccati and I^{1−α}D → D(T), so rough Heston must
    // agree with the classical Heston pricer tightly — across moneyness,
    // not just ATM. The pre-fix suite used a 15% ATM-only tolerance that
    // could not see B1/M7.
    let v0 = 0.04;
    let kappa = 2.0;
    let theta = 0.04;
    let sigma = 0.3;
    let rho = -0.5;

    let rough = RoughHestonFourierParams::new(v0, kappa, theta, sigma, rho, 0.499).expect("valid");
    let standard =
        crate::volatility::heston::HestonParams::new(v0, kappa, theta, sigma, rho).expect("valid");

    let spot = 100.0;
    let r = 0.05;
    let q = 0.0;
    let t = 1.0;

    for &strike in &[80.0, 90.0, 100.0, 110.0, 120.0] {
        let rough_price = price(&rough, spot, strike, r, q, t, true);
        let heston_price = {
            let dynamics = &crate::monte_carlo::process::heston::HestonProcessParams {
                r,
                q,
                model: standard,
            };
            crate::closed_form::heston_price(
                &crate::types::OptionContractParams {
                    spot,
                    strike,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: t,
                    option_type: crate::types::OptionType::Call,
                },
                &dynamics.model,
            )
        }
        .expect("checked Heston price");
        let rel_diff = (rough_price - heston_price).abs() / heston_price;
        assert!(
            rel_diff < 5e-3,
            "Rough Heston (H≈0.5, K={strike}) must match standard Heston: \
             rough={rough_price:.6}, heston={heston_price:.6}, rel_diff={rel_diff:.4e}"
        );
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn price_increases_with_vol_of_vol() {
    // Higher sigma generally increases OTM option value
    let base = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.2, -0.7, 0.3).expect("valid");
    let high = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.6, -0.7, 0.3).expect("valid");

    let base_price = price(&base, 100.0, 100.0, 0.05, 0.0, 1.0, true);
    let high_price = price(&high, 100.0, 100.0, 0.05, 0.0, 1.0, true);

    // For OTM puts, vol-of-vol effect is clearly visible
    let base_otm = price(&base, 100.0, 80.0, 0.05, 0.0, 1.0, false);
    let high_otm = price(&high, 100.0, 80.0, 0.05, 0.0, 1.0, false);

    assert!(
        high_otm > base_otm,
        "Higher sigma should increase OTM put: base={base_otm:.6}, high={high_otm:.6}"
    );

    assert!(
        base_price > 0.0,
        "Base ATM call should be positive: {base_price}"
    );
    assert!(
        high_price > 0.0,
        "High ATM call should be positive: {high_price}"
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn price_increases_with_time() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let short_t = price(&params, 100.0, 100.0, 0.05, 0.0, 0.25, true);
    let long_t = price(&params, 100.0, 100.0, 0.05, 0.0, 1.0, true);

    assert!(
        long_t > short_t,
        "Longer maturity should have higher ATM call: short={short_t:.4}, long={long_t:.4}"
    );
}

#[test]
fn finite_roughness_matches_independent_fractional_reference() {
    // Independent fractional product-integration refinement benchmark,
    // MODELS-ANALYTIC rough-Heston record, unit ATM with finite vol-of-vol.
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).unwrap();
    let contract = crate::types::OptionContractParams {
        spot: 1.0,
        strike: 1.0,
        rate: 0.0,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: crate::types::OptionType::Call,
    };
    let tol = RoughHestonControls::new(1e-6, 1e-4).unwrap();
    let value = params.price_european(&contract, &tol).unwrap();
    assert!(
        (value - 0.075750688498).abs() < 1e-6,
        "finite-H premium {value}"
    );
}

#[test]
fn short_expiry_frequency_truncation_cannot_hide_behind_time_convergence() {
    let params = RoughHestonFourierParams::new(0.01, 2.0, 0.01, 1e-8, 0.0, 0.1).unwrap();
    let c = crate::types::OptionContractParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.0,
        dividend_yield: 0.0,
        time_to_expiry: 1.0 / 365.0,
        option_type: crate::types::OptionType::Call,
    };
    let result = params.price_european(&c, &RoughHestonControls::new(1e-4, 1e-3).unwrap());
    match result {
        Ok(p) => assert!((p - 0.2088157).abs() < 1e-4),
        Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::SolverConvergenceFailed { .. },
        )) => (),
        Err(other) => panic!("unexpected error: {other}"),
    }
}
