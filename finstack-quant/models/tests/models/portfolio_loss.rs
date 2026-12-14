//! Behavioral tests for portfolio credit-loss simulation.

use finstack_quant_models::correlation::{
    CopulaSpec, CreditExposure, MAX_PORTFOLIO_LOSS_PATHS, PortfolioLossConfig, PortfolioLossResult,
    RecoverySpec, simulate_portfolio_loss,
};

fn exposure(
    id: &str,
    notional: f64,
    default_probability: f64,
    lgd: f64,
    factor_loadings: Vec<f64>,
) -> CreditExposure {
    CreditExposure {
        id: id.to_string(),
        notional,
        default_probability,
        lgd,
        factor_loadings,
    }
}

fn config(copula: CopulaSpec) -> PortfolioLossConfig {
    PortfolioLossConfig {
        num_paths: 4_096,
        seed: 42,
        confidence: 0.99,
        copula,
        recovery_factor_index: None,
    }
}

#[test]
fn one_name_probability_limits_are_exact_for_gaussian_and_student_t() {
    for copula in [
        CopulaSpec::gaussian(),
        CopulaSpec::student_t(5.0).expect("valid t copula"),
    ] {
        let never = simulate_portfolio_loss(
            &[exposure("never", 100.0, 0.0, 0.6, vec![0.4])],
            &config(copula.clone()),
            None,
        )
        .expect("valid simulation");
        assert!(never.losses.iter().all(|loss| *loss == 0.0));
        assert_eq!(never.expected_loss, 0.0);
        assert_eq!(never.var, 0.0);
        assert_eq!(never.expected_shortfall, 0.0);

        let certain = simulate_portfolio_loss(
            &[exposure("certain", 100.0, 1.0, 0.6, vec![0.4])],
            &config(copula),
            None,
        )
        .expect("valid simulation");
        assert!(certain.losses.iter().all(|loss| *loss == 60.0));
        assert_eq!(certain.expected_loss, 60.0);
        assert_eq!(certain.var, 60.0);
        assert_eq!(certain.expected_shortfall, 60.0);
    }
}

#[test]
fn path_indexed_streams_make_repeated_results_identical() {
    let exposures = vec![
        exposure("a", 100.0, 0.02, 0.6, vec![0.35, 0.10]),
        exposure("b", 80.0, 0.08, 0.5, vec![0.20, 0.25]),
        exposure("c", 120.0, 0.04, 0.7, vec![0.30, -0.15]),
    ];
    let cfg = config(CopulaSpec::student_t(6.0).expect("valid t copula"));

    let first = simulate_portfolio_loss(&exposures, &cfg, None).expect("parallel simulation");
    let second = simulate_portfolio_loss(&exposures, &cfg, None).expect("repeat simulation");

    assert_eq!(first, second);
}

#[test]
fn constant_recovery_model_matches_equivalent_exposure_lgd_bit_for_bit() {
    let exposures = vec![
        exposure("a", 100.0, 0.10, 0.6, vec![0.3]),
        exposure("b", 100.0, 0.10, 0.6, vec![0.3]),
    ];
    let cfg = config(CopulaSpec::gaussian());
    let direct = simulate_portfolio_loss(&exposures, &cfg, None).expect("direct LGD simulation");
    let recovery = RecoverySpec::constant(0.4).expect("valid recovery");
    let modeled = simulate_portfolio_loss(&exposures, &cfg, Some(&recovery))
        .expect("recovery-model simulation");

    assert_eq!(direct, modeled);
}

