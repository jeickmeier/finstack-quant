use super::engine::*;
use crate::risk::PreparedHistoricalScenarios;
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;

type TestResult = finstack_quant_core::Result<()>;

/// Historical VaR/ES decomposition through the prepare-then-decompose path
/// that `position_risk_report` runs for a historical source.
fn historical_decomposition(
    position_ids: &[String],
    position_pnls: &[f64],
    n_scenarios: usize,
    confidence: f64,
) -> finstack_quant_core::Result<PositionRiskDecomposition> {
    let prepared =
        PreparedHistoricalScenarios::prepare(position_ids, position_pnls, n_scenarios, confidence)?;
    historical_var_decomposition_prepared(&prepared)
}

fn entry_point_inputs() -> (Vec<String>, Vec<f64>, Vec<f64>, Vec<f64>, usize) {
    let weights = vec![0.5, 0.3, 0.2];
    let covariance = vec![
        0.04, 0.012, -0.004, 0.012, 0.09, 0.006, -0.004, 0.006, 0.0225,
    ];
    let (ids, pnls, n_scenarios) = crate::risk::historical_sample_pnls();
    (ids, weights, covariance, pnls, n_scenarios)
}

/// Every `f64` of a decomposition as raw bits (`None` encoded as `0`).
fn decomposition_bits(d: &PositionRiskDecomposition) -> Vec<u64> {
    let mut bits = vec![
        d.portfolio_var.to_bits(),
        d.portfolio_es.to_bits(),
        d.confidence.to_bits(),
    ];
    for c in &d.var_contributions {
        bits.extend([
            c.component_var.to_bits(),
            c.relative_var.map_or(0, f64::to_bits),
            c.marginal_var.map_or(0, f64::to_bits),
            c.incremental_var.map_or(0, f64::to_bits),
        ]);
    }
    for c in &d.es_contributions {
        bits.extend([
            c.component_es.to_bits(),
            c.relative_es.map_or(0, f64::to_bits),
            c.marginal_es.map_or(0, f64::to_bits),
        ]);
    }
    bits
}

/// Bit pins captured from the decomposer path the host bindings ran
/// before these entry points existed (preset resolution, incremental
/// switch, engine call, ES view).
#[test]
fn parametric_entry_points_reproduce_engine_bits() -> TestResult {
    let (ids, weights, covariance, _, _) = entry_point_inputs();
    let expected_shares = [
        0.5062166962699822_f64,
        0.455595026642984,
        0.03818827708703375,
    ];
    let sigma = 0.02252_f64.sqrt();
    let z95 = 1.6448536269514722_f64;
    let z99 = 2.3263478740408408_f64;
    for (confidence, z_ref) in [(0.95, z95), (0.99, z99)] {
        let base = parametric_var_decomposition(&ids, &weights, &covariance, confidence, false)?;
        let with_incr =
            parametric_var_decomposition(&ids, &weights, &covariance, confidence, true)?;
        assert_eq!(base.method, DecompositionMethod::Parametric);
        assert_eq!(
            base.portfolio_var.to_bits(),
            with_incr.portfolio_var.to_bits()
        );
        assert_eq!(
            base.portfolio_es.to_bits(),
            with_incr.portfolio_es.to_bits()
        );
        assert!((base.portfolio_var - (-z_ref * sigma)).abs() < 1e-13);
        for (i, ((a, b), share)) in base
            .var_contributions
            .iter()
            .zip(&with_incr.var_contributions)
            .zip(expected_shares)
            .enumerate()
        {
            assert_eq!(
                a.component_var.to_bits(),
                b.component_var.to_bits(),
                "cvar {i}"
            );
            assert_eq!(
                a.relative_var.map(f64::to_bits),
                b.relative_var.map(f64::to_bits),
                "rvar {i}"
            );
            assert_eq!(
                a.marginal_var.map(f64::to_bits),
                b.marginal_var.map(f64::to_bits),
                "mvar {i}"
            );
            assert!(a.incremental_var.is_none());
            assert!(b.incremental_var.is_some());
            assert!((a.relative_var.unwrap() - share).abs() < 1e-14);
        }
        for (i, (a, b)) in base
            .es_contributions
            .iter()
            .zip(&with_incr.es_contributions)
            .enumerate()
        {
            assert_eq!(
                a.component_es.to_bits(),
                b.component_es.to_bits(),
                "ces {i}"
            );
            assert_eq!(
                a.relative_es.map(f64::to_bits),
                b.relative_es.map(f64::to_bits),
                "res {i}"
            );
            assert_eq!(
                a.marginal_es.map(f64::to_bits),
                b.marginal_es.map(f64::to_bits),
                "mes {i}"
            );
        }
        assert_eq!(
            decomposition_bits(&base),
            decomposition_bits(&parametric_var_decomposition(
                &ids,
                &weights,
                &covariance,
                confidence,
                false
            )?)
        );
    }
    Ok(())
}

