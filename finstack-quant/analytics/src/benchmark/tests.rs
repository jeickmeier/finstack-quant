use super::capture::*;
use super::regression::*;
use finstack_quant_core::dates::Date;
#[test]
fn non_finite_field_lists_match_serde_sentinels() {
    use crate::test_support::assert_non_finite_fields;
    let beta = BetaResult {
        beta: f64::NAN,
        std_err: f64::NAN,
        ci_lower: f64::NAN,
        ci_upper: f64::NAN,
        n_obs: 0,
        confidence_level: BETA_CONFIDENCE_LEVEL,
    };
    assert_non_finite_fields(&beta);
    let greeks = GreeksResult {
        alpha: f64::NAN,
        beta: f64::NAN,
        r_squared: f64::NAN,
        adjusted_r_squared: f64::NAN,
        n_obs: 0,
    };
    assert_non_finite_fields(&greeks);
}

#[test]
fn regression_results_report_the_aligned_sample_size() {
    let port = [0.020, 0.042, 0.058, 0.081, 0.099];
    let bench = [0.010, 0.020, 0.030, 0.040, 0.050];
    let fit = beta(&port, &bench).expect("fit");
    assert_eq!(fit.n_obs, 5);
    assert_eq!(fit.confidence_level, 0.95);
    // Decimal OLS with intercept and R qt(.975, 3), allowing binary64 rounding.
    assert!((fit.beta - 1.97).abs() < 1e-12);
    assert!((fit.std_err - 0.05507570547286098).abs() < 1e-12);
    assert!((fit.ci_lower - 1.7947245246069998).abs() < 1e-12);
    assert!((fit.ci_upper - 2.145275475393).abs() < 1e-12);
    let short = beta(&port[..2], &bench[..2]).expect("two pairs");
    assert_eq!(short.n_obs, 2);
    assert!((short.beta - 2.2).abs() < 1e-12);
    assert!(short.std_err.is_nan());
    assert_eq!(
        greeks(&port[..1], &bench[..1], 252.0, 0.0)
            .expect("one pair")
            .n_obs,
        1
    );
}

use time::{Duration, Month};

fn jan(day: u8) -> Date {
    Date::from_calendar_date(2025, Month::January, day).expect("valid date")
}

#[test]
fn tracking_error_zero_when_identical() {
    let r = [0.01, 0.02, -0.01, 0.03];
    let te = tracking_error(&r, &r, 252.0).expect("valid benchmark request");
    assert!(te.abs() < 1e-12);
}

#[test]
fn tracking_error_rejects_invalid_frequency() {
    for factor in [0.0, -1.0, f64::NAN] {
        assert!(tracking_error(&[0.01, 0.02], &[0.01, 0.01], factor).is_err());
    }
}

#[test]
fn information_ratio_basic() {
    let r = [0.02, 0.03, 0.01, 0.04];
    let b = [0.01, 0.01, 0.01, 0.01];
    let ir = information_ratio(&r, &b, 252.0).expect("valid benchmark request");
    // Mean active return 1.5%, sample tracking risk, 252 sessions.
    assert!((ir - 18.444511378727277).abs() < 1e-12);
}

#[test]
fn information_ratio_rejects_invalid_frequency() {
    for factor in [0.0, f64::INFINITY] {
        assert!(information_ratio(&[0.01, 0.02], &[0.01, 0.01], factor).is_err());
    }
}

#[test]
fn r_squared_perfect_correlation() {
    let r = [1.0, 2.0, 3.0, 4.0];
    let b = [2.0, 4.0, 6.0, 8.0];
    let r2 = r_squared(&r, &b).expect("valid benchmark request");
    assert!((r2 - 1.0).abs() < 1e-10);
}

#[test]
fn regression_statistics_are_nan_without_two_overlapping_observations() {
    for (returns, benchmark) in [(&[][..], &[][..]), (&[0.02][..], &[0.01][..])] {
        let beta_result = beta(returns, benchmark).expect("valid benchmark request");
        assert!(beta_result.beta.is_nan());
        assert!(beta_result.std_err.is_nan());
        assert!(beta_result.ci_lower.is_nan());
        assert!(beta_result.ci_upper.is_nan());

        assert!(
            beta(returns, benchmark)
                .map(|fit| fit.beta)
                .expect("valid benchmark request")
                .is_nan()
        );
        assert!(
            r_squared(returns, benchmark)
                .expect("valid benchmark request")
                .is_nan()
        );

        let greeks_result =
            greeks(returns, benchmark, 252.0, 0.0).expect("valid benchmark request");
        assert!(greeks_result.alpha.is_nan());
        assert!(greeks_result.beta.is_nan());
        assert!(greeks_result.r_squared.is_nan());
        assert!(greeks_result.adjusted_r_squared.is_nan());
    }
}

