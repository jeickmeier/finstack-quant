use super::*;

#[test]
fn put_tail_price_and_greeks_retain_small_normal_probabilities() {
    // Evaluating N(-d) retains the tail that 1 - N(d) rounds away. The
    // independent erfc-form BSM reference is well within the f64 range.
    let price = bs_price(&crate::types::OptionMarketParams {
        spot: 100.0,
        strike: 20.0,
        rate: 0.0,
        dividend_yield: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Put,
    })
    .unwrap();
    let expected = 4.550_576_920_194_906e-16;
    assert!((price / expected - 1.0).abs() < 1e-6, "tail price={price}");
    let greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 10.0,
            rate: 0.0,
            volatility: 0.2,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: OptionType::Put,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!(greeks.delta < 0.0);
    assert!(greeks.rho_r < 0.0);
    assert!(greeks.rho_q > 0.0);
    assert!(greeks.vega > 0.0);
}

#[test]
fn test_bs_price_call_atm() {
    let price = bs_price_unchecked(100.0, 100.0, 0.05, 0.02, 0.20, 1.0, OptionType::Call);
    assert!(price > 8.0 && price < 12.0, "price = {}", price);
}

#[test]
fn test_bs_price_put_atm() {
    let price = bs_price_unchecked(100.0, 100.0, 0.05, 0.02, 0.20, 1.0, OptionType::Put);
    let call = bs_price_unchecked(100.0, 100.0, 0.05, 0.02, 0.20, 1.0, OptionType::Call);
    let parity = call - price - 100.0 * (-0.02_f64).exp() + 100.0 * (-0.05_f64).exp();
    assert!(parity.abs() < 1e-10, "Put-call parity violated: {}", parity);
}

#[test]
fn test_bs_price_expired() {
    // ITM call at expiration
    assert!(
        (bs_price_unchecked(110.0, 100.0, 0.05, 0.0, 0.2, 0.0, OptionType::Call) - 10.0).abs()
            < 1e-10
    );
    // OTM call at expiration
    assert!(bs_price_unchecked(90.0, 100.0, 0.05, 0.0, 0.2, 0.0, OptionType::Call).abs() < 1e-10);
    // ITM put at expiration
    assert!(
        (bs_price_unchecked(90.0, 100.0, 0.05, 0.0, 0.2, 0.0, OptionType::Put) - 10.0).abs()
            < 1e-10
    );
}

#[test]
fn zero_volatility_uses_deterministic_forward_moneyness() {
    let call = bs_price_unchecked(100.0, 102.0, 0.05, 0.0, 0.0, 1.0, OptionType::Call);
    assert!((call - 2.974_598_700_927_174_4).abs() < 1e-12);
}

#[test]
fn test_bs_price_put_is_non_negative_for_deep_otm_case() {
    let price = bs_price_unchecked(
        141.855_852_889_058_4,
        58.709_489_081_432_6,
        0.0,
        0.0,
        0.367_806_872_430_263_44,
        31.0 / 365.0,
        OptionType::Put,
    );
    assert!(price >= 0.0, "deep OTM put price = {}", price);
}

#[test]
fn test_bs_greeks_call() {
    let greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    // ATM call delta should be around 0.5-0.6
    assert!(
        greeks.delta > 0.4 && greeks.delta < 0.7,
        "delta = {}",
        greeks.delta
    );
    // Gamma always positive
    assert!(greeks.gamma > 0.0);
    // Vega always positive
    assert!(greeks.vega > 0.0);
}

#[test]
fn test_bs_greeks_put() {
    let greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Put,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    // ATM put delta should be negative, around -0.4 to -0.5
    assert!(
        greeks.delta < 0.0 && greeks.delta > -0.7,
        "delta = {}",
        greeks.delta
    );
    // Gamma same for calls and puts
    let call_greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!((greeks.gamma - call_greeks.gamma).abs() < 1e-10);
}

