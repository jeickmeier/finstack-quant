use super::*;
use crate::closed_form::{bachelier_call, bachelier_put, black_call, black_put, black_vega};

fn invert_black(price: f64, forward: f64, strike: f64, expiry: f64, is_call: bool) -> Result<f64> {
    implied_vol(
        &OptionModel::Black76 {
            forward,
            strike,
            expiry,
            is_call,
        },
        price,
        &IvControls::new(20.0, 1e-15, 200, 0.0, 1e-8)?,
    )
}
fn invert_normal(price: f64, forward: f64, strike: f64, expiry: f64, is_call: bool) -> Result<f64> {
    implied_vol(
        &OptionModel::Bachelier {
            forward,
            strike,
            expiry,
            is_call,
        },
        price,
        &IvControls::new(1e3, 1e-17, 200, 0.0, 1e-8)?,
    )
}

/// Base round-trip tolerance on implied volatility (σ_implied vs σ_true).
const VOL_TOL: f64 = 1e-12;

/// Compute a dynamic tolerance that accounts for the fundamental
/// floating-point precision limit of the OTM conversion.
///
/// For deep ITM options, `otm_price = price - intrinsic` loses
/// significant digits. The resulting vol error is bounded by
/// `ε × intrinsic / vega`, which exceeds 1e-12 for extreme cases.
fn rt_tolerance_black(forward: f64, strike: f64, sigma: f64, t: f64, is_call: bool) -> f64 {
    let intrinsic = if is_call {
        (forward - strike).max(0.0)
    } else {
        (strike - forward).max(0.0)
    };
    let vega = black_vega(forward, strike, sigma, t);
    let precision_limit = if vega > f64::MIN_POSITIVE {
        f64::EPSILON * intrinsic / vega
    } else {
        0.0
    };
    // Use base tolerance or the cancellation-limited precision (with 4× safety factor)
    VOL_TOL.max(precision_limit * 4.0)
}

/// Compute price from vol, then recover vol, assert round-trip accuracy.
fn assert_rt_black(forward: f64, strike: f64, sigma: f64, t: f64, is_call: bool) {
    let price = if is_call {
        black_call(forward, strike, sigma, t)
    } else {
        black_put(forward, strike, sigma, t)
    };

    let implied = invert_black(price, forward, strike, t, is_call).unwrap_or_else(|_| {
        panic!(
            "invert_black failed: F={forward}, K={strike}, σ={sigma}, T={t}, \
             call={is_call}, price={price:.6e}"
        )
    });

    let err = (implied - sigma).abs();
    let tol = rt_tolerance_black(forward, strike, sigma, t, is_call);
    assert!(
        err < tol,
        "Black round-trip |{implied:.15e} - {sigma:.15e}| = {err:.2e} > {tol:.2e} \
         (F={forward}, K={strike}, T={t}, call={is_call})"
    );
}

fn assert_rt_bach(forward: f64, strike: f64, sigma: f64, t: f64, is_call: bool) {
    let price = if is_call {
        bachelier_call(forward, strike, sigma, t)
    } else {
        bachelier_put(forward, strike, sigma, t)
    };

    let implied = invert_normal(price, forward, strike, t, is_call).unwrap_or_else(|_| {
        panic!(
            "invert_normal failed: F={forward}, K={strike}, σ_n={sigma}, T={t}, \
                 call={is_call}, price={price:.6e}"
        )
    });

    let err = (implied - sigma).abs();
    assert!(
        err < VOL_TOL,
        "Bachelier round-trip |{implied:.15e} - {sigma:.15e}| = {err:.2e} > {VOL_TOL:.2e} \
         (F={forward}, K={strike}, T={t}, call={is_call})"
    );
}

#[test]
fn black_rt_atm_various_expiries() {
    let f = 0.05;
    let k = 0.05;
    let sigma = 0.20;
    for &t in &[0.25, 0.5, 1.0, 2.0, 5.0, 10.0] {
        assert_rt_black(f, k, sigma, t, true);
        assert_rt_black(f, k, sigma, t, false);
    }
}

#[test]
fn black_rt_various_vols() {
    let f = 0.05;
    let k = 0.05;
    let t = 1.0;
    for &sigma in &[0.01, 0.05, 0.10, 0.20, 0.50, 1.0, 2.0] {
        assert_rt_black(f, k, sigma, t, true);
        assert_rt_black(f, k, sigma, t, false);
    }
}

#[test]
fn black_rt_otm_calls() {
    let f = 0.05;
    let sigma = 0.20;
    let t = 1.0;
    for &k in &[0.055, 0.06, 0.07, 0.08, 0.10] {
        assert_rt_black(f, k, sigma, t, true);
    }
}

