use super::*;
use crate::math::special_functions::standard_normal_inv_cdf;

#[test]
fn range_estimators_use_each_observed_bar_from_the_first() {
    let open: [f64; 3] = [100.0, 101.0, 99.0];
    let high: [f64; 3] = [103.0, 104.0, 102.0];
    let low: [f64; 3] = [98.0, 97.0, 96.0];
    let close: [f64; 3] = [102.0, 99.0, 100.0];
    // Independent NumPy log-price estimates for the first one, two and
    // three observations, annualized on 252 trading days. The tolerance
    // accommodates binary64 differences between ratios and log differences.
    for (method, reference) in [
        (
            RealizedVarMethod::Parkinson,
            [0.22506200398965173, 0.33317920125623046, 0.3334699026538004],
        ),
        (
            RealizedVarMethod::GarmanKlass,
            [0.2738284623583486, 0.423327051757504, 0.43330489332581784],
        ),
        (
            RealizedVarMethod::RogersSatchell,
            [0.2763424218703531, 0.42380004662782356, 0.43770888150924947],
        ),
    ] {
        assert_eq!(
            realized_variance_ohlc(OhlcParams {
                open: &[],
                high: &[],
                low: &[],
                close: &[],
                method,
                annualization_factor: 252.0,
                previous_close: None
            })
            .unwrap(),
            None
        );
        for (n, expected) in (1..=3).zip(reference) {
            let actual = realized_variance_ohlc(OhlcParams {
                open: &open[..n],
                high: &high[..n],
                low: &low[..n],
                close: &close[..n],
                method,
                annualization_factor: 252.0,
                previous_close: None,
            })
            .unwrap()
            .unwrap();
            assert!((actual - expected).abs() < 1e-12);
            assert!(actual > 0.0);
        }
    }
    let flat = [110.0; 3];
    for method in [
        RealizedVarMethod::CloseToClose,
        RealizedVarMethod::YangZhang,
    ] {
        let estimate = realized_variance_ohlc(OhlcParams {
            open: &flat,
            high: &flat,
            low: &flat,
            close: &flat,
            method,
            annualization_factor: 252.0,
            previous_close: Some(100.0),
        })
        .unwrap()
        .unwrap();
        let expected = 0.763058551443951;
        assert!((estimate - expected).abs() < 1e-12);
        assert!(
            realized_variance_ohlc(OhlcParams {
                open: &flat,
                high: &flat,
                low: &flat,
                close: &flat,
                method,
                annualization_factor: 252.0,
                previous_close: None
            })
            .is_err()
        );
    }
    assert_eq!(
        realized_variance_ohlc(OhlcParams {
            open: &open[..1],
            high: &high[..1],
            low: &low[..1],
            close: &close[..1],
            method: RealizedVarMethod::YangZhang,
            annualization_factor: 252.0,
            previous_close: Some(100.0)
        })
        .unwrap(),
        None
    );
}

#[test]
fn test_online_stats_basic() {
    let mut stats = OnlineStats::new();
    stats.update(1.0).unwrap();
    stats.update(2.0).unwrap();
    stats.update(3.0).unwrap();

    assert_eq!(stats.get_count(), 3);
    assert_eq!(stats.get_mean().unwrap(), Some(2.0));
    assert_eq!(stats.get_variance().unwrap(), Some(1.0));
    assert_eq!(stats.get_std_dev().unwrap(), Some(1.0));
}

#[test]
fn test_online_stats_merge() {
    let mut stats1 = OnlineStats::new();
    stats1.update(1.0).unwrap();
    stats1.update(2.0).unwrap();

    let mut stats2 = OnlineStats::new();
    stats2.update(3.0).unwrap();
    stats2.update(4.0).unwrap();

    stats1.merge(&stats2).unwrap();
    assert_eq!(stats1.get_count(), 4);
    assert_eq!(stats1.get_mean().unwrap(), Some(2.5));
}

#[test]
fn test_online_stats_merge_empty_accumulators() {
    let mut stats = OnlineStats::new();
    stats.update(1.0).unwrap();
    stats.update(3.0).unwrap();
    let before = stats;

    stats.merge(&OnlineStats::new()).unwrap();
    assert_eq!(stats.get_count(), before.get_count());
    assert_eq!(stats.get_mean().unwrap(), before.get_mean().unwrap());
    assert_eq!(
        stats.get_variance().unwrap(),
        before.get_variance().unwrap()
    );

    let mut empty = OnlineStats::new();
    empty.merge(&stats).unwrap();
    assert_eq!(empty.get_count(), stats.get_count());
    assert_eq!(empty.get_mean().unwrap(), stats.get_mean().unwrap());
    assert_eq!(empty.get_variance().unwrap(), stats.get_variance().unwrap());
}

#[test]
fn confidence_intervals_account_for_estimated_small_sample_variance() {
    let mut pair = OnlineStats::new();
    pair.update(1.0).unwrap();
    pair.update(3.0).unwrap();
    // With one degree of freedom Student-t is Cauchy, giving an
    // independent analytic critical value cot(pi * alpha / 2).
    let critical = 12.706204736174703;
    assert!((pair.get_stderr().unwrap().unwrap() - 1.0).abs() < 1e-12);
    assert!((pair.get_ci_half_width(0.05).unwrap().unwrap() - critical).abs() < 1e-10);

    let mut replicates = OnlineStats::new();
    for value in 1..=16 {
        replicates.update(f64::from(value)).unwrap();
    }
    // Tabulated 97.5th percentile for 15 degrees of freedom.
    // Independently computed sample standard error and 95% half-width for 1..=16.
    assert!((replicates.get_stderr().unwrap().unwrap() - 1.1902380714238083).abs() < 1e-12);
    let expected_half_width = 2.536932396443681;
    assert!(
        (replicates.get_ci_half_width(0.05).unwrap().unwrap() - expected_half_width).abs() < 1e-10
    );
}

#[test]
fn confidence_intervals_reject_insufficient_samples_and_invalid_alpha() {
    let mut stats = OnlineStats::new();
    for count in 0..=1 {
        if count == 1 {
            stats.update(42.0).unwrap();
        }
        assert_eq!(stats.get_ci_half_width(0.05).unwrap(), None);
        // Invalid alpha must validate BEFORE returning None on n < 2.
        for bad_alpha in [0.0, 1.0, -0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert_eq!(
                stats
                    .get_ci_half_width(bad_alpha)
                    .expect_err("invalid alpha on n<2")
                    .kind(),
                crate::ErrorKind::Validation
            );
        }
    }
    stats.update(43.0).unwrap();
    for alpha in [0.0, 1.0, -0.1, 1.1, f64::NAN, f64::INFINITY] {
        assert_eq!(
            stats.get_ci_half_width(alpha).unwrap_err().kind(),
            crate::ErrorKind::Validation
        );
    }
}

#[test]
fn test_standard_normal_inv_cdf() {
    let z_95 = standard_normal_inv_cdf(0.975).expect("valid probability");
    assert!((z_95 - 1.96).abs() < 0.01);

    let z_99 = standard_normal_inv_cdf(0.995).expect("valid probability");
    assert!((z_99 - 2.576).abs() < 0.01);

    assert!((standard_normal_inv_cdf(0.5).expect("valid probability")).abs() < 0.01);
    assert!(
        (standard_normal_inv_cdf(0.25).expect("valid probability")
            + standard_normal_inv_cdf(0.75).expect("valid probability"))
        .abs()
            < 0.01
    );
}

#[test]
fn covariance_and_correlation_reject_mismatched_lengths_and_nonfinite() {
    let x = [1.0, 2.0, 3.0];
    let y = [1.0, 2.0];
    assert!(matches!(
        covariance(&x, &y),
        Err(crate::Error::Input(crate::InputError::DimensionMismatch))
    ));
    assert!(matches!(
        correlation(&x, &y),
        Err(crate::Error::Input(crate::InputError::DimensionMismatch))
    ));
    // Length 1 with non-finite must error before insufficient-history None.
    assert!(covariance(&[f64::NAN], &[1.0]).is_err());
    assert!(correlation(&[1.0], &[f64::INFINITY]).is_err());
    assert_eq!(covariance(&[1.0], &[2.0]).unwrap(), None);
    assert_eq!(correlation(&[1.0], &[2.0]).unwrap(), None);
}

#[test]
fn variance_matches_online_stats() {
    let datasets: &[&[f64]] = &[
        &[1.0, 2.0, 3.0, 4.0, 5.0],
        &[0.0, 0.0, 0.0, 1.0],
        &[-3.0, -1.0, 0.0, 1.0, 3.0],
        &[1e6, 1e6 + 1.0, 1e6 + 2.0],
        &[1e-12, 2e-12, 3e-12],
    ];
    for xs in datasets {
        let mut s = OnlineStats::new();
        for &x in *xs {
            s.update(x).unwrap();
        }
        let v_batch = variance(xs).unwrap().unwrap();
        let v_online = s.get_variance().unwrap().unwrap();
        let rel_v = (v_batch - v_online).abs() / v_batch.max(1e-30);
        assert!(
            rel_v < 1e-12,
            "variance mismatch for {:?}: {v_batch} vs {v_online}",
            xs
        );

        let pv_batch = population_variance(xs).unwrap().unwrap();
        let pv_online = s.get_population_variance().unwrap().unwrap();
        let rel_pv = (pv_batch - pv_online).abs() / pv_batch.max(1e-30);
        assert!(
            rel_pv < 1e-12,
            "population_variance mismatch for {:?}: {pv_batch} vs {pv_online}",
            xs
        );

        let (m, v) = mean_var(xs).unwrap();
        assert!((m.unwrap() - s.get_mean().unwrap().unwrap()).abs() < 1e-12);
        assert!(
            (v.unwrap() - v_online).abs() / v.unwrap().max(1e-30) < 1e-12,
            "mean_var variance mismatch for {:?}",
            xs
        );
    }
}

