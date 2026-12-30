//! Strategy selection tests for the deflated Sharpe ratio and joint loss comparisons.
//! Duplicate strategies share resampling indices and ties count in the reality check tail.

use finstack_quant_econ::{
    DeflatedSharpeSpec, SelectionSpec, deflated_sharpe, reality_check, spa_test,
};

const RETURNS: [f64; 6] = [0.02, -0.01, 0.04, -0.03, 0.05, 0.01];

fn close(actual: f64, reference: f64) {
    assert!(
        (actual - reference).abs() < 1e-12,
        "{actual} vs {reference}"
    );
}

#[test]
fn deflated_sharpe_matches_standardized_moments_and_normal_quantiles() {
    // Independent NumPy central moments and Python statistics.NormalDist for
    // equation (2) of Bailey and López de Prado. Ratios are per observation.
    let mut spec = DeflatedSharpeSpec {
        effective_trials: 10,
        trial_std_dev: 0.1,
    };
    let fit = deflated_sharpe(&RETURNS, &spec).unwrap();
    close(fit.sharpe, 0.44280744277004763);
    close(fit.skewness, -0.20508527117042882);
    close(fit.kurtosis, 1.791955017301038);
    close(fit.threshold, 0.15745983013457499);
    close(fit.std_error, 0.47531770614069935);
    close(fit.statistic, 0.6003302821439742);
    close(fit.probability, 0.7258569294798429);
    close(fit.p_value, 0.2741430705201571);
    let scaled = deflated_sharpe(&RETURNS.map(|x| x * 1e-200), &spec).unwrap();
    close(scaled.probability, 0.7258569294798429);
    spec.effective_trials = 1;
    let single = deflated_sharpe(&RETURNS, &spec).unwrap();
    close(single.threshold, 0.);
    assert!(single.probability > fit.probability);
    // A symmetric zero-mean selection from a single trial has DSR 0.5.
    close(
        deflated_sharpe(&[-1., 1., 1., -1.], &spec)
            .unwrap()
            .probability,
        0.5,
    );
}

#[test]
fn deflated_sharpe_preserves_unit_variance_of_balanced_two_point_scores() {
    // The population-standardized returns are exactly ±1. The quadratic
    // term in each score vanishes even when the sample Sharpe exceeds 10^11.
    let spec = DeflatedSharpeSpec {
        effective_trials: 10,
        trial_std_dev: 0.1,
    };
    let step = 2.0_f64.powi(-40);
    for (pairs, ratio, error) in [
        (6, 526351118863.01953, 0.30151134457776363),
        (20, 542840371132.31165, 0.16012815380508713),
    ] {
        let returns = [0.5 - step, 0.5 + step].repeat(pairs);

        let fit = deflated_sharpe(&returns, &spec).unwrap();
        close(fit.skewness, 0.0);
        close(fit.kurtosis, 1.0);
        // Tolerance 1.099511627776 = 2^40 * 1e-12 (~2e-12 relative error on ratio ≈ 5.4e11),
        // matching the 2^40 sensitivity factor from step = 2^-40 around mean 0.5.
        assert!((fit.sharpe - ratio).abs() < 1.099511627776);
        close(fit.std_error, error);
    }
}

fn settings(block_length: usize) -> SelectionSpec {
    SelectionSpec {
        names: vec!["stable".into(), "noisy".into(), "inferior".into()],
        seed: 42,
        block_length,
        replications: 999,
    }
}

// Benchmark losses of zero. Column two has the largest raw improvement,
// column one the largest t statistic. Column three should retain its mean.
const LOSSES: [f64; 18] = [
    -2., -4., 9., 1., 8., 10., -4., -9., 11., 3., 12., 8., -5., -12., 11., -1., -4., 9.,
];