#[test]
fn black_rt_otm_puts() {
    let f = 0.05;
    let sigma = 0.20;
    let t = 1.0;
    for &k in &[0.045, 0.04, 0.03, 0.02] {
        assert_rt_black(f, k, sigma, t, false);
    }
}

#[test]
fn black_rt_itm_calls() {
    let f = 0.05;
    let sigma = 0.20;
    let t = 1.0;
    for &k in &[0.045, 0.04, 0.03, 0.02] {
        assert_rt_black(f, k, sigma, t, true);
    }
}

#[test]
fn black_rt_itm_puts() {
    let f = 0.05;
    let sigma = 0.20;
    let t = 1.0;
    for &k in &[0.055, 0.06, 0.07, 0.08] {
        assert_rt_black(f, k, sigma, t, false);
    }
}

#[test]
fn black_rt_deep_otm() {
    let f = 0.05;
    let sigma = 0.20;
    let t = 1.0;
    // Call K = 2F, Put K = F/2
    assert_rt_black(f, 0.10, sigma, t, true);
    assert_rt_black(f, 0.025, sigma, t, false);
}

#[test]
fn black_rt_near_zero_vol() {
    let f = 0.05;
    let k = 0.05;
    let t = 1.0;
    assert_rt_black(f, k, 0.001, t, true);
    assert_rt_black(f, k, 0.001, t, false);
}

#[test]
fn black_rt_high_vol() {
    let f = 0.05;
    let k = 0.05;
    let t = 1.0;
    assert_rt_black(f, k, 3.0, t, true);
    assert_rt_black(f, k, 3.0, t, false);
}

#[test]
fn black_rt_short_expiry() {
    let f = 0.05;
    let sigma = 0.20;
    for &k in &[0.05, 0.055, 0.045] {
        assert_rt_black(f, k, sigma, 0.01, true);
        assert_rt_black(f, k, sigma, 0.01, false);
    }
}

#[test]
fn black_rt_long_expiry() {
    let f = 0.05;
    let k = 0.05;
    let sigma = 0.20;
    assert_rt_black(f, k, sigma, 30.0, true);
    assert_rt_black(f, k, sigma, 30.0, false);
}

#[test]
fn black_rt_equity_like() {
    // Typical equity parameters: S=100, K=100, σ=30%, T=0.5
    let f = 100.0;
    let sigma = 0.30;
    let t = 0.5;
    for &k in &[80.0, 90.0, 100.0, 110.0, 120.0] {
        assert_rt_black(f, k, sigma, t, true);
        assert_rt_black(f, k, sigma, t, false);
    }
}

#[test]
fn black_put_call_parity_consistency() {
    let f = 0.05;
    let k = 0.06;
    let sigma = 0.25;
    let t = 1.0;

    let call_price = black_call(f, k, sigma, t);
    let put_price = black_put(f, k, sigma, t);

    let vol_from_call = invert_black(call_price, f, k, t, true).expect("call should succeed");
    let vol_from_put = invert_black(put_price, f, k, t, false).expect("put should succeed");

    assert!(
        (vol_from_call - vol_from_put).abs() < VOL_TOL,
        "Put-call parity: vol_call={vol_from_call:.15e} != vol_put={vol_from_put:.15e}"
    );
}

#[test]
fn black_put_call_parity_itm() {
    let f = 0.05;
    let k = 0.04; // call is ITM
    let sigma = 0.25;
    let t = 1.0;

    let call_price = black_call(f, k, sigma, t);
    let put_price = black_put(f, k, sigma, t);

    let vol_from_call = invert_black(call_price, f, k, t, true).expect("ITM call should succeed");
    let vol_from_put = invert_black(put_price, f, k, t, false).expect("OTM put should succeed");

    assert!(
        (vol_from_call - vol_from_put).abs() < VOL_TOL,
        "ITM put-call: vol_call={vol_from_call:.15e} != vol_put={vol_from_put:.15e}"
    );
}

#[test]
fn black_known_atm_100() {
    // F = K = 100, σ = 20%, T = 1 → well-known ATM price
    let f = 100.0;
    let k = 100.0;
    let t = 1.0;
    let price = black_call(f, k, 0.20, t);
    let implied = invert_black(price, f, k, t, true).expect("known ATM should succeed");
    assert!(
        (implied - 0.20).abs() < 1e-13,
        "Known ATM: expected 0.20, got {implied}"
    );
}

