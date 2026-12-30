//! Distribution fits and conditional variance diagnostics are checked across measurement
//! scales.
//! Benchmarks using SciPy 1.18.1 and statsmodels 0.15.0 on synthetic data.

use finstack_quant_econ::{
    ArchLmSpec, DistributionFamily, DistributionSpec, RegimeSpec, arch_lm, distribution_fit, regime,
};

const RESIDUALS: [f64; 24] = [
    -1., 0., 1., 0., -1., 1., 10., -11., 8., -9., 10., -6., 1., -1., 0., 1., -1., 0., 8., -11.,
    11., -9., 8., -9.,
];
const HEAVY_TAILS: [f64; 24] = [
    -8., -2., 0.5, 2., 1., 0.4, 1.7, -1.8, 4.4, 0.9, -2., 1.5, 1.2, -1.1, -4.1, -2.3, 0.7, -1.7,
    0.2, 2.4, 0.1, -0.5, -1.8, 1.3,
];

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

fn settings(family: DistributionFamily) -> DistributionSpec {
    DistributionSpec {
        family,
        seed: 42,
        replications: 39,
    }
}

#[test]
fn adjusted_arch_score_matches_statsmodels_and_survives_unit_changes() {
    // statsmodels.stats.diagnostic.het_arch(residuals,nlags=2,ddof=1).
    let spec = ArchLmSpec { lags: 2, fit_df: 1 };
    for units in [1.0, 1e-220, 1e220] {
        let result = arch_lm(&RESIDUALS.map(|r| units * r), &spec).unwrap();
        assert_eq!(result.n_obs, 22);
        close(result.statistic, 11.864042348205365, 1e-12);
        close(result.p_value, 0.0026531141603135075, 1e-15);
    }
    // One lag of [1,4,1,4,1,4] predicts the following square perfectly.
    let exact = arch_lm(
        &[1., 2., 1., 2., 1., 2.],
        &ArchLmSpec { lags: 1, fit_df: 0 },
    )
    .unwrap();
    close(exact.statistic, 5., 1e-13);
}

#[test]
fn gaussian_likelihood_and_omnibus_statistics_match_scipy() {
    // scipy.stats.norm.fit, norm.logpdf and kstest with estimated
    // parameters. AD uses logcdf and logsf on opposing sorted samples.
    let spec = settings(DistributionFamily::Normal);
    let fit = distribution_fit(&RESIDUALS, &spec).unwrap();
    assert_eq!(fit.df, None);
    close(fit.location, 0., 1e-14);
    close(fit.scale, 6.589132466923599, 1e-13);
    close(fit.log_likelihood, -79.30464550049655, 1e-12);
    close(fit.ks, 0.18968612550742792, 1e-14);
    close(fit.ad, 0.9201989313503134, 1e-13);
    // Independent 80-digit Python Decimal Normal MLE (k=2, n=24, ll=-79.304645500496548).
    close(fit.aic, 162.609_291_000_993_1, 1e-12);
    close(fit.bic, 164.965_398_661_689, 1e-12);
    let scaled = distribution_fit(&RESIDUALS.map(|x| 10.0 + 2.0 * x), &spec).unwrap();
    close(
        scaled.log_likelihood,
        fit.log_likelihood - 24. * 2_f64.ln(),
        1e-12,
    );
    assert_eq!(fit.ad_p_value, scaled.ad_p_value);
    assert_eq!(fit.ks_p_value, scaled.ks_p_value);
    // Independent PCG + Box–Muller sequence replayed through NumPy, refitting
    // the center and population SD on each of the 39 Gaussian samples.
    assert_eq!(fit.ks_p_value, 1.0 / 40.0);
    assert_eq!(fit.ad_p_value, 1.0 / 40.0);
}