#[test]
fn test_online_covariance_basic() {
    let mut cov = OnlineCovariance::new();
    cov.update(1.0, 2.0).unwrap();
    cov.update(2.0, 4.0).unwrap();
    cov.update(3.0, 6.0).unwrap();

    assert_eq!(cov.get_count(), 3);
    assert_eq!(cov.get_mean_x().unwrap(), Some(2.0));
    assert_eq!(cov.get_mean_y().unwrap(), Some(4.0));
    assert!((cov.get_correlation().unwrap().unwrap() - 1.0).abs() < 1e-10);
    assert!((cov.get_optimal_beta().unwrap().unwrap() - 0.5).abs() < 1e-10);
}

#[test]
fn test_online_covariance_negative() {
    let mut cov = OnlineCovariance::new();
    cov.update(1.0, 6.0).unwrap();
    cov.update(2.0, 4.0).unwrap();
    cov.update(3.0, 2.0).unwrap();

    assert!((cov.get_correlation().unwrap().unwrap() + 1.0).abs() < 1e-10);
}

#[test]
fn test_online_covariance_uncorrelated() {
    let mut cov = OnlineCovariance::new();
    cov.update(1.0, 1.0).unwrap();
    cov.update(1.0, -1.0).unwrap();
    cov.update(-1.0, 1.0).unwrap();
    cov.update(-1.0, -1.0).unwrap();

    assert!(cov.get_correlation().unwrap().unwrap().abs() < 1e-10);
}

#[test]
fn test_online_covariance_merge() {
    let mut cov1 = OnlineCovariance::new();
    cov1.update(1.0, 2.0).unwrap();
    cov1.update(2.0, 4.0).unwrap();

    let mut cov2 = OnlineCovariance::new();
    cov2.update(3.0, 6.0).unwrap();
    cov2.update(4.0, 8.0).unwrap();

    cov1.merge(&cov2).unwrap();

    assert_eq!(cov1.get_count(), 4);
    assert_eq!(cov1.get_mean_x().unwrap(), Some(2.5));
    assert_eq!(cov1.get_mean_y().unwrap(), Some(5.0));
    assert!((cov1.get_correlation().unwrap().unwrap() - 1.0).abs() < 1e-10);
}

#[test]
fn test_online_covariance_matches_independent_sample() {
    let data: Vec<(f64, f64)> = vec![(1.0, 2.1), (2.0, 3.9), (3.0, 6.2), (4.0, 7.8), (5.0, 10.1)];

    let mut online = OnlineCovariance::new();
    for &(x, y) in &data {
        online.update(x, y).unwrap();
    }

    // NumPy column means and sample covariance (ddof=1).
    assert!((online.get_mean_x().unwrap().unwrap() - 3.0).abs() < 1e-10);
    assert!((online.get_mean_y().unwrap().unwrap() - 6.02).abs() < 1e-10);
    assert!((online.get_covariance().unwrap().unwrap() - 4.975).abs() < 1e-10);
}

#[test]
fn test_online_covariance_tiny_and_huge_scale_perfect_correlation() {
    for scale in [2.0_f64.powi(-270), 1.0e-12, 2.0_f64.powi(256)] {
        let mut cov = OnlineCovariance::new();
        cov.update(-scale, -scale).unwrap();
        cov.update(scale, scale).unwrap();
        let r = cov.get_correlation().unwrap().unwrap();
        assert!(
            (r - 1.0).abs() < 1e-12,
            "scale {scale}: expected 1.0, got {r}"
        );

        let xs = [-scale, scale];
        assert_eq!(correlation(&xs, &xs).unwrap(), Some(1.0));
    }
}

#[test]
fn test_constant_series_availability_contracts() {
    let mut cov = OnlineCovariance::new();
    cov.update(5.0, 1.0).unwrap();
    cov.update(5.0, 2.0).unwrap();
    cov.update(5.0, 3.0).unwrap();
    assert_eq!(cov.get_covariance().unwrap(), Some(0.0));
    assert_eq!(cov.get_correlation().unwrap(), None);
    assert_eq!(cov.get_optimal_beta().unwrap(), Some(0.0));

    assert_eq!(
        covariance(&[5.0, 5.0, 5.0], &[1.0, 2.0, 3.0]).unwrap(),
        Some(0.0)
    );
    assert_eq!(
        correlation(&[5.0, 5.0, 5.0], &[1.0, 2.0, 3.0]).unwrap(),
        None
    );
}

// ── log_returns tests ──

#[test]
fn log_returns_empty_and_single_yield_empty() {
    assert!(super::log_returns(&[]).unwrap().is_empty());
    assert!(super::log_returns(&[100.0]).unwrap().is_empty());
}

#[test]
fn log_returns_matches_ln_ratio_for_positive_prices() {
    let lr = super::log_returns(&[100.0, 110.0, 99.0]).unwrap();
    assert_eq!(lr.len(), 2);
    assert!((lr[0] - 0.09531017980432487).abs() < 1e-12);
    assert!((lr[1] - -0.1053605156578263).abs() < 1e-12);
}

#[test]
fn log_returns_rejects_non_positive_or_non_finite_prices() {
    assert!(super::log_returns(&[0.0]).is_err());
    let extremes = super::log_returns(&[1e-300, 1e300, 1e-300]).unwrap();
    assert!((extremes[0] - 1381.5510557964276).abs() < 1e-12);
    assert_eq!(extremes[0], -extremes[1]);
    let near = super::log_returns(&[1e300, 1e300_f64.next_up()]).unwrap();
    assert!(near[0] > 0.0);
    assert!(super::log_returns(&[100.0, 0.0]).is_err());
    assert!(super::log_returns(&[0.0, 100.0]).is_err());
    assert!(super::log_returns(&[100.0, f64::NAN]).is_err());
    assert!(super::log_returns(&[f64::NAN, 100.0]).is_err());
}

// ── quantile & median tests ──

#[test]
fn quantile_empty_returns_none_and_invalid_p_on_empty_errors() {
    let mut data: Vec<f64> = vec![];
    assert_eq!(super::quantile(&mut data, 0.5).unwrap(), None);
    assert_eq!(super::quantile_sorted(&[], 0.5).unwrap(), None);
    assert_eq!(super::median(&[]).unwrap(), None);
    for p in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
        assert_eq!(
            super::quantile(&mut data, p).unwrap_err().kind(),
            crate::ErrorKind::Validation
        );
        assert_eq!(
            super::quantile_sorted(&[], p).unwrap_err().kind(),
            crate::ErrorKind::Validation
        );
    }
}

#[test]
fn quantile_single_element() {
    let mut data = vec![42.0];
    assert_eq!(super::quantile(&mut data, 0.0).unwrap(), Some(42.0));
    assert_eq!(super::quantile(&mut data, 0.5).unwrap(), Some(42.0));
    assert_eq!(super::quantile(&mut data, 1.0).unwrap(), Some(42.0));
}

#[test]
fn quantile_p0_and_p1_and_median_variants() {
    let mut data = vec![5.0, 1.0, 3.0, 2.0, 4.0];
    assert_eq!(super::quantile(&mut data, 0.0).unwrap(), Some(1.0));
    assert_eq!(super::quantile(&mut data, 1.0).unwrap(), Some(5.0));
    assert_eq!(super::quantile(&mut data, 0.5).unwrap(), Some(3.0));
    assert_eq!(
        super::median(&[3.0, 1.0, 2.0, 5.0, 4.0]).unwrap(),
        Some(3.0)
    );

    let mut even = vec![1.0, 2.0, 3.0, 4.0];
    assert_eq!(super::quantile(&mut even, 0.25).unwrap(), Some(1.75));
    assert_eq!(super::quantile(&mut even, 0.5).unwrap(), Some(2.5));
    assert_eq!(super::median(&[1.0, 2.0, 3.0, 4.0]).unwrap(), Some(2.5));
}

