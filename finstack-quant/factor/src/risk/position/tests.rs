use super::engine::*;
use crate::risk::PreparedHistoricalScenarios;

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
    // Original z values 1.6448536269514722 and 2.3263478740408408
    // times -sqrt(0.02252), evaluated offline. Shared 1e-13 roundoff allowance.
    for (confidence, var_ref) in [(0.95, -0.24683767659380665), (0.99, -0.3491072365152915)] {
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
        assert!((base.portfolio_var - var_ref).abs() < 1e-13);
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

    // Both volatility exposures are 0.12. Python NormalDist quantile
    // at 99% times sqrt(.0288) gives the total, split in equal halves.
    result.validate_positions()?;
    assert!((result.portfolio_var + 0.3947943257119649).abs() < 1e-12);
    assert_eq!(result.var_contributions.len(), 2);
    for row in &result.var_contributions {
        assert!((row.component_var + 0.19739716285598244).abs() < 1e-12);
        assert!((row.relative_var.expect("defined share") - 0.5).abs() < 1e-12);
    }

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
    // -sqrt(0.0288) times the 99th normal quantile 2.3263478740408408.
    assert!(
        (result.portfolio_var - (-0.3947943257119649)).abs() < 1e-6,
        "VaR must be negative (losses-negative convention), got {}",
        result.portfolio_var
    );
    assert!(result.portfolio_var < 0.0);
    assert!(result.portfolio_es < result.portfolio_var, "ES beyond VaR");

    // Contributions carry the loss sign; Euler exhaustion on signed totals.
    result.validate_positions()?;
    assert!(result.euler_residual.expect("normal Euler residual").abs() < 1e-10);
    assert!((result.portfolio_var + 0.3947943257119649).abs() < 1e-12);
    assert_eq!(result.var_contributions.len(), 2);
    for c in &result.var_contributions {
        assert!(c.component_var < 0.0, "long risk contributes losses");
        assert!((c.component_var + 0.19739716285598244).abs() < 1e-12);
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
    result.validate_positions()?;
    assert_eq!(result.es_contributions.len(), 1);
    assert!((result.es_contributions[0].component_es + 49.5).abs() < 1e-12);
    assert!((result.es_contributions[0].component_es - result.portfolio_es).abs() < 1e-9);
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
    // One half of the standard 99th normal quantile 2.3263478740408408.
    assert!((result.portfolio_var - (-1.1631739370204204)).abs() < 1e-6);

    // Euler exhaustion still holds on the singular direction.
    result.validate_positions()?;
    assert!(result.euler_residual.expect("normal Euler residual").abs() < 1e-10);
    assert!((result.portfolio_var + 1.1631739370204204).abs() < 1e-12);
    assert_eq!(result.var_contributions.len(), 2);
    // Each equal position carries one quarter of the standard quantile.
    for row in &result.var_contributions {
        assert!((row.component_var + 0.5815869685102102).abs() < 1e-12);
    }

    Ok(())
}

#[test]
fn parametric_risk_accepts_rank_two_negative_equicorrelation() -> TestResult {
    let ids = ["A", "B", "C"].map(String::from);
    let weights = [0.5, 0.5, 0.0];
    let covariance = [1.0, -0.5, -0.5, -0.5, 1.0, -0.5, -0.5, -0.5, 1.0];
    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;
    // Only the first two positions are held. Their portfolio variance is 1/4.
    assert!((result.portfolio_var + 1.1631739370204204).abs() < 1e-6);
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
    let var = 0.0225;
    let n = 3;
    let w = 0.3333333333333333;
    let weights = vec![w; n];
    let mut covariance = vec![0.0; n * n];
    for i in 0..n {
        covariance[i * n + i] = var;
    }
    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;

    let first_cvar = result.var_contributions[0].component_var;
    for c in &result.var_contributions {
        // One third of -sqrt(.0075) times the standard 95th normal quantile.
        assert!((c.component_var + 0.04748283421489822).abs() < 1e-12);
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
    // Two standalone 0.10 sigmas, times -Phi^-1(.95), via Python NormalDist.
    let sum_standalone = -0.3289707253902943;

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
    result.validate_positions()?;
    assert!(result.euler_residual.expect("normal Euler residual").abs() < 1e-10);
    // Equal positions share the volatility sqrt(.004) equally. Multiply
    // by the 95th normal quantile from Python NormalDist.
    assert!((result.portfolio_var + 0.10402967757511143).abs() < 1e-12);
    assert_eq!(result.var_contributions.len(), 2);
    for row in &result.var_contributions {
        assert!((row.component_var + 0.052014838787555716).abs() < 1e-12);
    }

    Ok(())
}

#[test]
fn euler_exhaustion_five_positions() -> TestResult {
    // 5-position portfolio with a realistic covariance structure.
    let weights = [0.15, 0.25, 0.20, 0.25, 0.15];
    let n = 5;
    // Fixed binary64 L L' from the original rows [0.2], [0.05, 0.18],
    // [0.03, 0.04, 0.22], [0.02, 0.06, 0.03, 0.15] and
    // [0.01, 0.02, 0.05, 0.04, 0.19]. Row products evaluated offline in order.
    #[rustfmt::skip]
    let covariance = [
        0.04000000000000001, 0.010000000000000002, 0.006, 0.004, 0.002,
        0.010000000000000002, 0.0349, 0.0087, 0.011799999999999998, 0.0040999999999999995,
        0.006, 0.0087, 0.0509, 0.0096, 0.012100000000000001,
        0.004, 0.011799999999999998, 0.0096, 0.0274, 0.0089,
        0.002, 0.0040999999999999995, 0.012100000000000001, 0.0089, 0.0407,
    ];

    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;

    // Independent controls calculated offline from L in integer
    // hundredths. ||L'w||^2 = 0.0142515. Position i receives the share
    // w_i L_i (L'w) / 0.0142515 of each signed total. Multipliers are
    // Python NormalDist.inv_cdf(.99) and NormalDist.pdf(z)/.01.
    // Each of the five rows and its total is pinned to 1e-12, so even
    // aggregate error is below the original 1e-10 closure threshold.
    result.validate_positions()?;
    assert!(result.euler_residual.expect("normal Euler residual").abs() < 1e-10);
    assert!((result.portfolio_var + 0.2777185868539787).abs() < 1e-12);
    assert!((result.portfolio_es + 0.3181723314887909).abs() < 1e-12);
    assert_eq!(result.var_contributions.len(), 5);
    assert_eq!(result.es_contributions.len(), 5);
    for (i, (var, es)) in [
        (-0.03215350442473178, -0.03683712921141669),
        (-0.0756581702600128, -0.08667888131110627),
        (-0.06808748149091687, -0.07800541179678179),
        (-0.06652365195753218, -0.0762137877851356),
        (-0.035295778720785105, -0.040437121384350606),
    ]
    .into_iter()
    .enumerate()
    {
        assert!((result.var_contributions[i].component_var - var).abs() < 1e-12);
        assert!((result.es_contributions[i].component_es - es).abs() < 1e-12);
    }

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

    // Offline Gaussian removal reference. Evaluate w' Sigma w once for each
    // principal submatrix and the full matrix, keeping the remaining weights
    // unchanged. Python NormalDist 99th quantile, 1e-12 for float roundoff.
    for (entry, expected) in result.var_contributions.iter().zip([
        -0.07780696764016226,
        -0.1462734519125331,
        -0.06279530836226674,
    ]) {
        assert!((entry.incremental_var.expect("incremental VaR") - expected).abs() < 1e-12);
    }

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

/// Every position in the original large scenario panel must match its
/// independent fixed tail mean. Preserve the serial-fold regression bound.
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

    // Independent trigonometric reference evaluated offline (Python math.fsum).
    // Summing the 64 evenly shifted sines gives a positive common factor
    // times sin(0.013s - 31.5 * 0.007). Its 200 smallest phases by sine
    // value end at s=367, with no boundary tie. The sine and cosine means
    // at 0.013s in that set, scaled by 1000, are -971.7245160317534 and
    // 216.7480634074493. Apply the sine difference identity to each column.
    #[rustfmt::skip]
    let serial_ces: [f64; 64] = [
        -971.7245160317534, -973.2179329314416, -974.6636623471405, -976.0616334383982,
        -977.4117777049106, -978.714028989879, -979.9683234832509, -981.1745997248472,
        -982.3327986073733, -983.4428633793157, -984.5047396477228, -985.5183753808697,
        -986.4837209108084, -987.4007289358012, -988.2693545226383, -989.0895551088397,
        -989.8612905047407, -990.5845228954614, -991.2592168427594, -991.8853392867662,
        -992.4628595476073, -992.9917493269056, -993.4719827091676, -993.9035361630537,
        -994.2863885425312, -994.6205210879097, -994.9059174267616, -995.1425635747235,
        -995.3304479361811, -995.4695613048387, -995.559896864169, -995.6014501877476,
        -995.5942192394696, -995.5382043736506, -995.4334083350075, -995.2798362585253,
        -995.077495669205, -994.8263964816949, -994.5265509998053, -994.1779739159044,
        -993.7806823101998, -993.3346956499006, -992.840035788264, -992.2967269635242,
        -991.7047957977048, -991.0642712953146, -990.3751848419262, -989.6375702026377,
        -988.8514635204189, -988.01690331434, -987.133930477684, -986.2025882759435,
        -985.2229223446997, -984.1949806873876, -983.1188136729422, -981.9944740333324,
        -980.8220168609753, -979.6014996060377, -978.3329820736212, -977.0165264208308,
        -975.6521971537303, -974.2400611241807, -972.7801875265648, -971.2726478943969,
    ];
    assert_eq!(result.es_contributions.len(), 64);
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
    // A 3-4-5 right triangle gives sigma=5s, without A=4s and
    // d sigma / d A=0.6. Compute normal references outside the test
    // with Python NormalDist (z=.95 quantile). Original 1e-12 in units
    // of s is expressed below in the returned monetary units.
    for (weights, var, incremental, tolerance) in [
        (
            [3e-160, -4e-160],
            -8.224268134757358e-160,
            -1.6448536269514715e-160,
            9.999999999999999e-173,
        ),
        (
            [3e-200, -4e-200],
            -8.224268134757358e-200,
            -1.6448536269514715e-200,
            1e-212,
        ),
    ] {
        let risk = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, true)?;
        let a = &risk.var_contributions[0];
        assert!((risk.portfolio_var - var).abs() < tolerance);
        assert!((a.incremental_var.unwrap() - incremental).abs() < tolerance);
        assert!((a.marginal_var.unwrap() + 0.9869121761708829).abs() < 1e-12);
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
    // Two full losses (-10 and -8) plus half of -2 yield -7.6.
    // A contributes -5.8 of that, or 29/38. Keep the original values and
    // the 1e-12 bound in units of each scale, expressed in P&L units.
    for (scale, tail, es, tolerance) in [
        (
            1e-18,
            [
                -6.0000000000000004e-18,
                -4e-18,
                -8e-18,
                0.,
                0.,
                -2e-18,
                -2e-18,
                0.,
            ],
            -7.6e-18,
            1e-30,
        ),
        (
            1e307,
            [-6e307, -4e307, -8e307, 0., 0., -2e307, -2e307, 0.],
            -7.6e307,
            1e295,
        ),
    ] {
        let mut pnl = vec![scale; 500];
        pnl[..8].copy_from_slice(&tail);
        let result = historical_decomposition(&ids, &pnl, 250, 0.99)?;
        assert!((result.portfolio_es - es).abs() < tolerance);
        assert!(
            (result.var_contributions[0]
                .relative_var
                .expect("defined share")
                - 0.7631578947368421)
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
    // The preceding variance components times -Phi^-1(.95)/sqrt(1.8),
    // evaluated offline using Python NormalDist. Keep 1e-12 for roundoff.
    assert!((pair.portfolio_var - (-2.2068027137403425)).abs() < 1e-12);
    assert!((pair.var_contributions[0].component_var - (-2.9424036183204563)).abs() < 1e-12);
    assert!((pair.var_contributions[1].component_var - 0.7356009045801141).abs() < 1e-12);

    // The signed short component is positive while its derivative is
    // negative. Use -phi(z)/.05 for the ES multiplier in the same formula.
    assert!((pair.portfolio_es + 2.7674196333876298).abs() < 1e-12);
    assert!((pair.es_contributions[0].component_es + 3.689892844516839).abs() < 1e-12);
    assert!((pair.es_contributions[1].component_es - 0.9224732111292098).abs() < 1e-12);
    assert!(
        (pair.var_contributions[0]
            .marginal_var
            .expect("long marginal")
            + 1.4712018091602281)
            .abs()
            < 1e-12
    );
    assert!(
        (pair.var_contributions[1]
            .marginal_var
            .expect("short marginal")
            + 0.7356009045801141)
            .abs()
            < 1e-12
    );
    assert!(
        (pair.es_contributions[0].marginal_es.expect("long marginal") + 1.8449464222584195).abs()
            < 1e-12
    );
    assert!(
        (pair.es_contributions[1]
            .marginal_es
            .expect("short marginal")
            + 0.9224732111292098)
            .abs()
            < 1e-12
    );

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
        assert!((c.incremental_var.unwrap() - 1.6448536269514715).abs() < 1e-12);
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

#[test]
fn removal_preserves_the_risk_of_a_small_uncorrelated_position() -> TestResult {
    // For independent unit risks weighted (1, 1e-10), removal of the
    // second changes sigma by sqrt(1 + 1e-20) - 1 = 5e-21 to binary64
    // precision. The 95th Gaussian quantile (Python NormalDist) multiplies
    // that difference on the negative P&L axis. Allow 1e-33 for rounding.
    let result = parametric_var_decomposition(
        &["base".into(), "small".into()],
        &[1.0, 1e-10],
        &[1.0, 0.0, 0.0, 1.0],
        0.95,
        true,
    )?;
    assert_eq!(result.var_allocation, VarAllocation::Euler);
    let second = &result.var_contributions[1];
    assert!((second.incremental_var.expect("removal") + 8.224268134757358e-21).abs() < 1e-33);
    assert!((second.component_var + 1.6448536269514715e-20).abs() < 1e-33);
    assert!((second.marginal_var.expect("marginal") + 1.6448536269514715e-10).abs() < 1e-23);
    Ok(())
}

#[test]
fn historical_component_survives_a_ratio_outside_binary64() -> TestResult {
    // At mass two the sole position has VaR -1e-200 and ES -5e199.
    // The ratio 2e-400 cannot be represented on its own. Allow 1e-13
    // of the boundary P&L for the divided and recombined significands.
    let result = historical_decomposition(
        &["sole".into()],
        &[-1e200, -1e-200, 0., 1., 2., 3., 4., 5.],
        8,
        0.75,
    )?;
    assert_eq!(result.var_allocation, VarAllocation::EsProportional);
    assert_eq!(result.portfolio_es, -5e199);
    assert_eq!(result.portfolio_var, -1e-200);
    assert!((result.var_contributions[0].component_var + 1e-200).abs() < 1e-213);
    assert!((result.var_contributions[0].relative_var.expect("share") - 1.0).abs() < 1e-13);
    let mut invalid = serde_json::to_value(&result).expect("serialize decomposition");
    invalid["var_allocation"] = serde_json::json!("euler");
    assert!(serde_json::from_value::<PositionRiskDecomposition>(invalid).is_err());
    Ok(())
}

#[test]
fn historical_mass_on_each_side_of_two_observations() -> TestResult {
    // Decimal confidence 0.7499999999999999 gives 2 plus 8e-16
    // observations. Even this small remainder selects the third loss.
    let ids = ["sole".into()];
    let rows = [-40., -30., -10., 0., 1., 2., 3., 4.];
    let result = historical_decomposition(&ids, &rows, 8, 0.7499999999999999)?;
    assert_eq!(result.raw_portfolio_var, -10.0);
    assert_eq!(result.tail_mass, Some(2.000000000000001));
    assert!(historical_decomposition(&ids, &rows, 8, 0.7500000000000001).is_err());
    Ok(())
}

#[test]
fn historical_rejects_unrepresentable_scenario_sum() {
    let ids = ["A".into(), "B".into()];
    let rows = [-f64::MAX, -f64::MAX].repeat(8);
    assert!(historical_decomposition(&ids, &rows, 8, 0.75).is_err());
}

#[test]
fn historical_mixed_tail_resolves_exact_decimal_cancellation() -> TestResult {
    // 70% of seven leaves 2.1 observations. The worst loss of 1e15
    // cancels one tenth of the boundary gain exactly. Rounding 0.1
    // to binary64 before weighting produces a spurious nonzero mean.
    let risk = historical_decomposition(
        &["A".into()],
        &[-1e15, 0., 1e16, 2e16, 3e16, 4e16, 5e16],
        7,
        0.70,
    )?;
    assert_eq!(risk.raw_portfolio_es, 0.);
    assert_eq!(risk.raw_portfolio_var, 1e16);
    assert_eq!(risk.tail_mass, Some(2.1));
    Ok(())
}

#[test]
fn historical_tied_fraction_below_one_ulp_of_two_observations() -> TestResult {
    // Mass 3 + 2e-16. The three equal gains share 2 + 2e-16 after
    // the loss, leaving a net gain of 2 over the tail. The bound
    // allows one binary64 rounding of the mean around two thirds.
    let risk = historical_decomposition(
        &["A".into()],
        &[-2e16, 1e16, 1e16, 1e16, 2e16, 3e16, 4e16],
        7,
        0.5714285714285714,
    )?;
    assert!((risk.raw_portfolio_es - 0.6666666666666666).abs() < f64::EPSILON);
    assert_eq!(risk.portfolio_es, 0.);
    Ok(())
}

#[test]
fn position_restoration_checks_both_signed_allocations_and_tail_basis() -> TestResult {
    // A one-position constant loss must allocate the entire loss to that
    // position. Historical method has neither a derivative nor removal VaR.
    let risk = historical_decomposition(&["A".into()], &[-4.; 8], 8, 0.75)?;
    assert_eq!(risk.var_contributions[0].component_var, -4.);
    assert_eq!(risk.es_contributions[0].component_es, -4.);
    let wire = serde_json::to_value(&risk).expect("historical wire");
    for (path, invalid) in [
        ("/var_contributions/0/component_var", -2.),
        ("/es_contributions/0/component_es", -1.),
        ("/var_contributions/0/marginal_var", -4.),
        ("/var_contributions/0/incremental_var", -4.),
        ("/es_contributions/0/marginal_es", -4.),
        ("/raw_portfolio_var", 1.),
        ("/portfolio_es", 1.),
        ("/tail_mass", 1.5),
        ("/confidence", 0.5),
    ] {
        let mut edited = wire.clone();
        *edited.pointer_mut(path).expect("risk field") = invalid.into();
        assert!(
            serde_json::from_value::<PositionRiskDecomposition>(edited).is_err(),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn report_rejects_swapped_historical_allocations_without_a_budget() -> TestResult {
    use crate::risk::{
        PositionRiskReport, PositionRiskRequest, PositionRiskSource, position_risk_report,
    };
    use serde_json::{from_value, json, to_value};

    // Tail losses of 16 and 8 give signed ES -12. A and B carry
    // respectively three quarters and one quarter of that loss.
    let report = position_risk_report(&PositionRiskRequest {
        position_ids: vec!["A".into(), "B".into()],
        horizon_years: 0.25,
        units: "USD".into(),
        confidence: 0.75,
        source: PositionRiskSource::Historical {
            pnls: vec![
                vec![-14., -4., 1., 2., 3., 4., 5., 6.],
                vec![-2., -4., 0., 0., 0., 0., 0., 0.],
            ],
            scenario_ids: None,
        },
        budget: None,
    })?;
    let wire = to_value(&report).expect("report wire");
    let risk = &report.decomposition;
    assert_eq!(risk.portfolio_var, -8.);
    assert_eq!(risk.portfolio_es, -12.);
    assert_eq!(risk.var_contributions[0].component_var, -6.);
    assert_eq!(risk.var_contributions[1].component_var, -2.);
    assert_eq!(risk.es_contributions[0].component_es, -9.);
    assert_eq!(risk.es_contributions[1].component_es, -3.);
    let mut standalone = wire["decomposition"].clone();
    standalone["es_contributions"]
        .as_array_mut()
        .expect("ES rows")
        .reverse();
    let reordered = from_value::<PositionRiskDecomposition>(standalone).expect("ES keyed by ID");
    assert_eq!(reordered.component_var("A")?, -6.);
    let mut edited = wire.clone();
    // Swap both shares and components so *all* VaR-only checks still pass.
    let rows = &mut edited["decomposition"]["var_contributions"];
    rows[0]["component_var"] = json!(-2.);
    rows[1]["component_var"] = json!(-6.);
    rows[0]["relative_var"] = json!(0.25);
    rows[1]["relative_var"] = json!(0.75);
    assert!(from_value::<PositionRiskReport>(edited).is_err());
    for (field, forged) in [
        ("/var_contributions/0/relative_var", json!(0.25)),
        ("/var_contributions/1/relative_var", json!(null)),
        ("/es_contributions/1/relative_es", json!(-0.25)),
        ("/es_contributions/0/relative_es", json!(null)),
    ] {
        let mut altered = wire.clone();
        *altered["decomposition"]
            .pointer_mut(field)
            .expect("signed share") = forged;
        assert!(
            from_value::<PositionRiskReport>(altered).is_err(),
            "{field}"
        );
    }
    Ok(())
}

#[test]
fn normal_restore_requires_consistent_loss_shares_and_marginals() -> TestResult {
    use serde_json::{from_value, json, to_value};
    // One unit of exposure, one unit of volatility. The 95% lower
    // quantile is -1.64485... and conditional mean is -2.06271...
    let result = parametric_var_decomposition(&["A".into()], &[1.], &[1.], 0.95, false)?;
    assert!((result.portfolio_var + 1.6448536269514722).abs() < 1e-12);
    assert!((result.portfolio_es + 2.0627128075074257).abs() < 1e-12);
    let wire = to_value(&result).expect("normal allocation");
    for (field, forged) in [
        ("/var_contributions/0/relative_var", json!(0.75)),
        ("/var_contributions/0/marginal_var", json!(null)),
        ("/es_contributions/0/relative_es", json!(null)),
        ("/es_contributions/0/marginal_es", json!(null)),
        ("/es_contributions/0/marginal_es", json!(-1.0)),
        ("/confidence", json!(0.99)),
        ("/euler_residual", json!(1.0)),
    ] {
        let mut altered = wire.clone();
        *altered.pointer_mut(field).expect("normal allocation field") = forged;
        assert!(
            from_value::<PositionRiskDecomposition>(altered).is_err(),
            "{field}"
        );
    }
    Ok(())
}

#[test]
fn subnormal_portfolio_cannot_restore_a_mismatched_normal_tail() -> TestResult {
    // One independent quantum of exposure and unit return volatility.
    // At 95% both 1.64485 and 2.06271 round to two quanta.
    let result = parametric_var_decomposition(&["A".into()], &[5e-324], &[1.], 0.95, false)?;
    assert_eq!(result.portfolio_var, -1e-323);
    assert_eq!(result.portfolio_es, -1e-323);
    let mut wire = serde_json::to_value(&result).expect("subnormal risk wire");
    for key in ["raw_portfolio_es", "portfolio_es"] {
        wire[key] = serde_json::json!(-1e-200);
    }
    wire["es_contributions"][0]["component_es"] = serde_json::json!(-1e-200);
    assert!(serde_json::from_value::<PositionRiskDecomposition>(wire).is_err());
    Ok(())
}

#[test]
fn historical_mean_cannot_round_above_the_var_boundary() -> TestResult {
    // One full loss lies one ULP below -1.5. The two tied boundary
    // rows share 1.2 observations. The exact mean is -1.5 minus 5/11
    // of one ULP, which rounds to the boundary.
    let pnl = [-1.5000000000000002, -1.5, -1.5, 0., 1., 2., 3., 4., 5., 6.];
    let result = historical_decomposition(&["A".into()], &pnl, 10, 0.78)?;
    assert_eq!(result.raw_portfolio_es, -1.5);
    assert_eq!(result.raw_portfolio_var, -1.5);
    assert_eq!(result.es_contributions[0].component_es, -1.5);
    result.validate_positions()?;
    let stress = crate::risk::build_stress_attribution(&["A".into()], &pnl, 10, 0.78)?;
    assert_eq!(stress.portfolio_tail_mean, -1.5);
    stress.validate()?;
    Ok(())
}

#[test]
fn normal_position_rejects_a_subnormal_share_on_a_whole_loss() -> TestResult {
    let result = parametric_var_decomposition(&["A".into()], &[1.], &[1.], 0.95, false)?;
    assert_eq!(result.var_contributions[0].relative_var, Some(1.));
    assert_eq!(result.es_contributions[0].relative_es, Some(1.));
    let mut wire = serde_json::to_value(&result).expect("normal risk wire");
    wire["es_contributions"][0]["relative_es"] = serde_json::json!(5e-324);
    wire["var_contributions"][0]["relative_var"] = serde_json::json!(5e-324);
    assert!(serde_json::from_value::<PositionRiskDecomposition>(wire).is_err());
    Ok(())
}

#[test]
fn normal_position_rejects_rounded_allocations_that_lose_the_net() {
    // Exact rank-one volatility is one. Each rounded leg of the 95%
    // VaR is on an integer grid at this scale. Their sum is -2, far
    // from the signed Gaussian quantile -1.64485362695147.
    let result = parametric_var_decomposition(
        &["Long".into(), "Short".into()],
        &[4_503_599_627_370_497., -4_503_599_627_370_496.],
        &[1.; 4],
        0.95,
        false,
    );
    assert!(
        matches!(result, Err(finstack_quant_core::Error::Internal(reason))
        if reason.contains("parametric position VaR") && reason.contains("failed conservation"))
    );
}

#[test]
fn historical_position_and_stress_reject_nonclosing_rounded_tail_means() {
    // The two worst portfolio losses are 2 and 4. The short position's
    // mean 9,999,999,999,999,997 is midway between adjacent binary64
    // numbers. Its even rounding gives a net loss of 4 rather than 3.
    let ids = ["Long".into(), "Short".into()];
    let mut pnl = [0.; 16];
    pnl[..4].copy_from_slice(&[-1e16, 9_999_999_999_999_998., -1e16, 9_999_999_999_999_996.]);
    let historical = historical_decomposition(&ids, &pnl, 8, 0.75);
    let stress = crate::risk::build_stress_attribution(&ids, &pnl, 8, 0.75);
    for error in [
        historical.expect_err("ES closure"),
        stress.expect_err("stress closure"),
    ] {
        assert!(matches!(error, finstack_quant_core::Error::Internal(reason)
            if reason.contains("stress tail P&L") && reason.contains("failed conservation")));
    }
}

#[test]
fn removal_recovers_residual_below_two_cancelling_scales() -> TestResult {
    // Rank one, sigma(full) = 2^60 - 2^-60 and
    // sigma(without E) = 2^60 + 2^-60. The last increment is
    // +2^-59 * Phi^-1(.95) via Python NormalDist. Allow 10 ULP.
    let risk = parametric_var_decomposition(
        &["A", "B", "C", "D", "E"].map(String::from),
        &[
            1.152921504606847e18,
            1.,
            8.673617379884035e-19,
            -1.,
            -2.305843009213694e18,
        ],
        &[1.; 25],
        0.95,
        true,
    )?;
    let increment = risk.var_contributions[4]
        .incremental_var
        .expect("requested removal");
    assert!((increment - 2.853366201218315e-18).abs() < 3.851859888774472e-33);
    Ok(())
}

#[test]
fn normal_restore_rejects_zero_derivatives_and_impossible_removal() -> TestResult {
    use serde_json::{from_value, json, to_value};
    let risk = parametric_var_decomposition(&["A".into()], &[1.], &[1.], 0.95, true)?;
    let wire = to_value(&risk).expect("one position");
    let mut zeroed = wire.clone();
    zeroed["var_contributions"][0]["marginal_var"] = json!(0.);
    zeroed["es_contributions"][0]["marginal_es"] = json!(0.);
    assert!(from_value::<PositionRiskDecomposition>(zeroed).is_err());
    let mut tampered = wire;
    tampered["var_contributions"][0]["incremental_var"] = json!(100.);
    assert!(from_value::<PositionRiskDecomposition>(tampered).is_err());

    // Removing A leaves exactly zero or a volatility 1e-30. The
    // difference in either case rounds to the same signed full VaR.
    for tiny in [0., 1e-30] {
        let paired = parametric_var_decomposition(
            &["A".into(), "B".into()],
            &[1., tiny],
            &[1., 0., 0., 1.],
            0.95,
            true,
        )?;
        let removal = paired.var_contributions[0]
            .incremental_var
            .expect("removal");
        assert!((removal + 1.6448536269514722).abs() < 1e-12);
        assert_eq!(removal, paired.portfolio_var);
        let mut tampered = to_value(&paired).expect("paired risk");
        tampered["var_contributions"][0]["incremental_var"] = json!(-2.);
        assert!(from_value::<PositionRiskDecomposition>(tampered).is_err());
    }
    Ok(())
}
