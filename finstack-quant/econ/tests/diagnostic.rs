use finstack_quant_econ::{
    AdfRegression, HalfLifeSpec, ReversionSpec, SpreadStudySpec, StationarityEvidence,
    reversion_report, spread_study,
};

const LEVELS: [f64; 32] = [
    10., 12., 13., 17., 15., 19., 22., 21., 24., 22., 20., 23., 17., 19., 15., 16., 18., 14., 12.,
    16., 19., 17., 12., 13., 15., 14., 17., 15., 18., 21., 16., 14.,
];

fn report_spec() -> ReversionSpec {
    ReversionSpec {
        lags: 1,
        bandwidth: 2,
        max_lag: 5,
        horizons: vec![2, 4],
        regression: AdfRegression::Constant,
        interval: HalfLifeSpec {
            level: 0.95,
            seed: 42,
            replications: 99,
        },
    }
}

fn close(value: f64, expected: f64) {
    assert!((value - expected).abs() < 1e-10, "{value} vs {expected}");
}

#[test]
fn stable_ar_estimates_do_not_force_a_stationarity_verdict() {
    let out = reversion_report(&LEVELS, &report_spec()).unwrap();
    assert_eq!(out.evidence, StationarityEvidence::Inconclusive);
    assert_eq!(out.current, 14.);
    // NumPy 2.5.1. OLS via polyfit(y[:-1], y[1:], 1). Divide residual
    // population variance by 1 - phi² to obtain the marginal variance.
    let fit = out.reversion.unwrap();
    close(fit.phi, 0.5856684672518563);
    close(fit.equilibrium.unwrap(), 17.150132409859413);
    close(out.stationary_std.unwrap(), 3.2253453835270514);
    close(out.z_score.unwrap(), -0.9766806451018311);
    close(out.kpss.statistic, 0.16743786003840244);
    close(out.cusum.unwrap().statistic, 1.0386064859926094);
    assert_eq!(out.break_detected, Some(false));
    assert!(out.unavailable.is_none());
    assert_eq!(out.half_life_interval.unwrap().half_life, fit.half_life);
}

#[test]
fn evidence_uses_both_critical_values_at_the_selected_coverage() {
    let mut spec = report_spec();
    spec.lags = 0;
    let result = reversion_report(&LEVELS, &spec).unwrap();
    assert_eq!(result.evidence, StationarityEvidence::LevelStationary);
    spec.interval.level = 0.99;
    spec.interval.replications = 249;
    let result = reversion_report(&LEVELS, &spec).unwrap();
    assert_eq!(result.evidence, StationarityEvidence::Inconclusive);
    spec.interval.level = 0.95;
    let conflict: [f64; 32] = std::array::from_fn(|i| LEVELS[(i * 7) % 32] + i as f64 * 0.4);
    let result = reversion_report(&conflict, &spec).unwrap();
    assert_eq!(result.evidence, StationarityEvidence::Conflicting);
    spec.regression = AdfRegression::Trend;
    let result = reversion_report(&conflict, &spec).unwrap();
    assert_eq!(result.evidence, StationarityEvidence::TrendStationary);
    assert!(result.reversion.is_none());
    assert!(result.z_score.is_none());
    assert!(result.unavailable.is_some());
}

#[test]
fn explosive_ar_has_no_stationary_statistics() {
    let levels: [f64; 32] = std::array::from_fn(|i| LEVELS[i] + (i * i) as f64);
    let report = reversion_report(&levels, &report_spec()).unwrap();
    assert_eq!(report.evidence, StationarityEvidence::Nonstationary);
    let ar = report.reversion.unwrap();
    assert!(ar.phi > 1.);
    assert!(ar.equilibrium.is_none());
    assert!(ar.half_life.is_none());
    assert!(report.half_life_interval.is_none());
    assert!(report.stationary_std.is_none());
    assert!(report.z_score.is_none());
    assert!(report.break_detected.is_none());
    assert!(report.unavailable.is_some());
}

fn pair() -> (Vec<f64>, SpreadStudySpec) {
    let data = (0..64)
        .flat_map(|i| {
            [
                2. * i as f64 + LEVELS[i % 32],
                i as f64 + ((7 * i) % 3) as f64,
            ]
        })
        .collect();
    let spec = SpreadStudySpec {
        names: vec!["y".into(), "x".into()],
        periods: (100..164).collect(),
        train_end: 131,
        report: report_spec(),
        weights: None,
    };
    (data, spec)
}