#[test]
fn quantile_and_sorted_reject_non_finite_unsorted_and_underflow() {
    let mut data = vec![1.0, f64::NAN, 3.0];
    assert_eq!(
        super::quantile(&mut data, 0.5).unwrap_err().kind(),
        crate::ErrorKind::Validation
    );
    // quantile_sorted validates entire slice including unselected entries and ordering.
    assert!(super::quantile_sorted(&[2.0, 1.0], 0.5).is_err());
    assert!(super::quantile_sorted(&[0.0, 1.0, 3.0, 2.0], 0.0).is_err());
    assert!(super::quantile_sorted(&[0.0, 1.0, f64::NAN], 0.0).is_err());
    // Nonzero mathematical R7 quantile that rounds to 0 errors with Computation/Internal.
    let tiny = f64::from_bits(1);
    let mut underflow = [0.0, tiny];
    assert_eq!(
        super::quantile(&mut underflow, 0.25).unwrap_err().kind(),
        crate::ErrorKind::Computation
    );
    assert_eq!(
        super::quantile_sorted(&[0.0, tiny], 0.25)
            .unwrap_err()
            .kind(),
        crate::ErrorKind::Computation
    );
}

#[test]
fn finite_filters_behave_separately_from_ordinary_estimators() {
    let values = [f64::NAN, f64::INFINITY, 3.0, -2.0];
    assert_eq!(super::finite_min(&values), Some(-2.0));
    assert_eq!(super::finite_max(&values), Some(3.0));
    assert_eq!(super::finite_count(&values), 2);

    assert_eq!(super::finite_min(&[f64::NAN, f64::NEG_INFINITY]), None);
    assert_eq!(super::finite_max(&[f64::NAN, f64::INFINITY]), None);
    assert_eq!(super::finite_count(&[f64::NAN]), 0);

    assert!(mean(&values).is_err());
    assert!(variance(&values).is_err());
}

#[test]
fn quantile_preserves_a_rank_residual_rounded_away_by_multiplication() {
    let sorted = [-2.0_f64.powi(53), 0.0, 1.0, 2.0];
    assert_eq!(
        super::quantile_sorted(&sorted, 1.0 / 3.0).unwrap(),
        Some(-0.5)
    );
    let mut data = sorted;
    assert_eq!(super::quantile(&mut data, 1.0 / 3.0).unwrap(), Some(-0.5));
}

#[test]
fn quantile_interpolates_opposite_extremes_without_overflow() {
    let sorted = [-f64::MAX, f64::MAX];
    assert_eq!(super::quantile_sorted(&sorted, 0.5).unwrap(), Some(0.0));
    let p = 0.5 + f64::EPSILON;
    assert_eq!(
        super::quantile_sorted(&sorted, p).unwrap(),
        Some(7.983361238138878e292)
    );
}

#[test]
fn quantile_ratio_preserves_unrepresentable_components_and_rounding_residuals() {
    let tiny = f64::from_bits(1);
    assert_eq!(
        super::quantile_ratio(&[0.0, tiny], 0.75, 0.25).expect("joint ratio"),
        3.0
    );
    assert_eq!(
        super::quantile_ratio(&[-1.0, -1.0 / 3.0, -tiny, 0.0], 0.875, 0.125)
            .expect("ratio above underflow midpoint"),
        tiny
    );
    assert!(super::quantile_sorted(&[0.0, tiny], 0.25).is_err());
    assert_eq!(
        super::quantile_sorted(&[0.0, tiny], 0.75).expect("rounded nonzero"),
        Some(tiny)
    );
}

#[test]
fn empirical_tail_means_widen_fractional_products_before_multiplication() {
    // The fractional part of n*p has a 76-bit numerator. Multiplying it by
    // the 53-bit mantissa of the boundary observation exceeds u128.
    let sorted = vec![1.75; 16_777_217];
    let p = 1.0430812835693361e-7;
    assert_eq!(quantile_and_tail_mean_sorted(&sorted, p).unwrap().1, 1.75);
    assert_eq!(empirical_upper_tail_mean(&sorted, p).unwrap(), 1.75);
}

#[test]
fn empirical_tail_mean_preserves_fractional_mass_and_subnormal_constants() {
    let mut sorted = [2.0_f64.powi(53); 10];
    sorted[0] = 0.0;
    let (_, tail) = super::quantile_and_tail_mean_sorted(&sorted, 0.1).expect("tail");
    assert_eq!(tail, 0.5);
    let tiny = f64::from_bits(1);
    let (_, tail) = super::quantile_and_tail_mean_sorted(&[tiny; 5], 0.4).expect("tiny constant");
    assert_eq!(tail, tiny);
    assert_eq!(
        super::quantile_sorted(&[0.0, tiny], 1.0).unwrap(),
        Some(tiny)
    );
    assert!(super::quantile_and_tail_mean_sorted(&[0.0, tiny], 1.0).is_err());
}

#[test]
fn checked_quantiles_and_tail_means_reject_invalid_requests_and_samples() {
    assert_eq!(
        super::quantile_sorted(&[], 0.5).expect("empty quantile"),
        None
    );
    assert!(super::quantile_ratio(&[], 0.75, 0.25).is_err());
    assert!(super::quantile_and_tail_mean_sorted(&[], 0.5).is_err());
    for sorted in [&[1.0, 0.0][..], &[0.0, f64::INFINITY]] {
        assert!(super::quantile_ratio(sorted, 0.75, 0.25).is_err());
        assert!(super::quantile_sorted(sorted, 0.5).is_err());
        assert!(super::quantile_and_tail_mean_sorted(sorted, 0.5).is_err());
    }
    for p in [f64::NAN, -0.1, 1.1] {
        assert!(super::quantile_ratio(&[0.0, 1.0], p, 0.25).is_err());
        assert!(super::quantile_ratio(&[0.0, 1.0], 0.75, p).is_err());
        assert!(super::quantile_sorted(&[0.0, 1.0], p).is_err());
        assert!(super::quantile_and_tail_mean_sorted(&[0.0, 1.0], p).is_err());
    }
    assert!(super::quantile_and_tail_mean_sorted(&[0.0, 1.0], 0.0).is_err());
}

// ── RealizedVarMethod FromStr / Display roundtrip ──

#[test]
fn realized_var_method_label_is_the_serde_name() {
    use super::RealizedVarMethod;

    for method in [
        RealizedVarMethod::CloseToClose,
        RealizedVarMethod::Parkinson,
        RealizedVarMethod::GarmanKlass,
        RealizedVarMethod::RogersSatchell,
        RealizedVarMethod::YangZhang,
    ] {
        let label = crate::wire::serde_label(&method).expect("label");
        assert_eq!(label, method.to_string());
        let parsed: RealizedVarMethod = crate::wire::serde_parse(&label).expect("parse");
        assert_eq!(parsed, method);
    }
    assert!(crate::wire::serde_parse::<RealizedVarMethod>("YangZhang").is_err());
    assert!(crate::wire::serde_parse::<RealizedVarMethod>("garbage").is_err());
}

#[test]
fn realized_variance_rejects_invalid_ohlc_and_annualization() {
    use super::{RealizedVarMethod, realized_variance, realized_variance_ohlc};

    let open = [100.0, 101.0];
    let high = [102.0, 103.0];
    let low = [99.0, 100.0];
    let close = [101.0, 102.0];
    assert!(
        realized_variance_ohlc(OhlcParams {
            open: &open,
            high: &high,
            low: &[0.0, 100.0],
            close: &close,
            method: RealizedVarMethod::Parkinson,
            annualization_factor: 252.0,
            previous_close: None
        })
        .is_err()
    );
    assert!(
        realized_variance_ohlc(OhlcParams {
            open: &[f64::NAN, 101.0],
            high: &high,
            low: &low,
            close: &close,
            method: RealizedVarMethod::GarmanKlass,
            annualization_factor: 252.0,
            previous_close: None
        })
        .is_err()
    );
    assert!(
        realized_variance_ohlc(OhlcParams {
            open: &open,
            high: &[98.0, 103.0],
            low: &low,
            close: &close,
            method: RealizedVarMethod::RogersSatchell,
            annualization_factor: 252.0,
            previous_close: None
        })
        .is_err()
    );
    assert!(
        realized_variance_ohlc(OhlcParams {
            open: &open,
            high: &high,
            low: &low,
            close: &close,
            method: RealizedVarMethod::YangZhang,
            annualization_factor: f64::INFINITY,
            previous_close: Some(100.0)
        })
        .is_err()
    );
    assert!(realized_variance(&close, -1.0).is_err());
}

#[test]
fn ohlc_estimators_support_wide_prices_and_positive_subnormal_variance() {
    use super::{RealizedVarMethod, realized_variance, realized_variance_ohlc};
    let smallest = f64::from_bits(1);
    let tiny = realized_variance(&[1.0, 16.0, 16.0, 16.0, 16.0], smallest).unwrap();
    assert_eq!(tiny, Some(f64::from_bits(2)));
    assert!(realized_variance(&[1.0, 1.0001], smallest).is_err());
    // Independent Decimal controls for the extreme 600-decade range.
    for (method, expected) in [
        (RealizedVarMethod::GarmanKlass, 217028.05629450874),
        (RealizedVarMethod::RogersSatchell, 0.0),
        (RealizedVarMethod::Parkinson, 688411.9900157176),
    ] {
        let value = realized_variance_ohlc(OhlcParams {
            open: &[1e-300],
            high: &[1e300],
            low: &[1e-300],
            close: &[1e300],
            method,
            annualization_factor: 1.0,
            previous_close: None,
        })
        .unwrap()
        .unwrap();
        assert!((value - expected).abs() <= 1e-14 * expected);
    }
}