#[test]
fn common_recovery_uses_the_selected_gaussian_coordinate_for_both_copulas() {
    use finstack_quant_models::monte_carlo::{rng::philox::PhiloxRng, traits::RandomStream};

    // With R = sigmoid(Z_j), a negatively loaded default at PD 50% occurs
    // exactly when Z_1 is positive. The recovery factor retains its own sign.
    let portfolio = [exposure("short-factor", 100.0, 0.5, 0.6, vec![0.0, -1.0])];
    let recovery = RecoverySpec::market_correlated(0.5, 0.25, 1.0).expect("valid recovery");
    for copula in [
        CopulaSpec::Gaussian,
        CopulaSpec::student_t(5.0).expect("valid t"),
    ] {
        let mut cfg = config(copula);
        cfg.num_paths = 64;
        for coordinate in 0..2 {
            cfg.recovery_factor_index = Some(coordinate);
            let result =
                simulate_portfolio_loss(&portfolio, &cfg, Some(&recovery)).expect("valid run");
            for (i, observed) in result.losses.iter().enumerate() {
                // Independent FNV-1a pairs for factor identities "0" and "1".
                let z = [0x17fe_8819_52de_7277, 0x6926_187b_032e_33fc].map(|id| {
                    let mut rng = PhiloxRng::with_stream(cfg.seed, id);
                    for _ in 0..i {
                        rng.next_u01();
                        rng.next_u01();
                    }
                    rng.next_std_normal().expect("systematic factor")
                });
                let expected = if z[1] >= 0.0 {
                    100.0 / (1.0 + z[coordinate].exp())
                } else {
                    0.0
                };
                assert!((observed - expected).abs() < 1e-12);
            }
            assert!(result.losses.iter().any(|loss| *loss > 0.0));
            assert_eq!(
                result.losses.iter().any(|loss| *loss > 50.0),
                coordinate == 0
            );
        }
    }
}

#[test]
fn recovery_coordinate_is_required_exactly_for_systematic_recovery() {
    let portfolio = [exposure("zero-default-loading", 1.0, 1.0, 0.5, vec![0.0])];
    let mut cfg = config(CopulaSpec::Gaussian);
    cfg.num_paths = 8;
    let systematic = RecoverySpec::market_correlated(0.5, 0.25, -1.0).expect("valid recovery");
    assert!(simulate_portfolio_loss(&portfolio, &cfg, Some(&systematic)).is_err());
    cfg.recovery_factor_index = Some(1);
    assert!(simulate_portfolio_loss(&portfolio, &cfg, Some(&systematic)).is_err());
    let empty = simulate_portfolio_loss(&[], &cfg, Some(&systematic)).expect("empty roster");
    assert_eq!(empty.losses, vec![0.0; cfg.num_paths]);

    cfg.recovery_factor_index = Some(0);
    let modeled =
        simulate_portfolio_loss(&portfolio, &cfg, Some(&systematic)).expect("valid coordinate");
    assert!(modeled.losses.windows(2).any(|pair| pair[0] != pair[1]));
    for spec in [
        None,
        Some(RecoverySpec::constant(0.4).expect("constant")),
        Some(RecoverySpec::market_correlated(0.5, 0.25, 0.0).expect("independent")),
        Some(RecoverySpec::market_correlated(0.0, 0.25, 1.0).expect("constant endpoint")),
        Some(RecoverySpec::market_correlated(0.5, 0.0, 1.0).expect("constant zero volatility")),
    ] {
        cfg.recovery_factor_index = Some(0);
        assert!(simulate_portfolio_loss(&portfolio, &cfg, spec.as_ref()).is_err());
        cfg.recovery_factor_index = None;
        simulate_portfolio_loss(&portfolio, &cfg, spec.as_ref()).expect("no systematic recovery");
    }
}

#[test]
fn loss_positive_var_uses_nearest_rank_and_es_uses_exact_tail_mass() {
    let result = PortfolioLossResult::from_losses(vec![20.0, 0.0, 10.0, 0.0], 0.75)
        .expect("valid loss distribution");

    assert_eq!(result.expected_loss, 7.5);
    assert_eq!(result.var, 10.0);
    assert_eq!(result.expected_shortfall, 20.0);
    assert!(result.expected_shortfall >= result.var);
}

#[test]
fn finite_extreme_losses_produce_finite_mean_and_expected_shortfall() {
    let result = PortfolioLossResult::from_losses(vec![1.0e308, 1.0e308], 0.5)
        .expect("scaled aggregation should not overflow");

    assert_eq!(result.expected_loss, 1.0e308);
    assert_eq!(result.var, 1.0e308);
    assert_eq!(result.expected_shortfall, 1.0e308);
    assert!(result.expected_loss.is_finite());
    assert!(result.expected_shortfall.is_finite());
}

