//! Independent fractional references use El Euch–Rosenbaum with flat forward
//! variance, integrating the Riccati forcing on 2,048 product-integration steps.
//! A 96-point Gauss–Legendre rule after a tangent substitution covers the Lewis
//! half-line. The 512/1,024/2,048 refinements agree well within the supplied
//! 0.001 absolute pricing budget. Limit prices use QuantLib blackFormula and
//! AnalyticHestonEngine (160-point Gauss–Laguerre).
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
fn stiff_rough_heston_price_matches_fractional_reference() {
    let params = RoughHestonFourierParams::new(0.04, 10.0, 0.04, 0.3, -0.7, 0.1)
        .expect("valid stiff parameters");
    let price = price(&params, 100.0, 100.0, 0.0, 0.0, 10.0, true);
    assert!((price - 24.68575113).abs() < 1e-3, "stiff ATM call {price}");
}

#[test]
fn deterministic_variance_limit_matches_gaussian_characteristic_and_black_price() {
    let params = RoughHestonFourierParams::new(0.04, 10.0, 0.04, 1e-8, 0.0, 0.1)
        .expect("valid deterministic limit");
    let frequency = Complex64::new(1.0, 0.0);
    let solver = FractionalRiccatiSolver::new(0.1, 10.0, 6400).unwrap();
    let actual = params
        .weighted_transform(
            &solver,
            frequency,
            0.0,
            1.0,
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .unwrap();
    // Gaussian characteristic function at integrated variance 0.4.
    let gaussian = Complex64::new(0.8024106473425202, -0.16265669081533915);
    assert!(
        (actual - gaussian).norm() < 2e-6,
        "actual={actual}, gaussian={gaussian}"
    );
    let price = price(&params, 100.0, 100.0, 0.0, 0.0, 10.0, true);
    let black = 24.817036595415075;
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
    let bad_rho = r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"vol_of_vol":0.3,"rho":1.5,"hurst":0.1}"#;
    assert!(serde_json::from_str::<RoughHestonFourierParams>(bad_rho).is_err());

    // Out-of-range hurst rejected (H must be in (0, 0.5)).
    let bad_hurst =
        r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"vol_of_vol":0.3,"rho":-0.7,"hurst":0.7}"#;
    assert!(serde_json::from_str::<RoughHestonFourierParams>(bad_hurst).is_err());

    // Unknown field rejected.
    let unknown =
        r#"{"v0":0.04,"kappa":2.0,"theta":0.04,"vol_of_vol":0.3,"rho":-0.7,"hurst":0.1,"x":1}"#;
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
    let [real, imag] = solver.fractional_integral_d(&[constant; 5]).unwrap();
    let integral = Complex64::new(real.checked_value().unwrap(), imag.checked_value().unwrap());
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
    let [real, imag] = solver.solve_c(&d_zero, 2.0, 0.04).unwrap();
    let c = Complex64::new(real.checked_value().unwrap(), imag.checked_value().unwrap());
    assert!(c.norm() < 1e-15, "C should be zero for zero D trajectory");
}

#[test]
fn riccati_trapezoids_preserve_scale_across_coefficients() {
    // Unit-time linear D from zero to ±2^-1022. Each trapezoidal integral
    // is ±2^-1023. κθ = 2^1024 gives ±2 exactly after weighting.
    let solver = FractionalRiccatiSolver::new(0.25, 1.0, 1).expect("one interval");
    let trajectory = [
        Complex64::default(),
        Complex64::new(f64::MIN_POSITIVE, -f64::MIN_POSITIVE),
    ];
    let [real, imag] = solver
        .solve_c(&trajectory, 8.98846567431158e307, 2.0)
        .unwrap();
    assert_eq!(real.checked_value().unwrap(), 2.0);
    assert_eq!(imag.checked_value().unwrap(), -2.0);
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

    // Constant-trajectory integral at order 0.4, evaluated with math.gamma.
    let expected = Complex64::new(0.9278585461583052, -0.39765366263927365);
    let [real, imag] = solver.fractional_integral_d(&traj).unwrap();
    let actual = Complex64::new(real.checked_value().unwrap(), imag.checked_value().unwrap());
    assert!(
        (actual - expected).norm() < 1e-12,
        "I^{{1−α}} of a constant must be exact: got {actual}, expected {expected}"
    );
}