#[test]
fn realized_variance_combines_scaling_before_rounding() {
    // CORE-NUMERICS-10: MAX * ln(2)^2 and eta * 4 ln(2) respectively.
    let annual = realized_variance(&[1., 4., 4., 4., 4.], f64::MAX)
        .unwrap()
        .unwrap();
    assert!((annual - 8.637070847446593e307).abs() < 2e292);
    let range = realized_variance_ohlc(OhlcParams {
        open: &[1.],
        high: &[16.],
        low: &[1.],
        close: &[16.],
        method: RealizedVarMethod::Parkinson,
        annualization_factor: f64::from_bits(1),
        previous_close: None,
    })
    .unwrap();
    assert_eq!(range, Some(f64::from_bits(3)));
}

#[test]
fn shifted_scaled_boundary_rows_from_decision_record() {
    // Empty & singleton availability.
    assert_eq!(mean(&[]).unwrap(), None);
    assert_eq!(population_variance(&[]).unwrap(), None);
    assert_eq!(variance(&[]).unwrap(), None);
    assert_eq!(std_dev(&[]).unwrap(), None);
    assert_eq!(mean_var(&[]).unwrap(), (None, None));
    assert_eq!(mean(&[42.0]).unwrap(), Some(42.0));
    assert_eq!(population_variance(&[42.0]).unwrap(), Some(0.0));
    assert_eq!(variance(&[42.0]).unwrap(), None);
    assert_eq!(std_dev(&[42.0]).unwrap(), None);
    assert_eq!(mean_var(&[42.0]).unwrap(), (Some(42.0), None));

    // Constant n >= 2 gives 0 variance/SD/SE and point CI without inverse-t.
    let mut cst = OnlineStats::new();
    cst.update(f64::MAX).unwrap();
    cst.update(f64::MAX).unwrap();
    assert_eq!(cst.get_mean().unwrap(), Some(f64::MAX));
    assert_eq!(cst.get_variance().unwrap(), Some(0.0));
    assert_eq!(cst.get_std_dev().unwrap(), Some(0.0));
    assert_eq!(cst.get_stderr().unwrap(), Some(0.0));
    assert_eq!(cst.get_ci_half_width(0.05).unwrap(), Some(0.0));
    // Merge equal MAX constants without weighted mean overflow.
    let mut cst2 = OnlineStats::new();
    cst2.update(f64::MAX).unwrap();
    cst.merge(&cst2).unwrap();
    assert_eq!(cst.get_count(), 3);
    assert_eq!(cst.get_mean().unwrap(), Some(f64::MAX));

    // [1e16, 1e16 + 2] exact variance 2.0 (shifted coordinates avoid raw Welford's 4.0).
    let shifted = [1.0e16, 1.0e16 + 2.0];
    assert_eq!(variance(&shifted).unwrap(), Some(2.0));
    let mut s_shifted = OnlineStats::new();
    s_shifted.update(shifted[0]).unwrap();
    s_shifted.update(shifted[1]).unwrap();
    assert_eq!(s_shifted.get_variance().unwrap(), Some(2.0));

    // [nextUp(1.0), 1.0]: genuine variation, never treated as constant zero M2.
    let next_up = f64::from_bits(1.0_f64.to_bits() + 1);
    assert!(variance(&[next_up, 1.0]).unwrap().unwrap() > 0.0);
    let mut s_tiny_diff = OnlineStats::new();
    s_tiny_diff.update(next_up).unwrap();
    s_tiny_diff.update(1.0).unwrap();
    assert!(s_tiny_diff.get_variance().unwrap().unwrap() > 0.0);

    // +/- 2^511 twice each -> pop var 2^1022, sample var (4/3)*2^1022.
    let p511 = 2.0_f64.powi(511);
    let xs_511 = [p511, -p511, p511, -p511];
    assert_eq!(
        population_variance(&xs_511).unwrap(),
        Some(2.0_f64.powi(1022))
    );
    let sv_511 = variance(&xs_511).unwrap().unwrap();
    let expected_sv = 5.992310449541053e307;
    assert!((sv_511 / expected_sv - 1.0).abs() < 1e-14);

    // [-MAX, +MAX] at n = 2 -> mean=0, SE=MAX, variance & SD overflow to Computation error.
    let mut extremes = OnlineStats::new();
    extremes.update(-f64::MAX).unwrap();
    extremes.update(f64::MAX).unwrap();
    assert_eq!(extremes.get_mean().unwrap(), Some(0.0));
    assert_eq!(extremes.get_stderr().unwrap(), Some(f64::MAX));
    assert_eq!(
        extremes.get_variance().unwrap_err().kind(),
        crate::ErrorKind::Computation
    );
    assert_eq!(
        extremes.get_std_dev().unwrap_err().kind(),
        crate::ErrorKind::Computation
    );

    // Tiny varying observations [0, 1e-200]: variance underflows -> error; mean & SD succeed.
    assert_eq!(
        variance(&[0.0, 1e-200]).unwrap_err().kind(),
        crate::ErrorKind::Computation
    );
    assert!((mean(&[0.0, 1e-200]).unwrap().unwrap() - 0.5e-200).abs() < 1e-215);
    assert!(std_dev(&[0.0, 1e-200]).unwrap().unwrap() > 0.0);

    // Atomic error behavior leaves accumulator unchanged.
    let mut s = OnlineStats::new();
    s.update(1.0).unwrap();
    let snap = s;
    assert!(s.update(f64::NAN).is_err());
    assert_eq!(s, snap);

    let mut c = OnlineCovariance::new();
    c.update(1.0, 2.0).unwrap();
    let c_snap = c;
    assert!(c.update(1.0, f64::INFINITY).is_err());
    assert_eq!(c, c_snap);

    // Collapsed / overflowing CI fails interval while standalone half-width succeeds.
    let mut big_base = OnlineStats::new();
    big_base.update(f64::MAX - 2.0e293).unwrap();
    big_base.update(f64::MAX).unwrap();
    assert!(
        big_base
            .get_ci_half_width(0.05)
            .unwrap()
            .unwrap()
            .is_finite()
    );

    let mut huge_shift = OnlineStats::new();
    huge_shift.update(1.0e12).unwrap();
    huge_shift.update(1.0e12 + 1.0).unwrap();
    let h_small = huge_shift.get_ci_half_width(0.9999999).unwrap().unwrap();
    assert!(h_small > 0.0 && h_small.is_finite());

    // Tiny alpha underflowing alpha/2 fails as computation error.
    let mut two = OnlineStats::new();
    two.update(1.0).unwrap();
    two.update(3.0).unwrap();
    assert_eq!(
        two.get_ci_half_width(f64::from_bits(1)).unwrap_err().kind(),
        crate::ErrorKind::Computation
    );
}

#[test]
fn online_stats_and_covariance_merge_without_weighted_mean_overflow() {
    let mut a = super::OnlineStats::new();
    let mut b = super::OnlineStats::new();
    let mut cov_a = super::OnlineCovariance::new();
    let mut cov_b = super::OnlineCovariance::new();
    for _ in 0..1000 {
        a.update(1.0e306).unwrap();
        b.update(1.0e306).unwrap();
        cov_a.update(1.0e306, -1.0e306).unwrap();
        cov_b.update(1.0e306, -1.0e306).unwrap();
    }
    a.merge(&b).unwrap();
    cov_a.merge(&cov_b).unwrap();
    let m = a.get_mean().unwrap().unwrap();
    assert!(m.is_finite());
    assert!((m - 1.0e306).abs() <= 1.0e292);
    assert!(cov_a.get_mean_x().unwrap().unwrap().is_finite());
    assert!(cov_a.get_mean_y().unwrap().unwrap().is_finite());
}

#[test]
fn mean_preserves_terms_lost_during_scaling_or_division() {
    // Scaling by 2^-1024 can erase the residual, round it to a subnormal
    // number, or keep it exact but lose precision on division by three.
    // Correctly rounded thirds of each binary64 residual, including
    // the two subnormal probes and canonical positive zero.
    for (residual, expected) in [
        (1e-20, 3.3333333333333333e-21_f64),
        (-1e-12, -3.3333333333333334e-13),
        (4.0, 1.3333333333333333),
        (f64::from_bits(2), f64::from_bits(1)),
        (-f64::from_bits(1), 0.0),
    ] {
        for large in [1e308, -1e308] {
            let mut sample = [large, -large, residual];
            for _ in 0..3 {
                assert_eq!(
                    mean(&sample).unwrap().unwrap().to_bits(),
                    expected.to_bits()
                );
                sample.rotate_left(1);
            }
        }
    }
    assert_eq!(mean(&[f64::MAX, -f64::MAX]).unwrap(), Some(0.0));
    assert_eq!(mean(&[f64::MAX; 3]).unwrap(), Some(f64::MAX));
}