#[test]
fn degenerate_beta_and_greeks_json_round_trip_nan_fields() {
    let beta_result = beta(&[], &[]).expect("valid benchmark request");
    let beta_json = serde_json::to_string(&beta_result).expect("beta result should serialize");
    let beta_round_trip: BetaResult =
        serde_json::from_str(&beta_json).expect("beta result should deserialize");
    assert!(beta_round_trip.beta.is_nan());
    assert!(beta_round_trip.std_err.is_nan());
    assert!(beta_round_trip.ci_lower.is_nan());
    assert!(beta_round_trip.ci_upper.is_nan());

    let greeks_result = greeks(&[], &[], 252.0, 0.0).expect("valid benchmark request");
    let greeks_json =
        serde_json::to_string(&greeks_result).expect("greeks result should serialize");
    let greeks_round_trip: GreeksResult =
        serde_json::from_str(&greeks_json).expect("greeks result should deserialize");
    assert!(greeks_round_trip.alpha.is_nan());
    assert!(greeks_round_trip.beta.is_nan());
    assert!(greeks_round_trip.r_squared.is_nan());
    assert!(greeks_round_trip.adjusted_r_squared.is_nan());
}

#[test]
fn beta_basic() {
    let y = [0.02, 0.04, 0.06, 0.08, 0.10];
    let x = [0.01, 0.02, 0.03, 0.04, 0.05];
    let result = beta(&y, &x).expect("valid benchmark request");
    assert!((result.beta - 2.0).abs() < 1e-10);
}

#[test]
fn beta_point_estimate_supports_two_pairs_without_inference() {
    let returns = [0.03, 0.05];
    let benchmark = [0.01, 0.02];

    assert!(
        (beta(&returns, &benchmark)
            .map(|fit| fit.beta)
            .expect("valid benchmark request")
            - 2.0)
            .abs()
            < 1e-12
    );

    let result = beta(&returns, &benchmark).expect("valid benchmark request");
    assert!((result.beta - 2.0).abs() < 1e-12);
    assert!(result.std_err.is_nan());
    assert!(result.ci_lower.is_nan());
    assert!(result.ci_upper.is_nan());

    let greeks_result = greeks(&returns, &benchmark, 12.0, 0.0).expect("valid benchmark request");
    assert!((greeks_result.alpha - 0.12).abs() < 1e-12);
    assert!((greeks_result.beta - 2.0).abs() < 1e-12);
    assert!((greeks_result.r_squared - 1.0).abs() < 1e-12);
    assert!(greeks_result.adjusted_r_squared.is_nan());
}

#[test]
fn batch_regression_rejects_mismatched_or_nonfinite_observations() {
    let returns = [0.01, 0.03, 0.05, 99.0];
    let benchmark = [0.0, 0.01, 0.02];
    assert!(beta(&returns, &benchmark).is_err());
    assert!(beta(&returns, &benchmark).map(|fit| fit.beta).is_err());
    assert!(r_squared(&returns, &benchmark).is_err());
    assert!(greeks(&returns, &benchmark, 12.0, 0.0).is_err());
    assert!(beta(&[0.0, f64::NAN], &[0.0, 1.0]).is_err());
}

#[test]
fn beta_uses_t_critical_value_beyond_df_37() {
    // Signed benchmark series. OLS with 40 residual degrees of freedom,
    // two-sided interval from R qt(.975,40).
    let x = [
        -0.02, -0.019, -0.018, -0.017, -0.016, -0.015, -0.014, -0.013, -0.012, -0.011, -0.01,
        -0.009, -0.008, -0.007, -0.006, -0.005, -0.004, -0.003, -0.002, -0.001, 0.0, 0.001, 0.002,
        0.003, 0.004, 0.005, 0.006, 0.007, 0.008, 0.009, 0.01, 0.011, 0.012, 0.013, 0.014, 0.015,
        0.016, 0.017, 0.018, 0.019, 0.02, 0.021,
    ];
    let y = [
        -0.026, -0.0281, -0.0232, -0.0253, -0.0204, -0.0225, -0.0176, -0.0197, -0.0148, -0.0169,
        -0.012, -0.0141, -0.0092, -0.0113, -0.0064, -0.0085, -0.0036, -0.0057, -0.0008, -0.0029,
        0.002, -0.0001, 0.0048, 0.0027, 0.0076, 0.0055, 0.0104, 0.0083, 0.0132, 0.0111, 0.016,
        0.0139, 0.0188, 0.0167, 0.0216, 0.0195, 0.0244, 0.0223, 0.0272, 0.0251, 0.03, 0.0279,
    ];
    let fit = beta(&y, &x).unwrap();
    assert_eq!(fit.n_obs, 42);
    assert!((fit.beta - 1.3940442427680089).abs() < 1e-12);
    assert!((fit.std_err - 0.022808813684495863).abs() < 1e-12);
    assert!((fit.ci_lower - 1.3479459107481935).abs() < 1e-12);
    assert!((fit.ci_upper - 1.4401425747878245).abs() < 1e-12);
}

