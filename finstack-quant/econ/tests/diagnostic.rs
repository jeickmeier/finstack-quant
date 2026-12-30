//! Reversion, pairs and basket diagnostics. Cases separate evidence of stationarity from
//! fitted persistence and check which observations may enter formation and scoring.

use finstack_quant_econ::{
    AdfRegression, BasketExposure, BasketSpec, BasketTurnover, HalfLifeSpec, ReversionSpec,
    SparseSearch, SparseSpec, SpreadStudySpec, StationarityEvidence, band_positions, basket_spread,
    constrained_basket, kernel_residuals, least_predictable_basket, ou_passage, ou_thresholds,
    pair_clusters, pair_distances, partial_cointegration, reversion_report, rolling_spread_scores,
    sparse_basket, spread_scores, spread_study, vine_scores,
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

#[test]
fn formation_distances_are_symmetric_and_ignore_quote_scale() {
    let names = ["a".into(), "b".into(), "c".into()];
    // Rebased paths (1,2,1), (1,1,1.5), (1,2,1). Squared Euclidean distances.
    let out = pair_distances(&[2., 4., 8., 4., 4., 16., 2., 6., 8.], &names).unwrap();
    assert_eq!(out, [[0., 1.25, 0.], [1.25, 0., 1.25], [0., 1.25, 0.]]);
    assert!(pair_distances(&[1., 0., 3., 4.], &names[..2]).is_err());
    assert!(pair_distances(&[1., 2., 3., 4.], &["a".into(), "a".into()]).is_err());
    assert!(pair_distances(&[1., 2., 3., 4., 5.], &names[..2]).is_err());
    assert!(pair_distances(&[1., 2., f64::MAX, 4.], &names[..2]).is_err());
}

const BASKET_PANEL: [f64; 36] = [
    1., 2., 4., 2., 4., 3., 3., 5., 6., 5., 2., 2., 2., 7., 8., 6., 8., 4., 9., 2., 1., 4., 8., 7.,
    3., 9., 6., 7., 3., 4., 8., 7., 3., 2., 8., 2.,
];

#[test]
fn minimum_predictability_matches_independent_var_projection() {
    // NumPy 2.5.5 offline. A and B are separately demeaned lag/current rows.
    // H = A @ lstsq(A,B)[0]. Smallest eigenvector of solve(B.T@B,H.T@H),
    // divided by its signed largest absolute element. No SVD of canonical scores.
    let data = BASKET_PANEL;
    let names = ["a".into(), "b".into(), "c".into()];
    let w = least_predictable_basket(&data, &names).unwrap();
    close(w[0], 0.8015241554693517);
    close(w[1], -0.306518611947481);
    close(w[2], 1.);
    assert!(least_predictable_basket(&data[..21], &names).is_err());
    assert!(
        least_predictable_basket(
            &[1., 1., 2., 2., 3., 3., 4., 4., 5., 5., 6., 6.],
            &names[..2]
        )
        .is_err()
    );
    // Orthogonal over a full period, both legs predicted perfectly by a rotation.
    assert!(
        least_predictable_basket(
            &[
                1., 0., 0., 1., -1., 0., 0., -1., 1., 0., 0., 1., -1., 0., 0., -1., 1., 0.
            ],
            &names[..2]
        )
        .is_err()
    );
}

#[test]
fn a_fixed_basket_can_be_scored_without_fitting_a_system() {
    // Explicit linear combination, with a redundant leg and one live observation.
    let levels = basket_spread(&[2., 1., 1., 6., 2., 2., 5., 1., 1.], &[1., -1., -1.]).unwrap();
    assert_eq!(levels, [0., 2., 3.]);
    // The two large legs exactly offset even though each product exceeds f64.
    assert_eq!(
        basket_spread(&[f64::MAX, f64::MAX, 7.], &[2., -2., 1.]).unwrap(),
        [7.]
    );
    assert_eq!(spread_scores(&levels[..2], &levels[2..]).unwrap(), [2.]);
    assert!(basket_spread(&[1., 2.], &[0., 0.]).is_err());
    assert!(basket_spread(&[1., 2., 3.], &[1., -1.]).is_err());
    assert!(spread_scores(&[2., 2.], &[1.]).is_err());
    assert!(spread_scores(&[1., 2.], &[]).is_err());
}

#[test]
fn prior_only_normalization_and_threshold_timing() {
    // Population moments (1,1), (3,1), (3,1). Frozen moments stay (1,1).
    assert_eq!(
        rolling_spread_scores(&[0., 2., 4., 2., 0.], 2).unwrap(),
        [3., -1., -3.]
    );
    assert_eq!(
        spread_scores(&[0., 2.], &[4., 2., 0.]).unwrap(),
        [3., 1., -1.]
    );
    assert!(rolling_spread_scores(&[0., 2., 2., 3.], 2).is_err());
    assert!(rolling_spread_scores(&[0., 2., 3.], usize::MAX).is_err());
    // A first extreme does not establish a crossing. Touch, hold, exit,
    // jump across both bands, then end with a position still open.
    assert_eq!(
        band_positions(&[3., 3., 1., 2., 1., 0.5, -2., -1., 3., 0., -2.], 2., 0.5).unwrap(),
        [0, 0, 0, -1, -1, 0, 1, 1, 0, 0, 1]
    );
    assert_eq!(
        band_positions(&[0., -2., 0., 2., 0.], 2., 0.).unwrap(),
        [0, 1, 0, -1, 0]
    );
    assert!(band_positions(&[1., 2.], 2., 2.).is_err());
    assert!(band_positions(&[1., f64::NAN], 2., 0.).is_err());
    assert!(band_positions(&[], 2., 0.).is_err());
}

// Independent controls from NumPy 2.5.5, recorded in PAIRS_AND_BASKETS.md.
// The external reference enumerated all 125 assignments and fitted each
// response by ordinary least squares with an explicit intercept.
fn grid_spec() -> BasketSpec {
    BasketSpec {
        names: vec!["a".into(), "b".into(), "c".into()],
        grid: vec![-2, -1, 0, 1, 2],
        gross_units: 4,
        max_net_units: 0,
        max_legs: 3,
        min_std: 0.,
        max_std: None,
        exposures: vec![],
        turnover: None,
    }
}

#[test]
fn constrained_basket_enumerates_both_directions_and_uses_every_predictor() {
    let mut spec = grid_spec();
    let out = constrained_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(out.units, [2, -2, 0]);
    assert_eq!(out.weights, [0.5, -0.5, 0.]);
    assert_eq!(out.legs, 2);
    assert_eq!(out.feasible, 12);
    assert_eq!(out.n_obs, 11);
    assert_eq!(out.net_units, 0);
    assert_eq!(out.turnover_units, None);
    close(out.lower_bound, 5.656469250114321e-05);
    close(out.predictability, 0.12572139383418712);
    close(out.spread_std, 2.0610516452281153);
    spec.grid = vec![2, 0, -1, -2, 1];
    assert_eq!(constrained_basket(&BASKET_PANEL, &spec).unwrap(), out);
    spec.max_net_units = 2;
    let net = constrained_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(net.units, [2, -1, 1]);
    assert_eq!(net.net_units, 2);
    assert_eq!(net.feasible, 24);
    close(net.predictability, 0.0731084131826354);
}

#[test]
fn constrained_basket_reoptimizes_under_joint_limits() {
    let mut spec = grid_spec();
    spec.min_std = 1.5;
    spec.max_std = Some(2.);
    spec.exposures = vec![BasketExposure {
        loadings: vec![1., 2., -1.],
        lower: 0.,
        upper: 1.,
    }];
    spec.turnover = Some(BasketTurnover {
        previous_units: vec![2, 0, -2],
        max_units: 2,
    });
    let fit = constrained_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(fit.units, [2, -1, -1]);
    assert_eq!(fit.feasible, 2);
    close(fit.predictability, 0.17622251878464326);
    close(fit.spread_std, 1.9402223609466405);
    assert_eq!(fit.turnover_units, Some(2));
    assert_eq!(fit.exposures, [0.25]);
    spec.max_legs = 2;
    let sparse = constrained_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(sparse.units, [2, 0, -2]);
    assert_eq!(sparse.feasible, 1);
    assert_eq!(sparse.exposures, [1.]);
    assert_eq!(sparse.turnover_units, Some(0));
    close(sparse.predictability, 0.27830989566275793);
    spec.max_legs = 3;
    spec.turnover = Some(BasketTurnover {
        previous_units: vec![2, 0, -2],
        max_units: 1,
    });
    assert_eq!(
        constrained_basket(&BASKET_PANEL, &spec).unwrap().units,
        [2, 0, -2]
    );
    spec.exposures[0].upper = 0.25;
    assert!(
        constrained_basket(&BASKET_PANEL, &spec)
            .unwrap_err()
            .to_string()
            .contains("No feasible")
    );
    spec.turnover = None;
    spec.exposures[0].lower = -0.25;
    spec.exposures[0].upper = -0.25;
    assert_eq!(
        constrained_basket(&BASKET_PANEL, &spec).unwrap().units,
        [-2, 1, 1]
    );
}

#[test]
fn asymmetric_grid_can_require_exact_factor_neutrality() {
    // Only the first leg has a loading equal to the average of the other two.
    // The signed grid allows one short and two longs, excluding the reverse.
    let mut spec = grid_spec();
    spec.grid = vec![-2, 0, 1];
    spec.exposures = vec![BasketExposure {
        loadings: vec![3., 4., 2.],
        lower: 0.,
        upper: 0.,
    }];
    let fit = constrained_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(fit.units, [-2, 1, 1]);
    assert_eq!(fit.exposures, [0.]);
    assert_eq!(fit.feasible, 1);
    close(fit.predictability, 0.17622251878464326);
}

#[test]
fn constrained_basket_rejects_invalid_and_empty_candidate_sets() {
    let mut spec = grid_spec();
    spec.grid = vec![-2, 0, 2, 2];
    assert!(constrained_basket(&BASKET_PANEL, &spec).is_err());
    spec.grid = vec![-1, 0, 1];
    assert!(
        constrained_basket(&BASKET_PANEL, &spec)
            .unwrap_err()
            .to_string()
            .contains("No feasible")
    );
    spec = grid_spec();
    spec.min_std = 2.1;
    assert!(constrained_basket(&BASKET_PANEL, &spec).is_err());
    spec.max_std = Some(1.);
    assert!(constrained_basket(&BASKET_PANEL, &spec).is_err());
    spec = grid_spec();
    spec.exposures = vec![BasketExposure {
        loadings: vec![1., 2.],
        lower: 0.,
        upper: 1.,
    }];
    assert!(constrained_basket(&BASKET_PANEL, &spec).is_err());
    spec = grid_spec();
    spec.turnover = Some(BasketTurnover {
        previous_units: vec![1],
        max_units: 2,
    });
    assert!(constrained_basket(&BASKET_PANEL, &spec).is_err());
    assert!(constrained_basket(&BASKET_PANEL[..21], &grid_spec()).is_err());
}

// Fixed R 4.6.1 references and independent methods are recorded in PAIRS_AND_BASKETS.md.
const PCI_X: [f64; 12] = [1., 2., 3., 5., 2., 6., 9., 4., 3., 7., 8., 2.];
const PCI_Y: [f64; 12] = [4., 3., 6., 2., 8., 4., 1., 7., 6., 4., 3., 2.];

#[test]
fn partial_fit_matches_dense_gaussian_conditioning() {
    let fit = partial_cointegration(
        &PCI_Y,
        &PCI_X,
        10,
        &[-0.5, 0., 0.5, 0.8],
        &[0., 0.25, 0.5, 0.75, 1.],
    )
    .unwrap();
    close(fit.beta, -0.8045834294976081);
    close(fit.persistence, -0.5);
    close(fit.share, 0.5);
    close(fit.log_likelihood, -17.531096394249694);
    close(fit.permanent_std, 0.9287639687809357);
    close(fit.transient_std, 0.9287639687809357);
    close(fit.transient[9], 0.42989523425109727);
    close(fit.transient[10], -0.01789792842644344);
    close(fit.transient[11], -2.557_873_216_683_739);
    close(fit.permanent[11], 6.167040075678955);
    close(fit.innovations[10], -5.8543474696253135);
    let prefix = partial_cointegration(
        &PCI_Y[..10],
        &PCI_X[..10],
        10,
        &[-0.5, 0., 0.5, 0.8],
        &[0., 0.25, 0.5, 0.75, 1.],
    )
    .unwrap();
    assert_eq!(prefix.transient, fit.transient[..10]);
    assert_eq!(prefix.permanent, fit.permanent[..10]);
    assert_eq!(prefix.beta, fit.beta);
}

#[test]
fn partial_boundary_models_and_invalid_grids() {
    let walk = partial_cointegration(&PCI_Y, &PCI_X, 10, &[0.7], &[0.]).unwrap();
    assert_eq!(walk.transient, [0.; 12]);
    close(walk.transient_std, 0.);
    close(walk.persistence, 0.);
    let stationary = partial_cointegration(
        &[1., 4., 3., 8., 9., 8., 10., 13.],
        &[1., 2., 3., 4., 5., 6., 7., 8.],
        7,
        &[0.],
        &[1.],
    )
    .unwrap();
    close(stationary.beta, 1.464285714285714);
    close(stationary.permanent_std, 0.);
    close(stationary.transient[7], 0.875);
    assert!(partial_cointegration(&PCI_X, &PCI_X, 10, &[0.], &[0.5]).is_err());
    assert!(partial_cointegration(&PCI_Y, &PCI_X, 10, &[1.], &[0.5]).is_err());
    assert!(partial_cointegration(&PCI_Y, &PCI_X, 10, &[0.], &[-0.1]).is_err());
    assert!(partial_cointegration(&PCI_Y, &PCI_X, 13, &[0.], &[1.]).is_err());
}

#[test]
fn gaussian_vine_matches_joint_conditional_law_and_pair() {
    let names = grid_spec().names;
    let fit = vine_scores(&BASKET_PANEL, &names, 8).unwrap();
    close(fit.correlations[0][0], 0.08528583976490171);
    close(fit.correlations[0][1], -0.4971453703231306);
    assert_eq!(fit.probabilities.len(), 4);
    close(fit.probabilities[0], 0.03240930771717486);
    close(fit.probabilities[1], 0.9523310919275578);
    close(fit.probabilities[3], 0.00002864147309422478);
    let pair = vine_scores(
        &[
            1., 2., 2., 4., 3., 5., 5., 2., 2., 7., 6., 8., 9., 2., 4., 8., 3., 9.,
        ],
        &names[..2],
        8,
    )
    .unwrap();
    close(pair.probabilities[0], 0.9464105506818025);
    assert!(vine_scores(&[1., 1., 2., 2., 3., 3., 4., 4.], &names[..2], 3).is_err());
    assert!(vine_scores(&BASKET_PANEL, &names, 12).is_err());
}

#[test]
fn ou_passage_and_optimal_cycle_match_independent_integrals() {
    close(ou_passage(-0.5, 1., 0., 1., 1.).unwrap(), 4.731392761083201);
    close(ou_passage(0.5, -1., 0., 1., 1.).unwrap(), 4.731392761083201);
    close(ou_passage(1., 1., 0., 1., 1.).unwrap(), 0.);
    let b = ou_thresholds(0., 1., 1., 0.5).unwrap();
    close(b.entry, -0.7786247197212174);
    close(b.exit, 0.7786247197212174);
    close(b.cycle_time, 6.871890462090074);
    close(b.reward_rate, 0.1538513230493016);
    assert!(ou_passage(1., 0., 0., 0., 1.).is_err());
    assert!(ou_passage(1., 27., 0., 1., 1.).is_err());
    assert!(ou_thresholds(0., 1., 1., 0.).is_err());
    assert!(ou_thresholds(0., 1., 1., 100.).is_err());
}

#[test]
fn sparse_path_matches_all_pair_generalized_eigenproblems() {
    let names = grid_spec().names;
    let mut spec = SparseSpec {
        names,
        max_legs: 2,
        search: SparseSearch::Forward,
    };
    let pair = sparse_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(pair.selected, ["a", "c"]);
    close(pair.weights[0], 0.7306148841409833);
    close(pair.weights[1], 0.);
    close(pair.weights[2], 1.);
    close(pair.path[0], 0.03634877357132063);
    close(pair.lower_bound, 0.00005656469250132677);
    spec.max_legs = 3;
    let all = sparse_basket(&BASKET_PANEL, &spec).unwrap();
    assert_eq!(all.selected, ["a", "c", "b"]);
    close(all.weights[0], 0.8015241554693521);
    close(all.weights[1], -0.3065186119474819);
    close(all.weights[2], 1.);
    close(all.path[1], 0.00005656469250132677);
    spec.max_legs = 1;
    assert!(sparse_basket(&BASKET_PANEL, &spec).is_err());
    spec.max_legs = 4;
    assert!(sparse_basket(&BASKET_PANEL, &spec).is_err());
}

#[test]
fn distance_clusters_preserve_links_and_chains() {
    let names = grid_spec().names;
    let groups = pair_clusters(&BASKET_PANEL, &names, 0.501).unwrap();
    close(groups.dependence[0][1], 0.3199830922139723);
    close(groups.dependence[0][2], 0.5014455372821123);
    close(groups.dependence[1][2], 0.5007393283560381);
    assert_eq!(groups.labels, [0, 1, 0]);
    assert_eq!(
        pair_clusters(&BASKET_PANEL, &names, 0.5).unwrap().labels,
        [0, 0, 0]
    );
    assert!(pair_clusters(&BASKET_PANEL, &names, f64::NAN).is_err());
    assert!(pair_clusters(&[1., 1., 2., 1., 3., 1., 4., 1.], &names[..2], 0.5).is_err());
}

#[test]
fn kernel_ridge_matches_augmented_system_on_unseen_rows() {
    let names = grid_spec().names;
    let residuals = kernel_residuals(&BASKET_PANEL, &names, 8, 1., 0.1).unwrap();
    assert_eq!(residuals.len(), 4);
    close(residuals[0], -0.9110789199625691);
    close(residuals[1], 2.294582199709977);
    close(residuals[2], 0.0655166667022824);
    close(residuals[3], -5.732742407865034);
    let first = kernel_residuals(&BASKET_PANEL[..27], &names, 8, 1., 0.1).unwrap();
    assert_eq!(first, residuals[..1]);
    assert!(kernel_residuals(&BASKET_PANEL, &names, 8, 0., 0.1).is_err());
    assert!(kernel_residuals(&BASKET_PANEL, &names, 8, 1., 0.).is_err());
    assert!(kernel_residuals(&BASKET_PANEL, &names, 12, 1., 0.1).is_err());
}