#[test]
fn mean_and_correlation_boundary_cases() {
    let mut mixed = Vec::with_capacity(257);
    mixed.push(1.0e16);
    mixed.extend(std::iter::repeat_n(1.0, 256));
    let expected_mixed = 38_910_505_836_576.875;
    assert!((mean(&mixed).unwrap().unwrap() - expected_mixed).abs() < 1e-12);

    let offset = [1.0e16, 1.0e16 + 2.0, 1.0e16 + 4.0];
    assert!((mean(&offset).unwrap().unwrap() - (1.0e16 + 2.0)).abs() <= 2.0);
    assert_eq!(mean(&[f64::MAX, f64::MAX]).unwrap(), Some(f64::MAX));

    // 0.1875 collinearity where sqrt(m2)^2 rounds down below c_s.
    let skew = [0.0, 0.0, 0.0, 1.0];
    assert_eq!(correlation(&skew, &skew).unwrap(), Some(1.0));
    let neg_skew = [0.0, 0.0, 0.0, -1.0];
    assert_eq!(correlation(&skew, &neg_skew).unwrap(), Some(-1.0));

    let mut oc = OnlineCovariance::new();
    for (&x, &y) in skew.iter().zip(&skew) {
        oc.update(x, y).unwrap();
    }
    assert_eq!(oc.get_correlation().unwrap(), Some(1.0));
}

#[test]
fn scaled_sum_dot_and_norms_preserve_cancellation_and_extremes() {
    use crate::math::summation::{
        ScaledSumOfSquares, scaled_dot, scaled_mean_square, scaled_norm, scaled_rms, scaled_sum,
    };

    let perms = [
        [1.0e16, 1.0, -1.0e16],
        [1.0e16, -1.0e16, 1.0],
        [1.0, 1.0e16, -1.0e16],
        [1.0, -1.0e16, 1.0e16],
        [-1.0e16, 1.0e16, 1.0],
        [-1.0e16, 1.0, 1.0e16],
    ];
    for p in perms {
        assert_eq!(scaled_sum(&p).unwrap(), 1.0);
    }

    assert_eq!(
        scaled_sum(&[f64::MAX, f64::MAX, -f64::MAX]).unwrap(),
        f64::MAX
    );
    assert!(scaled_sum(&[f64::MAX, f64::MAX]).is_err());
    assert_eq!(
        scaled_sum(&[1.0e100, 1.0e-250, -1.0e100]).unwrap(),
        1.0e-250
    );
    assert_eq!(
        scaled_sum(&[-0.0, 0.0]).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(scaled_sum(&[]).unwrap().to_bits(), 0.0_f64.to_bits());

    // Mixed-exponent and cancelling dot products.
    assert_eq!(
        scaled_dot(&[1.0e250, 1.0e-250], &[1.0e-250, 1.0e250]).unwrap(),
        2.0
    );
    assert_eq!(
        scaled_dot(&[1.0e200, 1.0, -1.0e200], &[1.0e200, 1.0e-200, 1.0e200]).unwrap(),
        1.0e-200
    );
    assert!(scaled_dot(&[1.0e300], &[1.0e300]).is_err());

    // Representable norm and RMS when squared norm overflows or underflows.
    let big = scaled_norm(&[1.0e200, 1.0e200]).unwrap();
    assert!((big / (2.0_f64.sqrt() * 1.0e200) - 1.0).abs() < 1e-14);
    assert!(
        ScaledSumOfSquares::try_from_iter([1.0e200, 1.0e200])
            .unwrap()
            .sum_of_squares()
            .is_err()
    );

    assert_eq!(scaled_rms(&[1.0e-240]).unwrap(), 1.0e-240);
    assert_eq!(scaled_rms(&[1.0e240]).unwrap(), 1.0e240);
    assert!(scaled_mean_square(&[1.0e-250]).is_err());
    assert_eq!(scaled_mean_square(&[0.0, -0.0]).unwrap(), 0.0);
}

#[test]
fn centering_extrema_preserve_coordinates_and_first_anchor_estimators() {
    // Endpoints 4 apart, mean midway and sample SD 2. The centered
    // coordinates are exact quarters on the 2^3 grid. The first entry
    // deliberately differs from the origin in every row.
    for (values, origin, reference, coordinate, ratio) in [
        ([8., 4., 6.], 4., 5., 0.25, 0.5),
        ([-8., -4., -6.], -4., -5., -0.25, -0.5),
        ([6., 8., 4.], 4., 7., 0., -0.5),
        ([-6., -8., -4.], -4., -7., 0., 0.5),
    ] {
        let fit = CenterScale::fit(&values).unwrap();
        assert_eq!(fit.origin(), origin);
        assert_eq!(fit.exponent(), 3);
        assert_eq!(fit.centered_scaled(values[0]).unwrap(), coordinate);
        assert_eq!(variance(&values).unwrap(), Some(4.0));
        assert_eq!(
            excess_risk_ratio(&values, reference, true, 1.).unwrap(),
            ScaledRatioOutcome::Finite(ratio)
        );
    }
    // First-to-last difference overflows here. The midpoint zero and
    // half-sized sample SD are both representable on the fallback grid.
    let extremes = [f64::MAX, 0., f64::MIN];
    let fit = CenterScale::fit(&extremes).unwrap();
    assert_eq!(fit.origin(), 0.);
    assert_eq!(fit.exponent(), 1024);
    assert_eq!(fit.mean(), 0.);
    // Deviations (MAX, 0, -MAX) give a sample SD of exactly MAX.
    let score = fit.standardize_sample(f64::MAX).unwrap().unwrap();
    assert!((score - 1.0).abs() < 1e-15, "score={score}");
    assert_eq!(correlation(&extremes, &[-1., 0., 1.]).unwrap(), Some(-1.));
}

#[test]
fn exact_excess_keeps_the_grid_through_final_scaling() {
    // Each total is the exact sum of the original observations less
    // three times the reference. With a unit hurdle the total is 2^-52,
    // even though the physical mean rounds to the hurdle.
    let values = [0., 2., 1.000_000_000_000_000_2];
    assert_eq!(
        scaled_mean_excess(&values, 1., 3.).unwrap(),
        Some(2.220_446_049_250_313e-16)
    );
    // Sample SD differs from one by less than 2^-104. The return ratio
    // and downside ratio with one shortfall of 1 round to these values.
    let ScaledRatioOutcome::Finite(sharpe) = excess_risk_ratio(&values, 1., true, 1.).unwrap()
    else {
        panic!("expected finite ratio")
    };
    assert!((sharpe - 7.401_486_830_834_377e-17).abs() <= 3e-32);
    let ScaledRatioOutcome::Finite(sortino) = downside_risk_ratio(&values, 1., 1.).unwrap() else {
        panic!("expected finite ratio")
    };
    assert!((sortino - 1.281_975_124_255_709_2e-16).abs() <= 6e-32);

    // The first two full-width terms cancel. Scaling by three restores
    // the one-unit residual that the physical mean would round to zero.
    let wide = [f64::MAX, f64::MIN, f64::from_bits(1)];
    assert_eq!(mean(&wide).unwrap(), Some(0.0));
    assert_eq!(
        scaled_mean_excess(&wide, 0., 3.).unwrap(),
        Some(f64::from_bits(1))
    );
    assert!(scaled_mean_excess(&wide, 0., 1.).is_err());
    assert_eq!(
        scaled_mean_excess(&[f64::MAX], f64::MIN, 0.25).unwrap(),
        Some(8.988_465_674_311_579e307)
    );
    assert_eq!(
        downside_deviation_scaled(&[f64::MIN], f64::MAX, 0.25).unwrap(),
        Some(8.988_465_674_311_579e307)
    );
}

#[test]
fn risk_ratio_checks_nonfinite_values_before_short_sample_dispatch() {
    use crate::{Error, InputError, NonFiniteKind};
    for sample in [&[][..], &[0.], &[0., 1.]] {
        assert!(matches!(
            scaled_mean_excess(sample, f64::INFINITY, 0.),
            Err(Error::Input(InputError::NonFiniteValue {
                kind: NonFiniteKind::PosInfinity
            }))
        ));
    }
    assert!(matches!(
        scaled_mean_excess(&[0., f64::NAN], f64::INFINITY, 0.),
        Err(Error::Input(InputError::NonFiniteValue {
            kind: NonFiniteKind::NaN
        }))
    ));
    assert!(matches!(
        excess_risk_ratio(&[f64::NAN], 0., true, 1.),
        Err(Error::Input(InputError::NonFiniteValue {
            kind: NonFiniteKind::NaN
        }))
    ));
    assert!(matches!(
        excess_risk_ratio(&[1., f64::NEG_INFINITY, f64::NAN], 0., true, 1.),
        Err(Error::Input(InputError::NonFiniteValue {
            kind: NonFiniteKind::NegInfinity
        }))
    ));
    assert!(matches!(
        excess_risk_ratio(&[f64::NEG_INFINITY], f64::INFINITY, true, -1.),
        Err(Error::Input(InputError::NonFiniteValue {
            kind: NonFiniteKind::PosInfinity
        }))
    ));
    assert!(matches!(
        excess_risk_ratio(&[f64::NAN], 0., true, -1.),
        Err(Error::Validation(_))
    ));
    for values in [&[][..], &[0.0]] {
        assert_eq!(
            excess_risk_ratio(values, 0., true, 1.).unwrap(),
            ScaledRatioOutcome::Insufficient
        );
    }
    assert_eq!(
        excess_risk_ratio(&[-0., 0.], 0., true, 1.).unwrap(),
        ScaledRatioOutcome::ZeroDispersion { numerator_sign: 0 }
    );
    assert_eq!(
        excess_risk_ratio(&[-1.], 0., false, 1.).unwrap(),
        ScaledRatioOutcome::ZeroDispersion { numerator_sign: -1 }
    );
}

#[test]
fn center_scale_handles_large_offsets_extremes_subnormals_and_constants() {
    use super::CenterScale;

    let shifted = [1.0e16, 1.0e16 + 2.0];
    let cs = CenterScale::fit(&shifted).unwrap();
    assert_eq!(cs.centered(shifted[0]).unwrap(), -1.0);
    assert_eq!(cs.centered(shifted[1]).unwrap(), 1.0);
    assert_eq!(cs.standardize_population(shifted[0]).unwrap(), Some(-1.0));
    assert_eq!(cs.standardize_population(shifted[1]).unwrap(), Some(1.0));
    assert_eq!(cs.inverse_population(-1.0).unwrap(), shifted[0]);
    assert_eq!(cs.inverse_population(1.0).unwrap(), shifted[1]);
    assert_eq!(
        cs.standardized_diff_from_reference(1.0e16, false).unwrap(),
        Some(1.0)
    );
    assert_eq!(variance(&shifted).unwrap(), Some(2.0));

    // Opposite extremes and subnormals.
    let extremes = [-f64::MAX, f64::MAX];
    let cs_ext = CenterScale::fit(&extremes).unwrap();
    assert_eq!(
        cs_ext.standardize_population(-f64::MAX).unwrap(),
        Some(-1.0)
    );
    assert_eq!(cs_ext.standardize_population(f64::MAX).unwrap(), Some(1.0));
    assert_eq!(cs_ext.population_std().unwrap(), Some(f64::MAX));
    assert!(cs_ext.sample_std().is_err());

    let sub = [f64::from_bits(2), f64::from_bits(4)];
    let cs_sub = CenterScale::fit(&sub).unwrap();
    assert_eq!(cs_sub.standardize_population(sub[0]).unwrap(), Some(-1.0));
    assert_eq!(cs_sub.standardize_population(sub[1]).unwrap(), Some(1.0));
    assert_eq!(cs_sub.inverse_population(1.0).unwrap(), sub[1]);

    // Constant & singleton.
    let cst = CenterScale::fit(&[5.0, 5.0, 5.0]).unwrap();
    assert!(cst.is_constant());
    assert_eq!(cst.population_std().unwrap(), Some(0.0));
    assert_eq!(cst.sample_std().unwrap(), Some(0.0));
    assert_eq!(cst.standardize_population(5.0).unwrap(), None);
    assert_eq!(cst.inverse_population(0.0).unwrap(), 5.0);

    let single = CenterScale::fit(&[42.0]).unwrap();
    assert_eq!(single.population_std().unwrap(), Some(0.0));
    assert_eq!(single.sample_std().unwrap(), None);
    assert_eq!(single.standardize_sample(42.0).unwrap(), None);

    // Translation invariance.
    let base = [1.0, 3.0, 5.0];
    let moved = [1.0e14 + 1.0, 1.0e14 + 3.0, 1.0e14 + 5.0];
    let cs_b = CenterScale::fit(&base).unwrap();
    let cs_m = CenterScale::fit(&moved).unwrap();
    for (&xb, &xm) in base.iter().zip(&moved) {
        assert_eq!(
            cs_b.standardize_population(xb).unwrap(),
            cs_m.standardize_population(xm).unwrap()
        );
    }
}

#[test]
fn simple_slope_and_centered_prediction_handle_cancellation_and_extremes() {
    use super::{SimpleLinearFit, simple_slope};

    let x = [-1.0e-100, 0.0, 1.0e-100];
    let y_sym = [1.0e220, -2.0e220, 1.0e220];
    assert_eq!(simple_slope(&x, &y_sym).unwrap(), Some(0.0));

    let y_pert = [1.0e220, -2.0e220, 1.0000000000000002e220];
    let slope = simple_slope(&x, &y_pert).unwrap().unwrap();
    assert!(slope.is_finite());
    assert!(
        (slope / 1.25411412752828e304 - 1.0).abs() < 1e-10,
        "slope={slope}"
    );

    let diag = [0.0, 1.0e200, 2.0e200];
    let fit = SimpleLinearFit::fit(&diag, &diag).unwrap().unwrap();
    assert_eq!(fit.slope().unwrap(), 1.0);
    assert_eq!(fit.predict(1.0e200).unwrap(), 1.0e200);
    assert_eq!(fit.predict(2.0e200).unwrap(), 2.0e200);

    // Constant predictor -> None; constant response with varying predictor -> Some(0.0).
    assert_eq!(
        simple_slope(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]).unwrap(),
        None
    );
    assert_eq!(
        simple_slope(&[1.0, 2.0, 3.0], &[5.0, 5.0, 5.0]).unwrap(),
        Some(0.0)
    );
}