#[test]
fn beta_intervals_cover_the_student_t_probability_at_bucket_boundaries() {
    // Decimal OLS on the alternating-error series, using R qt(.975, n-2).
    // The absolute bound covers binary64 regression and quantile rounding.
    let sample: Vec<[f64; 2]> =
        serde_json::from_str(include_str!("../../tests/data/beta_sample.json")).unwrap();
    let (x, y): (Vec<_>, Vec<_>) = sample.into_iter().map(|[a, b]| (a, b)).unzip();
    for (n, slope, se, lower, upper) in [
        (
            40,
            1.39343339587242,
            0.024569982839978993,
            1.3436940660037495,
            1.443172725741091,
        ),
        (
            61,
            1.4,
            0.012938169334474928,
            1.3741107829607921,
            1.4258892170392077,
        ),
        (
            62,
            1.3972677595628415,
            0.012619678015073793,
            1.3720246451147682,
            1.4225108740109147,
        ),
        (
            121,
            1.4,
            0.004592718431621584,
            1.3909059588009447,
            1.4090940411990551,
        ),
        (
            122,
            1.399294497077202,
            0.004535749198881323,
            1.3903140293285088,
            1.4082749648258954,
        ),
        (
            241,
            1.4,
            0.0016270941313733095,
            1.3967947231534714,
            1.4032052768465284,
        ),
        (
            242,
            1.3998207059064596,
            0.0016169636939583158,
            1.3966354529497262,
            1.403005958863193,
        ),
        (
            1002,
            1.3999895418639186,
            0.00019132006405974026,
            1.399614107025268,
            1.4003649767025692,
        ),
    ] {
        let result = beta(&y[..n], &x[..n]).unwrap();
        assert_eq!(result.n_obs, n);
        assert!((result.beta - slope).abs() < 1e-12);
        assert!((result.std_err - se).abs() < 1e-12);
        assert!((result.ci_lower - lower).abs() < 1e-12);
        assert!((result.ci_upper - upper).abs() < 1e-12);
    }
}

#[test]
fn greeks_basic() {
    let r = [0.01, 0.02, 0.03, 0.04, 0.05];
    let b = [0.005, 0.01, 0.015, 0.02, 0.025];
    let g = greeks(&r, &b, 252.0, 0.0).expect("valid benchmark request");
    assert!((g.beta - 2.0).abs() < 1e-10);
}

#[test]
fn greeks_reports_adjusted_r_squared() {
    let r = [0.011, 0.018, 0.031, 0.039, 0.052, 0.061];
    let b = [0.005, 0.010, 0.015, 0.020, 0.025, 0.030];
    let g = greeks(&r, &b, 252.0, 0.0).expect("valid benchmark request");
    // Univariate OLS, six observations and four residual degrees of freedom.
    assert!((g.r_squared - 0.9946786737617683).abs() < 1e-12);
    assert!((g.adjusted_r_squared - 0.9933483422022105).abs() < 1e-12);
    assert!(g.adjusted_r_squared <= g.r_squared);
}

#[test]
fn greeks_alpha_is_annualized_jensen_alpha() {
    let ann_factor = 12.0;
    let risk_free_rate = 0.12;
    let b = [-0.02, -0.01, 0.0, 0.01, 0.02, 0.03];
    let r = [-0.031, -0.015, 0.001, 0.017, 0.033, 0.049];

    let zero_rf = greeks(&r, &b, ann_factor, 0.0).expect("valid benchmark request");
    let nonzero_rf = greeks(&r, &b, ann_factor, risk_free_rate).expect("valid benchmark request");
    // Excess-return regressions with effective monthly cash and annualized intercepts.
    assert!((zero_rf.beta - 1.6).abs() < 1e-12);
    assert!((zero_rf.alpha - 0.012).abs() < 1e-12);
    assert!((nonzero_rf.beta - 1.6).abs() < 1e-12);
    assert!((nonzero_rf.alpha - 0.08031930912899742).abs() < 1e-12);
}

#[test]
fn rolling_greeks_basic() {
    let r: Vec<f64> = (0..20).map(|i| (i as f64 + 1.0) * 0.001).collect();
    let b: Vec<f64> = (0..20).map(|i| i as f64 * 0.0005).collect();
    let dates: Vec<Date> = (1..=20).map(jan).collect();
    let rg = rolling_greeks(&r, &b, &dates, 5, 252.0, 0.0).expect("valid benchmark request");
    assert_eq!(rg.betas.len(), 16);
    assert_eq!(rg.alphas.len(), 16);
    assert_eq!(rg.dates, dates[4..]);
    for i in 0..16 {
        assert!((rg.alphas[i] - 0.252).abs() < 1e-12);
        assert!((rg.betas[i] - 2.0).abs() < 1e-12);
    }
}