/// Independent finite-difference cross-check of every analytic Greek
/// against `bs_price`. The price formula and the Greek formulas are
/// separate derivations, so central differences of the price are a
/// non-circular oracle — a sign flip or scaling error (×100, missing √T)
/// in any Greek fails here even though put-call parity would not notice.
#[test]
fn analytic_greeks_match_finite_differences_of_price() {
    let (s, k, r, q, sigma, t) = (100.0, 105.0, 0.03, 0.02, 0.25, 0.75);
    for option_type in [OptionType::Call, OptionType::Put] {
        let p = |s: f64, r: f64, q: f64, sigma: f64, t: f64| {
            bs_price_unchecked(s, k, r, q, sigma, t, option_type)
        };
        let g = bs_greeks(
            &OptionMarketParams {
                spot: s,
                strike: k,
                rate: r,
                volatility: sigma,
                time_to_expiry: t,
                dividend_yield: q,
                option_type,
            },
            365.0,
        )
        .unwrap()
        .unwrap();

        // Delta: ∂V/∂S
        let hs = 1e-4 * s;
        let fd_delta = (p(s + hs, r, q, sigma, t) - p(s - hs, r, q, sigma, t)) / (2.0 * hs);
        assert!(
            (g.delta - fd_delta).abs() < 1e-7,
            "{option_type:?} delta {} vs FD {fd_delta}",
            g.delta
        );

        // Gamma: ∂²V/∂S² (0.1%-of-spot bump: truncation ~1e-8, roundoff ~1e-13)
        let hg = 1e-3 * s;
        let fd_gamma = (p(s + hg, r, q, sigma, t) - 2.0 * p(s, r, q, sigma, t)
            + p(s - hg, r, q, sigma, t))
            / (hg * hg);
        assert!(
            (g.gamma - fd_gamma).abs() < 1e-6,
            "{option_type:?} gamma {} vs FD {fd_gamma}",
            g.gamma
        );

        // Vega: ∂V/∂σ, reported per 1% vol.
        let hv = 1e-5;
        let fd_vega = (p(s, r, q, sigma + hv, t) - p(s, r, q, sigma - hv, t)) / (2.0 * hv) * 0.01;
        assert!(
            (g.vega - fd_vega).abs() < 1e-7,
            "{option_type:?} vega {} vs FD {fd_vega}",
            g.vega
        );

        // Theta: ∂V/∂calendar-time = −∂V/∂T; reported per day (365 basis).
        let ht = 1e-6;
        let fd_theta_annual = -(p(s, r, q, sigma, t + ht) - p(s, r, q, sigma, t - ht)) / (2.0 * ht);
        assert!(
            (g.theta - fd_theta_annual / 365.0).abs() < 1e-9,
            "{option_type:?} theta {} vs FD {}",
            g.theta,
            fd_theta_annual / 365.0
        );

        // Rho_r and rho_q, reported per 1% rate move.
        let hr = 1e-6;
        let fd_rho_r = (p(s, r + hr, q, sigma, t) - p(s, r - hr, q, sigma, t)) / (2.0 * hr) * 0.01;
        assert!(
            (g.rho_r - fd_rho_r).abs() < 1e-8,
            "{option_type:?} rho_r {} vs FD {fd_rho_r}",
            g.rho_r
        );
        let fd_rho_q = (p(s, r, q + hr, sigma, t) - p(s, r, q - hr, sigma, t)) / (2.0 * hr) * 0.01;
        assert!(
            (g.rho_q - fd_rho_q).abs() < 1e-8,
            "{option_type:?} rho_q {} vs FD {fd_rho_q}",
            g.rho_q
        );
    }
}