#[test]
fn ewma_moments_handles_maturity_extreme_scales_and_calendar_weights() {
    use super::EwmaMoments;

    let mut st = EwmaMoments::first(f64::MAX).unwrap();
    assert_eq!(st.vol(), None);
    assert_eq!(st.standardized_diff(f64::MAX).unwrap(), None);

    // span = 19 -> alpha = 0.1
    st = st.update(-f64::MAX, 0.1).unwrap();
    assert!(st.vol().is_some());
    let z = st.standardized_diff(-f64::MAX).unwrap().unwrap();
    assert!((z + 3.0).abs() < 1e-14, "z={z}");

    // Constant sequence after maturity has zero volatility and zero score.
    let c = EwmaMoments::first(5.0).unwrap().update(5.0, 1.0).unwrap();
    assert_eq!(c.vol(), Some(0.0));
    assert_eq!(c.standardized_diff(5.0).unwrap(), Some(0.0));

    // Calendar-aged weights [1, gap, 2/3 retained / 1/3 added] at span 3 (alpha = 0.5).
    let mut aged = EwmaMoments::first(10.0).unwrap();
    // 1 gap step decays prior weight by 1 - alpha = 0.5, next step by 0.5 -> old_weight = 0.25?
    // For gap weight aging tested against Statements: [10, gap, 20] at alpha = 0.5 ->
    // after 1 gap, retained = 0.5 / (0.5 + 0.5) = 0.5? No, Statements gives retained = 1/3, added = 2/3 -> 16 2/3!
    aged = aged
        .update_with_weights(20.0, 1.0 / 3.0, 2.0 / 3.0)
        .unwrap();
    assert!((aged.mean() - (10.0 / 3.0 + 40.0 / 3.0)).abs() < 1e-12);
}

#[test]
fn scaled_median_mad_and_quantile_bounds_cover_ties_and_extremes() {
    use super::{quantile_bounds_sorted, scaled_median_mad_in_place};

    let zero_mad = scaled_median_mad_in_place(&mut [0.0, 0.0, 1.0])
        .unwrap()
        .unwrap();
    assert!(!zero_mad.is_constant());
    assert_eq!(zero_mad.median(), 0.0);
    assert_eq!(zero_mad.mad().unwrap(), 0.0);
    let score = zero_mad.scorer(1.0).unwrap();
    assert_eq!(score(0.0).unwrap(), None);
    assert_eq!(score(1.0).unwrap(), None);
    assert!(zero_mad.exceeds_scaled_threshold(1.0, 3.0, 1.0).unwrap());
    assert!(!zero_mad.exceeds_scaled_threshold(0.0, 3.0, 1.0).unwrap());

    let constant = scaled_median_mad_in_place(&mut [4.0, 4.0, 4.0])
        .unwrap()
        .unwrap();
    assert!(constant.is_constant());
    assert_eq!(constant.scorer(1.0).unwrap()(4.0).unwrap(), Some(0.0));
    assert!(!constant.exceeds_scaled_threshold(4.0, 0.0, 1.0).unwrap());

    let extreme = scaled_median_mad_in_place(&mut [-1.0e308, 0.0, 1.0e308])
        .unwrap()
        .unwrap();
    assert_eq!(extreme.median(), 0.0);
    assert_eq!(extreme.mad().unwrap(), 1.0e308);
    assert_eq!(extreme.scorer(1.0).unwrap()(1.0e308).unwrap(), Some(1.0));
    assert!(!extreme.exceeds_scaled_threshold(1.0e308, 1.0, 1.0).unwrap());

    let bounds1 = quantile_bounds_sorted(&[0.0, 4.0, 8.0], 0.25, 0.75)
        .unwrap()
        .unwrap();
    assert_eq!(bounds1, (2.0, 6.0));
}

