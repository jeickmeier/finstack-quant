//! Independent cross-method references and repeated-sample finance checks.
//! The designs and acceptance thresholds are in goldens/data/econ/finance.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    AdfRegression, ArchLmSpec, Covariance, EngleGrangerSpec, HacKernel, JohansenSpec,
    KpssRegression, KpssSpec, LinearSpec, PValueAdjustment, RiskSpec, WaldSpec, adjust_p_values,
    arch_lm, chow_test, cusum_test, engle_granger, johansen, kpss, linear, risk_backtest,
    wald_test,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Reference {
    levels: Vec<[f64; 3]>,
    hac: [[f64; 3]; 3],
    wald: [f64; 2],
    cusum: [f64; 2],
    arch: [f64; 2],
    chow: [f64; 2],
    trace: [f64; 3],
    max_eigen: [f64; 3],
    eg: [f64; 2],
    kpss: f64,
    risk: [f64; 4],
    adjusted: [[f64; 5]; 4],
}

fn compare(actual: &[f64], reference: &[f64]) {
    assert_eq!(actual.len(), reference.len());
    for (&a, &b) in actual.iter().zip(reference) {
        assert!((a - b).abs() <= 1e-10 + 1e-8 * b.abs(), "{a} != {b}");
    }
}

fn regression(names: &[&str], bandwidth: usize) -> LinearSpec {
    LinearSpec {
        names: names.iter().map(|s| (*s).to_owned()).collect(),
        intercept: true,
        level: 0.95,
        covariance: Covariance::Hac {
            bandwidth,
            kernel: HacKernel::Bartlett,
        },
        weights: None,
        periods: None,
        clusters: None,
        other_clusters: None,
    }
}

const LEVEL_KPSS: KpssSpec = KpssSpec {
    bandwidth: 4,
    regression: KpssRegression::Constant,
};

#[test]
fn shared_price_history_matches_statsmodels_and_scipy() -> Result<()> {
    let suite =
        load_suite_from_str::<Reference>(include_str!("../../../data/econ/finance.json")).unwrap();
    assert_eq!(suite.cases.len(), 1);
    let case = &suite.cases[0];
    let asset: Vec<_> = case.levels.iter().map(|v| v[0]).collect();
    let factor: Vec<_> = case.levels.iter().map(|v| v[1]).collect();
    let other: Vec<_> = case.levels.iter().map(|v| v[2]).collect();
    let y = finstack_quant_econ::transform(&asset, 2)?;
    let dx = finstack_quant_econ::transform(&factor, 2)?;
    let dz = finstack_quant_econ::transform(&other, 2)?;
    let x: Vec<_> = dx.into_iter().zip(dz).flat_map(|(x, z)| [x, z]).collect();
    let mut spec = regression(&["x", "z"], 3);
    let fit = linear(&x, &y, &spec)?;
    for (actual, reference) in fit.covariance.iter().zip(case.hac) {
        compare(actual, &reference);
    }
    let wald = wald_test(
        &fit,
        &WaldSpec {
            restrictions: vec![vec![1., 0., 0.], vec![0., 1., 0.]],
            targets: vec![0., 2.],
        },
    )?;
    compare(&[wald.statistic, wald.p_value], &case.wald);
    spec.covariance = Covariance::Classical;
    let cusum = cusum_test(&linear(&x, &y, &spec)?)?;
    let arch = arch_lm(&fit.residuals, &ArchLmSpec { lags: 3, fit_df: 3 })?;
    let chow = chow_test(&x, &y, 25, &spec)?;
    compare(&[cusum.statistic, cusum.p_value], &case.cusum);
    compare(&[arch.statistic, arch.p_value], &case.arch);
    compare(&[chow.statistic, chow.p_value], &case.chow);

    // Original stationary draws from goldens/data/econ/finance.py, NumPy seed 61000.
    let spread = [
        2.0, -2.0, -7.0, 6.0, -2.0, -6.0, 5.0, -4.0, 4.0, 6.0, -3.0, 4.0, 2.0, 3.0, -3.0, -7.0,
        -5.0, -1.0, 0.0, 6.0, -1.0, 7.0, -1.0, 6.0, -1.0, -6.0, 0.0, 1.0, 2.0, -2.0, 7.0, -4.0,
        -1.0, -7.0, 4.0, -3.0, 3.0, 4.0, -5.0, 7.0, -1.0, 7.0, 3.0, -1.0, 3.0, -2.0, 5.0, -6.0,
        -7.0, 7.0, 7.0, 4.0, 0.0, -3.0, 7.0, 3.0, 5.0, 4.0, 2.0, -7.0,
    ];
    let eg = engle_granger(
        &asset,
        &factor,
        &EngleGrangerSpec {
            lags: 2,
            regression: AdfRegression::Constant,
        },
    )?;
    compare(&[eg.statistic, eg.p_value], &case.eg);
    compare(&[kpss(&spread, &LEVEL_KPSS)?.statistic], &[case.kpss]);
    let system = johansen(
        case.levels.as_flattened(),
        &JohansenSpec {
            names: vec!["y".into(), "x".into(), "z".into()],
            lags: 3,
            regression: AdfRegression::Constant,
        },
    )?;
    assert_eq!(system.tests.len(), 3);
    for (i, test) in system.tests.iter().enumerate() {
        compare(
            &[test.trace, test.max_eigen],
            &[case.trace[i], case.max_eigen[i]],
        );
    }

    let risk = risk_backtest(
        &y,
        &vec![-6.5; y.len()],
        Some(&vec![-10.5; y.len()]),
        &RiskSpec {
            confidence: 0.8,
            bandwidth: 2,
        },
    )?;
    compare(
        &[
            risk.kupiec,
            risk.independence,
            risk.conditional_coverage,
            risk.joint_calibration,
        ]
        .map(|t| t.p_value.unwrap()),
        &case.risk,
    );
    let probabilities = [
        wald.p_value,
        cusum.p_value,
        arch.p_value,
        chow.p_value,
        eg.p_value,
    ];
    let corrections = [
        PValueAdjustment::Holm,
        PValueAdjustment::Bonferroni,
        PValueAdjustment::BenjaminiHochberg,
        PValueAdjustment::BenjaminiYekutieli,
    ];
    for (method, reference) in corrections.into_iter().zip(case.adjusted) {
        compare(&adjust_p_values(&probabilities, method)?, &reference);
    }
    Ok(())
}
