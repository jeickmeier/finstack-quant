//! Independent cross-method references and repeated-sample finance checks.
//! The designs and acceptance thresholds are in tests/golden/finance.md.

use finstack_quant_core::{
    Result,
    math::random::{Pcg64Rng, path_stream},
};
use finstack_quant_econ::{
    AdfRegression, AdfSpec, Alternative, ArchLmSpec, Covariance, EngleGrangerSpec, HacKernel,
    HalfLifeSpec, JohansenSpec, JointMetricSpec, KpssRegression, KpssSpec, LinearSpec,
    MetricValues, PValueAdjustment, RiskSpec, WaldSpec, adf, adjust_p_values, arch_lm, chow_test,
    cusum_test, engle_granger, half_life_interval, johansen, joint_metric_test, kpss, linear,
    risk_backtest, variance_ratio, wald_test,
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
    let suite = load_suite_from_str::<Reference>(include_str!("golden/finance.json")).unwrap();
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

    // Original stationary draws from golden/finance.py, NumPy seed 61000.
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

fn frequency(label: &str, count: usize, samples: usize, target: f64) {
    let n = samples as f64;
    let observed = count as f64 / n;
    let tolerance = 4.0 * (target * (1. - target) / n).sqrt() + 0.01;
    eprintln!("{label}: {count}/{samples} = {observed:.4}, expected {target:.2} ± {tolerance:.4}");
    assert!(
        (observed - target).abs() <= tolerance,
        "{label}: {observed}"
    );
}

fn size_power(name: &str, [null, alternative]: [usize; 2], samples: usize) {
    frequency(name, null, samples, 0.05);
    let power = alternative as f64 / samples as f64;
    eprintln!("{name} power: {power:.4}");
    assert!(power >= 0.90, "{name}: power {power}");
}

#[test]
fn romano_wolf_controls_joint_rejections_with_a_shared_benchmark() -> Result<()> {
    const SAMPLES: usize = 600;
    const N: usize = 240;
    let mut rejected = [0; 2];
    let mut covered = 0;
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(61001, path_stream(stream as u64));
        // Both observations have independent unit-variance noise and a
        // shared unit-variance Gaussian benchmark shock at each date.
        let mut data = Vec::with_capacity(2 * N);
        for _ in 0..N {
            let common = rng.normal(0., 1.)?;
            data.extend([rng.normal(common, 1.)?, rng.normal(common, 1.)?]);
        }
        let mut spec = JointMetricSpec {
            names: vec!["a".into(), "b".into()],
            seed: 71001 + stream as u32,
            block_length: 1,
            replications: 399,
            level: 0.95,
            null_values: [("a".into(), 0.), ("b".into(), 0.)].into(),
            alternative: Alternative::TwoSided,
            adjustment: PValueAdjustment::RomanoWolf,
        };
        let metric = |sample: &[f64]| {
            let column_mean = |j| {
                let column: Vec<_> = sample.iter().skip(j).step_by(2).copied().collect();
                finstack_quant_core::math::stats::mean(&column)?
                    .ok_or_else(|| finstack_quant_core::Error::Validation("empty column".into()))
            };
            Ok(MetricValues::Named(
                [("a".into(), column_mean(0)?), ("b".into(), column_mean(1)?)].into(),
            ))
        };
        let fit = joint_metric_test(&data, metric, &spec)?;
        rejected[0] += usize::from(fit.metrics.iter().any(|m| m.adjusted_p_value <= 0.05));
        covered +=
            usize::from(fit.metrics.iter().all(|m| {
                m.simultaneous_lower.unwrap() <= 0. && m.simultaneous_upper.unwrap() >= 0.
            }));
        spec.null_values.insert("a".into(), -0.5);
        let shifted = joint_metric_test(&data, metric, &spec)?;
        rejected[1] += usize::from(shifted.metrics[0].adjusted_p_value <= 0.05);
    }
    size_power("Romano-Wolf family", rejected, SAMPLES);
    frequency("simultaneous coverage", covered, SAMPLES, 0.95);
    Ok(())
}

#[test]
fn hac_detects_a_mean_shift_and_covers_the_true_ma_mean() -> Result<()> {
    const SAMPLES: usize = 800;
    const N: usize = 720;
    let mut rejected = [0; 2];
    let mut covered = 0;
    let mut standard_errors = Vec::with_capacity(SAMPLES);
    let spec = regression(&[], 10);
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(61002, path_stream(stream as u64));
        let mut prev = rng.normal(0., 1.)?;
        let mut response = Vec::with_capacity(N);
        for _ in 0..N {
            let shock = rng.normal(0., 1.)?;
            response.push(shock + 0.6 * prev);
            prev = shock;
        }
        let fit = linear(&[], &response, &spec)?;
        standard_errors.push(fit.std_errors[0]);
        covered += usize::from(fit.lower[0].unwrap() <= 0. && fit.upper[0].unwrap() >= 0.);
        for (i, target) in [0., -0.35].into_iter().enumerate() {
            let test = wald_test(
                &fit,
                &WaldSpec {
                    restrictions: vec![vec![1.]],
                    targets: vec![target],
                },
            )?;
            rejected[i] += usize::from(test.p_value <= 0.05);
        }
    }
    size_power("MA(1) intercept", rejected, SAMPLES);
    frequency("HAC coverage", covered, SAMPLES, 0.95);
    // Variance of the sum includes 2(N - 1) adjacent covariances.
    let reported = finstack_quant_core::math::stats::mean(&standard_errors)?.unwrap();
    assert!((reported - 0.05960906592743037).abs() < 0.005960906592743037);
    Ok(())
}