#[test]
fn joint_loss_tests_match_dense_stationary_covariance_and_seeded_oracle() {
    // Independent NumPy reference. For centred improvements X, h = |i-j|,
    // q = 1 - 1/block, Kij = (1-h/n)q^h + (h/n)q^(n-h), use sqrt(diag(X'KX))/n.
    // PCG64(state=43,inc=1).advance(1) with starts random_raw()%6 and
    // restart when (random_raw()>>11)/2^53 < 1/block. At block two the first
    // draw uses rows 2,0,1,4,5,2. Recompute each column's mean on these rows.
    let spec = settings(2);
    let white = reality_check(&[0.; 6], &LOSSES, &spec).unwrap();
    assert_eq!(
        white.differences,
        [1.3333333333333333, 1.5, -9.666666666666666]
    );
    assert_eq!(white.recentered, [true; 3]);
    assert!(white.std_errors.is_none());
    close(white.statistic, 3.674234614174767);
    close(white.p_value, 0.282);
    let spa = spa_test(&[0.; 6], &LOSSES, &spec).unwrap();
    assert_eq!(spa.differences, white.differences);
    assert_eq!(spa.recentered, [true, true, false]);
    let ses = spa.std_errors.unwrap();
    close(ses[0], 0.7671646933134154);
    close(ses[1], 2.571123700511769);
    close(ses[2], 0.32004773949452536);
    close(spa.statistic, 1.7380014290994188);
    close(spa.p_value, 0.058);
    for (length, statistic, p_value) in [
        (1, 1.1881770515720091, 0.138),
        (6, 2.816165487742596, 0.013),
    ] {
        let result = spa_test(&[0.; 6], &LOSSES, &settings(length)).unwrap();
        close(result.statistic, statistic);
        close(result.p_value, p_value);
    }
}

#[test]
fn joint_resampling_preserves_duplicate_models_and_loss_units() {
    let mut spec = settings(2);
    spec.names.truncate(1);
    let losses = RETURNS.map(|r| -r);
    let one = spa_test(&[0.; 6], &losses, &spec).unwrap();
    let one_white = reality_check(&[0.; 6], &losses, &spec).unwrap();
    spec.names.push("duplicate".into());
    let both: Vec<_> = losses.iter().flat_map(|r| [r * 1e200; 2]).collect();
    let duplicate = spa_test(&[0.; 6], &both, &spec).unwrap();
    // Same independent stationary kernel and PCG64 stream as above.
    // 51 resampled sums reach the null cutoff of 16 percentage points.
    for result in [one, duplicate] {
        close(result.statistic, 1.738001429099419);
        close(result.p_value, 0.052);
    }
    let duplicate_white = reality_check(&[0.; 6], &both, &spec).unwrap();
    close(one_white.statistic, 0.03265986323710904);
    close(one_white.p_value, 0.052);
    assert!((duplicate_white.statistic - 3.265986323710904e198).abs() < 1e188);
    close(duplicate_white.p_value, 0.052);
    // With no positive sample improvement the SPA statistic hits the zero floor.
    let worse = spa_test(&[-1e201; 6], &both, &spec).unwrap();
    close(worse.statistic, 0.);
    close(worse.p_value, 1.);
}

#[test]
fn zero_mean_ties_count_in_white_tail() {
    // For these integer losses 481 of the 999 bootstrap sums are exactly
    // zero and another 270 are positive, calculated before normalization.
    let mut spec = settings(2);
    spec.names.truncate(1);
    let result = reality_check(&[0.; 3], &[3., -1., -2.], &spec).unwrap();
    close(result.statistic, 0.);
    close(result.p_value, 0.752);
}

#[test]
fn selection_rejects_invalid_or_unidentified_inputs() {
    let mut dsr = DeflatedSharpeSpec {
        effective_trials: 1,
        trial_std_dev: 0.0,
    };
    assert!(deflated_sharpe(&RETURNS[..3], &dsr).is_err());
    assert!(deflated_sharpe(&[0.0; 9], &dsr).is_err());
    dsr.effective_trials = 0;
    assert!(deflated_sharpe(&RETURNS, &dsr).is_err());
    dsr.effective_trials = 2;
    dsr.trial_std_dev = f64::NAN;
    assert!(deflated_sharpe(&RETURNS, &dsr).is_err());

    assert!(spa_test(&[0.; 6], &LOSSES[..16], &settings(2)).is_err());
    assert!(spa_test(&[0.; 6], &LOSSES, &settings(0)).is_err());
    assert!(spa_test(&[0.; 6], &LOSSES, &settings(7)).is_err());
    assert!(spa_test(&[0.; 6], &[0.; 18], &settings(2)).is_err());
    assert!(reality_check(&[f64::NAN; 6], &LOSSES, &settings(2)).is_err());
    let mut spec = settings(2);
    spec.names[1] = spec.names[2].clone();
    assert!(spa_test(&[0.; 6], &LOSSES, &spec).is_err());
    let mut spec = settings(2);
    spec.replications = usize::MAX;
    assert!(reality_check(&[0.; 6], &LOSSES, &spec).is_err());
}