#[test]
fn simulation_rejects_path_loss_overflow() {
    let exposures = vec![
        exposure("huge_a", 1.0e308, 1.0, 1.0, vec![0.0]),
        exposure("huge_b", 1.0e308, 1.0, 1.0, vec![0.0]),
    ];
    let mut cfg = config(CopulaSpec::gaussian());
    cfg.num_paths = 1;

    let error =
        simulate_portfolio_loss(&exposures, &cfg, None).expect_err("path sum must overflow");
    assert!(error.to_string().contains("path loss overflow"));
}

#[test]
fn portfolio_admission_compares_represented_loading_squares_exactly() {
    let mut cfg = config(CopulaSpec::gaussian());
    cfg.num_paths = 8;

    for first in [0.5_f64.next_down(), 0.5] {
        let valid = exposure("unit", 100.0, 0.05, 0.6, vec![first, -0.5, 0.5, 0.5]);
        simulate_portfolio_loss(&[valid], &cfg, None).expect("norm at or below one");
    }
    for loadings in [
        vec![0.5_f64.next_up(), -0.5, 0.5, 0.5],
        vec![0.5_f64.sqrt(); 2],
        vec![1.0, f64::from_bits(1)],
        vec![0.8, 0.8],
    ] {
        let invalid = exposure("over", 100.0, 0.05, 0.6, loadings);
        let err = simulate_portfolio_loss(&[invalid], &cfg, None).unwrap_err();
        assert!(err.to_string().contains("factor-loading norm"));
    }
}

#[test]
fn simulation_rejects_padding_and_duplicate_literal_ids() {
    let cfg = config(CopulaSpec::gaussian());
    let a = exposure("a", 1.0, 0.0, 0.0, vec![0.0]);
    assert!(simulate_portfolio_loss(&[a.clone(), a], &cfg, None).is_err());
    for id in [" a", "a ", " ", ""] {
        let padded = exposure(id, 0.0, 0.0, 0.0, vec![0.0]);
        assert!(simulate_portfolio_loss(&[padded], &cfg, None).is_err());
    }
}

#[test]
fn draws_are_independent_of_roster_order_and_recovery_stride() {
    for copula in [CopulaSpec::Gaussian, CopulaSpec::student_t(7.0).unwrap()] {
        let mut cfg = config(copula);
        cfg.num_paths = 256;
        let a = exposure("a", 0.0, 0.25, 1.0, vec![0.2]);
        let b = exposure("B", 1.0, 0.5, 1.0, vec![0.2]);
        let c = exposure("c", 10.0, 0.3, 1.0, vec![0.2]);
        let names = [b.clone(), c.clone()];
        let reordered = [c, a, b];
        let recovery = RecoverySpec::market_correlated(0.5, 0.25, 0.0).unwrap();
        for spec in [None, Some(&recovery)] {
            let first = simulate_portfolio_loss(&names, &cfg, spec).unwrap();
            let second = simulate_portfolio_loss(&reordered, &cfg, spec).unwrap();
            assert_eq!(first, second);
        }
        let single = &reordered[1..];
        let fixed = simulate_portfolio_loss(single, &cfg, None).unwrap();
        let sampled = simulate_portfolio_loss(single, &cfg, Some(&recovery)).unwrap();
        assert!(
            fixed
                .losses
                .iter()
                .zip(sampled.losses)
                .all(|(a, b)| (*a == 0.0) == (b == 0.0))
        );
    }
}

#[test]
fn certain_defaults_keep_small_contributions_and_reject_underflow() {
    let mut cfg = config(CopulaSpec::Gaussian);
    cfg.num_paths = 1;
    let mut names = [
        exposure("a", 1e16, 1.0, 1.0, vec![0.0]),
        exposure("b", 1.0, 1.0, 1.0, vec![0.0]),
        exposure("c", 1.0, 1.0, 1.0, vec![0.0]),
    ];
    let first = simulate_portfolio_loss(&names, &cfg, None).unwrap();
    assert_eq!(first.losses, [1e16 + 2.0]);
    names.reverse();
    assert_eq!(simulate_portfolio_loss(&names, &cfg, None).unwrap(), first);
    let tiny = exposure("small", f64::from_bits(1), 1.0, 0.1, vec![0.0]);
    assert!(simulate_portfolio_loss(&[tiny], &cfg, None).is_err());
}