#[test]
fn rolling_greeks_alpha_is_annualized_jensen_alpha() {
    let ann_factor = 12.0;
    let risk_free_rate = 0.12;
    let b = [
        -0.03, -0.024, -0.018, -0.012, -0.006, 0.0, 0.006, 0.012, 0.018, 0.024, 0.03, 0.036,
    ];
    let r = [
        -0.04, -0.0316, -0.0232, -0.0148, -0.0064, 0.002, 0.0104, 0.0188, 0.0272, 0.0356, 0.044,
        0.0524,
    ];
    let dates: Vec<Date> = (1..=12).map(jan).collect();

    let zero_rf =
        rolling_greeks(&r, &b, &dates, 6, ann_factor, 0.0).expect("valid benchmark request");
    let nonzero_rf = rolling_greeks(&r, &b, &dates, 6, ann_factor, risk_free_rate)
        .expect("valid benchmark request");
    // Annualized six-month OLS intercepts, zero and 12% effective annual cash.
    for (result, alpha) in [(&zero_rf, 0.024), (&nonzero_rf, 0.06954620608599828)] {
        assert_eq!(result.dates.len(), 7);
        assert_eq!(result.alphas.len(), 7);
        assert_eq!(result.betas.len(), 7);
        assert_eq!(result.dates, dates[5..]);
        for i in 0..7 {
            assert!((result.betas[i] - 1.4).abs() < 1e-12);
            assert!((result.alphas[i] - alpha).abs() < 1e-12);
        }
    }
}

#[test]
fn rolling_greeks_emits_nan_when_benchmark_window_is_constant() {
    // Use exactly-representable benchmark values (0.5) so the OLS denominator
    // collapses to a true zero rather than floating-point noise.
    let window = 5;
    let r: Vec<f64> = (0..20).map(|i| (i as f64 + 1.0) * 0.001).collect();
    let b: Vec<f64> = vec![0.5_f64; 20];
    let dates: Vec<Date> = (1..=20).map(jan).collect();
    let rg = rolling_greeks(&r, &b, &dates, window, 252.0, 0.0).expect("valid benchmark request");
    assert_eq!(rg.dates.len(), 16);
    assert_eq!(rg.alphas.len(), 16);
    assert_eq!(rg.betas.len(), 16);
    assert_eq!(rg.dates, dates[window - 1..]);
    assert!(
        rg.alphas.iter().all(|a| a.is_nan()),
        "constant benchmark window must surface as NaN alpha rather than a plausible 0"
    );
    assert!(
        rg.betas.iter().all(|b| b.is_nan()),
        "constant benchmark window must surface as NaN beta rather than a plausible 0"
    );
}

#[test]
fn rolling_greeks_rejects_nonfinite_history_before_window_selection() {
    let mut portfolio = vec![0.01; 30];
    portfolio[7] = f64::NAN;
    let benchmark: Vec<f64> = (0..30).map(|i| i as f64 * 0.001).collect();
    let dates: Vec<Date> = (1..=30).map(jan).collect();
    assert!(rolling_greeks(&portfolio, &benchmark, &dates, 5, 252.0, 0.0).is_err());
}

#[test]
fn batch_beta_functions_report_nan_for_zero_variance_benchmark() {
    let r: Vec<f64> = (0..10).map(|i| (i as f64 + 1.0) * 0.001).collect();
    let b = vec![0.5_f64; 10];

    assert!(
        beta(&r, &b)
            .map(|fit| fit.beta)
            .expect("valid benchmark request")
            .is_nan()
    );
    assert!(r_squared(&r, &b).expect("valid benchmark request").is_nan());

    let g = greeks(&r, &b, 252.0, 0.0).expect("valid benchmark request");
    assert!(g.beta.is_nan());
    assert!(g.alpha.is_nan());
    assert!(g.r_squared.is_nan());
    assert!(g.adjusted_r_squared.is_nan());

    let result = beta(&r, &b).expect("valid benchmark request");
    assert!(result.beta.is_nan());
    assert!(result.std_err.is_nan());
    assert!(result.ci_lower.is_nan());
    assert!(result.ci_upper.is_nan());

    assert!(treynor_from_returns(&r, &b, 0.02, 1.0).unwrap().is_nan());
}

