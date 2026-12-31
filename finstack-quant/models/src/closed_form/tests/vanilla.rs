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
    let greeks = bs_greeks(&OptionMarketParams {
        spot: 100.0,
        strike: 10.0,
        rate: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: OptionType::Put,
    })
    .unwrap()
    .unwrap();
    // 100-digit Gaussian integration preserves the put tail. Bounds allow
    // relative rounding at 1e-6 in the small normal probabilities.
    assert!((greeks.delta + 1.771_416_068_891_34e-31).abs() < 1e-37);
    assert!((greeks.rho_r + 1.802_002_770_017_394e-29).abs() < 1e-37);
    assert!((greeks.rho_q - 1.771_416_068_891_34e-29).abs() < 1e-37);
    assert!((greeks.vega - 2.072_167_848_624_574_4e-28).abs() < 1e-36);
}

#[test]
fn vanilla_boundaries_and_deep_put() {
    for (spot, strike, rate, volatility, time_to_expiry, option_type, expected, tol) in [
        (110.0, 100.0, 0.05, 0.2, 0.0, OptionType::Call, 10.0, 1e-12),
        (90.0, 100.0, 0.05, 0.2, 0.0, OptionType::Call, 0.0, 1e-12),
        (90.0, 100.0, 0.05, 0.2, 0.0, OptionType::Put, 10.0, 1e-12),
        (
            100.0,
            102.0,
            0.05,
            0.0,
            1.0,
            OptionType::Call,
            2.974_598_700_927_174_4,
            1e-12,
        ),
        (
            141.855_852_889_058_4,
            58.709_489_081_432_6,
            0.0,
            0.367_806_872_430_263_44,
            0.084_931_506_849_315_07,
            OptionType::Put,
            1.077_329_291_560_436e-16,
            1e-22,
        ),
    ] {
        let market = OptionMarketParams {
            spot,
            strike,
            rate,
            volatility,
            time_to_expiry,
            dividend_yield: 0.0,
            option_type,
        };
        let value = bs_price(&market).unwrap();
        assert!((value - expected).abs() < tol, "{value} vs {expected}");
    }
}

#[test]
fn vanilla_prices_and_greeks_in_native_units() {
    // Offline 100-digit normal power series and analytic Black–Scholes
    // sensitivities. Vega and both rhos are per unit, theta per model year. Allow 1e-12 for binary64 CDF and arithmetic rounding.
    for (
        strike,
        rate,
        volatility,
        time_to_expiry,
        option_type,
        price,
        delta,
        gamma,
        vega,
        theta,
        rho_r,
        rho_q,
    ) in [
        (
            100.0,
            0.05,
            0.2,
            1.0,
            OptionType::Call,
            9.227005508154049,
            0.586851146134764,
            0.018950578755008714,
            37.90115751001743,
            -5.0893189139983335,
            49.45810910532235,
            -58.6851146134764,
        ),
        (
            100.0,
            0.05,
            0.2,
            1.0,
            OptionType::Put,
            6.330080627549918,
            -0.3933475271719913,
            0.018950578755008714,
            37.90115751001743,
            -2.2935691381082735,
            -45.66483334474905,
            39.33475271719913,
        ),
        (
            105.0,
            0.03,
            0.25,
            0.75,
            OptionType::Call,
            6.751390317564664,
            0.46018646046724915,
            0.018090416131525806,
            33.91953024661088,
            -5.910899792042124,
            29.45044179687019,
            -34.51398453504369,
        ),
        (
            105.0,
            0.03,
            0.25,
            0.75,
            OptionType::Put,
            10.904076262558716,
            -0.5249254791358134,
            0.018090416131525806,
            33.91953024661088,
            -4.801207274089239,
            -47.54746813210505,
            39.36941093518601,
        ),
    ] {
        let market = OptionMarketParams {
            spot: 100.0,
            strike,
            rate,
            volatility,
            time_to_expiry,
            dividend_yield: 0.02,
            option_type,
        };
        let g = bs_greeks(&market).unwrap().unwrap();
        for (name, actual, expected) in [
            ("price", bs_price(&market).unwrap(), price),
            ("delta", g.delta, delta),
            ("gamma", g.gamma, gamma),
            ("vega", g.vega, vega),
            ("theta", g.theta, theta),
            ("rate rho", g.rho_r, rho_r),
            ("dividend rho", g.rho_q, rho_q),
        ] {
            assert!(
                (actual - expected).abs() < 1e-12,
                "{option_type:?} {name} at {strike}: {actual} vs {expected}"
            );
        }
    }
}

