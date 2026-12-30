//! Break tests compare fixed and trimmed scans and check recursive residuals against
//! one-step forecasts.
//! Fixed reference comparisons documented in reference/stability.md.

use finstack_quant_econ::{BreaksSpec, StabilitySpec, breaks, stability};

fn example() -> StabilitySpec {
    StabilitySpec {
        data: BreaksSpec {
            names: vec![],
            x: vec![vec![]; 18],
            y: vec![
                1., 2., 1., 2., 1., 2., 11., 12., 11., 12., 11., 12., 4., 5., 4., 5., 4., 5.,
            ],
            periods: (100..118).collect(),
            available: (200..218).collect(),
            as_of: 217,
            min_segment: 4,
            max_breaks: 2,
            alpha: 0.05,
            replications: 49,
            seed: 8,
        },
        known_period: Some(106),
        confidence_breaks: Some(2),
        factors: None,
    }
}

fn close(value: f64, target: f64) {
    assert!((value - target).abs() <= 1e-10, "{value} vs {target}");
}

#[test]
fn fixed_chow_and_trimmed_scans_match_r_lm() {
    let s = example();
    let result = stability(&s).unwrap();
    assert_eq!(result.fit, breaks(&s.data).unwrap());
    assert_eq!(result.terms, ["intercept"]);
    assert_eq!(
        result.scan_periods,
        [104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114]
    );
    let fixed = result.chow.unwrap();
    assert_eq!(fixed.split, 6);
    close(fixed.statistic, 17.848184818481837);
    close(fixed.p_value, 0.0006443397283717333);
    for (scan, expected) in [
        (
            &result.andrews,
            [17.848184818481837, 4.53613408633609, 6.584394319898971],
        ),
        (
            &result.score,
            [9.491419656786272, 3.117089406126422, 2.925193360819375],
        ),
        (
            &result.likelihood_ratio,
            [13.487339725403416, 3.916263501473567, 4.569663075031603],
        ),
    ] {
        assert_eq!(scan.peak_period, 106);
        assert_eq!(scan.values.len(), 11);
        close(scan.supremum.statistic, expected[0]);
        close(scan.average.statistic, expected[1]);
        close(scan.exponential.statistic, expected[2]);
        close(scan.supremum.p_value, 0.02);
        assert!(scan.supremum.critical.is_some());
    }
    close(result.score.values[7], 0.04412747938488972);
    close(result.likelihood_ratio.values[0], 6.453992752361316);
    close(result.andrews.values[10], 0.46983253039686945);
}

#[test]
fn recursive_residuals_match_rolling_one_step_forecasts() {
    let result = stability(&example()).unwrap();
    assert_eq!(result.recursive_periods.first(), Some(&101));
    assert_eq!(result.recursive_periods.last(), Some(&117));
    close(result.recursive_residuals[5], 8.795290947839238);
    close(result.recursive_residuals[11], -2.4019223070763087);
    close(result.cusum_path[10], 2.593337501242085);
    close(result.squared_path[5], 0.2460441274793848);
    close(result.squared_path[16], 1.);
    close(result.recursive_cusum.statistic, 1.1304291672080884);
    close(result.cusum_squared.statistic, 0.2983389923832245);
}

#[test]
fn profile_sets_match_all_28_admissible_partitions() {
    let result = stability(&example()).unwrap();
    assert_eq!(result.partitions.len(), 3);
    assert_eq!(result.partitions[1].periods, [106]);
    assert_eq!(result.partitions[2].periods, [106, 112]);
    close(result.partitions[0].rss, 320.5);
    close(result.partitions[1].rss, 151.5);
    close(result.partitions[2].rss, 4.5);
    close(result.partitions[2].f_statistic.unwrap(), 526.6666666666666);
    close(result.udmax, 526.6666666666666);
    close(
        result.partitions[1].p_upper_bound.unwrap(),
        0.007087737012089067,
    );
    assert!((result.partitions[2].p_upper_bound.unwrap() - 3.5689595909628766e-13).abs() < 1e-20);
    assert!((result.udmax_p_upper_bound - 1.6070236353777722e-12).abs() < 1e-20);
    let first = &result.date_sets[0];
    let second = &result.date_sets[1];
    assert_eq!(first.candidates, [104, 105, 106, 107, 108, 109, 110]);
    assert_eq!(second.candidates, [108, 109, 110, 111, 112, 113, 114]);
    assert_eq!(first.periods, [106]);
    assert_eq!(second.periods, [112]);
    for (&actual, target) in first.profile_rss.iter().zip([
        154.5,
        81.55714285714285,
        4.5,
        81.55714285714285,
        154.5,
        241.50555555555556,
        293.5,
    ]) {
        close(actual, target);
    }
    for (&actual, target) in second.profile_rss.iter().zip([
        222.1,
        172.08888888888887,
        78.,
        52.41428571428571,
        4.5,
        52.41428571428571,
        78.,
    ]) {
        close(actual, target);
    }
}