#[test]
fn future_observations_cannot_change_training_or_previous_scores() {
    let (mut data, spec) = pair();
    let study = spread_study(&data, &spec).unwrap();
    // NumPy 2.5.1. beta = polyfit(x[:32], y[:32], 1)[0].
    // z[t] = (s[t]-mean(s[:32])) / std(s[:32]), s = y - beta*x.
    close(study.weights[0], 1.);
    close(study.weights[1], -1.9463082688889137);
    close(study.training_mean, 15.696735696735693);
    close(study.training_std, 3.548408783331516);
    close(study.holdout_z_scores[31], 0.47509840782209517);
    assert_eq!(study.holdout.n_obs, 32);
    close(study.holdout.z_score.unwrap(), -0.133783480094615);
    assert!(study.johansen.is_none());
    data[126] += 10.;
    let revised = spread_study(&data, &spec).unwrap();
    assert_eq!(revised.weights, study.weights);
    assert_eq!(revised.engle_granger, study.engle_granger);
    assert_eq!(revised.training_spread, study.training_spread);
    assert_eq!(revised.holdout_z_scores[..31], study.holdout_z_scores[..31]);
    // Same training sample and NumPy standardization, final y ten units higher.
    close(revised.holdout_z_scores[31], 3.2932630023227434);
}

#[test]
fn basket_uses_the_leading_training_vector() {
    let (data, mut spec) = pair();
    spec.names.push("z".into());
    let basket: Vec<_> = data
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .flat_map(|(i, row)| [row[0], row[1], ((i * i) % 17) as f64 + 0.7 * i as f64])
        .collect();
    let study = spread_study(&basket, &spec).unwrap();
    // NumPy 2.5.1. Residualize levels L and changes D on an intercept and
    // one lag of differences. Normalize the leading eigenvector of
    // solve(L.T@L,L.T@D) @ solve(D.T@D,D.T@L) by its largest element.
    assert!(study.engle_granger.is_none());
    assert_eq!(study.johansen.unwrap().n_obs, 30);
    close(study.weights[0], -0.669088258643598);
    close(study.weights[1], 0.5094357060754361);
    close(study.weights[2], 1.);
    close(study.training_mean, -4.365445065801968);
    close(study.training_std, 5.2163484815916545);
}

#[test]
fn rejects_unaligned_samples_and_unsupported_contracts() {
    let (data, mut spec) = pair();
    assert!(spread_study(&data[1..], &spec).is_err());
    for end in [99, 100, 162, 163, i32::MAX] {
        spec.train_end = end;
        assert!(spread_study(&data, &spec).is_err());
    }
    spec.train_end = 131;
    spec.periods[35] += 1;
    assert!(spread_study(&data, &spec).is_err());
    spec.periods[35] -= 1;
    spec.report.regression = AdfRegression::Trend;
    assert!(spread_study(&data, &spec).is_err());
    spec.report.regression = AdfRegression::None;
    assert!(reversion_report(&LEVELS, &spec.report).is_err());
    spec.report.regression = AdfRegression::Constant;
    spec.report.interval.level = 0.93;
    assert!(reversion_report(&LEVELS, &spec.report).is_err());
}

#[test]
fn fixed_weights_replace_the_estimated_hedge() {
    let (data, mut spec) = pair();
    let estimated = spread_study(&data, &spec).unwrap();
    spec.weights = Some(vec![1., -2.]);
    let fixed = spread_study(&data, &spec).unwrap();
    // y = 2t + LEVELS[t % 32] and x = t + (7t mod 3), so y - 2x is
    // LEVELS[t % 32] - 2 (7t mod 3): 10, 12 - 2, 13 - 4 for t = 0, 1, 2.
    assert_eq!(fixed.weights, vec![1., -2.]);
    assert_eq!(fixed.training_spread[..3], [10., 10., 9.]);
    assert_eq!(fixed.engle_granger, estimated.engle_granger);
    for bad in [vec![1.], vec![0., -2.], vec![1., f64::NAN]] {
        spec.weights = Some(bad);
        assert!(spread_study(&data, &spec).is_err());
    }
}