/// Hull, Options, Futures, and Other Derivatives, 10th ed., Ch. 19.
/// Use the textbook's native annual theta and decimal derivatives.
/// Bounds are expressed in the same units as the published figures.
#[test]
fn hull_chapter19_worked_example_anchor() {
    let g = bs_greeks(&OptionMarketParams {
        spot: 49.0,
        strike: 50.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 0.3846,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    })
    .unwrap()
    .unwrap();

    assert!((g.delta - 0.522).abs() < 0.001, "delta {}", g.delta);
    assert!((g.gamma - 0.066).abs() < 0.001, "gamma {}", g.gamma);
    assert!((g.vega - 12.1).abs() < 0.05, "vega {}", g.vega);
    assert!((g.theta + 4.31).abs() < 0.009855, "theta {}", g.theta);
    assert!((g.rho_r - 8.91).abs() < 0.05, "rho {}", g.rho_r);
}

#[test]
fn negative_carry_delta_above_one_is_not_invalid() {
    // Deep ITM call, q = −5%, T = 2y: delta = e^{0.1}·N(d1) ≈ 1.105·~1.
    let greeks = bs_greeks(&OptionMarketParams {
        spot: 200.0,
        strike: 100.0,
        rate: 0.03,
        volatility: 0.20,
        time_to_expiry: 2.0,
        dividend_yield: -0.05,
        option_type: OptionType::Call,
    })
    .unwrap()
    .unwrap();
    assert!((greeks.delta - 1.104_292_358_715_992_7).abs() < 1e-12);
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
        (1000.0, 100.0, OptionType::Call, 0.9801986733067553),
        (1000.0, 100.0, OptionType::Put, -2.9698842626448385e-32),
        (10.0, 100.0, OptionType::Call, 9.802322694774787e-30),
        (10.0, 100.0, OptionType::Put, -0.9801986733067553),
    ];
    for (spot, strike, opt_type, expected) in cases {
        let greeks = bs_greeks(&OptionMarketParams {
            spot,
            strike,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: opt_type,
        })
        .unwrap()
        .unwrap();
        assert!(
            greeks.is_valid(),
            "Greeks should be valid for spot={}, strike={}, type={:?}",
            spot,
            strike,
            opt_type
        );
        assert!(
            (greeks.delta / expected - 1.0).abs() < 1e-10,
            "{:?}",
            greeks.delta
        );
    }
}

#[test]
fn bs_greeks_distinguishes_zero_and_negative_sigma() {
    for strike in [90.0, 100.0, 110.0] {
        for option in [OptionType::Call, OptionType::Put] {
            assert!(
                bs_greeks(&OptionMarketParams {
                    spot: 100.0,
                    strike,
                    rate: 0.05,
                    volatility: 0.0,
                    time_to_expiry: 1.0,
                    dividend_yield: 0.02,
                    option_type: option
                },)
                .unwrap()
                .is_none()
            );
            assert!(
                bs_greeks(&OptionMarketParams {
                    spot: 100.0,
                    strike,
                    rate: 0.05,
                    volatility: -0.1,
                    time_to_expiry: 1.0,
                    dividend_yield: 0.02,
                    option_type: option
                },)
                .is_err()
            );
        }
    }
    assert!(
        bs_greeks(&OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.2,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Call
        },)
        .unwrap()
        .unwrap()
        .vega
            > 0.0
    );
}

#[test]
fn native_derivatives_survive_probability_underflow() {
    // MODELS-ANALYTIC-01 independent Gaussian tail at d1=40, d2=-40.
    // The e^700 carry is applied before conversion to binary64.
    let market = OptionMarketParams {
        spot: 1.0,
        strike: 1.0,
        rate: -700.0,
        dividend_yield: -700.0,
        volatility: 80.0,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    };
    let g = bs_greeks(&market).unwrap().unwrap();
    assert!((g.get_gamma() / 1.855_119_491_425_422e-46 - 1.0).abs() < 1e-12);
    assert!((g.get_vega() / 1.484_095_593_140_338e-44 - 1.0).abs() < 1e-12);
    assert!((g.get_rho_r() / 3.707_924_417_894_682e-46 - 1.0).abs() < 1e-12);
}