#[test]
fn student_shape_matches_independent_likelihood_maximization() {
    // scipy.optimize.minimize initialized from scipy.stats.t.fit, Nelder-Mead
    // with xatol=1e-11 and fatol=1e-12 for the sum of negative log densities.
    let spec = settings(DistributionFamily::StudentT);
    let fit = distribution_fit(&HEAVY_TAILS, &spec).unwrap();
    close(fit.df.unwrap(), 4.11695485670329, 2e-6);
    assert!(!fit.df_at_boundary);
    close(fit.location, -0.00916803859693, 2e-7);
    close(fit.scale, 1.78893348566241, 2e-7);
    close(fit.log_likelihood, -54.13520907692816, 1e-9);
    close(fit.ks, 0.1349958385229282, 2e-7);
    close(fit.ad, 0.42332139925677836, 2e-7);
    assert_eq!(fit, distribution_fit(&HEAVY_TAILS, &spec).unwrap());
    let bounded = distribution_fit(&[-2., -1., 0., 1., 2.], &spec).unwrap();
    assert_eq!(bounded.df, Some(200.));
    assert!(bounded.df_at_boundary);
}

#[test]
fn student_profile_finds_interior_peak_after_negative_boundary_score() {
    // The profile score is negative at 2.01, 5, 20 and 200. All four
    // likelihoods are below the interior peak. Independent SciPy Nelder-Mead
    // fit started at (df, location, scale) = (3, 15, 20) with 1e-10 tolerances.
    let y = [3., 7., 2., 90., 3., 1., 30., 50., 2., 40.];
    let fit = distribution_fit(&y, &settings(DistributionFamily::StudentT)).unwrap();
    assert!(!fit.df_at_boundary);
    close(fit.df.unwrap(), 3.5422547686926453, 2e-6);
    close(fit.location, 15.073978103568564, 2e-6);
    close(fit.scale, 20.564162217245993, 2e-6);
    close(fit.log_likelihood, -47.406936013132125, 1e-9);
}

fn intercept_only_spec(y: &[f64]) -> RegimeSpec {
    RegimeSpec {
        y: y.to_vec(),
        names: vec![],
        x: vec![],
        lags: 0,
        train_rows: y.len(),
    }
}

#[test]
fn gaussian_regimes_match_stationary_markov_regression() {
    // statsmodels.tsa.MarkovRegression(k_regimes=2, switching_variance=True,
    // trend='c').fit(start_params=[.85,.15,0,0,.67,80],em_iter=20,
    // method='bfgs',maxiter=1000,gtol=1e-11), transitions transposed.
    let fit = regime(&intercept_only_spec(&RESIDUALS)).unwrap();
    close(fit.log_likelihood, -67.37583738139641, 1e-8);
    close(fit.transition[0][0], 0.858343938656339, 2e-6);
    close(fit.transition[1][0], 0.127974744261513, 2e-6);
    close(fit.means[0], -0.0242718125795162, 2e-6);
    close(fit.means[1], 0.0217479631024831, 2e-5);
    close(fit.variances[0], 0.657287223441657, 2e-6);
    close(fit.variances[1], 81.7288076332824, 2e-4);
    close(fit.filtered[5][0], 0.96222512822465, 2e-6);
    close(fit.smoothed[5][0], 0.80536788098555, 2e-6);
    for row in fit
        .predicted
        .iter()
        .chain(&fit.filtered)
        .chain(&fit.smoothed)
        .chain(&fit.transition)
    {
        close(row[0] + row[1], 1.0, 1e-13);
    }
    assert_eq!(fit.filtered.last(), fit.smoothed.last());
    close(fit.durations[0] * fit.transition[0][1], 1.0, 1e-14);
    close(fit.durations[1] * fit.transition[1][0], 1.0, 1e-14);
}

#[test]
fn gaussian_regimes_order_by_mean_even_when_variance_ordering_is_opposite() {
    let y = [
        -3.0, -1.4, -1.8, -2.1, 1.8, 1.9, 2.1, 2.0, -2.5, -1.5, -1.6, -1.9, 2.1, 1.8, 1.95, 2.0,
    ];
    let fit = regime(&intercept_only_spec(&y)).unwrap();
    close(fit.log_likelihood, -7.86205963976438, 1e-7);
    assert!(fit.means[0] < fit.means[1]);
    assert!(fit.variances[0] > fit.variances[1]);
    close(fit.durations[0] * fit.transition[0][1], 1.0, 1e-14);
    close(fit.durations[1] * fit.transition[1][0], 1.0, 1e-14);

    // Appending holdout data cannot change fitted moments or earlier filtered rows.
    let mut with_holdout = y.to_vec();
    with_holdout.extend_from_slice(&[3.5, -4.0]);
    let extended = regime(&RegimeSpec {
        y: with_holdout,
        names: vec![],
        x: vec![],
        lags: 0,
        train_rows: y.len(),
    })
    .unwrap();
    assert_eq!(extended.means, fit.means);
    assert_eq!(extended.variances, fit.variances);
    assert_eq!(extended.transition, fit.transition);
    assert_eq!(extended.durations, fit.durations);
    assert_eq!(extended.log_likelihood, fit.log_likelihood);
    assert_eq!(extended.filtered[..y.len()], fit.filtered[..]);
}