#[test]
fn black_known_otm_100() {
    let f = 100.0;
    let k = 110.0;
    let sigma = 0.25;
    let t = 0.5;
    let price = black_call(f, k, sigma, t);
    let implied = invert_black(price, f, k, t, true).expect("known OTM should succeed");
    assert!(
        (implied - sigma).abs() < 1e-13,
        "Known OTM: expected {sigma}, got {implied}"
    );
}

#[test]
fn black_near_cap_iv_is_invariant_under_exact_rescaling() {
    // Q/scale = erf(sigma / sqrt(8)). The same target gap 2^-53
    // must survive even when ln(price) rounds to ln(scale).
    for level in [1.0, 2.0_f64.powi(100), 2.0_f64.powi(500)] {
        let vol = invert_black(level.next_down(), level, level, 1.0, true).unwrap();
        assert!(
            (vol - 16.584_722_151_627_19).abs() < 1e-10,
            "{level}: {vol}"
        );
    }
}

#[test]
fn black_intrinsic_only() {
    let f = 0.05;
    let k = 0.04;
    let t = 1.0;
    let intrinsic = f - k;
    let vol = invert_black(intrinsic, f, k, t, true).expect("intrinsic should succeed");
    assert_eq!(vol, 0.0, "Intrinsic price should give vol = 0");
}

#[test]
fn black_zero_price_otm() {
    let f = 0.05;
    let k = 0.06;
    let t = 1.0;
    let vol = invert_black(0.0, f, k, t, true).expect("zero OTM should succeed");
    assert_eq!(vol, 0.0);
}

#[test]
fn black_err_negative_price() {
    assert!(invert_black(-0.001, 0.05, 0.05, 1.0, true).is_err());
}

#[test]
fn black_err_nan_price() {
    assert!(invert_black(f64::NAN, 0.05, 0.05, 1.0, true).is_err());
}

#[test]
fn black_err_non_positive_forward() {
    assert!(invert_black(0.001, 0.0, 0.05, 1.0, true).is_err());
    assert!(invert_black(0.001, -0.01, 0.05, 1.0, true).is_err());
}

#[test]
fn black_err_non_positive_strike() {
    assert!(invert_black(0.001, 0.05, 0.0, 1.0, true).is_err());
}

#[test]
fn black_err_non_positive_time() {
    assert!(invert_black(0.001, 0.05, 0.05, 0.0, true).is_err());
    assert!(invert_black(0.001, 0.05, 0.05, -1.0, true).is_err());
}

#[test]
fn black_err_arbitrage_below_intrinsic() {
    let f = 0.05;
    let k = 0.04;
    let intrinsic = f - k;
    assert!(invert_black(intrinsic - 0.001, f, k, 1.0, true).is_err());
}

#[test]
fn black_err_price_at_upper_bound() {
    // Call price = forward → vol = ∞ (not representable)
    assert!(invert_black(0.05, 0.05, 0.05, 1.0, true).is_err());
    // Put price = strike → vol = ∞
    assert!(invert_black(0.05, 0.05, 0.05, 1.0, false).is_err());
}

#[test]
fn black_err_infinite_inputs() {
    assert!(invert_black(0.001, f64::INFINITY, 0.05, 1.0, true).is_err());
    assert!(invert_black(0.001, 0.05, f64::INFINITY, 1.0, true).is_err());
    assert!(invert_black(0.001, 0.05, 0.05, f64::INFINITY, true).is_err());
}

#[test]
fn bach_rt_atm_various_expiries() {
    let f = 0.03;
    let k = 0.03;
    let sigma = 0.005;
    for &t in &[0.25, 0.5, 1.0, 2.0, 5.0, 10.0] {
        assert_rt_bach(f, k, sigma, t, true);
        assert_rt_bach(f, k, sigma, t, false);
    }
}

#[test]
fn bach_rt_various_vols() {
    let f = 0.03;
    let k = 0.03;
    let t = 1.0;
    for &sigma in &[0.001, 0.002, 0.005, 0.010, 0.020] {
        assert_rt_bach(f, k, sigma, t, true);
        assert_rt_bach(f, k, sigma, t, false);
    }
}

#[test]
fn bach_rt_otm() {
    let f = 0.03;
    let sigma = 0.005;
    let t = 1.0;
    for &k in &[0.035, 0.04, 0.05] {
        assert_rt_bach(f, k, sigma, t, true);
    }
    for &k in &[0.025, 0.02, 0.01] {
        assert_rt_bach(f, k, sigma, t, false);
    }
}

#[test]
fn bach_rt_itm() {
    let f = 0.03;
    let sigma = 0.005;
    let t = 1.0;
    for &k in &[0.025, 0.02] {
        assert_rt_bach(f, k, sigma, t, true);
    }
    for &k in &[0.035, 0.04] {
        assert_rt_bach(f, k, sigma, t, false);
    }
}

