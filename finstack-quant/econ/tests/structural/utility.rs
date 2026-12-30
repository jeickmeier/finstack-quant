//! Utility and claim valuation tests compare deterministic discounting with the limit as
//! risk vanishes.
//! Closed-form Gaussian controls and fixed offline quadrature in reference/utility.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{UtilitySpec, UtilityVolatility, recursive_utility};

fn baseline() -> UtilitySpec {
    UtilitySpec {
        discount: 0.98,
        risk_aversion: 2.0,
        elasticity: 1.5,
        mean_growth: 0.0,
        growth_volatility: 0.0,
        persistence: 0.0,
        news_volatility: 0.0,
        growth_points: 1,
        volatility: None,
        inflation: 0.0,
        inflation_loading: 0.0,
        inflation_growth: 0.0,
        inflation_news: 0.0,
        inflation_volatility: 0.0,
        quadrature: 5,
        periods: 2,
        annualization: 1,
        leverage: 1.0,
        tolerance: 1e-13,
        max_iterations: 1000,
    }
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} differs from {expected}"
    );
}

#[test]
fn deterministic_and_vanishing_risk_converge_to_constant_discount() {
    for growth_volatility in [0.0, 1e-9] {
        let fit = recursive_utility(&UtilitySpec {
            growth_volatility,
            ..baseline()
        })
        .unwrap();
        close(fit.deterministic_value, 1., 1e-14);
        close(fit.risky_value, 1., 1e-14);
        close(fit.certainty_equivalents[0], 1., 1e-14);
        close(fit.kernel[62].real, 0.98, 1e-14);
        close(fit.kernel[62].nominal, 0.98, 1e-14);
        for curve in [&fit.real, &fit.nominal] {
            close(curve.prices[0], 0.98, 1e-14);
            close(curve.prices[1], 0.9604, 1e-14);
            close(curve.yields[1], 0.02020270731751945, 1e-14);
            close(curve.term_premia[1], 0.0, 1e-14);
        }
        assert!(fit.residual <= 1e-13 && fit.pricing_residual <= 1e-13);
    }
    assert!(
        recursive_utility(&baseline())
            .unwrap()
            .moments
            .sharpe_ratio
            .is_none()
    );
}

fn independent_growth() -> UtilitySpec {
    UtilitySpec {
        discount: 0.96,
        risk_aversion: 4.,
        mean_growth: 0.01,
        growth_volatility: 0.08,
        inflation: 0.005,
        inflation_growth: 0.02,
        inflation_news: -0.01,
        inflation_volatility: 0.012,
        annualization: 4,
        leverage: 1.5,
        quadrature: 10,
        ..baseline()
    }
}

#[test]
fn gaussian_claims_match_lognormal_prices_and_quadrature_refinement() {
    let coarse = recursive_utility(&UtilitySpec {
        quadrature: 5,
        ..independent_growth()
    })
    .unwrap();
    close(coarse.risky_value, 1.009662417714334, 2e-13);
    close(coarse.real.prices[0], 0.9721077161995663, 2e-13);
    close(coarse.kernel[0].real, 2.304218891414844, 2e-13);
    for quadrature in [10, 15] {
        let fit = recursive_utility(&UtilitySpec {
            quadrature,
            ..independent_growth()
        })
        .unwrap();
        close(fit.deterministic_value, 1.284770527397705, 2e-13);
        close(fit.risky_value, 1.0096624175469884, 2e-13);
        close(fit.certainty_equivalents[0], 1.0100663632977713, 2e-13);
        close(fit.real.prices[0], 0.9721077165295061, 2e-13);
        close(fit.real.prices[1], 0.9449934125362107, 2e-13);
        close(fit.nominal.prices[1], 0.9482535806360124, 2e-13);
        close(fit.real.yields[1], 0.11315464474768718, 2e-13);
        close(fit.nominal.yields[1], 0.10626664474768718, 2e-13);
        close(fit.nominal.term_premia[1], 0., 2e-13);
        close(fit.moments.sdf_mean, 0.9721077165295061, 2e-13);
        close(fit.moments.risk_free, 0.02869258519011792, 2e-13);
        close(
            fit.moments.hansen_jagannathan_bound,
            0.32836947744745636,
            2e-13,
        );
        close(fit.moments.equity_price, 0.9564864454531508, 2e-13);
        close(fit.moments.equity_return, 0.06896261680861547, 2e-13);
        close(fit.moments.equity_premium, 0.04027003161849755, 2e-13);
        close(fit.moments.equity_std, 0.1287386942401916, 2e-13);
        close(fit.moments.sharpe_ratio.unwrap(), 0.312804412505261, 2e-13);
        assert!(fit.residual <= 1e-13 && fit.pricing_residual <= 1e-13);
    }
}

fn persistent() -> UtilitySpec {
    UtilitySpec {
        discount: 0.9,
        risk_aversion: 4.,
        elasticity: 1.,
        mean_growth: 0.003,
        growth_volatility: 0.004,
        persistence: 0.6,
        news_volatility: 0.008,
        growth_points: 9,
        inflation: 0.004,
        inflation_loading: -0.4,
        inflation_growth: 0.002,
        inflation_news: 0.001,
        inflation_volatility: 0.01,
        annualization: 12,
        periods: 12,
        quadrature: 7,
        ..baseline()
    }
}