#[test]
fn rejects_inadequate_support_and_invalid_specifications() {
    let lag = ArchLmSpec { lags: 2, fit_df: 1 };
    assert!(arch_lm(&[1., -1., 1., -1., 1., -1., 1.], &lag).is_err());
    assert!(arch_lm(&RESIDUALS, &ArchLmSpec { lags: 0, fit_df: 0 }).is_err());
    assert!(
        arch_lm(
            &RESIDUALS,
            &ArchLmSpec {
                lags: 2,
                fit_df: 22
            }
        )
        .is_err()
    );
    let mut spec = settings(DistributionFamily::Normal);
    for bad in [&[0.; 12][..], &[1., 2., 3.], &[f64::NAN; 12]] {
        assert!(distribution_fit(bad, &spec).is_err());
        assert!(regime(&intercept_only_spec(bad)).is_err());
    }
    spec.replications = 1;
    assert!(distribution_fit(&RESIDUALS, &spec).is_err());
    spec.replications = usize::MAX;
    assert!(distribution_fit(&RESIDUALS, &spec).is_err());
}

#[test]
fn arch_score_size_and_power_on_seeded_gaussian_innovations() {
    use finstack_quant_core::math::random::{Pcg64Rng, path_stream};
    // Predeclared 512 independent streams of 128 periods. At 5% nominal
    // size allow four binomial standard errors and require >50% power
    // against ARCH(1) with coefficient 0.75 and unit unconditional variance.
    const TRIALS: usize = 512;
    const ALPHA: f64 = 0.05;
    let spec = ArchLmSpec { lags: 1, fit_df: 0 };
    let (mut null, mut alternative) = (0usize, 0usize);
    for stream in 0..TRIALS {
        let mut rng = Pcg64Rng::new(421, path_stream(stream as u64));
        let mut noise = [0.; 128];
        let mut arch = [0.; 128];
        let mut previous: f64 = 0.;
        for (e, x) in noise.iter_mut().zip(&mut arch) {
            *e = rng.normal(0., 1.).unwrap();
            *x = *e * (0.25 + 0.75 * previous.powi(2)).sqrt();
            previous = *x;
        }
        null += usize::from(arch_lm(&noise, &spec).unwrap().p_value < ALPHA);
        alternative += usize::from(arch_lm(&arch, &spec).unwrap().p_value < ALPHA);
    }
    let mean = TRIALS as f64 * ALPHA;
    assert!(
        (null as f64 - mean).abs() <= 4.0 * (mean * (1.0 - ALPHA)).sqrt(),
        "{null} false positives"
    );
    assert!(
        alternative > TRIALS / 2,
        "{alternative} detected ARCH paths"
    );
}

#[test]
fn student_t_fit_preserves_shape_under_shift_and_extreme_scale() {
    let spec = settings(DistributionFamily::StudentT);
    let base = distribution_fit(&HEAVY_TAILS, &spec).unwrap();
    let shifted: Vec<_> = HEAVY_TAILS.iter().map(|&v| 1e8 + v).collect();
    let fit_shifted = distribution_fit(&shifted, &spec).unwrap();
    close(fit_shifted.df.unwrap(), base.df.unwrap(), 1e-6);
    close(fit_shifted.ks, base.ks, 1e-8);
    let huge: Vec<_> = HEAVY_TAILS.iter().map(|&v| v * 1e200).collect();
    let fit_huge = distribution_fit(&huge, &spec).unwrap();
    close(fit_huge.df.unwrap(), base.df.unwrap(), 1e-8);
}