#[test]
fn rank_order_and_bucket_boundaries_match_exact_461_cases() {
    use super::{
        RankedOrder, closed_rank_bucket, count_less_and_equal, midrank_bucket, open_percentile,
    };

    // Position 15 of 23 distinct values with 22 buckets -> 15 (not 14).
    assert_eq!(closed_rank_bucket(15, 23, 22).unwrap(), 15);
    // [1, 2, 2, 3] with 2 buckets -> Features: [0,0,0,1] (3,1); Econ: [0,1,1,1] (1,3).
    let order = RankedOrder::new(&[1.0, 2.0, 2.0, 3.0]).unwrap();
    let groups: Vec<_> = order.tie_groups().collect();
    assert_eq!(groups.len(), 3);
    let mut feat_counts = [0usize; 2];
    let mut econ_counts = [0usize; 2];
    for g in &groups {
        let len = g.end - g.start;
        feat_counts[closed_rank_bucket(g.start, order.len(), 2).unwrap()] += len;
        econ_counts[midrank_bucket(g.start, g.end, order.len(), 2).unwrap()] += len;
    }
    assert_eq!(feat_counts, [3, 1]);
    assert_eq!(econ_counts, [1, 3]);

    // Signed zero normalization in count_less_and_equal & RankedOrder.
    assert_eq!(count_less_and_equal(&[-0.0, 0.0, 1.0], -0.0), (0, 2));
    assert_eq!(open_percentile(0, 1, 1), 0.5);

    // Enumerate all sorted vectors of length 2..=8 from {0, 1, 2} and q in 2..=min(n, 4).
    fn gen_non_decreasing(n: usize, min_val: usize, cur: &mut Vec<f64>, out: &mut Vec<Vec<f64>>) {
        if cur.len() == n {
            out.push(cur.clone());
            return;
        }
        for v in min_val..=2 {
            cur.push(v as f64);
            gen_non_decreasing(n, v, cur, out);
            cur.pop();
        }
    }
    let mut cases = 0usize;
    let mut differing = 0usize;
    for n in 2..=8 {
        let mut vecs = Vec::new();
        let mut cur = Vec::new();
        gen_non_decreasing(n, 0, &mut cur, &mut vecs);
        for v in vecs {
            let ranked = RankedOrder::new(&v).unwrap();
            let gs: Vec<_> = ranked.tie_groups().collect();
            for q in 2..=n.min(4) {
                cases += 1;
                let mut f_bins = vec![0usize; n];
                let mut e_bins = vec![0usize; n];
                for g in &gs {
                    let fb = closed_rank_bucket(g.start, n, q).unwrap();
                    let eb = midrank_bucket(g.start, g.end, n, q).unwrap();
                    for pos in g.start..g.end {
                        f_bins[pos] = fb;
                        e_bins[pos] = eb;
                    }
                }
                if f_bins != e_bins {
                    differing += 1;
                }
            }
        }
    }
    assert_eq!(cases, 461);
    assert_eq!(differing, 312);
}

#[test]
fn core_order_statistics_cover_prefix_multi_prob_and_tails() {
    use super::{
        empirical_upper_tail_mean, expected_shortfall, median, quantile,
        quantile_and_tail_mean_sorted, quantile_copy, quantile_sorted, quantiles_sorted,
        split_dyadic_product,
    };

    // Binary64 0.9 * 10 > 9 while 0.9.next_down() * 10 < 9.
    let s_exact = split_dyadic_product(10, 0.9).unwrap();
    assert_eq!(s_exact.whole, 9);
    assert!(s_exact.frac_num > 0);
    let s_down = split_dyadic_product(10, 0.9_f64.next_down()).unwrap();
    assert_eq!(s_down.whole, 8);
    assert!(s_down.frac_num > 0);

    // ES alone survives even when VaR underflows binary64 range.
    let tiny = f64::from_bits(1);
    assert!(quantile_copy(&[0.0, tiny], 0.25).is_err());
    assert_eq!(expected_shortfall(&[0.0, tiny], 0.75).unwrap(), 0.0);

    // Reflection symmetry between lower and upper tail means.
    let sample = [-10.0, -4.0, -4.0, 0.0, 3.0, 10.0];
    let neg_sample: Vec<f64> = sample.iter().rev().map(|&x| -x).collect();
    for p in [0.05, 0.25, 0.5, 0.75, 1.0] {
        assert_eq!(
            quantile_and_tail_mean_sorted(&sample, p).unwrap().1,
            -empirical_upper_tail_mean(&neg_sample, p).unwrap()
        );
    }

    // Multiple-probability validation and consistency with unsorted/median.
    let unsorted = [4.0, 1.0, 3.0, 2.0, 2.0];
    let mut sorted = unsorted;
    sorted.sort_by(f64::total_cmp);
    let probs = [0.0, 0.25, 0.5, 0.75, 1.0];
    let batch = quantiles_sorted(&sorted, &probs).unwrap().unwrap();
    for (&p, &q) in probs.iter().zip(&batch) {
        let mut copy = unsorted;
        assert_eq!(q, quantile(&mut copy, p).unwrap().unwrap());
        assert_eq!(q, quantile_copy(&unsorted, p).unwrap().unwrap());
        assert_eq!(q, quantile_sorted(&sorted, p).unwrap().unwrap());
    }
    assert_eq!(batch[2], median(&unsorted).unwrap().unwrap());
    assert_eq!(quantiles_sorted(&[], &probs).unwrap(), None);

    // Large n >= 600 triggers prefix selection in quantile_copy & expected_shortfall.
    let large: Vec<f64> = (0..700).rev().map(|i| i as f64 - 100.0).collect();
    let mut large_sorted = large.clone();
    large_sorted.sort_by(f64::total_cmp);
    assert_eq!(
        quantile_copy(&large, 0.05).unwrap().unwrap(),
        quantile_sorted(&large_sorted, 0.05).unwrap().unwrap()
    );
    let p95 = 1.0 - 0.95;
    let (_, tail) = quantile_and_tail_mean_sorted(&large_sorted, 0.05).unwrap();
    assert_eq!(tail, -83.0);
    let (var, es) = quantile_and_tail_mean_sorted(&large_sorted, p95).unwrap();
    assert_eq!(var, quantile_copy(&large, p95).unwrap().unwrap());
    assert_eq!(es, expected_shortfall(&large, 0.95).unwrap());

    // Extreme opposite-signed cancellation.
    let extreme = [-f64::MAX, f64::MAX];
    assert_eq!(quantile_copy(&extreme, 0.5).unwrap(), Some(0.0));
    assert_eq!(expected_shortfall(&extreme, 0.5).unwrap(), -f64::MAX);
}