#[test]
fn retrospective_loadings_use_the_matching_dynamic_factor_vintage() {
    let archive: serde_json::Value = serde_json::from_str(include_str!(
        "../schemas/econ/1/dynamic_factor_spec.schema.json"
    ))
    .unwrap();
    let mut s = example();
    s.data.periods = (0..18).collect();
    s.data.as_of = 520;
    s.known_period = Some(9);
    s.confidence_breaks = Some(1);
    s.data.y = vec![
        0.1, 1.5, 3.6, 1.45, 1.9, -1.52, -4.25, -3.27, 0.53, -1.55, -5.02, -2.9, -1.98, 2.65, 5.4,
        4.95, -0.1, -2.02,
    ];
    s.factors = Some(serde_json::from_value(archive["examples"][0].clone()).unwrap());
    let result = stability(&s).unwrap();
    assert_eq!(result.terms, ["intercept", "factor_1"]);
    assert_eq!(result.fit.break_periods, [9]);
    let loadings = result.factor_loadings.unwrap();
    let scores = result.factor_scores.unwrap();
    // Independent stacked Gaussian EM with a different linear solver.
    assert!((scores[0][0] - 0.05066552381325726).abs() < 1e-8);
    assert!((loadings[0][0] - 2.0434327945161415).abs() < 1e-8);
    assert!((loadings[1][0] - -2.9241843772142926).abs() < 1e-8);
    assert!(result.fit.alarm.is_none());
    assert!(result.warnings.iter().any(|w| w.contains("smoothed")));
    s.data.as_of = 519;
    assert!(stability(&s).is_err());
    s.data.as_of = 520;
    s.data.periods = (1..19).collect();
    assert!(stability(&s).is_err());
}

#[test]
fn late_observations_and_unattainable_simulation_sizes_are_explicit() {
    let mut spec = example();
    spec.data.as_of = 211;
    spec.data.max_breaks = 1;
    spec.confidence_breaks = None;
    spec.data.replications = 9;
    let first = stability(&spec).unwrap();
    assert_eq!(first.periods.last(), Some(&111));
    assert_eq!(first.confidence_breaks, 1);
    assert!(first.warnings.iter().any(|w| w.contains("BIC selection")));
    assert!(first.andrews.supremum.critical.is_none());
    assert!(first.cusum_squared.critical.is_none());
    spec.data.y[12..].fill(1e20);
    assert_eq!(first, stability(&spec).unwrap());
    spec.known_period = Some(112);
    assert!(stability(&spec).is_err());
}

#[test]
fn rejects_unsupported_trimming_singular_start_and_invalid_counts() {
    let mut s = example();
    s.data.min_segment = 7;
    assert!(stability(&s).is_err());
    s.data.min_segment = 4;
    s.confidence_breaks = Some(3);
    assert!(stability(&s).is_err());
    s.confidence_breaks = Some(1);
    s.known_period = Some(101);
    assert!(stability(&s).is_err());
    s.known_period = None;
    s.data.names = vec!["trend".into()];
    s.data.x = vec![
        0., 0., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12., 13., 14., 15., 16., 17.,
    ]
    .into_iter()
    .map(|x| vec![x])
    .collect();
    assert!(stability(&s).is_err());
    let mut huge = example();
    huge.data.replications = usize::MAX;
    assert!(stability(&huge).is_err());
}

#[test]
fn stable_gaussian_design_respects_predeclared_binomial_intervals() {
    let null: Vec<Vec<f64>> =
        serde_json::from_str(include_str!("data/stability_null.json")).unwrap();
    assert_eq!(null.len(), 128);
    let mut spec = example();
    spec.data.x = vec![vec![]; 12];
    spec.data.periods = (100..112).collect();
    spec.data.available = (200..212).collect();
    spec.data.max_breaks = 1;
    spec.data.replications = 19;
    spec.data.alpha = 0.1;
    spec.confidence_breaks = Some(1);
    let mut rejected = [0; 5];
    for (seed, y) in (6900..).zip(null) {
        spec.data.seed = seed;
        spec.data.y = y;
        let f = stability(&spec).unwrap();
        for (count, test) in rejected.iter_mut().zip([
            f.andrews.supremum,
            f.score.average,
            f.likelihood_ratio.exponential,
            f.recursive_cusum,
            f.cusum_squared,
        ]) {
            if test.p_value <= 0.1 {
                *count += 1;
            }
        }
    }
    for count in rejected {
        assert!((3..=25).contains(&count), "{count} null rejections");
    }
}
