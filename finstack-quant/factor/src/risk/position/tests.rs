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
    Ok(historical_var_decomposition_prepared(&prepared))
}

fn entry_point_inputs() -> (Vec<String>, Vec<f64>, Vec<f64>, Vec<f64>, usize) {
    let weights = vec![0.5, 0.3, 0.2];
    let covariance = vec![
        0.04, 0.012, -0.004, 0.012, 0.09, 0.006, -0.004, 0.006, 0.0225,
    ];
    let (ids, pnls, n_scenarios) = crate::risk::historical_sample_pnls();
    (ids, weights, covariance, pnls, n_scenarios)
}

// Independent Gaussian references computed offline using SciPy normal quantiles,
// the standard normal tail integral and the derivatives of sqrt(w' covariance w).
// Each row contains signed VaR, ES, share, both weight derivatives and optionally
// leave-one-out VaR without renormalization. Allow 1e-12 absolute roundoff.
fn check_gaussian(
    result: &PositionRiskDecomposition,
    totals: [f64; 2],
    rows: &[(&str, [f64; 5], Option<f64>)],
) {
    assert!((result.portfolio_var - totals[0]).abs() < 1e-12);
    assert!((result.portfolio_es - totals[1]).abs() < 1e-12);
    assert_eq!(result.n_positions, rows.len());
    assert_eq!(result.var_contributions.len(), rows.len());
    assert_eq!(result.es_contributions.len(), rows.len());
    assert!(result.euler_residual.expect("Euler residual").abs() < 1e-12);
    for ((v, e), (id, expected, increment)) in result
        .var_contributions
        .iter()
        .zip(&result.es_contributions)
        .zip(rows)
    {
        assert_eq!(v.position_id, *id);
        assert_eq!(e.position_id, *id);
        for (actual, reference) in [
            v.component_var,
            e.component_es,
            v.relative_var,
            v.marginal_var.expect("marginal VaR"),
            e.marginal_es.expect("marginal ES"),
        ]
        .iter()
        .zip(expected)
        {
            assert!(
                (actual - reference).abs() < 1e-12,
                "{id}: {actual} vs {reference}"
            );
        }
        assert!((e.relative_es - expected[2]).abs() < 1e-12);
        match increment {
            Some(value) => assert!(
                (v.incremental_var.expect("requested incremental VaR") - value).abs() < 1e-12
            ),
            None => assert_eq!(v.incremental_var, None),
        }
    }
}

// Offline NumPy order statistics and empirical conditional means, equal
// probability for every tail row. The 1e-9 amount tolerance covers rounding
// across thousands of signed P&Ls. Shares have unit scale.
fn check_empirical(result: &PositionRiskDecomposition, totals: [f64; 2], rows: &[[f64; 3]]) {
    assert_eq!(result.euler_residual, None);
    assert_eq!(result.var_contributions.len(), rows.len());
    assert_eq!(result.es_contributions.len(), rows.len());
    assert!((result.portfolio_var - totals[0]).abs() < 1e-9);
    assert!((result.portfolio_es - totals[1]).abs() < 1e-9);
    for ((v, e), [var, es, share]) in result
        .var_contributions
        .iter()
        .zip(&result.es_contributions)
        .zip(rows)
    {
        assert_eq!(v.marginal_var, None);
        assert_eq!(v.incremental_var, None);
        assert_eq!(e.marginal_es, None);
        assert!((v.component_var - var).abs() < 1e-9);
        assert!((e.component_es - es).abs() < 1e-9);
        assert!((v.relative_var - share).abs() < 1e-12);
        assert!((e.relative_es - share).abs() < 1e-12);
    }
}