#[test]
fn demeaned_characteristic_function_matches_independent_fractional_grid() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).unwrap();
    let solver = FractionalRiccatiSolver::new(0.1, 1.0, 6400).unwrap();
    let mut d = Vec::new();
    let mut f = Vec::new();
    // The normalized transform at zero and -i is exactly one. Nonzero
    // frequencies allow 1e-6 for discretization across the two meshes.
    for (re, im, expected_re, expected_im, tolerance) in [
        (0.0, 0.0, 1.0, 0.0, 1e-12),
        (0.0, -1.0, 1.0, 0.0, 1e-10),
        (0.1, 0.0, 0.99978472, -0.00199811, 1e-6),
        (1.0, 0.0, 0.97886814, -0.01816171, 1e-6),
        (5.0, 0.0, 0.62871986, 0.02856640, 1e-6),
        (10.0, 0.0, 0.19942361, 0.12623094, 1e-6),
        (20.0, 0.0, -0.01771383, 0.01319976, 1e-6),
    ] {
        let u = Complex64::new(re, im);
        let phi = params
            .weighted_transform(&solver, u, 0.0, 1.0, &mut d, &mut f)
            .unwrap();
        assert!(phi.norm() <= 1.0);
        assert!(
            (phi - Complex64::new(expected_re, expected_im)).norm() < tolerance,
            "u={u} phi={phi}"
        );
    }
    assert!(
        params
            .weighted_transform(
                &solver,
                Complex64::new(f64::NAN, 0.0),
                0.0,
                1.0,
                &mut d,
                &mut f
            )
            .is_err()
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn discounted_call_and_put_match_fractional_reference() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let s = 100.0;
    let k = 100.0;
    let r = 0.05;
    let q = 0.02;
    let t = 1.0;

    let call = price(&params, s, k, r, q, t, true);
    let put = price(&params, s, k, r, q, t, false);

    assert!((call - 9.02609056).abs() < 1e-3);
    assert!((put - 6.12916568).abs() < 1e-3);
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn strike_grid_preserves_price_bounds_and_ordering() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid");
    let prices = [
        (80.0, 25.05996761, 1.15832157),
        (90.0, 17.07240101, 2.68304922),
        (100.0, 10.36502547, 5.48796792),
        (110.0, 5.38249313, 10.01772983),
        (120.0, 2.28404893, 16.43157987),
    ]
    .map(|(k, expected_call, expected_put)| {
        let call = price(&params, 100.0, k, 0.05, 0.0, 1.0, true);
        let put = price(&params, 100.0, k, 0.05, 0.0, 1.0, false);
        assert!((call - expected_call).abs() < 1e-3, "K={k} call {call}");
        assert!((put - expected_put).abs() < 1e-3, "K={k} put {put}");
        assert!(call >= 0.0, "Negative call for K={k}: {call}");
        assert!(put >= 0.0, "Negative put for K={k}: {put}");
        (call, put)
    });
    let [_, (itm, _), (atm, put), (otm, _), _] = prices;
    assert!(atm > 0.0, "Call should be positive, got {atm}");
    assert!(atm < 100.0, "Call should be < spot, got {atm}");
    assert!(put > 0.0, "Put should be positive, got {put}");
    assert!(put < 100.0, "Put should be < strike, got {put}");
    assert!(itm > atm, "ITM > ATM: {itm:.4} vs {atm:.4}");
    assert!(atm > otm, "ATM > OTM: {atm:.4} vs {otm:.4}");

    let short = price(&params, 100.0, 100.0, 0.05, 0.0, 0.25, true);
    assert!((short - 4.46051793).abs() < 1e-3);
    assert!(
        atm > short,
        "Longer maturity should have higher ATM call: short={short:.4}, long={atm:.4}"
    );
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

// Black-Scholes limit values (σ → 0, B1/M7 regression)

/// With vanishing vol-of-vol and v₀ = θ the variance is deterministic at
/// θ, so the model degenerates to Black-Scholes at vol √θ. This is a
/// genuine external reference (no circularity): the pre-fix pricer
/// returned 34.22 / 12.66 / 0.00 against the true 24.59 / 10.45 / 3.25.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bs_limit_call_prices_across_moneyness() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 1e-3, 0.0, 0.1).unwrap();
    // One cent covers the finite vol-of-vol approximation to the Black limit.
    for (strike, expected) in [
        (80.0, 24.58883544392776),
        (100.0, 10.450583572185577),
        (120.0, 3.2474774165608165),
    ] {
        let call = price(&params, 100.0, strike, 0.05, 0.0, 1.0, true);
        assert!((call - expected).abs() < 1e-2, "K={strike} call {call}");
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bs_limit_put_prices_across_moneyness() {
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 1e-3, 0.0, 0.1).unwrap();
    for (strike, expected) in [
        (80.0, 0.6871894039848733),
        (100.0, 5.573526022256966),
        (120.0, 17.395008356646496),
    ] {
        let put = price(&params, 100.0, strike, 0.05, 0.0, 1.0, false);
        assert!((put - expected).abs() < 1e-2, "K={strike} put {put}");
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
    // Retain the 0.5% limit comparison for H=0.499.
    for (strike, expected) in [
        (80.0, 24.937266717612196),
        (90.0, 16.9662416118307),
        (100.0, 10.368685937786815),
        (110.0, 5.562389653470972),
        (120.0, 2.5926794618163953),
    ] {
        let premium = price(&rough, 100.0, strike, 0.05, 0.0, 1.0, true);
        assert!(
            (premium - expected).abs() < 5e-3 * expected,
            "K={strike} call {premium}"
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

    assert!((base_price - 10.45206809).abs() < 1e-3);
    assert!((high_price - 9.98221925).abs() < 1e-3);
    assert!((base_otm - 1.01948371).abs() < 1e-3);
    assert!((high_otm - 1.38654094).abs() < 1e-3);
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
    let price = result.expect("short-expiry Gaussian limit should resolve");
    assert!((price - 0.20881569492069652).abs() < 1e-4);
}

#[test]
fn lewis_log_transform_matches_independent_fractional_power_series() {
    // MODELS-ANALYTIC-12 records the two finite-H series and their
    // 512-step product integration errors, both below 4e-8 in modulus.
    for (kappa, sigma, rho, t, re, im) in [
        (0.8, 0.2, -0.6, 0.3, -0.039898590639, 0.002546774559),
        (0.1, 0.8, 0.8, 0.2, -0.024924161263, -0.007290870093),
    ] {
        let params = RoughHestonFourierParams::new(0.04, kappa, 0.05, sigma, rho, 0.25).unwrap();
        let solver = FractionalRiccatiSolver::new(0.25, t, 512).unwrap();
        let log = params
            .log_transform(
                &solver,
                Complex64::new(2.5, -0.5),
                &mut Vec::new(),
                &mut Vec::new(),
            )
            .unwrap();
        assert!((log - Complex64::new(re, im)).norm() < 4e-8, "log={log}");
    }
}

#[test]
fn lewis_dyadic_tail_encloses_the_reference_at_unit_atm() {
    // Record 12, G(200) ≈ 6.51705. Bound rounded to four significant figures.
    let params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).unwrap();
    let tail = params.tail_bound(1.0, 200.0).unwrap();
    assert!((tail - 4.995e-7).abs() < 5e-11);
}