#[test]
fn log_ratios_growth_and_excess_risk_match_reference_values() {
    use super::{
        ScaledRatioOutcome, downside_deviation_scaled, downside_risk_ratio, excess_risk_ratio,
    };
    use crate::math::{
        growth::{
            annualize_positive_ratio, compound_cumulative, compound_total,
            compound_total_with_status,
        },
        proportional_change, stable_log_cross_ratio, stable_positive_log_ratio,
        stable_second_growth_diff, stable_signed_log_ratio,
    };

    // Slice 18: 1e15 -> 1e15 + 1 -> 1e15 + 2
    let x0 = 1.0e15_f64;
    let x1 = x0 + 1.0;
    let x2 = x0 + 2.0;
    let r1 = stable_positive_log_ratio(x1, x0).unwrap();
    assert!((r1 - 1.0e-15).abs() < 1e-29, "r1={r1}");
    let d2 = stable_log_cross_ratio(x2, x0, x1, x1).unwrap();
    assert!((d2 + 1.0e-30).abs() < 1e-42, "d2={d2}");
    let g2 = stable_second_growth_diff(x0, x1, x2).unwrap();
    assert!((g2 + 1.0e-30).abs() < 1e-42, "g2={g2}");
    assert_eq!(proportional_change(1.0e15, 0.0).unwrap(), -1.0);
    assert_eq!(proportional_change(-5.0, -5.0).unwrap(), 0.0);
    assert!(proportional_change(0.0, 1.0).is_err());
    assert!(stable_signed_log_ratio(-2.0, 2.0).unwrap().is_none());
    assert!((stable_signed_log_ratio(-4.0, -2.0).unwrap().unwrap() - 2.0_f64.ln()).abs() < 1e-15);

    // Slice 19: compounding, cancellation, and annualization
    assert_eq!(compound_total(&[1e-17, 1e-17]).unwrap().unwrap(), 2.0e-17);
    assert!((compound_total(&[1e-8, -1e-8]).unwrap().unwrap() + 1.0e-16).abs() < 1e-30);
    let cancel_seq = [-0.1, 0.11111111111111112];
    let exact_cancel = 7.709882115452477e-19;
    let tot = compound_total(&cancel_seq).unwrap().unwrap();
    assert!((tot - exact_cancel).abs() < 1e-32, "tot={tot}");
    let cum = compound_cumulative(&cancel_seq).unwrap();
    assert!((cum[1] - exact_cancel).abs() < 1e-32);
    let wiped = compound_total_with_status(&[0.2, -1.0]).unwrap().unwrap();
    assert_eq!(wiped.total_return, -1.0);
    assert!(wiped.terminal);
    assert!(compound_total(&[-1.0, 0.1]).is_err());
    let wide_cagr = annualize_positive_ratio(1e-200, 1e200, 2.0, "cagr").unwrap();
    assert!((wide_cagr / 1.0e200 - 1.0).abs() < 1e-13);

    // Slice 20: scaled volatility & Sharpe / Sortino ratios
    let u = f64::from_bits(1);
    // u/sqrt(2) * sqrt(252) is 11.22 u. Rounding the deviation before
    // annualizing it would give 16 u instead.
    assert_eq!(
        downside_deviation_scaled(&[0.0, -u], 0.0, 15.874507866387544).unwrap(),
        Some(f64::from_bits(11))
    );

    // Fixed binary64 sample inputs and a 90-digit decimal worksheet.
    // Mean alone rounds to zero for [0, ±u], yet its risk ratio survives.
    for (history, multiplier, expected, tolerance) in [
        (
            &[0.01, -0.01, 1e-20][..],
            15.874507866387544,
            5.291502622129181e-18,
            2e-32,
        ),
        (
            &[-0.01, 0.01, -1e-20],
            15.874507866387544,
            -5.291502622129181e-18,
            2e-32,
        ),
        (&[0.0, u], 15.874507866387544, 11.224972160321824, 4e-14),
        (&[0.0, -u], 15.874507866387544, -11.224972160321824, 4e-14),
        (&[0.0, u], 1.0, std::f64::consts::FRAC_1_SQRT_2, 3e-16),
        (&[0.0, -u], 1.0, -std::f64::consts::FRAC_1_SQRT_2, 3e-16),
    ] {
        let ScaledRatioOutcome::Finite(actual) =
            excess_risk_ratio(history, 0.0, true, multiplier).unwrap()
        else {
            panic!("expected a finite quotient")
        };
        assert!((actual - expected).abs() <= tolerance, "{actual:e}");
    }
    let next_01 = 0.010000000000000002;
    let ratio = match excess_risk_ratio(&[0.01, next_01], 0.01, true, 1.0).unwrap() {
        ScaledRatioOutcome::Finite(v) => v,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert!((ratio - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-15);
    assert_eq!(
        excess_risk_ratio(&[0.0, 0.02], 0.01, true, 1.0).unwrap(),
        ScaledRatioOutcome::Finite(0.0)
    );
    assert_eq!(
        excess_risk_ratio(&[0.05, 0.05], 0.01, true, 1.0).unwrap(),
        ScaledRatioOutcome::ZeroDispersion { numerator_sign: 1 }
    );
    let dd = downside_deviation_scaled(&[-0.02, 0.02, 0.0], 0.0, 1.0)
        .unwrap()
        .unwrap();
    assert!((dd - 0.011547005383792516).abs() < 1e-16);
    assert!(matches!(
        downside_risk_ratio(&[0.02, 0.03], 0.0, 1.0).unwrap(),
        ScaledRatioOutcome::ZeroDispersion { numerator_sign: 1 }
    ));
}

/// Shifts outside the normal exponent range round once, half to even, and never
/// return negative zero. Expected values follow from the binary64 format.
#[test]
fn ldexp_extreme_shifts_round_once() {
    use super::ldexp;
    let two_pow = |biased: u64| f64::from_bits(biased << 52);
    let (two_999, two_1000) = (two_pow(1023 + 999), two_pow(1023 + 1000));
    for (x, shift, expected) in [
        (f64::from_bits(1), 1100, 67_108_864.0),
        (f64::MAX, -2098, f64::from_bits(1)),
        (1.5 * two_1000, -2074, f64::from_bits(2)),
        (two_999, -2074, 0.0),
        (-two_999, -2074, 0.0),
        (-1.0, 1024, f64::NEG_INFINITY),
    ] {
        assert_eq!(
            ldexp(x, shift).to_bits(),
            expected.to_bits(),
            "{x:e} * 2^{shift}"
        );
    }
}

#[test]
fn normal_mad_is_the_standard_normal_third_quartile() {
    let quartile = standard_normal_inv_cdf(0.75).unwrap();
    assert!((NORMAL_MAD - quartile).abs() <= f64::EPSILON);
}

#[test]
fn ordered_scratch_resets_after_an_invalid_input() {
    let mut order = RankedOrder::from_indexed([(4, -0.0), (3, 0.0), (2, -1.0)]).unwrap();
    assert_eq!(order.entries(), &[(2, -1.0), (3, 0.0), (4, 0.0)]);
    assert!(order.refill([(1, 9.0), (2, f64::NAN)]).is_err());
    assert!(order.is_empty());
    order.refill([(8, 3.0)]).unwrap();
    assert_eq!(order.entries(), &[(8, 3.0)]);
}

#[test]
fn prepared_mad_preserves_exact_midpoint_and_final_range_checks() {
    // The mathematical midpoint of 1 and 1 + 2^-51 is 1 + 2^-52.
    let mut values = [1.0000000000000004, 1.0];
    let fitted = scaled_median_mad_in_place(&mut values).unwrap().unwrap();
    assert_eq!(values, [1., 1.0000000000000004]);
    let score = fitted.scorer(0.5).unwrap();
    assert_eq!(score(1.0000000000000002).unwrap(), Some(0.));
    assert_eq!(score(1.).unwrap(), Some(-0.5));
    assert_eq!(score(1.0000000000000004).unwrap(), Some(0.5));
    assert!(score(f64::INFINITY).is_err());
    assert!(fitted.scorer(-0.5).is_err());
    assert!(fitted.scorer(f64::NAN).is_err());

    let mut tiny = [0., 5e-324];
    let extreme = scaled_median_mad_in_place(&mut tiny).unwrap().unwrap();
    let scaled = extreme.scorer(1.).unwrap();
    assert_eq!(scaled(0.).unwrap(), Some(-1.));
    assert_eq!(scaled(5e-324).unwrap(), Some(1.));
    assert!(scaled(1.).is_err());

    let mut large = [-f64::MAX, 0., f64::MAX];
    let spread = scaled_median_mad_in_place(&mut large).unwrap().unwrap();
    assert!(spread.scorer(1.).unwrap()(5e-324).is_err());
}

#[test]
fn ewma_correlation_is_scale_free_and_stays_within_one() {
    use super::EwmaCorrelation;

    let run = |pairs: &[(f64, f64)], alpha: f64| {
        let mut state = EwmaCorrelation::first(pairs[0].0, pairs[0].1).unwrap();
        for &(x, y) in &pairs[1..] {
            state = state.update(x, y, alpha).unwrap();
        }
        state.correlation()
    };
    let pairs = [(1.0, 2.0), (2.0, 1.0), (4.0, 3.0), (3.0, 5.0)];

    // pandas ewm(alpha=0.5, adjust=False).corr on these pairs.
    let plain = run(&pairs, 0.5).unwrap();
    assert!((plain - 0.417_207_743_618_246_64).abs() < 1e-15, "{plain}");

    // Powers of two leave every ratio exact, at scales where a covariance
    // overflows or vanishes.
    let (large, small) = (2_f64.powi(700), 2_f64.powi(-700));
    for (a, b) in [(large, large), (small, small), (large, small)] {
        let scaled = pairs.map(|(x, y)| (a * x, b * y));
        assert_eq!(run(&scaled, 0.5), Some(plain));
    }

    // On the smallest positive binary64 values.
    let least = f64::from_bits(1);
    let few = [(0.0, 0.0), (2.0, 2.0), (4.0, 2.0)];
    let subnormal = few.map(|(x, y)| (x * least, y * least));
    assert_eq!(run(&subnormal, 0.5), run(&few, 0.5));

    // Steps of one unit in the last place of the level.
    let high = [0.0, 1.0, 2.0, 3.0].map(|step| (1e16 + 2.0 * step, step));
    let rho = run(&high, 0.5).unwrap();
    assert!((rho - 1.0).abs() < 1e-15, "{rho}");

    // A bad first print fades, and the later data keep their precision.
    let mut faded = vec![(1e16, 0.0)];
    faded.extend((0..400).map(|i| pairs[i % 4]));
    let clean = (0..400).map(|i| pairs[i % 4]).collect::<Vec<_>>();
    let gap = run(&faded, 0.5).unwrap() - run(&clean, 0.5).unwrap();
    assert!(gap.abs() < 1e-14, "{gap}");
    let mut faded = vec![(1e200, 0.0)];
    faded.extend([(-1e-200, -1.0), (1e-200, 1.0)].repeat(1500));
    let rho = run(&faded, 0.5).unwrap();
    assert!((rho - 1.0).abs() < 1e-14, "{rho}");

    for slope in [0.3, -0.3] {
        let line = std::array::from_fn::<_, 200, _>(|i| {
            let x = f64::from((i as u32 * 37) % 101) * 0.1;
            (x, slope * x + 0.7)
        });
        let rho = run(&line, 0.03).unwrap();
        assert!(rho.abs() <= 1.0, "{rho}");
        assert!((rho - slope.signum()).abs() < 1e-13, "{rho}");
    }

    assert_eq!(run(&pairs[..1], 0.5), None, "one pair");
    assert_eq!(run(&[(1.0, 2.0), (1.0, 3.0)], 0.5), None, "a constant side");
    assert_eq!(run(&pairs, 1.0), None, "no memory");
}