#[test]
fn rank_and_tail_use_the_same_exact_confidence_before_and_after_restoration() {
    let mut xs = vec![0.0; 10];
    xs[0] = 100.0;
    for (c, var, es) in [
        (0.9_f64.next_down(), 0.0, 99.99999999999991),
        (0.9, 100.0, 100.0),
        (0.9_f64.next_up(), 100.0, 100.0),
        (0.5, 0.0, 20.0),
    ] {
        let result = PortfolioLossResult::from_losses(xs.clone(), c).unwrap();
        assert_eq!((result.var, result.expected_shortfall), (var, es));
        let full = result.tranche_loss_statistics(0.0, 100.0, 100.0).unwrap();
        assert_eq!((full.var_amount, full.expected_shortfall_amount), (var, es));
        let wire = serde_json::to_string(&result).unwrap();
        assert_eq!(
            serde_json::from_str::<PortfolioLossResult>(&wire).unwrap(),
            result
        );
    }
    let tiny = f64::from_bits(1);
    assert!(PortfolioLossResult::from_losses(vec![tiny, 0.0], 0.5).is_err());
    assert!(
        PortfolioLossResult::from_losses(vec![0.0; MAX_PORTFOLIO_LOSS_PATHS + 1], 0.5).is_err()
    );
    let zero = PortfolioLossResult::from_losses(vec![-0.0], 0.9).unwrap();
    assert_eq!(zero.losses[0].to_bits(), 0);
}

#[test]
fn simulation_rejects_invalid_paths_confidence_exposures_and_loadings() {
    let valid = exposure("ok", 100.0, 0.05, 0.6, vec![0.3]);
    let mut cfg = config(CopulaSpec::gaussian());

    cfg.num_paths = 0;
    assert!(simulate_portfolio_loss(std::slice::from_ref(&valid), &cfg, None).is_err());
    cfg.num_paths = MAX_PORTFOLIO_LOSS_PATHS + 1;
    let error = simulate_portfolio_loss(std::slice::from_ref(&valid), &cfg, None)
        .expect_err("path maximum must be enforced before allocation");
    assert!(
        error
            .to_string()
            .contains("portfolio loss num_paths must not exceed")
    );
    cfg.num_paths = 10;
    for confidence in [0.0, 1.0, f64::NAN, f64::INFINITY] {
        cfg.confidence = confidence;
        assert!(simulate_portfolio_loss(std::slice::from_ref(&valid), &cfg, None).is_err());
    }

    let invalid_exposures = [
        exposure("", 100.0, 0.05, 0.6, vec![0.3]),
        exposure("notional", -1.0, 0.05, 0.6, vec![0.3]),
        exposure("notional_nan", f64::NAN, 0.05, 0.6, vec![0.3]),
        exposure("pd", 100.0, 1.01, 0.6, vec![0.3]),
        exposure("lgd", 100.0, 0.05, -0.1, vec![0.3]),
        exposure("empty_loadings", 100.0, 0.05, 0.6, vec![]),
        exposure("loading_nan", 100.0, 0.05, 0.6, vec![f64::NAN]),
        exposure("loading_norm", 100.0, 0.05, 0.6, vec![0.9, 0.9]),
    ];
    cfg.confidence = 0.99;
    for invalid in invalid_exposures {
        assert!(simulate_portfolio_loss(&[invalid], &cfg, None).is_err());
    }

    let mismatched = vec![
        exposure("one", 100.0, 0.05, 0.6, vec![0.3]),
        exposure("two", 100.0, 0.05, 0.6, vec![0.2, 0.1]),
    ];
    assert!(simulate_portfolio_loss(&mismatched, &cfg, None).is_err());

    cfg.copula = CopulaSpec::TwoFactorGaussian { sector_share: 0.4 };
    assert!(simulate_portfolio_loss(std::slice::from_ref(&valid), &cfg, None).is_err());
    cfg.copula = CopulaSpec::random_factor_loading(0.1).unwrap();
    assert!(simulate_portfolio_loss(&[valid], &cfg, None).is_err());
}

// Tranche loss statistics

/// Five-path pool distribution used by the tranche cases below.
///
/// Pool notional is 100, so the path loss fractions are
/// `[0.00, 0.01, 0.02, 0.05, 0.10]`. At confidence 0.75 the nearest-rank VaR
/// index is `ceil(0.75 * 5) - 1 = 3`, i.e. the fourth-smallest observation.
fn tranche_pool() -> PortfolioLossResult {
    PortfolioLossResult::from_losses(vec![0.0, 1.0, 2.0, 5.0, 10.0], 0.75)
        .expect("valid loss distribution")
}