#[test]
fn historical_entry_point_reproduces_engine_bits() -> TestResult {
    let (ids, _, _, pnls, n_scenarios) = entry_point_inputs();
    let cases: [(f64, &[u64]); 2] = [
        (
            0.95,
            &[
                0xc07102844ec18e47,
                0xc071f7648ef88a5e,
                0x3fee666666666666,
                0xc053e9306a597658,
                0x3fd2ba94e9a53f0a,
                0x0000000000000000,
                0x0000000000000000,
                0xc05b37ec7f5400e1,
                0x3fd99a4169e6f3d0,
                0x0000000000000000,
                0x0000000000000000,
                0xc054e8f45158c1e2,
                0x3fd3ab29ac73cd25,
                0x0000000000000000,
                0x0000000000000000,
                0xc05507d4489405d6,
                0x3fd2ba94e9a53f0a,
                0x0000000000000000,
                0xc05cbfc3bb37cf30,
                0x3fd99a4169e6f3d1,
                0x0000000000000000,
                0xc05615fa38165473,
                0x3fd3ab29ac73cd26,
                0x0000000000000000,
            ],
        ),
        (
            0.99,
            &[
                0xc072d39718b7da19,
                0xc072d3e61b7e14d6,
                0x3fefae147ae147ae,
                0xc05622c6d7e7cda0,
                0x3fd2cffe75875b04,
                0x0000000000000000,
                0x0000000000000000,
                0xc05d5b7660a86b7d,
                0x3fd8f320785be213,
                0x0000000000000000,
                0x0000000000000000,
                0xc057d01f2a4f2f49,
                0x3fd43ce1121cc2eb,
                0x0000000000000000,
                0x0000000000000000,
                0xc0562323be2344b8,
                0x3fd2cffe75875b04,
                0x0000000000000000,
                0xc05d5bf1956c3e1c,
                0x3fd8f320785be213,
                0x0000000000000000,
                0xc057d0831a68d086,
                0x3fd43ce1121cc2eb,
                0x0000000000000000,
            ],
        ),
    ];
    for (confidence, expected) in cases {
        let result = historical_decomposition(&ids, &pnls, n_scenarios, confidence)?;
        assert_eq!(decomposition_bits(&result), expected, "{confidence:?}");
        assert_eq!(result.method, DecompositionMethod::Historical);
    }
    Ok(())
}

#[test]
fn historical_es_is_invariant_to_empirical_sample_replication() -> TestResult {
    let mut pnls = vec![0.0; 250];
    pnls[..3].copy_from_slice(&[-100.0, -50.0, -10.0]);
    let doubled: Vec<f64> = pnls.iter().flat_map(|&pnl| [pnl, pnl]).collect();
    for sample in [&pnls, &doubled] {
        let result = historical_decomposition(&["P".into()], sample, sample.len(), 0.99)?;
        // The exact 1% tail is 2.5 observations: -100, -50, half of -10.
        assert!((result.portfolio_es + 62.0).abs() < 1e-12);
        assert!((result.es_contributions[0].component_es + 62.0).abs() < 1e-12);
        assert_eq!(result.portfolio_var, -10.0);
    }
    Ok(())
}

#[test]
fn historical_es_boundary_ties_allocate_independently_of_input_order() -> TestResult {
    // 99% of 250 scenarios leaves 2.5 observations in the tail. The two
    // -50 scenarios have different position composition and share the
    // remaining 1.5 observations of mass equally.
    let mut pnls = vec![0.0; 500];
    pnls[..6].copy_from_slice(&[-100.0, 0.0, -50.0, 0.0, 0.0, -50.0]);
    let mut reordered = pnls.clone();
    reordered[2..6].copy_from_slice(&[0.0, -50.0, -50.0, 0.0]);
    for sample in [&pnls, &reordered] {
        let result = historical_decomposition(&["A".into(), "B".into()], sample, 250, 0.99)?;
        assert!((result.portfolio_es + 70.0).abs() < 1e-12);
        assert!((result.es_contributions[0].component_es + 55.0).abs() < 1e-12);
        assert!((result.es_contributions[1].component_es + 15.0).abs() < 1e-12);
    }
    Ok(())
}

// Parametric tests