/// Literal textbook anchor: Hull, *Options, Futures, and Other
/// Derivatives* (10th ed., Ch. 19 worked examples) — S=49, K=50, r=5%,
/// σ=20%, T=0.3846, q=0. Hull reports (rounded): Δ=0.522, Γ=0.066,
/// vega=12.1 (per 100% vol), Θ=−4.31/yr, ρ=8.91 (per 100% rate).
/// Tolerances cover Hull's rounding only — a scaling or sign error is far
/// outside them.
#[test]
fn hull_chapter19_worked_example_anchor() {
    let g = bs_greeks(
        &OptionMarketParams {
            spot: 49.0,
            strike: 50.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 0.3846,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();

    assert!((g.delta - 0.522).abs() < 0.001, "delta {}", g.delta);
    assert!((g.gamma - 0.066).abs() < 0.001, "gamma {}", g.gamma);
    // vega is per 1% here; Hull's 12.1 is per 100%.
    assert!((g.vega * 100.0 - 12.1).abs() < 0.05, "vega {}", g.vega);
    // theta is per day (365 basis); Hull's −4.31 is per year.
    assert!(
        (g.theta * 365.0 - (-4.31)).abs() < 0.01,
        "theta/yr {}",
        g.theta * 365.0
    );
    // rho_r is per 1%; Hull's 8.91 is per 100%.
    assert!((g.rho_r * 100.0 - 8.91).abs() < 0.05, "rho {}", g.rho_r);
}

/// Under NEGATIVE carry (q < 0 — negative dividend yield, or the foreign
/// rate above domestic in the Garman-Kohlhagen reuse of this struct), the
/// call delta `e^{−qT}·N(d1)` legitimately exceeds 1; `is_valid()` must not
/// reject it.
#[test]
fn negative_carry_delta_above_one_is_not_invalid() {
    // Deep ITM call, q = −5%, T = 2y: delta = e^{0.1}·N(d1) ≈ 1.105·~1.
    let greeks = bs_greeks(
        &OptionMarketParams {
            spot: 200.0,
            strike: 100.0,
            rate: 0.03,
            volatility: 0.20,
            time_to_expiry: 2.0,
            dividend_yield: -0.05,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!(
        greeks.delta > 1.0,
        "test premise: negative-carry deep-ITM call delta must exceed 1, got {}",
        greeks.delta
    );

    assert!(
        greeks.is_valid(),
        "a correct negative-carry delta > 1 must not be flagged invalid"
    );
}

#[test]
fn test_bs_greeks_delta_bounds() {
    // Test that delta stays in [-1, 1] for extreme cases
    let cases = [
        // (spot, strike, option_type, expected_delta_sign)
        (1000.0, 100.0, OptionType::Call, 1), // Deep ITM call → delta ≈ 1
        (10.0, 100.0, OptionType::Call, 1),   // Deep OTM call → delta ≈ 0
        (1000.0, 100.0, OptionType::Put, -1), // Deep OTM put → delta ≈ 0
        (10.0, 100.0, OptionType::Put, -1),   // Deep ITM put → delta ≈ -1
    ];

    for (spot, strike, opt_type, expected_sign) in cases {
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot,
                strike,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: opt_type,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(
            greeks.is_valid(),
            "Greeks should be valid for spot={}, strike={}, type={:?}",
            spot,
            strike,
            opt_type
        );
        if expected_sign > 0 {
            assert!(greeks.delta >= 0.0);
        } else {
            assert!(greeks.delta <= 0.0);
        }
    }
}

#[test]
fn bs_greeks_distinguishes_zero_and_negative_sigma() {
    for strike in [90.0, 100.0, 110.0] {
        for option in [OptionType::Call, OptionType::Put] {
            assert!(
                bs_greeks(
                    &OptionMarketParams {
                        spot: 100.0,
                        strike,
                        rate: 0.05,
                        volatility: 0.0,
                        time_to_expiry: 1.0,
                        dividend_yield: 0.02,
                        option_type: option
                    },
                    365.0
                )
                .unwrap()
                .is_none()
            );
            assert!(
                bs_greeks(
                    &OptionMarketParams {
                        spot: 100.0,
                        strike,
                        rate: 0.05,
                        volatility: -0.1,
                        time_to_expiry: 1.0,
                        dividend_yield: 0.02,
                        option_type: option
                    },
                    365.0
                )
                .is_err()
            );
        }
    }
    assert!(
        bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call
            },
            365.0
        )
        .unwrap()
        .unwrap()
        .vega
            > 0.0
    );
}
