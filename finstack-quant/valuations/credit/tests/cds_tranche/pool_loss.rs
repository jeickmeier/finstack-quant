//! Input validation and invariants of the finite homogeneous pool loss.

use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_credit::cds_tranche::{
    PoolLossParams, expected_pool_loss, pool_loss_distribution,
};

fn pool() -> PoolLossParams {
    PoolLossParams {
        num_constituents: 20,
        default_probability: 0.05,
        recovery_rate: 0.4,
        correlation: 0.3,
        copula: CopulaSpec::Gaussian,
    }
}

/// One pool per invalid input, with the name its error must carry.
fn invalid_pools() -> Vec<(&'static str, PoolLossParams)> {
    let mut cases = vec![(
        "num_constituents",
        PoolLossParams {
            num_constituents: 0,
            ..pool()
        },
    )];
    for value in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
        cases.push((
            "default_probability",
            PoolLossParams {
                default_probability: value,
                ..pool()
            },
        ));
        cases.push((
            "recovery_rate",
            PoolLossParams {
                recovery_rate: value,
                ..pool()
            },
        ));
    }
    for value in [-0.01, 1.0, f64::NAN] {
        cases.push((
            "correlation",
            PoolLossParams {
                correlation: value,
                ..pool()
            },
        ));
    }
    cases.push((
        "degrees of freedom",
        PoolLossParams {
            copula: CopulaSpec::StudentT {
                degrees_of_freedom: 2.0,
            },
            ..pool()
        },
    ));
    cases
}

#[test]
fn each_invalid_input_is_rejected_by_name() {
    for (name, params) in invalid_pools() {
        let loss = expected_pool_loss(&params, 0.03).expect_err(name);
        let distribution = pool_loss_distribution(&params).expect_err(name);
        for error in [loss.to_string(), distribution.to_string()] {
            assert!(error.contains(name), "{name}: {error}");
        }
    }
    for cap in [-0.01, f64::NAN, f64::INFINITY] {
        let error = expected_pool_loss(&pool(), cap)
            .expect_err("invalid cap")
            .to_string();
        assert!(error.contains("cap"), "{cap}: {error}");
    }
}

#[test]
fn json_params_are_validated_and_need_a_copula() {
    let json = serde_json::to_value(pool()).expect("serialize");
    assert_eq!(
        serde_json::from_value::<PoolLossParams>(json.clone()).expect("round trip"),
        pool()
    );
    let mut without_copula = json.clone();
    without_copula
        .as_object_mut()
        .expect("object")
        .remove("copula");
    let error = serde_json::from_value::<PoolLossParams>(without_copula).expect_err("no default");
    assert!(error.to_string().contains("copula"), "{error}");
    let mut empty = json;
    empty["num_constituents"] = 0.into();
    let error = serde_json::from_value::<PoolLossParams>(empty).expect_err("empty pool");
    assert!(error.to_string().contains("num_constituents"), "{error}");
}

#[test]
fn every_copula_family_caps_the_expected_loss() {
    for copula in [
        CopulaSpec::Gaussian,
        CopulaSpec::student_t(48.0).expect("valid df"),
        CopulaSpec::random_factor_loading(0.15).expect("valid volatility"),
        CopulaSpec::two_factor_gaussian(0.4).expect("valid share"),
    ] {
        let params = PoolLossParams { copula, ..pool() };
        let capped = expected_pool_loss(&params, 0.03).expect("capped loss");
        // Default probability 5% times loss given default 60%.
        let uncapped = expected_pool_loss(&params, 1.0).expect("uncapped loss");
        assert!((uncapped - 0.03).abs() < 1e-15, "{params:?}: {uncapped}");
        assert!(capped > 0.0 && capped < uncapped, "{params:?}: {capped}");
    }
}

#[test]
fn an_unresolved_student_t_mixing_law_is_an_error() {
    let params = PoolLossParams {
        copula: CopulaSpec::student_t(6.0).expect("valid df"),
        ..pool()
    };
    let error = expected_pool_loss(&params, 0.03).expect_err("fat-tailed mixing law");
    assert!(
        error.to_string().contains("quadrature unresolved"),
        "{error}"
    );
}

#[test]
fn probability_and_cap_endpoints_are_exact() {
    let loss = |default_probability, cap| {
        expected_pool_loss(
            &PoolLossParams {
                default_probability,
                ..pool()
            },
            cap,
        )
        .expect("endpoint")
    };
    assert_eq!(loss(0.0, 0.03), 0.0);
    assert_eq!(loss(1.0, 0.03), 0.03);
    assert_eq!(loss(0.05, 0.0), 0.0);
}

#[test]
fn distribution_has_one_level_per_default_count() {
    let distribution = pool_loss_distribution(&PoolLossParams {
        num_constituents: 4,
        ..pool()
    })
    .expect("distribution");
    // k of 4 names at 60% loss given default.
    let levels = [0.0, 0.15, 0.3, 0.45, 0.6];
    assert_eq!(distribution.losses.len(), levels.len());
    assert_eq!(distribution.probabilities.len(), levels.len());
    for (loss, level) in distribution.losses.iter().zip(levels) {
        assert!((loss - level).abs() < 1e-15, "{loss} vs {level}");
    }
}

/// The distribution must carry the mean loss of the pool. A count whose
/// probability is a narrow spike in the factor would drop out of the mean if
/// the integrator stepped over it: large pools, correlation near one, and a
/// random loading clipped at one.
#[test]
fn distribution_reproduces_the_expected_loss() {
    let two_factor = |copula| PoolLossParams {
        num_constituents: 5,
        copula,
        ..pool()
    };
    for params in [
        PoolLossParams {
            num_constituents: 400,
            correlation: 0.99,
            ..pool()
        },
        PoolLossParams {
            correlation: 0.999_999,
            ..pool()
        },
        PoolLossParams {
            copula: CopulaSpec::student_t(48.0).expect("valid df"),
            ..pool()
        },
        two_factor(CopulaSpec::random_factor_loading(0.5).expect("valid volatility")),
        two_factor(CopulaSpec::two_factor_gaussian(0.4).expect("valid share")),
    ] {
        let distribution = pool_loss_distribution(&params).expect("distribution");
        let mean: f64 = distribution
            .losses
            .iter()
            .zip(&distribution.probabilities)
            .map(|(loss, probability)| loss * probability)
            .sum();
        // Default probability 5% times loss given default 60%.
        assert!((mean - 0.03).abs() < 1e-9, "{params:?}: {mean}");
        assert!(
            distribution
                .probabilities
                .iter()
                .all(|p| (0.0..=1.0).contains(p)),
            "{params:?}"
        );
    }
}