#[test]
fn stationarity_and_random_walk_tests_distinguish_opposite_nulls() -> Result<()> {
    const SAMPLES: usize = 800;
    let mut df = [0; 2];
    let mut kpss_counts = [0; 2];
    let mut vr = [0; 2];
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(61003, path_stream(stream as u64));
        let noise = (0..400)
            .map(|_| rng.normal(0., 1.))
            .collect::<Result<Vec<_>>>()?;
        let walk: Vec<_> = noise
            .iter()
            .scan(0., |x, d| {
                *x += d;
                Some(*x)
            })
            .collect();
        for (i, series) in [&walk, &noise].into_iter().enumerate() {
            let test = adf(
                series,
                &AdfSpec {
                    regression: AdfRegression::Constant,
                    lags: 0,
                },
            )?;
            df[i] += usize::from(test.statistic < test.critical_5pct);
            vr[i] += usize::from(variance_ratio(series, &[2])?.tests[0].p_value <= 0.05);
            let stationary = kpss(series, &LEVEL_KPSS)?;
            kpss_counts[1 - i] += usize::from(stationary.statistic > stationary.critical_5pct);
        }
    }
    size_power("DF", df, SAMPLES);
    size_power("variance ratio", vr, SAMPLES);
    size_power("KPSS", kpss_counts, SAMPLES);
    Ok(())
}

#[test]
fn risk_tests_detect_distinct_frequency_timing_and_severity_failures() -> Result<()> {
    const SAMPLES: usize = 800;
    const N: usize = 1000;
    let spec = RiskSpec {
        confidence: 0.8,
        bandwidth: 0,
    };
    let mut kupiec = [0; 2];
    let mut independence = [0; 2];
    let mut calibration = [0; 2];
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(61004, path_stream(stream as u64));
        let draws: Vec<_> = (0..N).map(|_| 2. * rng.uniform() - 1.).collect();
        let good = risk_backtest(&draws, &[-0.6; N], Some(&[-0.8; N]), &spec)?;
        kupiec[0] += usize::from(good.kupiec.p_value.unwrap() <= 0.05);
        independence[0] += usize::from(good.independence.p_value.unwrap() <= 0.05);
        calibration[0] += usize::from(good.joint_calibration.p_value.unwrap() <= 0.05);

        let too_many = risk_backtest(&draws, &[-0.4; N], None, &spec)?;
        kupiec[1] += usize::from(too_many.kupiec.p_value.unwrap() <= 0.05);
        let shallow = risk_backtest(&draws, &[-0.6; N], Some(&[-0.7; N]), &spec)?;
        calibration[1] += usize::from(shallow.joint_calibration.p_value.unwrap() <= 0.05);

        // The two-state chain retains a stationary 20% breach frequency.
        let mut hit = rng.uniform() < 0.2;
        let clustered: Vec<_> = (0..N)
            .map(|_| {
                hit = rng.uniform() < if hit { 0.75 } else { 0.0625 };
                if hit { -0.8 } else { 0.2 }
            })
            .collect();
        let streaks = risk_backtest(&clustered, &[-0.6; N], None, &spec)?;
        independence[1] += usize::from(streaks.independence.p_value.unwrap() <= 0.05);
    }
    size_power("Kupiec", kupiec, SAMPLES);
    size_power("Christoffersen independence", independence, SAMPLES);
    size_power("joint tail calibration", calibration, SAMPLES);
    Ok(())
}

#[test]
#[ignore = "grid-bootstrap test inversion for 400 synthetic AR(1) samples"]
fn half_life_intervals_cover_stable_and_persistent_shocks() -> Result<()> {
    const SAMPLES: usize = 200;
    for (phi, truth) in [(0.5, 1.), (0.98, 34.309618491520645)] {
        let mut covered = 0;
        for stream in 0..SAMPLES {
            let mut rng = Pcg64Rng::new(61005, path_stream(stream as u64));
            let mut y = [0.; 96];
            for i in 1..y.len() {
                y[i] = phi * y[i - 1] + rng.normal(0., 1.)?;
            }
            let interval = match half_life_interval(
                &y,
                &HalfLifeSpec {
                    seed: 71005 + stream as u32,
                    level: 0.95,
                    replications: 99,
                },
            ) {
                // Inverting tests on the nonexplosive parameter space can reject every
                // candidate. This path stays in the denominator as a miss.
                Err(finstack_quant_core::Error::Validation(reason))
                    if reason == "No nonexplosive AR(1) coefficient accepted on the grid" =>
                {
                    continue;
                }
                other => other?,
            };
            covered += usize::from(
                interval.lower.is_some_and(|lo| lo <= truth)
                    && (interval.unbounded || interval.upper.is_some_and(|hi| truth <= hi)),
            );
        }
        frequency(&format!("AR(1) phi={phi}"), covered, SAMPLES, 0.95);
    }
    Ok(())
}