#[test]
fn long_run_growth_news_matches_joint_gaussian_strip() {
    let fit = recursive_utility(&persistent()).unwrap();
    close(fit.deterministic_value, 1.0273678027634894, 2e-12);
    close(fit.risky_value, 1.0237543728695258, 2e-12);
    close(fit.certainty_equivalents[4], 1.02642833668568, 2e-12);
    close(fit.real.prices[0], 0.897354296386608, 2e-12);
    close(fit.real.prices[3], 0.649684617610331, 2e-12);
    close(fit.real.prices[11], 0.27554270240215254, 2e-12);
    close(fit.real.yields[11], 1.289012662755535, 2e-12);
    close(fit.real.term_premia[11], -0.0106415251383807, 2e-12);
    close(fit.nominal.prices[11], 0.26184848309103335, 2e-12);
    close(fit.nominal.expected_rates[11], 1.346076709633046, 2e-12);
    close(fit.nominal.yields[11], 1.3399892513189295, 2e-12);
    close(fit.nominal.term_premia[11], -0.006087458314116461, 2e-12);
    assert!(fit.residual <= 1e-13 && fit.pricing_residual <= 1e-13);
}

#[test]
fn log_preferences_and_persistent_volatility_match_direct_normal_integral() {
    let fit = recursive_utility(&UtilitySpec {
        discount: 0.97,
        risk_aversion: 1.,
        elasticity: 1.,
        growth_volatility: 0.04,
        volatility: Some(UtilityVolatility {
            persistence: 0.4,
            innovation: 0.1,
            points: 401,
        }),
        quadrature: 10,
        ..baseline()
    })
    .unwrap();
    close(fit.risky_value, 1., 1e-13);
    close(fit.real.prices[0], 0.9707763104827899, 2e-13);
    close(fit.real.prices[1], 0.9424215850281428, 1e-7);
    assert_eq!(fit.kernel.len(), 10_000);
}

#[test]
fn large_normalized_values_remain_finite_at_high_risk_aversion() {
    let fit = recursive_utility(&UtilitySpec {
        discount: 0.995,
        risk_aversion: 100.,
        elasticity: 1.,
        mean_growth: 0.05,
        growth_volatility: 0.002,
        quadrature: 10,
        ..baseline()
    })
    .unwrap();
    close(fit.deterministic_value, 20_952.222_381_778_655, 1e-8);
    close(fit.risky_value, 20_142.715_734_352_954, 1e-8);
    close(fit.certainty_equivalents[0], 21_171.262_529_036_594, 1e-8);
    close(fit.real.prices[0], 0.9468500487151295, 5e-13);
}

#[test]
fn iid_gaussian_divergence_is_rejected_at_every_quadrature_order() {
    // Exact Gaussian log certainty-equivalent growth is -0.0202780512.
    // The log continuation multiplier is +0.00007534388248055, even though
    // the five-node approximation admits a positive fixed point.
    for quadrature in [5, 7, 10, 15, 20] {
        let spec = UtilitySpec {
            risk_aversion: 100.,
            elasticity: 0.5,
            growth_volatility: 0.02024,
            quadrature,
            ..baseline()
        };
        assert!(matches!(
            recursive_utility(&spec),
            Err(Error::Validation(message)) if message.contains("divergent")
        ));
    }
}

#[test]
fn divergent_growth_and_invalid_domains_do_not_generate_curves() {
    for spec in [
        UtilitySpec {
            discount: 1.,
            ..baseline()
        },
        UtilitySpec {
            elasticity: 0.,
            ..baseline()
        },
        UtilitySpec {
            risk_aversion: -1.,
            ..baseline()
        },
        UtilitySpec {
            mean_growth: 0.12,
            ..baseline()
        },
        UtilitySpec {
            discount: 0.5,
            elasticity: 0.5,
            mean_growth: -std::f64::consts::LN_2,
            ..baseline()
        },
        UtilitySpec {
            elasticity: 0.5,
            risk_aversion: 5.,
            growth_volatility: 0.5,
            ..baseline()
        },
        UtilitySpec {
            persistence: 1.,
            ..persistent()
        },
        UtilitySpec {
            news_volatility: f64::NAN,
            ..persistent()
        },
        UtilitySpec {
            quadrature: 6,
            ..baseline()
        },
        UtilitySpec {
            growth_points: 2,
            ..persistent()
        },
        UtilitySpec {
            growth_points: usize::MAX,
            ..persistent()
        },
        UtilitySpec {
            periods: usize::MAX,
            ..baseline()
        },
        UtilitySpec {
            volatility: Some(UtilityVolatility {
                persistence: 1.,
                innovation: 0.2,
                points: 3,
            }),
            ..persistent()
        },
    ] {
        assert!(matches!(
            recursive_utility(&spec),
            Err(Error::Validation(_))
        ));
    }
    let short = UtilitySpec {
        max_iterations: 1,
        ..persistent()
    };
    assert!(matches!(
        recursive_utility(&short),
        Err(Error::Computation(_))
    ));
}