#[test]
fn euler_exhaustion_two_position_portfolio() -> TestResult {
    // Two uncorrelated assets: sigma1 = 0.20, sigma2 = 0.30.
    // Weights: 0.6, 0.4.
    let weights = [0.6, 0.4];
    let covariance = [0.04, 0.0, 0.0, 0.09];
    let ids = [String::from("A"), String::from("B")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;

    let sum_cvar: f64 = result
        .var_contributions
        .iter()
        .map(|c| c.component_var)
        .sum();
    assert!(
        (sum_cvar - result.portfolio_var).abs() < 1e-10,
        "Euler exhaustion failed: sum={sum_cvar}, total={}",
        result.portfolio_var
    );

    let sum_rel: f64 = result
        .var_contributions
        .iter()
        .map(|c| c.relative_var.expect("defined share"))
        .sum();
    assert!(
        (sum_rel - 1.0).abs() < 1e-10,
        "relative VaR sum failed: {sum_rel}"
    );

    let residual = result
        .euler_residual
        .expect("parametric decomposition must report euler_residual");
    assert!(residual.abs() < 1e-10, "euler_residual = {residual}");

    Ok(())
}

/// Workspace sign convention: VaR and ES follow the P&L sign, so losses
/// are reported as **negative** numbers — matching the factor-level
/// engine (`decompose_factors`) and
/// `analytics::value_at_risk`. Component/marginal contributions carry
/// the same sign so Euler exhaustion holds with signed totals.
#[test]
fn parametric_var_and_es_report_losses_as_negative() -> TestResult {
    let weights = [0.6, 0.4];
    let covariance = [0.04, 0.0, 0.0, 0.09];
    let ids = [String::from("A"), String::from("B")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;

    // sigma_p = sqrt(0.36*0.04 + 0.16*0.09) = sqrt(0.0288)
    let sigma_p = 0.0288_f64.sqrt();
    let z_99 = 2.326_347_874_040_840_8;
    assert!(
        (result.portfolio_var - (-sigma_p * z_99)).abs() < 1e-6,
        "VaR must be negative (losses-negative convention), got {}",
        result.portfolio_var
    );
    assert!(result.portfolio_var < 0.0);
    assert!(result.portfolio_es < result.portfolio_var, "ES beyond VaR");

    // Contributions carry the loss sign; Euler exhaustion on signed totals.
    let sum_cvar: f64 = result
        .var_contributions
        .iter()
        .map(|c| c.component_var)
        .sum();
    assert!((sum_cvar - result.portfolio_var).abs() < 1e-10);
    for c in &result.var_contributions {
        assert!(c.component_var < 0.0, "long risk contributes losses");
        // relative share stays a positive fraction (signs cancel).
        assert!(c.relative_var.expect("defined share") > 0.0);
    }
    Ok(())
}

/// Historical decomposition follows the same losses-negative convention:
/// the VaR is the signed P&L at the tail quantile, ES the signed tail
/// probability-weighted mean over the exact empirical tail.
#[test]
fn historical_var_and_es_report_losses_as_negative() -> TestResult {
    // 200 scenarios, single position, P&L = -50..149 (worst = -50).
    // (200 rather than 100 scenarios: the historical engine now requires
    // at least two tail observations, like the simulation engine.)
    let n_scenarios = 200;
    let pnls: Vec<f64> = (0..n_scenarios).map(|s| s as f64 - 50.0).collect();
    let ids = [String::from("A")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.99)?;

    // 1% tail of 200 scenarios = 2 scenarios (-50, -49): VaR is the
    // boundary P&L, ES the tail mean.
    assert!(
        (result.portfolio_var - (-49.0)).abs() < 1e-12,
        "historical VaR must be the signed tail P&L, got {}",
        result.portfolio_var
    );
    assert!((result.portfolio_es - (-49.5)).abs() < 1e-12);
    let sum_ces: f64 = result.es_contributions.iter().map(|c| c.component_es).sum();
    assert!((sum_ces - result.portfolio_es).abs() < 1e-9);
    Ok(())
}

/// Rank-deficient PSD covariance (perfectly collinear positions) is a
/// valid risk input — factor covariance `B Σ_f Bᵀ + D` can be exactly
/// singular and sample covariance with T < N always is. The position
/// decomposer must accept it like the factor-level engines do
/// (see `parametric::tests::test_parametric_accepts_rank_deficient_psd_covariance`);
/// Euler allocation only requires `σ_p = √(wᵀΣw) ≥ 0` (Meucci, *Risk
/// and Asset Allocation* §4).
#[test]
fn accepts_rank_deficient_psd_covariance() -> TestResult {
    // Two perfectly correlated positions with identical variance:
    // covariance is PSD but rank 1. Dyadic-exact entries (0.25, whose
    // square root 0.5 is exact in binary) make the second Cholesky
    // pivot exactly zero, so a strict positive-definite factorization
    // deterministically rejects this matrix rather than escaping via
    // floating-point rounding noise.
    let weights = [0.5, 0.5];
    let covariance = [0.25, 0.25, 0.25, 0.25];
    let ids = [String::from("A"), String::from("A2")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;

    // sigma_p = sqrt(0.25*0.25 + 2*0.25*0.25 + 0.25*0.25) = 0.5;
    // losses-negative convention: VaR = -sigma_p * z.
    let z_99 = 2.326_347_874_040_840_8;
    assert!((result.portfolio_var - (-0.5 * z_99)).abs() < 1e-6);

    // Euler exhaustion still holds on the singular direction.
    let sum_cvar: f64 = result
        .var_contributions
        .iter()
        .map(|c| c.component_var)
        .sum();
    assert!((sum_cvar - result.portfolio_var).abs() < 1e-10);

    Ok(())
}

#[test]
fn parametric_risk_accepts_rank_two_negative_equicorrelation() -> TestResult {
    let ids = ["A", "B", "C"].map(String::from);
    let weights = [0.5, 0.5, 0.0];
    let covariance = [1.0, -0.5, -0.5, -0.5, 1.0, -0.5, -0.5, -0.5, 1.0];
    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;
    // Only the first two positions are held. Their portfolio variance is 1/4.
    assert!((result.portfolio_var + 0.5 * 2.326_347_874_040_840_8).abs() < 1e-6);
    assert!(
        (result.var_contributions[0]
            .relative_var
            .expect("defined share")
            - 0.5)
            .abs()
            < 1e-12
    );
    assert!(
        (result.var_contributions[1]
            .relative_var
            .expect("defined share")
            - 0.5)
            .abs()
            < 1e-12
    );
    assert_eq!(result.var_contributions[2].component_var, 0.0);
    Ok(())
}

#[test]
fn equal_weight_equal_vol_has_equal_component_var() -> TestResult {
    // Three assets, all identical vol, zero correlation.
    let vol = 0.15;
    let var = vol * vol;
    let n = 3;
    let w = 1.0 / n as f64;
    let weights = vec![w; n];
    let mut covariance = vec![0.0; n * n];
    for i in 0..n {
        covariance[i * n + i] = var;
    }
    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

    let first_cvar = result.var_contributions[0].component_var;
    for c in &result.var_contributions {
        assert!(
            (c.component_var - first_cvar).abs() < 1e-12,
            "unequal component VaR: {} vs {first_cvar}",
            c.component_var
        );
    }

    for c in &result.var_contributions {
        assert!(
            (c.relative_var.expect("defined share") - w).abs() < 1e-12,
            "relative VaR {:?} != expected {w}",
            c.relative_var
        );
    }

    Ok(())
}

#[test]
fn single_position_portfolio() -> TestResult {
    let weights = [1.0];
    let covariance = [0.04]; // sigma = 0.20
    let ids = [String::from("SOLO")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, true)?;

    assert!((result.var_contributions[0].component_var - result.portfolio_var).abs() < 1e-12);

    // Single-position, weight = 1: marginal VaR equals portfolio VaR.
    let mvar = result.var_contributions[0]
        .marginal_var
        .expect("parametric: marginal_var must be Some");
    assert!((mvar - result.portfolio_var).abs() < 1e-12);

    let ivar = result.var_contributions[0]
        .incremental_var
        .unwrap_or(f64::NAN);
    assert!(
        (ivar - result.portfolio_var).abs() < 1e-12,
        "incremental VaR {ivar} != portfolio VaR {}",
        result.portfolio_var
    );

    assert!(
        (result.var_contributions[0]
            .relative_var
            .expect("defined share")
            - 1.0)
            .abs()
            < 1e-12
    );

    Ok(())
}

#[test]
fn zero_weight_position_has_zero_contributions() -> TestResult {
    let weights = [1.0, 0.0];
    let covariance = [0.04, 0.01, 0.01, 0.09];
    let ids = [String::from("A"), String::from("ZERO")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

    let zero_pos = &result.var_contributions[1];
    assert!(
        zero_pos.component_var.abs() < 1e-12,
        "zero-weight component VaR = {}",
        zero_pos.component_var
    );
    assert!(!zero_pos.component_var.is_nan());
    let mvar = zero_pos
        .marginal_var
        .expect("parametric: marginal_var must be Some");
    assert!(!mvar.is_nan());
    assert!(zero_pos.relative_var.is_some_and(|v| !v.is_nan()));

    Ok(())
}

#[test]
fn es_ge_var_for_all_positions() -> TestResult {
    // Losses-negative convention: ES is beyond VaR in the loss tail,
    // i.e. ES <= VaR as signed numbers.
    let weights = [0.4, 0.3, 0.3];
    let covariance = [0.04, 0.01, 0.005, 0.01, 0.09, 0.02, 0.005, 0.02, 0.0625];
    let ids = [String::from("A"), String::from("B"), String::from("C")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;

    assert!(
        result.portfolio_es <= result.portfolio_var,
        "portfolio ES ({}) < VaR ({})",
        result.portfolio_es,
        result.portfolio_var
    );

    for (vc, ec) in result
        .var_contributions
        .iter()
        .zip(result.es_contributions.iter())
    {
        // For a risk-adding (loss-signed, negative) component VaR, the
        // ES component lies beyond it in the loss tail.
        if vc.component_var < 0.0 {
            assert!(
                ec.component_es <= vc.component_var + 1e-12,
                "position {} ES ({}) < VaR ({})",
                vc.position_id,
                ec.component_es,
                vc.component_var
            );
        }
    }

    Ok(())
}

#[test]
fn negative_correlation_shows_diversification() -> TestResult {
    // Two positions with high negative correlation.
    let weights = [0.5, 0.5];
    // sigma1 = 0.2, sigma2 = 0.2, rho = -0.8
    // cov(1,2) = rho * sigma1 * sigma2 = -0.8 * 0.04 = -0.032
    let covariance = [0.04, -0.032, -0.032, 0.04];
    let ids = [String::from("A"), String::from("B")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

    // Diversification: the portfolio loses less than the sum of
    // standalone losses, so the signed portfolio VaR sits above the
    // (negative) sum of standalone VaRs.
    let z = standard_normal_inv_cdf(0.95).expect("valid probability");
    let standalone_var_a = -(0.5 * 0.2 * z);
    let standalone_var_b = -(0.5 * 0.2 * z);
    let sum_standalone = standalone_var_a + standalone_var_b;

    assert!(
        result.portfolio_var > sum_standalone,
        "portfolio VaR ({}) should show diversification vs standalone sum ({sum_standalone})",
        result.portfolio_var
    );

    // Both component VaRs stay loss-signed (negative) even with
    // negative correlation: each long position still adds risk here.
    for c in &result.var_contributions {
        assert!(
            c.component_var < 0.0,
            "component VaR for {} should be negative: {}",
            c.position_id,
            c.component_var
        );
    }

    // Euler still holds.
    let sum_cvar: f64 = result
        .var_contributions
        .iter()
        .map(|c| c.component_var)
        .sum();
    assert!((sum_cvar - result.portfolio_var).abs() < 1e-10);

    Ok(())
}

#[test]
fn euler_exhaustion_five_positions() -> TestResult {
    // 5-position portfolio with a realistic covariance structure.
    let weights = [0.15, 0.25, 0.20, 0.25, 0.15];
    let n = 5;
    // Lower triangular L (hand-crafted to ensure PSD).
    #[rustfmt::skip]
    let l = [
        0.20, 0.00, 0.00, 0.00, 0.00,
        0.05, 0.18, 0.00, 0.00, 0.00,
        0.03, 0.04, 0.22, 0.00, 0.00,
        0.02, 0.06, 0.03, 0.15, 0.00,
        0.01, 0.02, 0.05, 0.04, 0.19,
    ];
    // Sigma = L * L'.
    let mut covariance = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..n {
            let mut sum = 0.0;
            for k in 0..n {
                sum += l[i * n + k] * l[j * n + k];
            }
            covariance[i * n + j] = sum;
        }
    }

    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;

    let sum_cvar: f64 = result
        .var_contributions
        .iter()
        .map(|c| c.component_var)
        .sum();
    assert!(
        (sum_cvar - result.portfolio_var).abs() < 1e-10,
        "5-pos Euler exhaustion: sum={sum_cvar}, total={}",
        result.portfolio_var
    );

    let sum_ces: f64 = result.es_contributions.iter().map(|c| c.component_es).sum();
    assert!(
        (sum_ces - result.portfolio_es).abs() < 1e-10,
        "5-pos ES Euler exhaustion: sum={sum_ces}, total={}",
        result.portfolio_es
    );

    Ok(())
}

#[test]
fn empty_portfolio_returns_zero() -> TestResult {
    let result = parametric_var_decomposition(&[], &[], &[], 0.95, false)?;

    assert!(result.portfolio_var.abs() < 1e-12);
    assert!(result.portfolio_es.abs() < 1e-12);
    assert_eq!(result.n_positions, 0);
    assert!(result.var_contributions.is_empty());
    assert!(result.es_contributions.is_empty());

    Ok(())
}

#[test]
fn rejects_mismatched_dimensions() {
    // Weights longer than position_ids.
    let result = parametric_var_decomposition(
        &[String::from("A")],
        &[0.5, 0.5],
        &[0.04, 0.0, 0.0, 0.04],
        0.95,
        false,
    );
    assert!(result.is_err());
}

#[test]
fn rejects_invalid_confidence() {
    let result = parametric_var_decomposition(&[String::from("A")], &[1.0], &[0.04], 1.5, false);
    assert!(result.is_err());
}

#[test]
fn minor22_23_rejects_sub_median_and_nan_confidence() {
    for confidence in [0.5, f64::NAN] {
        let result =
            parametric_var_decomposition(&[String::from("A")], &[1.0], &[0.04], confidence, false);
        assert!(
            result.is_err(),
            "minor 22/23: confidence {confidence:?} must fail"
        );
    }

    for confidence in [0.5, f64::NAN] {
        let result = historical_decomposition(&[String::from("A")], &[-1.0, -2.0], 2, confidence);
        assert!(
            result.is_err(),
            "minor 22/23: historical confidence {confidence:?} must fail"
        );
    }
}

#[test]
fn incremental_var_three_positions() -> TestResult {
    let weights = [0.4, 0.35, 0.25];
    let covariance = [0.04, 0.01, 0.005, 0.01, 0.09, 0.02, 0.005, 0.02, 0.0625];
    let ids = [String::from("A"), String::from("B"), String::from("C")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, true)?;

    // With losses negative and no renormalization, removing any one of
    // these positively correlated long positions must reduce risk.
    for c in &result.var_contributions {
        let ivar = c
            .incremental_var
            .unwrap_or_else(|| panic!("incremental VaR missing for {}", c.position_id));
        assert!(
            ivar.is_finite(),
            "incremental VaR for {} should be finite: {ivar}",
            c.position_id
        );
        assert!(
            ivar <= 1e-12,
            "long-only incremental VaR for {} must be non-positive, got {ivar}",
            c.position_id
        );
        assert!(
            ivar >= result.portfolio_var - 1e-12,
            "incremental VaR for {} exceeds portfolio VaR: ivar={ivar}, pvar={}",
            c.position_id,
            result.portfolio_var
        );
    }

    // Position B (highest standalone vol = 0.30) should have the most
    // negative incremental VaR since removing it reduces risk most
    // (losses-negative convention).
    let ivar_b = result.var_contributions[1]
        .incremental_var
        .expect("incremental VaR");
    let ivar_c = result.var_contributions[2]
        .incremental_var
        .expect("incremental VaR");
    assert!(
        ivar_b < ivar_c,
        "position B (higher vol) should have a more negative incremental VaR than C: B={ivar_b}, C={ivar_c}"
    );

    Ok(())
}

// Historical decomposition tests

#[test]
fn historical_decomposition_basic() -> TestResult {
    // 100 scenarios, 2 positions.
    // Position A: steady small losses around -0.01.
    // Position B: occasional large losses.
    let n = 2;
    let n_scenarios = 100;
    let mut pnls = Vec::with_capacity(n_scenarios * n);

    for s in 0..n_scenarios {
        let a_pnl = -0.01 + 0.001 * (s as f64 / 10.0).sin();
        let b_pnl = if s < 5 {
            -0.10 // Tail scenario for B.
        } else {
            0.005 + 0.002 * (s as f64 / 5.0).cos()
        };
        pnls.push(a_pnl);
        pnls.push(b_pnl);
    }

    let ids = [String::from("A"), String::from("B")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.95)?;

    assert!(
        result.portfolio_var < 0.0,
        "portfolio VaR should be negative (losses-negative convention)"
    );
    assert!(
        result.portfolio_es <= result.portfolio_var,
        "ES should lie at or beyond VaR in the loss tail"
    );
    assert_eq!(result.n_positions, 2);
    assert_eq!(result.method, DecompositionMethod::Historical);

    Ok(())
}

#[test]
fn historical_rejects_dimension_mismatch() {
    let result = historical_decomposition(
        &[String::from("A"), String::from("B")],
        &[1.0, 2.0, 3.0], // 3 values, but 2 scenarios x 2 positions = 4.
        2,
        0.95,
    );
    assert!(result.is_err());
}

#[test]
fn historical_empty_returns_zero() -> TestResult {
    let result = historical_decomposition(&[], &[], 0, 0.95)?;

    assert!(result.portfolio_var.abs() < 1e-12);
    assert_eq!(result.n_positions, 0);
    Ok(())
}

// C1 regression: VaR quantile index is the boundary of the tail, not
// one-past-the-end. With 100 equally-spaced sorted P&Ls and 95%
// confidence, the tail spans indices 0..5; VaR = -pnl[4] (index n_tail-1),
// not -pnl[5].
#[test]
fn historical_var_uses_boundary_tail_index() -> TestResult {
    // 100 scenarios, single position with deterministic P&Ls:
    // pnl[s] = s as f64 / 100.0 - 0.5, so sorted ascending is
    // [-0.50, -0.49, ..., -0.46, -0.45, ...].
    let n_scenarios = 100;
    let n = 1;
    let mut pnls = Vec::with_capacity(n_scenarios * n);
    for s in 0..n_scenarios {
        pnls.push(s as f64 / 100.0 - 0.5);
    }

    let ids = [String::from("X")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.95)?;

    // n_tail = 5, var_idx = 4, sorted pnl[4] = 4/100 - 0.5 = -0.46.
    // Losses-negative convention: portfolio VaR = -0.46.
    assert!(
        (result.portfolio_var - (-0.46)).abs() < 1e-12,
        "portfolio_var = {}, expected -0.46 (boundary index 4)",
        result.portfolio_var
    );

    Ok(())
}

// C2 regression: reject configurations where the tail is too small
// to resolve (e.g. 99% confidence with 50 scenarios: 0.01 * 50 = 0.5 < 1).
#[test]
fn historical_rejects_underspecified_tail() {
    let n_scenarios = 50;
    let n = 1;
    let pnls = vec![0.0; n_scenarios * n];
    let ids = [String::from("X")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.99);
    assert!(
        result.is_err(),
        "expected rejection when (1 - conf) * n_scenarios < 1"
    );
}

// C3/C4 regression: historical mode must report None for marginal
// VaR, marginal ES, and euler_residual (none are meaningful in that
// mode without additional inputs).
#[test]
fn historical_reports_none_for_marginals_and_residual() -> TestResult {
    let n = 2;
    let n_scenarios = 200;
    let mut pnls = Vec::with_capacity(n_scenarios * n);
    for s in 0..n_scenarios {
        pnls.push(-0.01 + 0.001 * (s as f64 / 10.0).sin());
        pnls.push(if s < 10 { -0.10 } else { 0.005 });
    }
    let ids = [String::from("A"), String::from("B")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.95)?;

    assert!(
        result.euler_residual.is_none(),
        "historical euler_residual must be None"
    );
    for c in &result.var_contributions {
        assert!(
            c.marginal_var.is_none(),
            "historical marginal_var must be None for position {}",
            c.position_id
        );
    }
    for c in &result.es_contributions {
        assert!(
            c.marginal_es.is_none(),
            "historical marginal_es must be None for position {}",
            c.position_id
        );
    }

    Ok(())
}

// Parametric mode must report Some for marginals and residual.
#[test]
fn parametric_reports_some_for_marginals_and_residual() -> TestResult {
    let weights = [0.6, 0.4];
    let covariance = [0.04, 0.0, 0.0, 0.09];
    let ids = [String::from("A"), String::from("B")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

    assert!(
        result.euler_residual.is_some(),
        "parametric euler_residual must be Some"
    );
    for c in &result.var_contributions {
        assert!(
            c.marginal_var.is_some(),
            "parametric marginal_var must be Some for {}",
            c.position_id
        );
    }
    for c in &result.es_contributions {
        assert!(
            c.marginal_es.is_some(),
            "parametric marginal_es must be Some for {}",
            c.position_id
        );
    }

    Ok(())
}

/// Component ES must match a hand-rolled serial accumulation over the
/// sorted tail. The production path is serial: a previous Rayon shard
/// lost throughput on measured books.
#[test]
fn historical_tail_component_es_matches_sorted_serial_fold() -> TestResult {
    let n_scenarios = 4_000_usize;
    let n = 64_usize;
    let confidence = 0.95_f64;

    // Build a deterministic synthetic P&L matrix so the test is
    // reproducible and covers a mix of profits and losses.
    let mut pnls = Vec::with_capacity(n_scenarios * n);
    for s in 0..n_scenarios {
        for i in 0..n {
            let v = ((s as f64 * 0.013) - (i as f64 * 0.007)).sin() * 1_000.0;
            pnls.push(v);
        }
    }
    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = historical_decomposition(&ids, &pnls, n_scenarios, confidence)?;

    // Serial reference: replicate the inner accumulation directly so we
    // know exactly which order was used.
    let mut portfolio_pnls: Vec<(usize, f64)> = (0..n_scenarios)
        .map(|s| {
            let row_start = s * n;
            let pnl: f64 = pnls[row_start..row_start + n].iter().sum();
            (s, pnl)
        })
        .collect();
    portfolio_pnls.sort_by(|a, b| a.1.total_cmp(&b.1));
    let n_tail = ((1.0 - confidence) * n_scenarios as f64).floor() as usize;
    let mut serial_ces = vec![0.0_f64; n];
    for &(s, _) in &portfolio_pnls[..n_tail] {
        let row_start = s * n;
        for i in 0..n {
            serial_ces[i] += pnls[row_start + i];
        }
    }
    for v in serial_ces.iter_mut() {
        *v /= n_tail as f64;
    }

    for (i, contrib) in result.es_contributions.iter().enumerate() {
        let got = contrib.component_es;
        let ser = serial_ces[i];
        let scale = got.abs().max(ser.abs()).max(1.0);
        assert!(
            (got - ser).abs() <= 1e-9 * scale,
            "component ES diverged at position {i}: \
             serial={ser}, got={got}, |diff|={}, scale={scale}",
            (got - ser).abs()
        );
    }

    Ok(())
}

// Tail-count convention: ceil on the exact rational (B4 regression)

#[test]
fn historical_tail_count_is_exact_at_rational_boundaries() -> TestResult {
    // (1 - 0.90) * 1000 is exactly 100 in the rationals; the float
    // product is 99.99999999999999 and a plain floor() dropped a tail
    // scenario, overstating VaR by one quantile step.
    let n_scenarios = 1000;
    let pnls: Vec<f64> = (0..n_scenarios).map(|s| s as f64 - 500.0).collect();
    let ids = [String::from("A")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.90)?;

    // Tail = worst 100 scenarios [-500, -401]; VaR = boundary index 99.
    assert!(
        (result.portfolio_var - (-401.0)).abs() < 1e-12,
        "portfolio_var = {}, expected -401 (100-scenario tail)",
        result.portfolio_var
    );
    assert!(
        (result.portfolio_es - (-450.5)).abs() < 1e-9,
        "portfolio_es = {}, expected -450.5",
        result.portfolio_es
    );
    Ok(())
}

#[test]
fn historical_requires_two_tail_scenarios() {
    // 100 scenarios at 99%: the exact tail is a single observation. A
    // one-scenario tail cannot support a VaR/ES split; it must be
    // rejected like the simulation engine's tail >= 2 guard.
    let n_scenarios = 100;
    let pnls: Vec<f64> = (0..n_scenarios).map(|s| s as f64 - 50.0).collect();
    let ids = [String::from("A")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.99);
    assert!(
        result.is_err(),
        "single-observation tail must be rejected, got {result:?}"
    );
}

// B5 / H2 regression: negative or non-finite w' Sigma w must error.

#[test]
fn parametric_rejects_negative_portfolio_variance() {
    // Indefinite covariance producing w' Sigma w = -2.4e-11 < 0. The
    // factor-level decompose_factors rejects this via
    // validated_variance; the position-level twin must match instead of
    // clamping to zero risk with only a tracing warning.
    let weights = [1.0, -2.5e-5];
    let covariance = [1e-12, 1e-6, 1e-6, 0.04];
    let ids = [String::from("A"), String::from("B")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false);
    assert!(
        result.is_err(),
        "negative portfolio variance must error, got {result:?}"
    );
}

#[test]
fn tiny_weights_preserve_euler_shares_marginals_and_removal_risk() -> TestResult {
    let ids = ["A".to_owned(), "B".to_owned()];
    let covariance = [1.0, 0.0, 0.0, 1.0];
    let z = standard_normal_inv_cdf(0.95)?;
    for scale in [1e-160, 1e-200] {
        let risk = parametric_var_decomposition(
            &ids,
            &[3.0 * scale, -4.0 * scale],
            &covariance,
            0.95,
            true,
        )?;
        let a = &risk.var_contributions[0];
        assert!((risk.portfolio_var / scale + 5.0 * z).abs() < 1e-12);
        assert!((a.incremental_var.unwrap() / scale + z).abs() < 1e-12);
        assert!((a.marginal_var.unwrap() + 0.6 * z).abs() < 1e-12);
        assert!((a.relative_var.expect("defined share") - 0.36).abs() < 1e-12);
        assert!(
            (risk.es_contributions[1].relative_es.expect("defined share") - 0.64).abs() < 1e-12
        );
    }
    Ok(())
}

#[test]
fn parametric_rejects_unrepresentable_overflow_risk() {
    // 1e200 * 1e200 has finite volatility ~1e300 (even though raw variance 1e600 overflows).
    let ok = parametric_var_decomposition(&["A".into()], &[1e200], &[1e200], 0.95, false);
    assert!(
        ok.is_ok(),
        "finite scaled VaR/ES ~1e300 must succeed: {ok:?}"
    );

    // 1e200^2 * 1e220 = 1e620 -> sigma = 1e310 > f64::MAX must fail cleanly.
    let overflow = parametric_var_decomposition(&["A".into()], &[1e200], &[1e220], 0.95, false);
    assert!(
        overflow.is_err(),
        "overflowing scaled VaR must fail, got {overflow:?}"
    );
}

// Gain-tail clamp: totals and components must clamp together.

#[test]
fn historical_gain_tail_zeroes_components_and_totals() -> TestResult {
    // Every scenario is a gain: the tail quantile P&L is positive, so
    // both totals clamp to zero. Components must clamp with them (Euler
    // consistency) and the degenerate VaR/ES proration ratio falls back
    // to 0 (no proration when ES ~ 0), matching the simulation engine.
    let n_scenarios = 200;
    let pnls: Vec<f64> = (0..n_scenarios).map(|s| 1.0 + s as f64).collect();
    let ids = [String::from("A")];

    let result = historical_decomposition(&ids, &pnls, n_scenarios, 0.95)?;

    assert_eq!(result.portfolio_var, 0.0);
    assert_eq!(result.portfolio_es, 0.0);
    assert!(result.raw_portfolio_var > 0.0);
    assert!(result.raw_portfolio_es > 0.0);
    assert_eq!(result.var_contributions[0].component_var, 0.0);
    assert_eq!(result.es_contributions[0].component_es, 0.0);
    assert_eq!(result.var_contributions[0].relative_var, None);
    assert_eq!(result.es_contributions[0].relative_es, None);
    Ok(())
}

#[test]
fn small_positive_parametric_risk_preserves_euler_shares() -> TestResult {
    let report = parametric_var_decomposition(&["A".into()], &[1e-18], &[1.0], 0.95, false)?;
    assert!(
        (report.var_contributions[0]
            .relative_var
            .expect("defined share")
            - 1.0)
            .abs()
            < 1e-14
    );
    assert!(
        (report.es_contributions[0]
            .relative_es
            .expect("defined share")
            - 1.0)
            .abs()
            < 1e-14
    );
    Ok(())
}

#[test]
fn historical_tail_has_consistent_shares_across_monetary_scales() -> TestResult {
    let ids = ["A".into(), "B".into()];
    for scale in [1e-18, 1e307] {
        let mut pnl = vec![scale; 500];
        for (value, x) in pnl.iter_mut().zip([-6., -4., -8., 0., 0., -2., -2., 0.]) {
            *value = x * scale;
        }
        let result = historical_decomposition(&ids, &pnl, 250, 0.99)?;
        assert!((result.portfolio_es / scale + 7.6).abs() < 1e-12);
        assert!(
            (result.var_contributions[0]
                .relative_var
                .expect("defined share")
                - 5.8 / 7.6)
                .abs()
                < 1e-12
        );
    }
    Ok(())
}

#[test]
fn slice17_historical_boundary_raw_tails_and_tiny_shares() -> TestResult {
    // Worst [-100, -50, -10] at mass 2.5 (8 scenarios, confidence = 0.6875):
    let mut eight = vec![0.0; 8];
    eight[..3].copy_from_slice(&[-100.0, -50.0, -10.0]);
    let res = historical_decomposition(&["P".into()], &eight, 8, 0.6875)?;
    assert_eq!(res.raw_portfolio_var, -10.0);
    assert!((res.raw_portfolio_es + 62.0).abs() < 1e-12);
    assert_eq!(res.tail_mass, Some(2.5));

    // [-0.03, -0.02] followed by 38 gains of 0.05 at 0.95 -> Factor VaR = -0.02, ES = -0.025.
    let mut forty = vec![0.05; 40];
    forty[0] = -0.03;
    forty[1] = -0.02;
    let res40 = historical_decomposition(&["P".into()], &forty, 40, 0.95)?;
    assert_eq!(res40.raw_portfolio_var, -0.02);
    assert_eq!(res40.portfolio_var, -0.02);
    assert!((res40.portfolio_es + 0.025).abs() < 1e-12);

    // Zero risk portfolio reports None relative shares instead of NaN or 0.0.
    let zero_hist = historical_decomposition(&["A".into(), "B".into()], &[0.0; 40], 20, 0.90)?;
    assert_eq!(zero_hist.var_contributions[0].relative_var, None);
    assert_eq!(zero_hist.es_contributions[0].relative_es, None);
    let zero_param = parametric_var_decomposition(&["A".into()], &[0.0], &[1.0], 0.95, false)?;
    assert_eq!(zero_param.var_contributions[0].relative_var, None);
    assert_eq!(zero_param.es_contributions[0].relative_es, None);
    Ok(())
}

#[test]
fn slice31_position_risk_cancellation_signed_contributions_and_hedged_removal() -> TestResult {
    // 1. All 6 permutations of [1e16, 1, -1e16] with all-ones covariance recover unit risk.
    let all_ones = vec![1.0; 9];
    let base = [1.0e16, 1.0, -1.0e16];
    let perms = [
        [base[0], base[1], base[2]],
        [base[0], base[2], base[1]],
        [base[1], base[0], base[2]],
        [base[1], base[2], base[0]],
        [base[2], base[0], base[1]],
        [base[2], base[1], base[0]],
    ];
    for w in perms {
        let risk = parametric_var_decomposition(
            &["P1".into(), "P2".into(), "P3".into()],
            &w,
            &all_ones,
            0.95,
            true,
        )?;
        assert!((risk.portfolio_var - (-1.6448536269514724)).abs() < 1e-12);
        assert!((risk.portfolio_es - (-2.062712807507425)).abs() < 1e-12);
    }

    // 2. Signed allocations +2.4 and -0.6 sum to 1.8 variance for [2, -1], rho = 0.8.
    let cov_pair = [1.0, 0.8, 0.8, 1.0];
    let pair = parametric_var_decomposition(
        &["LONG".into(), "SHORT".into()],
        &[2.0, -1.0],
        &cov_pair,
        0.95,
        false,
    )?;
    let sigma = 1.8_f64.sqrt();
    let z = standard_normal_inv_cdf(0.95)?;
    assert!((pair.portfolio_var - (-z * sigma)).abs() < 1e-12);
    assert!((pair.var_contributions[0].component_var - (-z * 2.4 / sigma)).abs() < 1e-12);
    assert!((pair.var_contributions[1].component_var - (z * 0.6 / sigma)).abs() < 1e-12);

    // 3. Fully hedged rank-one pair [1, -1]: exact zero risk, None shares/marginals, positive removal benefit.
    let hedged = parametric_var_decomposition(
        &["A".into(), "B".into()],
        &[1.0, -1.0],
        &[1.0, 1.0, 1.0, 1.0],
        0.95,
        true,
    )?;
    assert_eq!(hedged.portfolio_var, 0.0);
    assert_eq!(hedged.portfolio_es, 0.0);
    for c in &hedged.var_contributions {
        assert_eq!(c.component_var, 0.0);
        assert_eq!(c.relative_var, None);
        assert_eq!(c.marginal_var, None);
        assert!((c.incremental_var.unwrap() - z).abs() < 1e-12);
    }
    for c in &hedged.es_contributions {
        assert_eq!(c.component_es, 0.0);
        assert_eq!(c.relative_es, None);
        assert_eq!(c.marginal_es, None);
    }

    // 4. Repeated position IDs must be rejected cleanly.
    assert!(
        parametric_var_decomposition(
            &["DUP".into(), "DUP".into()],
            &[1.0, 1.0],
            &[1.0, 0.0, 0.0, 1.0],
            0.95,
            false,
        )
        .is_err()
    );

    Ok(())
}