const TRANCHE_POOL_NOTIONAL: f64 = 100.0;
const TOL: f64 = 1e-12;

#[test]
fn from_losses_records_the_confidence_used_for_tail_statistics() {
    assert_eq!(tranche_pool().confidence, 0.75);
}

#[test]
fn equity_tranche_absorbs_the_first_losses_and_writes_down_fully() {
    let stats = tranche_pool()
        .tranche_loss_statistics(0.0, 3.0, TRANCHE_POOL_NOTIONAL)
        .expect("valid 0-3% equity tranche");

    assert_eq!(stats.attachment, 0.0);
    assert_eq!(stats.detachment, 0.03);
    assert!((stats.tranche_notional - 3.0).abs() < TOL);

    // Per-path tranche fractions: [0, 1/3, 2/3, 1, 1].
    assert!((stats.expected_loss_fraction - 0.6).abs() < 1e-9);
    assert!((stats.expected_loss_amount - 1.8).abs() < 1e-9);
    // VaR at rank 3 of the sorted fractions is a full write-down, so ES is too.
    assert!((stats.var_fraction - 1.0).abs() < TOL);
    assert!((stats.var_amount - 3.0).abs() < TOL);
    assert!((stats.expected_shortfall_fraction - 1.0).abs() < TOL);
    assert!((stats.expected_shortfall_amount - 3.0).abs() < TOL);
    // Four of five paths lose something; two reach the 3% detachment.
    assert!((stats.prob_attachment_breached - 0.8).abs() < TOL);
    assert!((stats.prob_full_writedown - 0.4).abs() < TOL);
}

#[test]
fn mezzanine_tranche_is_protected_by_subordination() {
    let pool = tranche_pool();
    let equity = pool
        .tranche_loss_statistics(0.0, 3.0, TRANCHE_POOL_NOTIONAL)
        .expect("valid equity tranche");
    let mezzanine = pool
        .tranche_loss_statistics(3.0, 10.0, TRANCHE_POOL_NOTIONAL)
        .expect("valid 3-10% mezzanine tranche");

    // Only the 5% and 10% paths pierce 3%; only the 10% path exhausts it.
    let expected = (0.02 / 0.07 + 1.0) / 5.0;
    assert!((mezzanine.expected_loss_fraction - expected).abs() < 1e-12);
    assert!((mezzanine.tranche_notional - 7.0).abs() < 1e-12);
    assert!((mezzanine.expected_loss_amount - expected * 7.0).abs() < 1e-12);
    assert!((mezzanine.prob_attachment_breached - 0.4).abs() < TOL);
    assert!((mezzanine.prob_full_writedown - 0.2).abs() < TOL);

    // Subordination: the junior tranche can never lose a smaller share.
    assert!(equity.expected_loss_fraction > mezzanine.expected_loss_fraction);
}

#[test]
fn senior_tranche_above_the_worst_loss_is_untouched() {
    // Boundary case L <= A for every path: the worst path loses exactly 10%.
    let stats = tranche_pool()
        .tranche_loss_statistics(10.0, 30.0, TRANCHE_POOL_NOTIONAL)
        .expect("valid 10-30% senior tranche");

    assert_eq!(stats.expected_loss_fraction, 0.0);
    assert_eq!(stats.expected_loss_amount, 0.0);
    assert_eq!(stats.var_fraction, 0.0);
    assert_eq!(stats.expected_shortfall_fraction, 0.0);
    assert_eq!(stats.prob_attachment_breached, 0.0);
    assert_eq!(stats.prob_full_writedown, 0.0);
}

#[test]
fn thin_equity_tranche_below_every_positive_loss_is_fully_written_down() {
    // Boundary case L >= D on every path that loses anything at all.
    let stats = tranche_pool()
        .tranche_loss_statistics(0.0, 0.5, TRANCHE_POOL_NOTIONAL)
        .expect("valid 0-0.5% first-loss tranche");

    assert!((stats.expected_loss_fraction - 0.8).abs() < TOL);
    assert!((stats.var_fraction - 1.0).abs() < TOL);
    assert!((stats.expected_shortfall_fraction - 1.0).abs() < TOL);
    assert!((stats.prob_attachment_breached - 0.8).abs() < TOL);
    assert!((stats.prob_full_writedown - 0.8).abs() < TOL);
}