/// Historical bit references encode absence as zero. The independent
/// checks above require the option discriminants separately.
fn decomposition_bits(d: &PositionRiskDecomposition) -> Vec<u64> {
    let mut bits = vec![
        d.portfolio_var.to_bits(),
        d.portfolio_es.to_bits(),
        d.confidence.to_bits(),
    ];
    for c in &d.var_contributions {
        bits.extend([
            c.component_var.to_bits(),
            c.relative_var.to_bits(),
            c.marginal_var.map_or(0, f64::to_bits),
            c.incremental_var.map_or(0, f64::to_bits),
        ]);
    }
    for c in &d.es_contributions {
        bits.extend([
            c.component_es.to_bits(),
            c.relative_es.to_bits(),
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
    let var_cases: [(f64, bool, &[u64]); 4] = [
        (
            0.95,
            false,
            &[
                0xbfcf986082320d16,
                0xbfd3cf9355c8e4ff,
                0x3fee666666666666,
                0xbfbffcf1655952d4,
                0x3fe032ed5b656650,
                0xbfcffcf1655952d4,
                0x0000000000000000,
                0xbfbcca0c74d06424,
                0x3fdd28780ae9b829,
                0xbfd7fdb50c02fe1f,
                0x0000000000000000,
                0xbf834e1951d319bd,
                0x3fa38d69f25bd9d0,
                0xbfa8219fa647e02b,
                0x0000000000000000,
                0xbfc40ea1e6158273,
                0x3fe032ed5b656650,
                0xbfd40ea1e6158273,
                0xbfc20d2b4f135bcd,
                0x3fdd28780ae9b829,
                0xbfde15f2d92043ac,
                0xbf883597668ebbff,
                0x3fa38d69f25bd9d0,
                0xbfae42fd40326afd,
            ],
        ),
        (
            0.95,
            true,
            &[
                0xbfcf986082320d16,
                0xbfd3cf9355c8e4ff,
                0x3fee666666666666,
                0xbfbffcf1655952d4,
                0x3fe032ed5b656650,
                0xbfcffcf1655952d4,
                0xbfb5ad07581043ba,
                0xbfbcca0c74d06424,
                0x3fdd28780ae9b829,
                0xbfd7fdb50c02fe1f,
                0xbfb4df46d989d786,
                0xbf834e1951d319bd,
                0x3fa38d69f25bd9d0,
                0xbfa8219fa647e02b,
                0xbf7293edb8418bc0,
                0xbfc40ea1e6158273,
                0x3fe032ed5b656650,
                0xbfd40ea1e6158273,
                0xbfc20d2b4f135bcd,
                0x3fdd28780ae9b829,
                0xbfde15f2d92043ac,
                0xbf883597668ebbff,
                0x3fa38d69f25bd9d0,
                0xbfae42fd40326afd,
            ],
        ),
        (
            0.99,
            false,
            &[
                0xbfd657c5e0e853ca,
                0xbfd998f0e1d55d36,
                0x3fefae147ae147ae,
                0xbfc69ee39f0b0ba1,
                0x3fe032ed5b656650,
                0xbfd69ee39f0b0ba1,
                0x0000000000000000,
                0xbfc45bccdbf05743,
                0x3fdd28780ae9b828,
                0xbfe0f72ab74848b9,
                0x0000000000000000,
                0xbf8b4db46d544b1f,
                0x3fa38d69f25bd9d0,
                0xbfb11090c454aef2,
                0x0000000000000000,
                0xbfc9ea6a8e3f3c46,
                0x3fe032ed5b656650,
                0xbfd9ea6a8e3f3c46,
                0xbfc752f98005b63e,
                0x3fdd28780ae9b829,
                0xbfe36fcfeaaf6d34,
                0xbf8f47db565c7ea6,
                0x3fa38d69f25bd9d0,
                0xbfb38ce915f9cf27,
            ],
        ),
        (
            0.99,
            true,
            &[
                0xbfd657c5e0e853ca,
                0xbfd998f0e1d55d36,
                0x3fefae147ae147ae,
                0xbfc69ee39f0b0ba1,
                0x3fe032ed5b656650,
                0xbfd69ee39f0b0ba1,
                0xbfbea818dff32538,
                0xbfc45bccdbf05743,
                0x3fdd28780ae9b828,
                0xbfe0f72ab74848b9,
                0xbfbd851929394b4c,
                0xbf8b4db46d544b1f,
                0x3fa38d69f25bd9d0,
                0xbfb11090c454aef2,
                0xbf7a46668ba2c880,
                0xbfc9ea6a8e3f3c46,
                0x3fe032ed5b656650,
                0xbfd9ea6a8e3f3c46,
                0xbfc752f98005b63e,
                0x3fdd28780ae9b829,
                0xbfe36fcfeaaf6d34,
                0xbf8f47db565c7ea6,
                0x3fa38d69f25bd9d0,
                0xbfb38ce915f9cf27,
            ],
        ),
    ];
    for (confidence, incremental, expected) in var_cases {
        let result =
            parametric_var_decomposition(&ids, &weights, &covariance, confidence, incremental)?;
        assert_eq!(
            decomposition_bits(&result),
            expected,
            "{confidence:?} {incremental}"
        );
        assert_eq!(result.method, DecompositionMethod::Parametric);
        match (confidence, incremental) {
            (0.95, true) => {
                check_gaussian(
                    &result,
                    [-0.24683767659380662, -0.3095444047681471],
                    &[
                        (
                            "A",
                            [
                                -0.12495335316027514,
                                -0.1566965459305896,
                                0.5062166962699823,
                                -0.2499067063205503,
                                -0.3133930918611792,
                            ],
                            Some(-0.08467145824421506),
                        ),
                        (
                            "B",
                            [
                                -0.11245801784424761,
                                -0.14102689133753063,
                                0.45559502664298407,
                                -0.3748600594808254,
                                -0.47008963779176877,
                            ],
                            Some(-0.08153193293568788),
                        ),
                        (
                            "C",
                            [
                                -0.009426305589283914,
                                -0.011820967500026935,
                                0.03818827708703376,
                                -0.047131527946419574,
                                -0.05910483750013468,
                            ],
                            Some(-0.004535606949590728),
                        ),
                    ],
                );
            }
            (0.95, false) => {
                check_gaussian(
                    &result,
                    [-0.24683767659380662, -0.3095444047681471],
                    &[
                        (
                            "A",
                            [
                                -0.12495335316027514,
                                -0.1566965459305896,
                                0.5062166962699823,
                                -0.2499067063205503,
                                -0.3133930918611792,
                            ],
                            None,
                        ),
                        (
                            "B",
                            [
                                -0.11245801784424761,
                                -0.14102689133753063,
                                0.45559502664298407,
                                -0.3748600594808254,
                                -0.47008963779176877,
                            ],
                            None,
                        ),
                        (
                            "C",
                            [
                                -0.009426305589283914,
                                -0.011820967500026935,
                                0.03818827708703376,
                                -0.047131527946419574,
                                -0.05910483750013468,
                            ],
                            None,
                        ),
                    ],
                );
            }
            (0.99, true) => {
                check_gaussian(
                    &result,
                    [-0.3491072365152915, -0.39995977453277776],
                    &[
                        (
                            "A",
                            [
                                -0.17672391191271422,
                                -0.20246631570486978,
                                0.5062166962699823,
                                -0.35344782382542844,
                                -0.40493263140973956,
                            ],
                            Some(-0.11975245921634756),
                        ),
                        (
                            "B",
                            [
                                -0.15905152072144277,
                                -0.1822196841343828,
                                0.45559502664298407,
                                -0.5301717357381427,
                                -0.6073989471146093,
                            ],
                            Some(-0.11531216865959695),
                        ),
                        (
                            "C",
                            [
                                -0.013331803881134583,
                                -0.015273774693525264,
                                0.03818827708703376,
                                -0.06665901940567291,
                                -0.07636887346762633,
                            ],
                            Some(-0.006414795463728245),
                        ),
                    ],
                );
            }
            (0.99, false) => {
                check_gaussian(
                    &result,
                    [-0.3491072365152915, -0.39995977453277776],
                    &[
                        (
                            "A",
                            [
                                -0.17672391191271422,
                                -0.20246631570486978,
                                0.5062166962699823,
                                -0.35344782382542844,
                                -0.40493263140973956,
                            ],
                            None,
                        ),
                        (
                            "B",
                            [
                                -0.15905152072144277,
                                -0.1822196841343828,
                                0.45559502664298407,
                                -0.5301717357381427,
                                -0.6073989471146093,
                            ],
                            None,
                        ),
                        (
                            "C",
                            [
                                -0.013331803881134583,
                                -0.015273774693525264,
                                0.03818827708703376,
                                -0.06665901940567291,
                                -0.07636887346762633,
                            ],
                            None,
                        ),
                    ],
                );
            }
            _ => unreachable!("declared inputs"),
        }
    }
    let es_cases: [(f64, u64, [u64; 3]); 2] = [
        (
            0.95,
            0xbfd3cf9355c8e4ff,
            [0xbfc40ea1e6158273, 0xbfc20d2b4f135bcd, 0xbf883597668ebbff],
        ),
        (
            0.99,
            0xbfd998f0e1d55d36,
            [0xbfc9ea6a8e3f3c46, 0xbfc752f98005b63e, 0xbf8f47db565c7ea6],
        ),
    ];
    for (confidence, portfolio_es, components) in es_cases {
        let view = parametric_var_decomposition(&ids, &weights, &covariance, confidence, false)?;
        assert_eq!(view.portfolio_es.to_bits(), portfolio_es);
        let bits: Vec<u64> = view
            .es_contributions
            .iter()
            .map(|c| c.component_es.to_bits())
            .collect();
        assert_eq!(bits, components);
        assert_eq!(view.confidence, confidence);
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
                0xc054e8f45158c1e3,
                0x3fd3ab29ac73cd26,
                0x0000000000000000,
                0x0000000000000000,
                0xc05507d4489405d6,
                0x3fd2ba94e9a53f0a,
                0x0000000000000000,
                0xc05cbfc3bb37cf30,
                0x3fd99a4169e6f3d1,
                0x0000000000000000,
                0xc05615fa38165474,
                0x3fd3ab29ac73cd27,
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
        match confidence {
            0.95 => {
                check_empirical(
                    &result,
                    [-272.1573016701481, -287.46205041013843],
                    &[
                        [-79.64358004318764, -84.12233175711967, 0.29263804261152926],
                        [-108.87380965426885, -114.99632149171953, 0.4000400098992119],
                        [-83.63991197269166, -88.34339716129927, 0.30732194748925895],
                    ],
                );
            }
            0.99 => {
                check_empirical(
                    &result,
                    [-301.22438880746046, -301.2436785626463],
                    &[
                        [-88.54338643681557, -88.54905656284507, 0.2939449451200036],
                        [-117.42910019347433, -117.43662009783333, 0.389839284456259],
                        [-95.25190217717058, -95.25800190196796, 0.31621577042373755],
                    ],
                );
            }
            _ => unreachable!("declared inputs"),
        }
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
    check_gaussian(
        &result,
        [-0.3947943257119649, -0.4523018516451208],
        &[
            (
                "A",
                [
                    -0.19739716285598238,
                    -0.22615092582256038,
                    0.49999999999999994,
                    -0.32899527142663737,
                    -0.3769182097042673,
                ],
                None,
            ),
            (
                "B",
                [
                    -0.19739716285598238,
                    -0.22615092582256036,
                    0.49999999999999994,
                    -0.49349290713995597,
                    -0.5653773145564008,
                ],
                None,
            ),
        ],
    );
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
    check_gaussian(
        &result,
        [-0.3947943257119649, -0.4523018516451208],
        &[
            (
                "A",
                [
                    -0.19739716285598238,
                    -0.22615092582256038,
                    0.49999999999999994,
                    -0.32899527142663737,
                    -0.3769182097042673,
                ],
                None,
            ),
            (
                "B",
                [
                    -0.19739716285598238,
                    -0.22615092582256036,
                    0.49999999999999994,
                    -0.49349290713995597,
                    -0.5653773145564008,
                ],
                None,
            ),
        ],
    );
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
    check_empirical(&result, [-49., -49.5], &[[-49., -49.5, 1.]]);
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
    check_gaussian(
        &result,
        [-1.1631739370204204, -1.332607110172903],
        &[
            (
                "A",
                [
                    -0.5815869685102102,
                    -0.6663035550864514,
                    0.5,
                    -1.1631739370204204,
                    -1.332607110172903,
                ],
                None,
            ),
            (
                "A2",
                [
                    -0.5815869685102102,
                    -0.6663035550864514,
                    0.5,
                    -1.1631739370204204,
                    -1.332607110172903,
                ],
                None,
            ),
        ],
    );
    Ok(())
}

#[test]
fn parametric_risk_accepts_rank_two_negative_equicorrelation() -> TestResult {
    let ids = ["A", "B", "C"].map(String::from);
    let weights = [0.5, 0.5, 0.0];
    let covariance = [1.0, -0.5, -0.5, -0.5, 1.0, -0.5, -0.5, -0.5, 1.0];
    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;
    check_gaussian(
        &result,
        [-1.1631739370204204, -1.332607110172903],
        &[
            (
                "A",
                [
                    -0.5815869685102102,
                    -0.6663035550864514,
                    0.5,
                    -1.1631739370204204,
                    -1.332607110172903,
                ],
                None,
            ),
            (
                "B",
                [
                    -0.5815869685102102,
                    -0.6663035550864514,
                    0.5,
                    -1.1631739370204204,
                    -1.332607110172903,
                ],
                None,
            ),
            (
                "C",
                [0.0, 0.0, -0.0, 2.3263478740408408, 2.665214220345806],
                None,
            ),
        ],
    );
    Ok(())
}

#[test]
fn equal_weight_equal_vol_has_equal_component_var() -> TestResult {
    // Three assets, all identical vol, zero correlation.
    let n = 3;
    let weights = [0.3333333333333333; 3];
    let covariance = [0.0225, 0., 0., 0., 0.0225, 0., 0., 0., 0.0225];
    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;
    check_gaussian(
        &result,
        [-0.14244850264469466, -0.17863616920129527],
        &[
            (
                "P0",
                [
                    -0.04748283421489823,
                    -0.0595453897337651,
                    0.3333333333333334,
                    -0.14244850264469472,
                    -0.17863616920129533,
                ],
                None,
            ),
            (
                "P1",
                [
                    -0.04748283421489823,
                    -0.0595453897337651,
                    0.3333333333333334,
                    -0.14244850264469472,
                    -0.17863616920129533,
                ],
                None,
            ),
            (
                "P2",
                [
                    -0.04748283421489823,
                    -0.0595453897337651,
                    0.3333333333333334,
                    -0.14244850264469472,
                    -0.17863616920129533,
                ],
                None,
            ),
        ],
    );
    Ok(())
}

#[test]
fn single_position_portfolio() -> TestResult {
    let weights = [1.0];
    let covariance = [0.04]; // sigma = 0.20
    let ids = [String::from("SOLO")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, true)?;
    check_gaussian(
        &result,
        [-0.3289707253902944, -0.4125425615014855],
        &[(
            "SOLO",
            [
                -0.32897072539029437,
                -0.41254256150148544,
                0.9999999999999999,
                -0.32897072539029437,
                -0.41254256150148544,
            ],
            Some(-0.3289707253902944),
        )],
    );
    Ok(())
}

#[test]
fn zero_weight_position_has_zero_contributions() -> TestResult {
    let weights = [1.0, 0.0];
    let covariance = [0.04, 0.01, 0.01, 0.09];
    let ids = [String::from("A"), String::from("ZERO")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false)?;
    check_gaussian(
        &result,
        [-0.3289707253902944, -0.4125425615014855],
        &[
            (
                "A",
                [
                    -0.32897072539029437,
                    -0.41254256150148544,
                    0.9999999999999999,
                    -0.32897072539029437,
                    -0.41254256150148544,
                ],
                None,
            ),
            (
                "ZERO",
                [-0.0, -0.0, 0.0, -0.08224268134757359, -0.10313564037537136],
                None,
            ),
        ],
    );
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
    check_gaussian(
        &result,
        [-0.3845517069635237, -0.44056724675367426],
        &[
            (
                "A",
                [
                    -0.11540069522784611,
                    -0.13221048209991326,
                    0.3000914913083258,
                    -0.28850173806961527,
                    -0.33052620524978316,
                ],
                None,
            ),
            (
                "B",
                [
                    -0.15621313622305996,
                    -0.17896784772061428,
                    0.4062214089661483,
                    -0.5207104540768666,
                    -0.5965594924020475,
                ],
                None,
            ),
            (
                "C",
                [
                    -0.11293787551261768,
                    -0.1293889169331468,
                    0.29368709972552615,
                    -0.37645958504205895,
                    -0.431296389777156,
                ],
                None,
            ),
        ],
    );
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
    check_gaussian(
        &result,
        [-0.10402967757511146, -0.13045741261047872],
        &[
            (
                "A",
                [
                    -0.05201483878755574,
                    -0.06522870630523937,
                    0.5000000000000001,
                    -0.10402967757511147,
                    -0.13045741261047875,
                ],
                None,
            ),
            (
                "B",
                [
                    -0.05201483878755574,
                    -0.06522870630523937,
                    0.5000000000000001,
                    -0.10402967757511147,
                    -0.13045741261047875,
                ],
                None,
            ),
        ],
    );
    Ok(())
}

#[test]
fn euler_exhaustion_five_positions() -> TestResult {
    // 5-position portfolio with a realistic covariance structure.
    let weights = [0.15, 0.25, 0.20, 0.25, 0.15];
    let n = 5;
    let covariance = [
        0.04, 0.01, 0.006, 0.004, 0.002, 0.01, 0.0349, 0.0087, 0.0118, 0.0041, 0.006, 0.0087,
        0.0509, 0.0096, 0.0121, 0.004, 0.0118, 0.0096, 0.0274, 0.0089, 0.002, 0.0041, 0.0121,
        0.0089, 0.0407,
    ];
    let ids: Vec<String> = (0..n).map(|i| format!("P{i}")).collect();

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.99, false)?;
    check_gaussian(
        &result,
        [-0.2777185868539787, -0.31817233148879065],
        &[
            (
                "P0",
                [
                    -0.03215350442473177,
                    -0.036837129211416665,
                    0.11577728660141037,
                    -0.21435669616487849,
                    -0.2455808614094444,
                ],
                None,
            ),
            (
                "P1",
                [
                    -0.07565817026001279,
                    -0.08667888131110617,
                    0.2724274637757429,
                    -0.30263268104005114,
                    -0.34671552524442467,
                ],
                None,
            ),
            (
                "P2",
                [
                    -0.06808748149091685,
                    -0.0780054117967817,
                    0.2451671753850472,
                    -0.3404374074545843,
                    -0.39002705898390855,
                ],
                None,
            ),
            (
                "P3",
                [
                    -0.06652365195753217,
                    -0.07621378778513553,
                    0.23953618917306949,
                    -0.26609460783012867,
                    -0.3048551511405421,
                ],
                None,
            ),
            (
                "P4",
                [
                    -0.035295778720785105,
                    -0.04043712138435057,
                    0.12709188506473004,
                    -0.23530519147190074,
                    -0.2695808092290038,
                ],
                None,
            ),
        ],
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
    check_gaussian(
        &result,
        [-0.39363600245547226, -0.45097480178752625],
        &[
            (
                "A",
                [
                    -0.11411233600979419,
                    -0.1307344546548428,
                    0.28989303645492254,
                    -0.28528084002448545,
                    -0.326836136637107,
                ],
                Some(-0.07780696764016226),
            ),
            (
                "B",
                [
                    -0.19488462204082319,
                    -0.2232723969557104,
                    0.4950884086444008,
                    -0.5568132058309234,
                    -0.6379211341591726,
                ],
                Some(-0.1462734519125331),
            ),
            (
                "C",
                [
                    -0.08463904440485487,
                    -0.096967950176973,
                    0.2150185549006767,
                    -0.3385561776194195,
                    -0.387871800707892,
                ],
                Some(-0.06279530836226674),
            ),
        ],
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

/// Equal mass 1/200 on the worst 200 of 4,000 scenarios.
#[test]
fn historical_tail_component_es_matches_independent_panel() -> TestResult {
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

    check_empirical(
        &result,
        [-62636.41160958166, -63187.25809845614],
        &[
            [-963.2533296894804, -971.7245160317539, 0.015378488405330822],
            [-964.7337274539752, -973.217932931441, 0.015402123184630159],
            [-966.1668534588536, -974.6636623471409, 0.01542500326297518],
            [-967.552637481225, -976.0616334383984, 0.015447127519246583],
            [-968.8910116179504, -977.4117777049105, 0.015468494869360246],
            [-970.1819102889652, -978.7140289898787, 0.015489104266320296],
            [-971.4252702404939, -979.9683234832513, 0.015508954700270416],
            [-972.6210305481453, -981.1745997248472, 0.015528045198543285],
            [-973.769132619905, -982.3327986073731, 0.015546374825708326],
            [-974.8695201990018, -983.4428633793162, 0.015563942683617486],
            [-975.9221393666626, -984.5047396477229, 0.015580747911449212],
            [-976.9269385447603, -985.5183753808699, 0.015596789685750727],
            [-977.8838684983351, -986.4837209108081, 0.015612067220478284],
            [-978.7928823380124, -987.4007289358011, 0.01562657976703576],
            [-979.6539355222939, -988.2693545226374, 0.015640326614311247],
            [-980.4669858597482, -989.0895551088392, 0.015653307088712015],
            [-981.2319935110702, -989.8612905047409, 0.015665520554197402],
            [-981.9489209910374, -990.5845228954615, 0.015676966412310023],
            [-982.6177331703469, -991.2592168427592, 0.015687644102205137],
            [-983.2383972773367, -991.8853392867661, 0.015697553100678076],
            [-983.8108828995892, -992.4628595476072, 0.015706692922189895],
            [-984.3351619854241, -992.9917493269062, 0.01571506311889118],
            [-984.8112088452694, -993.471982709168, 0.015722663280643943],
            [-985.2390001529258, -993.9035361630542, 0.015729493035041796],
            [-985.6185149467037, -994.2863885425312, 0.01573555204742813],
            [-985.9497346304556, -994.6205210879102, 0.01574084002091257],
            [-986.2326429744811, -994.9059174267614, 0.015745356696385437],
            [-986.4672261163307, -995.1425635747239, 0.015749101852530586],
            [-986.6534725614748, -995.3304479361811, 0.01575207530583607],
            [-986.7913731838772, -995.4695613048394, 0.015754276910603306],
            [-986.8809212264326, -995.5598968641691, 0.01575570655895407],
            [-986.9221123013062, -995.6014501877474, 0.0157563641808359],
            [-986.9149443901433, -995.5942192394692, 0.015756249744025442],
            [-986.8594178441713, -995.538204373651, 0.015755363254130107],
            [-986.7555353841778, -995.4334083350077, 0.015753704754587684],
            [-986.6033021003836, -995.2798362585255, 0.015751274326664337],
            [-986.4027254521892, -995.0774956692053, 0.01574807208945055],
            [-986.1538152678099, -994.8263964816953, 0.015744098199855294],
            [-985.8565837437951, -994.5265509998055, 0.015739352852598375],
            [-985.5110454444299, -994.1779739159045, 0.015733836280200857],
            [-985.1172173010219, -993.7806823101997, 0.015727548752973677],
            [-984.6751186110716, -993.3346956499007, 0.015720490579004424],
            [-984.1847710373258, -992.8400357882638, 0.015712662104142194],
            [-983.6461986067187, -992.2967269635245, 0.01570406371198071],
            [-983.0594277091903, -991.7047957977053, 0.015694695823839453],
            [-982.4244870963971, -991.0642712953148, 0.01568455889874306],
            [-981.7414078803023, -990.3751848419256, 0.015673653433398837],
            [-981.0102235316525, -989.6375702026377, 0.015661979962172428],
            [-980.2309698783329, -988.8514635204193, 0.015649539057061568],
            [-979.4036851036161, -988.0169033143402, 0.015636331327668108],
            [-978.5284097442911, -987.1339304776839, 0.015622357421168154],
            [-977.6051866886766, -986.2025882759439, 0.015607618022280346],
            [-976.6340611745158, -985.2229223446999, 0.015592113853232253],
            [-975.6150807867647, -984.194980687387, 0.015575845673725061],
            [-974.5482954552602, -983.1188136729422, 0.015558814280896338],
            [-973.4337574522692, -981.994474033333, 0.015541020509280907],
            [-972.2715213899295, -980.8220168609755, 0.01552246523077],
            [-971.0616442175765, -979.6014996060374, 0.01550314935456856],
            [-969.8041852189505, -978.3329820736208, 0.015483073827150674],
            [-968.4992060092906, -977.016526420831, 0.015462239632213168],
            [-967.1467705323162, -975.6521971537309, 0.015440647790627413],
            [-965.7469450570944, -974.2400611241806, 0.015418299360389309],
            [-964.2997981747958, -972.7801875265656, 0.015395195436567512],
            [-962.8054007953248, -971.2726478943965, 0.015371337151249607],
        ],
    );
    for ((v, e), id) in result
        .var_contributions
        .iter()
        .zip(&result.es_contributions)
        .zip(&ids)
    {
        assert_eq!(&v.position_id, id);
        assert_eq!(&e.position_id, id);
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
    // The 3-4-5 exposure norm and 95% normal quantile, in original units.
    for (weights, total, removed, tolerance) in [
        (
            [3e-160, -4e-160],
            -8.22426813475736e-160,
            -1.6448536269514722e-160,
            1e-172,
        ),
        (
            [3e-200, -4e-200],
            -8.22426813475736e-200,
            -1.6448536269514722e-200,
            1e-212,
        ),
    ] {
        let risk = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, true)?;
        let a = &risk.var_contributions[0];
        assert!((risk.portfolio_var - total).abs() < tolerance);
        assert!((a.incremental_var.unwrap() - removed).abs() < tolerance);
        assert!((a.marginal_var.unwrap() + 0.9869121761708833).abs() < 1e-12);
        assert!((a.relative_var - 0.36).abs() < 1e-12);
        assert!((risk.es_contributions[1].relative_es - 0.64).abs() < 1e-12);
    }
    Ok(())
}

#[test]
fn parametric_rejects_non_finite_overflow_portfolio_variance() {
    let weights = [1e200];
    let covariance = [1e200];
    let ids = [String::from("A")];

    let result = parametric_var_decomposition(&ids, &weights, &covariance, 0.95, false);
    assert!(
        result.is_err(),
        "overflowing portfolio variance must fail via validated_variance, got {result:?}"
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
    assert_eq!(result.var_contributions[0].component_var, 0.0);
    assert_eq!(result.es_contributions[0].component_es, 0.0);
    Ok(())
}

#[test]
fn small_positive_parametric_risk_preserves_euler_shares() -> TestResult {
    let report = parametric_var_decomposition(&["A".into()], &[1e-18], &[1.0], 0.95, false)?;
    assert!((report.var_contributions[0].relative_var - 1.0).abs() < 1e-14);
    assert!((report.es_contributions[0].relative_es - 1.0).abs() < 1e-14);
    Ok(())
}

#[test]
fn historical_tail_has_consistent_shares_across_monetary_scales() -> TestResult {
    let ids = ["A".into(), "B".into()];
    // The two scenarios tied for third place split a half observation.
    for (scale, losses, es, tol) in [
        (
            1e-18,
            [-6e-18, -4e-18, -8e-18, 0., 0., -2e-18, -2e-18, 0.],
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
        pnl[..8].copy_from_slice(&losses);
        let result = historical_decomposition(&ids, &pnl, 250, 0.99)?;
        assert!((result.portfolio_es - es).abs() < tol);
        assert!((result.var_contributions[0].relative_var - 0.7631578947368421).abs() < 1e-12);
    }
    Ok(())
}