#[test]
fn rolling_greeks_matches_independent_decimal_ols_on_long_series() {
    // 64-point centered least squares in 70-digit Decimal on the exact binary64
    // inputs. Annualize the intercept by 252. The first 63 rows have no estimate.
    // CSV preserves each input bit through Rust's round-trip decimal parser.
    let rows: Vec<Vec<&str>> = include_str!("../../tests/data/rolling_ols.csv")
        .lines()
        .skip(1)
        .map(|s| s.split(',').collect())
        .collect();
    assert_eq!(rows.len(), 353);
    let dates: Vec<Date> = (0..353).map(|i| jan(1) + Duration::days(i)).collect();
    for (x, y, alpha, beta, alpha_abs, beta_abs) in
        [(0, 1, 4, 5, 0.00013, 1e-12), (2, 3, 6, 7, 1e-10, 1e-10)]
    {
        let col = |idx: usize| {
            rows.iter()
                .map(|row| row[idx].parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        };
        let result = rolling_greeks(&col(y), &col(x), &dates, 64, 252.0, 0.0).unwrap();
        assert_eq!(result.dates, dates[63..]);
        assert_eq!(result.alphas.len(), 290);
        assert_eq!(result.betas.len(), 290);
        for (i, row) in rows[63..].iter().enumerate() {
            let a = row[alpha].parse::<f64>().unwrap();
            let b = row[beta].parse::<f64>().unwrap();
            // For the level series, 1e-12 slope error at 500k propagates to
            // 0.000126 annualized intercept error. The spike windows need a
            // separate roundoff allowance at the two billion-unit shocks.
            let (atol, btol) = if x == 2 && i < 4 {
                (1e-3, 1e-6)
            } else {
                (alpha_abs, beta_abs)
            };
            assert!((result.alphas[i] - a).abs() < atol, "alpha, window {i}");
            assert!((result.betas[i] - b).abs() < btol, "beta, window {i}");
        }
    }
}

#[test]
fn capture_ratio_hand_calc() {
    // up/down = 2.0/0.5 = 4.0
    let r = [0.10, -0.05];
    let b = [0.05, -0.10];
    let up = up_capture(&r, &b, 1.0).expect("up capture");
    let down = down_capture(&r, &b, 1.0).expect("down capture");
    assert!((up - 2.0).abs() < 1e-12);
    assert!((down - 0.5).abs() < 1e-12);
    let cr = capture_ratio(&r, &b, 1.0).expect("valid benchmark request");
    assert!((cr - 4.0).abs() < 1e-12);
}

#[test]
fn up_capture_multiple_periods() {
    // r = [0.04, −0.01, 0.06], b = [0.02, −0.03, 0.03]
    // Up periods: indices 0, 2 (b[0]=0.02≥0, b[2]=0.03≥0)
    // port geometric return = sqrt((1.04)(1.06)) − 1
    // bench geometric return = sqrt((1.02)(1.03)) − 1
    let r = [0.04, -0.01, 0.06];
    let b = [0.02, -0.03, 0.03];
    let uc = up_capture(&r, &b, 1.0).expect("valid benchmark request");
    let expected = 1.9990703569742185;
    assert!((uc - expected).abs() < 1e-12);
}

#[test]
fn up_capture_uses_empyrical_style_annualized_subset_return() {
    let r = vec![0.02; 36];
    let b = vec![0.015; 36];
    let uc = up_capture(&r, &b, 12.0).expect("valid benchmark request");
    assert!((uc - 1.371_251_926_947_35).abs() < 1e-12);
}

#[test]
fn up_capture_uses_geometric_subset_returns() {
    let r = [1.0, 0.0, -0.4];
    let b = [0.5, 0.5, -0.1];
    let uc = up_capture(&r, &b, 1.0).expect("valid benchmark request");
    let expected = 0.8284271247461901;
    assert!((uc - expected).abs() < 1e-12);
}

#[test]
fn down_capture_defensive_portfolio() {
    // Portfolio loses less than benchmark → down < 1.0 (desirable)
    let r = [0.04, -0.01, 0.06];
    let b = [0.02, -0.03, 0.03];
    let down = down_capture(&r, &b, 1.0).expect("valid benchmark request");
    // Down periods: index 1. port_prod=0.99, bench_prod=0.97
    let expected = 0.3333333333333333;
    assert!((down - expected).abs() < 1e-12);
    assert!(down < 1.0);
}

#[test]
fn down_capture_uses_geometric_subset_returns() {
    let r = [-0.25, 0.0, 0.1];
    let b = [-0.5, -0.5, 0.1];
    let down = down_capture(&r, &b, 1.0).expect("valid benchmark request");
    let expected = 0.2679491924311227;
    assert!((down - expected).abs() < 1e-12);
}

#[test]
fn up_capture_no_up_periods() {
    assert!(
        up_capture(&[0.01, 0.02], &[-0.01, -0.02], 1.0)
            .unwrap()
            .is_nan()
    );
}

#[test]
fn down_capture_no_down_periods() {
    assert!(
        down_capture(&[0.01, 0.02], &[0.01, 0.02], 1.0)
            .unwrap()
            .is_nan()
    );
}

#[test]
fn capture_ratio_perfect_tracking() {
    // Portfolio = benchmark → up_capture=1, down_capture=1, ratio=1
    let r = [0.02, -0.03, 0.01, -0.01];
    let cr = capture_ratio(&r, &r, 1.0).expect("valid benchmark request");
    assert!((cr - 1.0).abs() < 1e-12);
}

#[test]
fn batting_average_hand_calc() {
    // r = [0.02, 0.01, 0.03, -0.01], b = [0.01, 0.02, 0.01, 0.00]
    // Wins: r[0]>b[0] (0.02>0.01), r[2]>b[2] (0.03>0.01) → 2/4 = 0.5
    let r = [0.02, 0.01, 0.03, -0.01];
    let b = [0.01, 0.02, 0.01, 0.00];
    assert!((batting_average(&r, &b).expect("valid benchmark request") - 0.5).abs() < 1e-12);
}

#[test]
fn batting_average_all_wins() {
    let r = [0.05, 0.03, 0.04];
    let b = [0.01, 0.01, 0.01];
    assert!((batting_average(&r, &b).expect("valid benchmark request") - 1.0).abs() < 1e-12);
}

#[test]
fn batting_average_empty() {
    assert!(batting_average(&[], &[]).unwrap().is_nan());
}

#[test]
fn treynor_hand_calc() {
    let t = treynor_from_returns(&[0.088, 0.1, 0.112], &[-0.01, 0.0, 0.01], 0.02, 1.0).unwrap();
    assert!((t - 0.06666666666666667).abs() < 1e-14);
}

#[test]
fn treynor_zero_beta() {
    let b = [-0.01, 0.0, 0.01];
    assert_eq!(
        treynor_from_returns(&[0.1; 3], &b, 0.02, 1.0).unwrap(),
        f64::INFINITY
    );
    assert_eq!(
        treynor_from_returns(&[0.01; 3], &b, 0.02, 1.0).unwrap(),
        f64::NEG_INFINITY
    );
    assert!(
        treynor_from_returns(&[0.02; 3], &b, 0.02, 1.0)
            .unwrap()
            .is_nan()
    );
}

#[test]
fn treynor_negative_beta() {
    let t = treynor_from_returns(&[0.105, 0.1, 0.095], &[-0.01, 0.0, 0.01], 0.02, 1.0).unwrap();
    assert!((t + 0.16).abs() < 1e-14);
}

#[test]
fn m_squared_hand_calc() {
    let m2 = m_squared_from_returns(&[-0.08, 0.12, 0.32], &[-0.15, 0.0, 0.15], 0.02, 1.0)
        .expect("valid benchmark request");
    assert!((m2 - 0.095).abs() < 1e-12);
}

#[test]
fn m_squared_zero_vol() {
    assert!(
        m_squared_from_returns(&[0.1, 0.1, 0.1], &[-0.15, 0.0, 0.15], 0.02, 1.0)
            .unwrap()
            .is_nan()
    );
    assert!(
        (m_squared_from_returns(&[-0.08, 0.12, 0.32], &[0.0, 0.0, 0.0], 0.02, 1.0).unwrap() - 0.02)
            .abs()
            < 1e-14
    );
}

#[test]
fn jensen_and_sharpe_agree_on_rf_when_beta_is_zero() {
    let mu = 0.0004_f64;
    let ann_factor = 252.0;
    let rf_annual = 0.02;
    let rf_period = crate::returns::periodic_risk_free_rate(rf_annual, ann_factor).expect("cash");
    // Daily equivalent of 2% effective annual cash, sample volatility.
    assert!((rf_period - 7.858494198471285e-05).abs() < 1e-16);
    // Independent single-rounding control from risk_v2 daily_positive.
    assert_eq!(rf_period.to_bits(), 0x3f14_99bf_05eb_d23c);
    let alpha = jensen_alpha(mu, 0.001, 0.0, ann_factor, rf_period);
    let sharpe = crate::sharpe(&[0.0002, 0.0006], rf_annual, ann_factor).unwrap();
    assert!((alpha - 0.08099659461985237).abs() < 1e-12);
    assert!(finstack_quant_test_utils::assert::matches_risk(
        sharpe,
        18.03937539064911
    ));
}
#[test]
fn scaled_ols_and_rolling_keep_tiny_identifiable_variation() {
    let b = [0.0, 1e-200, 2e-200];
    let p = [0.0, 2e-200, 4e-200];
    let estimate = beta(&p, &b).expect("tiny fit");
    assert!((estimate.beta - 2.0).abs() < 1e-14);
    let rolling = rolling_greeks(&p, &b, &[jan(1), jan(2), jan(3)], 2, 12.0, 0.0).expect("rolling");
    assert_eq!(rolling.dates, [jan(2), jan(3)]);
    assert_eq!(rolling.betas.len(), 2);
    assert_eq!(rolling.alphas.len(), 2);
    assert!(rolling.betas.iter().all(|x| (*x - 2.0).abs() < 1e-14));
    assert!(rolling.alphas.iter().all(|x| x.abs() < 1e-212));
}

#[test]
fn strict_capture_ignores_neutral_and_cancels_explosive_growth() {
    let p = [0.02, 0.75];
    let b = [0.01, 0.0];
    let capture = up_capture(&p, &b, 12.0).expect("strict capture");
    let expected = 2.115054057416129;
    assert!((capture - expected).abs() < 1e-12);
    let explosive = [100.0, 200.0];
    assert_eq!(
        up_capture(&explosive, &explosive, 1e300).expect("cancel equal growth"),
        1.0
    );
    assert!(
        capture_ratio(&[0.02, 0.0], &[0.01, -0.01], 12.0)
            .expect("zero down")
            .is_nan()
    );
}

#[test]
fn sample_risk_and_zero_risk_are_distinct() {
    assert!(
        tracking_error(&[0.1], &[0.1], 12.0)
            .expect("singleton")
            .is_nan()
    );
    assert_eq!(
        tracking_error(&[0.1, 0.1], &[0.0, 0.0], 12.0).expect("constant"),
        0.0
    );
    assert!(
        information_ratio(&[0.0, 0.0], &[0.0, 0.0], 12.0)
            .expect("zero reward risk")
            .is_nan()
    );
    let tiny = treynor_from_returns(&[1.0, 2.0, 3.0], &[1e-310, 2e-310, 3e-310], 0.0, 1.0).unwrap();
    assert!((tiny - 2e-310).abs() < 1e-322);
}

#[test]
fn rolling_greeks_roundtrip_preserves_undefined_and_rejects_invalid_state() {
    let result = rolling_greeks(&[0.1, 0.2], &[0.1, 0.2], &[jan(1), jan(2)], 1, 12.0, 0.0)
        .expect("one point windows");
    let json = serde_json::to_value(&result).expect("wire");
    assert_eq!(json["alphas"][0], "nan");
    let restored: RollingGreeks = serde_json::from_value(json.clone()).expect("restore");
    assert!(restored.alphas.iter().all(|x| x.is_nan()));
    for key in ["alphas", "betas"] {
        let mut invalid = json.clone();
        invalid[key][0] = serde_json::json!(0.0);
        assert!(serde_json::from_value::<RollingGreeks>(invalid).is_err());
    }
    let mut invalid = json.clone();
    invalid["alphas"] = serde_json::json!(["nan"]);
    assert!(serde_json::from_value::<RollingGreeks>(invalid).is_err());
    let mut invalid = json;
    invalid["dates"] = serde_json::json!(["2025-01-02", "2025-01-01"]);
    assert!(serde_json::from_value::<RollingGreeks>(invalid).is_err());
}
#[test]
fn noisy_ols_matches_exact_rational_reference() {
    // Exact decimal rational arithmetic: beta=199/100, intercept=1/2000,
    // SSE=67/10^7, SST=9917/2500000 and SE(beta)^2=67/30000.
    let p = [0.020, 0.041, 0.059, 0.082, 0.099];
    let b = [0.010, 0.020, 0.030, 0.040, 0.050];
    let estimate = beta(&p, &b).expect("fit");
    assert!((estimate.beta - 1.99).abs() < 1e-14);
    assert!((estimate.beta - 1.99).abs() < 1e-14);
    assert!((estimate.std_err - 0.04725815626252612).abs() < 1e-14);
    assert!((estimate.ci_lower - 1.8396034552078036).abs() < 1e-12);
    assert!((estimate.ci_upper - 2.140396544792196).abs() < 1e-12);

    let point = greeks(&p, &b, 12.0, 0.0).expect("point fit");
    assert!((point.alpha - 0.006).abs() < 1e-14);
    assert!((point.r_squared - 0.9983109811434909).abs() < 1e-14);
}

#[test]
fn requested_r_squared_and_ratios_avoid_unrequested_overflows() {
    assert!(
        (r_squared(&[0.0, 1e300, 2e300], &[0.0, 1e-300, 2e-300]).expect("r squared") - 1.0).abs()
            < 1e-14
    );
    let p = [0.0, 1e300, 2e300];
    let b = [0.0, 1.0, 2.0];
    assert!((treynor_from_returns(&p, &b, 0.0, 1e100).expect("Treynor") - 1e100).abs() < 1e88);
    assert_eq!(
        m_squared_from_returns(&p, &[0.0, 0.0, 0.0], 0.0, 1e100).expect("cash target"),
        0.0
    );
}

#[test]
fn rolling_reconstructs_covariance_product_underflow() {
    let b = [0.0, 1e-100, 2e-100];
    let p = [0.0, 1e-250, 2e-250];
    let result =
        rolling_greeks(&p, &b, &[jan(1), jan(2), jan(3)], 3, 1.0, 0.0).expect("scaled rolling");
    assert!((result.betas[0] - 1e-150).abs() < 1e-162);
}
#[test]
fn tiny_capture_ratios_do_not_require_representable_component_growth() {
    let tiny = f64::from_bits(1);
    assert_eq!(up_capture(&[tiny, tiny], &[tiny, tiny], 1.0).unwrap(), 1.0);
    assert_eq!(up_capture(&[1e-200], &[1e-200], 1e-200).unwrap(), 1.0);
    assert_eq!(
        up_capture(&[tiny, tiny, tiny], &[tiny, tiny, tiny], tiny).unwrap(),
        1.0
    );
}

#[test]
fn exact_active_rebuild_retains_variation_beneath_large_differences() {
    let risk = tracking_error(&[1e308, 1e308], &[1.0, 2.0], 1.0).unwrap();
    assert!((risk - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-14);
}

#[test]
fn exact_treynor_avoids_unrequested_unrepresentable_beta() {
    let ratio =
        treynor_from_returns(&[1.0, 2.0, 3.0], &[1e-310, 2e-310, 3e-310], 0.0, 1.0).unwrap();
    assert!((ratio - 2e-310).abs() < 1e-322);
}

#[test]
fn exact_slope_and_alpha_recover_cancelled_cross_scale_terms() {
    let p = [1e308, 0.0, 1.0];
    let b = [0.0, 1.0, -1.0];
    let result = fit(&p, &b, FitDetail::SlopeOnly).unwrap();
    assert_eq!(result.beta, -0.5);
    let point = greeks(&p, &b, 1.0, 0.0).unwrap_err();
    // The nonzero R squared is below binary64 range, an explicit failure.
    assert!(point.to_string().contains("range"));
}
#[test]
fn exact_uncertainty_preserves_tiny_nonzero_residuals() {
    let p = [0.0, 1.0, 2.0, 1e-300];
    let b = [0.0, 1.0, 2.0, 0.0];
    let result = beta(&p, &b).unwrap();
    assert!((result.beta - 1.0).abs() < 1e-14);
    assert!(result.std_err > 0.0);
    assert!(result.std_err < 1e-299);
}

#[test]
fn regression_json_rejects_states_the_estimator_cannot_produce() {
    use serde_json::{Value, from_value, json, to_value};
    let port = [0.020, 0.042, 0.058, 0.081, 0.099];
    let bench = [0.010, 0.020, 0.030, 0.040, 0.050];
    let with = |state: &Value, changes: &[(&str, Value)]| {
        let mut state = state.clone();
        for (key, value) in changes {
            state[*key] = value.clone();
        }
        state
    };
    let nan = json!("nan");
    let fitted = to_value(beta(&port, &bench).unwrap()).unwrap();
    for changes in [
        &[("std_err", json!(-1.0))][..],
        &[("ci_lower", json!(5.0)), ("ci_upper", json!(-5.0))],
        &[("ci_lower", json!(1.99))],
        &[("ci_upper", json!("inf"))],
        &[("std_err", nan.clone())],
        &[("beta", nan.clone())],
        &[("n_obs", json!(2))],
        &[("confidence_level", json!(0.9))],
        &[("confidence_level", json!(7.0))],
    ] {
        assert!(from_value::<BetaResult>(with(&fitted, changes)).is_err());
    }
    let fitted = to_value(greeks(&port, &bench, 252.0, 0.0).unwrap()).unwrap();
    for changes in [
        &[("r_squared", json!(3.0))][..],
        &[("r_squared", json!(-0.1))],
        &[("adjusted_r_squared", json!(1.5))],
        &[("adjusted_r_squared", nan.clone())],
        &[("alpha", nan)],
        &[("beta", json!("inf"))],
        &[("n_obs", json!(1))],
    ] {
        assert!(from_value::<GreeksResult>(with(&fitted, changes)).is_err());
    }
    // Every availability state the estimators report restores unchanged:
    // empty, one pair, two pairs, constant benchmark and constant response.
    let flat = [0.01; 5];
    for (p, b) in [
        (&port[..0], &bench[..0]),
        (&port[..1], &bench[..1]),
        (&port[..2], &bench[..2]),
        (&port[..], &bench[..]),
        (&port[..], &flat[..]),
        (&flat[..], &bench[..]),
        (&bench[..], &bench[..]),
    ] {
        let state = to_value(beta(p, b).unwrap()).unwrap();
        let restored: BetaResult = from_value(state.clone()).unwrap();
        assert_eq!(to_value(restored).unwrap(), state);
        let state = to_value(greeks(p, b, 252.0, 0.02).unwrap()).unwrap();
        let restored: GreeksResult = from_value(state.clone()).unwrap();
        assert_eq!(to_value(restored).unwrap(), state);
    }
}