#[test]
fn bach_rt_price_quoted_underlying() {
    // Normal vol in price units: F = K = 100 with σ_n = 20 (20% of spot).
    // The pre-fix absolute ceiling VOL_CEIL_BACH = 10.0 made this fail.
    assert_rt_bach(100.0, 100.0, 20.0, 1.0, true);
    assert_rt_bach(100.0, 100.0, 20.0, 1.0, false);
    // OTM/ITM variants at price scale
    assert_rt_bach(100.0, 110.0, 15.0, 0.5, true);
    assert_rt_bach(100.0, 90.0, 15.0, 0.5, false);
}

#[test]
fn bach_rt_negative_rates() {
    // Bachelier is designed for negative rate environments
    let f = -0.005; // −50bp
    let k = 0.0;
    let sigma = 0.006; // 60bp normal vol
    let t = 1.0;
    // Call is OTM (F < K)
    assert_rt_bach(f, k, sigma, t, true);
    // Put is ITM → converted to OTM call internally
    assert_rt_bach(f, k, sigma, t, false);
}

#[test]
fn bach_rt_deep_negative_rates() {
    let f = -0.02;
    let k = -0.01;
    let sigma = 0.008;
    let t = 2.0;
    assert_rt_bach(f, k, sigma, t, true);
    assert_rt_bach(f, k, sigma, t, false);
}

#[test]
fn bach_put_call_parity() {
    let f = 0.03;
    let k = 0.04;
    let sigma = 0.005;
    let t = 1.0;

    let call_price = bachelier_call(f, k, sigma, t);
    let put_price = bachelier_put(f, k, sigma, t);

    let vol_call = invert_normal(call_price, f, k, t, true).expect("call should succeed");
    let vol_put = invert_normal(put_price, f, k, t, false).expect("put should succeed");

    assert!(
        (vol_call - vol_put).abs() < VOL_TOL,
        "Bachelier parity: vol_call={vol_call:.15e} != vol_put={vol_put:.15e}"
    );
}

#[test]
fn bach_intrinsic_only() {
    let f = 0.03;
    let k = 0.02;
    let intrinsic = f - k;
    let vol = invert_normal(intrinsic, f, k, 1.0, true).expect("intrinsic should succeed");
    assert_eq!(vol, 0.0);
}

#[test]
fn bach_zero_price_otm() {
    let vol = invert_normal(0.0, 0.03, 0.04, 1.0, true).expect("zero OTM should succeed");
    assert_eq!(vol, 0.0);
}

#[test]
fn bach_err_negative_price() {
    assert!(invert_normal(-0.001, 0.03, 0.03, 1.0, true).is_err());
}

#[test]
fn bach_err_non_positive_time() {
    assert!(invert_normal(0.001, 0.03, 0.03, 0.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, 0.03, -1.0, true).is_err());
}

#[test]
fn bach_err_nan_inputs() {
    assert!(invert_normal(f64::NAN, 0.03, 0.03, 1.0, true).is_err());
    assert!(invert_normal(0.001, f64::NAN, 0.03, 1.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, f64::NAN, 1.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, 0.03, f64::NAN, true).is_err());
}

#[test]
fn bach_err_infinite_inputs() {
    assert!(invert_normal(0.001, f64::INFINITY, 0.03, 1.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, f64::INFINITY, 1.0, true).is_err());
}

#[test]
fn bach_err_arbitrage_below_intrinsic() {
    let f = 0.03;
    let k = 0.02;
    let intrinsic = f - k;
    assert!(invert_normal(intrinsic - 0.001, f, k, 1.0, true).is_err());
}

#[test]
fn black_vs_bachelier_atm_approx() {
    // For ATM options: σ_normal ≈ σ_lognormal × F (first-order)
    let f = 0.05;
    let k = 0.05;
    let sigma_ln = 0.20;
    let t = 1.0;

    let price = black_call(f, k, sigma_ln, t);
    let sigma_n = invert_normal(price, f, k, t, true).expect("bachelier should succeed");

    // First-order ATM relationship: σ_n ≈ σ_ln × F
    let expected_sigma_n = sigma_ln * f;
    let rel_err = (sigma_n - expected_sigma_n).abs() / expected_sigma_n;
    assert!(
        rel_err < 0.05,
        "ATM normal ≈ lognormal × F: got σ_n={sigma_n:.6}, expected ≈{expected_sigma_n:.6}, \
         rel_err={rel_err:.4}"
    );
}