#[test]
fn tranche_counts_compare_loss_amounts_before_rounding() {
    // 0.03 is just below the exact 3/100, while 0.05 is just above 5/100.
    let below = PortfolioLossResult::from_losses(vec![0.03], 0.75).expect("valid loss");
    let equity = below
        .tranche_loss_statistics(0.0, 3.0, 1.0)
        .expect("equity");
    assert_eq!(equity.expected_loss_fraction, 1.0);
    assert_eq!(equity.prob_full_writedown, 0.0);

    let above = PortfolioLossResult::from_losses(vec![0.05], 0.75).expect("valid loss");
    let senior = above
        .tranche_loss_statistics(5.0, 100.0, 1.0)
        .expect("senior");
    assert_eq!(senior.prob_attachment_breached, 1.0);
    // Binary64 0.05 exceeds 1/20 by exactly 1 / (80 * 2^52).
    assert_eq!(senior.expected_loss_amount, f64::EPSILON / 80.0);
    assert!(senior.expected_loss_fraction > 0.0);

    let at = PortfolioLossResult::from_losses(vec![3.0, 5.0], 0.75).expect("valid losses");
    let mezzanine = at
        .tranche_loss_statistics(3.0, 5.0, 100.0)
        .expect("mezzanine");
    assert_eq!(mezzanine.prob_attachment_breached, 0.5);
    assert_eq!(mezzanine.prob_full_writedown, 0.5);
}

#[test]
fn tranche_es_weights_the_partial_loss_at_the_tail_boundary() {
    let pool =
        PortfolioLossResult::from_losses(vec![0.0, 1.0, 3.0, 10.0], 0.625).expect("valid losses");
    let tranche = pool
        .tranche_loss_statistics(2.0, 6.0, 100.0)
        .expect("mezzanine");
    // Payoffs are 0, 0, 1, 4. The worst 1.5 paths average (4 + 0.5) / 1.5.
    assert_eq!(tranche.expected_loss_amount, 1.25);
    assert_eq!(tranche.var_amount, 1.0);
    assert_eq!(tranche.expected_shortfall_amount, 3.0);
    assert_eq!(tranche.expected_shortfall_fraction, 0.75);
}

#[test]
fn tranche_notional_preserves_thin_width_and_large_pool() {
    let result = PortfolioLossResult::from_losses(vec![50.0, 51.0], 0.75).expect("valid losses");
    let thin = result
        .tranche_loss_statistics(50.0, 50.0_f64.next_up(), 100.0)
        .expect("thin");
    assert_eq!(thin.tranche_notional, 50.0_f64.next_up() - 50.0);
    assert_eq!(thin.expected_loss_fraction, 0.5);
    let whole = result
        .tranche_loss_statistics(0.0, 100.0, f64::MAX)
        .expect("large pool");
    assert_eq!(whole.tranche_notional, f64::MAX);
    assert_eq!(whole.expected_loss_amount, 50.5);
}

#[test]
fn tranche_statistics_reject_invalid_boundaries_and_pool_notional() {
    let pool = tranche_pool();
    assert!(
        pool.tranche_loss_statistics(0.0, 3.0, 10.0_f64.next_down())
            .is_err()
    );
    assert!(pool.tranche_loss_statistics(0.0, 3.0, 10.0).is_ok());

    // attachment >= detachment
    assert!(pool.tranche_loss_statistics(10.0, 10.0, 100.0).is_err());
    assert!(pool.tranche_loss_statistics(20.0, 10.0, 100.0).is_err());
    // outside [0, 100]
    for (attachment, detachment) in [(-1.0, 10.0), (10.0, 101.0), (f64::NAN, 10.0)] {
        assert!(
            pool.tranche_loss_statistics(attachment, detachment, 100.0)
                .is_err()
        );
    }
    // non-positive or non-finite pool notional
    for notional in [0.0, -100.0, f64::NAN, f64::INFINITY] {
        assert!(pool.tranche_loss_statistics(0.0, 3.0, notional).is_err());
    }
}
