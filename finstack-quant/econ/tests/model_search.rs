//! Variable selection checks track mandatory terms, candidate scores and influence across
//! search directions.
//! Fixed R and analytic controls documented in golden/model_search.md.

use finstack_quant_econ::{
    Covariance, ModelSearchSpec, PenaltyPathSpec, SearchCriterion, SearchMethod, model_search,
    penalty_path,
};

fn search_spec() -> ModelSearchSpec {
    serde_json::from_str(include_str!("golden/model_search.json")).unwrap()
}

fn path_spec() -> PenaltyPathSpec {
    serde_json::from_str(include_str!("golden/penalty_path.json")).unwrap()
}

fn close(value: f64, expected: f64) {
    assert!((value - expected).abs() <= 1e-10, "{value} vs {expected}");
}

#[test]
fn subset_search_keeps_forced_terms_scores_and_influence() {
    let spec = search_spec();
    let result = model_search(&spec).unwrap();
    assert_eq!(result.selected, 0);
    assert_eq!(result.forced, ["x"]);
    assert_eq!(result.history.len(), 2);
    assert!(result.history[0].accepted);
    assert!(!result.history[1].accepted);
    assert_eq!(result.history[0].columns, [0]);
    assert_eq!(result.history[1].columns, [0, 1]);
    close(result.history[0].score.unwrap(), 5.94403149387335);
    close(result.history[1].score.unwrap(), 6.238324625039504);
    assert_eq!(result.fit.names, ["intercept", "x"]);
    close(result.fit.coefficients[0], 10.);
    close(result.fit.coefficients[1], 2.);
    close(result.fit.rss, 10.);
    assert_eq!(result.vif, [1.]);
    assert!(result.fit.warnings.iter().any(|w| w.contains("unadjusted")));
    for &h in result.fit.leverage.as_ref().unwrap() {
        close(h, 0.25);
    }
    close(result.deleted_residuals[0].unwrap(), -2.);
    close(result.studentized[0].unwrap(), -1.4638501094228);
    close(result.dffits[0].unwrap(), -0.8451542547285166);
    close(result.studentized[1].unwrap(), -0.41522739926869956);
    close(result.dffits[1].unwrap(), -0.2397316507426919);
}

#[test]
fn all_search_directions_recover_the_signal_and_record_trials() {
    let mut spec = search_spec();
    spec.forced.clear();
    for method in [
        SearchMethod::BestSubset,
        SearchMethod::Forward,
        SearchMethod::Backward,
        SearchMethod::Bidirectional,
        SearchMethod::GeneralToSpecific { cutoff: 0.05 },
    ] {
        spec.method = method;
        let fit = model_search(&spec).unwrap();
        assert_eq!(fit.fit.names, ["intercept", "x"]);
        assert!(fit.history[fit.selected].accepted);
        assert_eq!(fit.history[fit.selected].columns, [0]);
        assert!(fit.history.len() > 1);
        if matches!(method, SearchMethod::GeneralToSpecific { .. }) {
            close(fit.history[0].largest_p.unwrap(), 0.3143726376470167);
            close(fit.history[1].largest_p.unwrap(), 0.004659214943993928);
        }
    }
    spec.method = SearchMethod::Backward;
    spec.linear.covariance = Covariance::Hc3;
    spec.forced = vec!["z".into()];
    let retained = model_search(&spec).unwrap();
    assert_eq!(retained.fit.names, ["intercept", "x", "z"]);
    assert!(retained.history.iter().all(|row| row.columns.contains(&1)));
}

#[test]
fn strict_and_pivoted_models_handle_aliases_and_preserve_required_columns() {
    let mut spec = search_spec();
    spec.method = SearchMethod::Fixed;
    spec.linear.names = vec!["alias".into(), "required".into()];
    spec.forced = vec!["required".into()];
    spec.x = vec![
        vec![-2., -1.],
        vec![-2., -1.],
        vec![2., 1.],
        vec![2., 1.],
        vec![-2., -1.],
        vec![-2., -1.],
        vec![2., 1.],
        vec![2., 1.],
    ];
    assert!(model_search(&spec).is_err());
    spec.omit_aliases = true;
    let result = model_search(&spec).unwrap();
    assert_eq!(result.omitted, ["alias"]);
    assert_eq!(result.fit.names, ["intercept", "required"]);
    close(result.fit.coefficients[1], 2.);
    assert!(result.fit.warnings.is_empty());
    spec.forced.push("alias".into());
    assert!(model_search(&spec).is_err());
    spec.forced = vec!["missing".into()];
    assert!(model_search(&spec).is_err());
}

#[test]
fn weighted_vif_and_influence_match_weighted_least_squares() {
    let mut spec = search_spec();
    spec.method = SearchMethod::Fixed;
    spec.linear.weights = Some(vec![1., 1., 1., 2., 2., 2., 3., 3.]);
    spec.x = vec![
        vec![-1., -2.],
        vec![-1., -1.],
        vec![1., 0.],
        vec![1., 1.],
        vec![-1., 2.],
        vec![-1., 3.],
        vec![1., 4.],
        vec![1., 5.],
    ];
    let result = model_search(&spec).unwrap();
    close(result.vif[0], 1.279673135852911);
    close(result.vif[1], 1.279673135852911);
    close(result.fit.coefficients[1], 1.4913176710929517);
    close(result.studentized[0].unwrap(), -0.4847599050391227);
    close(result.dffits[6].unwrap(), -1.39174664959297);
}

#[test]
fn unit_leverage_and_undefined_scale_are_explicit() {
    let mut spec = search_spec();
    spec.method = SearchMethod::Fixed;
    spec.linear.names = vec!["x".into()];
    spec.x = vec![vec![1.], vec![0.], vec![0.], vec![0.]];
    spec.y = vec![1., 0., 1., 2.];
    let result = model_search(&spec).unwrap();
    assert_eq!(result.deleted_residuals[0], None);
    assert_eq!(result.studentized[0], None);
    assert_eq!(result.dffits[0], None);
    spec.y = vec![1., 0., 0., 0.];
    let exact = model_search(&spec).unwrap();
    assert!(exact.studentized.iter().all(Option::is_none));
    spec.method = SearchMethod::Backward;
    assert!(model_search(&spec).is_err());
}

#[test]
fn assigned_validation_scores_adaptive_weights_and_post_ols() {
    let result = penalty_path(&path_spec()).unwrap();
    assert_eq!(result.fold_labels, [2, 7]);
    assert_eq!(result.refit_fold_ids.unwrap(), [2, 2, 2, 2, 7, 7, 7, 7]);
    let weights = result.adaptive_weights.unwrap();
    close(weights[0], 1.);
    close(weights[1], 4.);
    assert_eq!(result.fit.selected, 1);
    close(result.fit.model.intercept, 10.);
    close(result.fit.model.coefficients[0], 1.75);
    close(result.fit.model.coefficients[1], 0.);
    close(result.fit.path[0].validation_mse.unwrap(), 5.25);
    close(result.fit.path[1].validation_mse.unwrap(), 4.3125);
    close(result.fit.path[1].objective, 1.09375);
    close(result.fit.path[1].kkt_error, 0.);
    let post = result.post_ols.unwrap();
    assert_eq!(post.names, ["intercept", "x"]);
    assert_eq!(post.rows, [0, 1, 2, 3, 4, 5, 6, 7]);
    close(post.coefficients[1], 2.);
    assert!(post.warnings.iter().any(|s| s.contains("unadjusted")));
}

#[test]
fn ordered_validation_freezes_adaptive_pilot_and_scaling() {
    let mut spec = path_spec();
    spec.fold_ids = None;
    spec.data.splits.origins = vec![1];
    spec.data.splits.as_of = 1;
    for row in &mut spec.data.splits.rows[4..] {
        row.period = 1;
        row.through = 1;
        row.available = Some(1);
    }
    spec.data.x[4..].clone_from_slice(&[
        vec![Some(-3.), Some(-1.)],
        vec![Some(-3.), Some(1.)],
        vec![Some(3.), Some(-1.)],
        vec![Some(3.), Some(1.)],
    ]);
    spec.data.y[4..].copy_from_slice(&[Some(7.5), Some(8.5), Some(13.5), Some(14.5)]);
    let result = penalty_path(&spec).unwrap();
    assert_eq!(result.fit.splits.folds[0].training, [0, 1, 2, 3]);
    assert_eq!(result.fit.splits.folds[0].validation, [4, 5, 6, 7]);
    close(result.fit.path[1].fold_mse[0], 9.3125);
}

#[test]
fn training_criteria_include_ebic_model_count() {
    let mut spec = path_spec();
    spec.fold_ids = None;
    for (criterion, expected) in [
        (SearchCriterion::Aic, 6.175469723869134),
        (SearchCriterion::Bic, 6.334352807228806),
        (SearchCriterion::Hqic, 5.103867196214916),
        (SearchCriterion::Ebic { gamma: 1. }, 7.720647168348696),
    ] {
        spec.criterion = Some(criterion);
        let result = penalty_path(&spec).unwrap();
        assert_eq!(result.fit.selected, 1);
        close(result.scores.unwrap()[1], expected);
        assert_eq!(result.fit.path[1].validation_mse, None);
    }
}

#[test]
fn nonunique_lasso_is_judged_by_objective_and_kkt() {
    let mut spec = path_spec();
    spec.adaptive = None;
    spec.post_ols = false;
    spec.data.x = vec![
        vec![Some(-1.), Some(-1.)],
        vec![Some(-1.), Some(-1.)],
        vec![Some(1.), Some(1.)],
        vec![Some(1.), Some(1.)],
        vec![Some(-1.), Some(-1.)],
        vec![Some(-1.), Some(-1.)],
        vec![Some(1.), Some(1.)],
        vec![Some(1.), Some(1.)],
    ];
    let result = penalty_path(&spec).unwrap();
    close(result.fit.path[1].objective, 1.09375);
    close(result.fit.path[1].kkt_error, 0.);
}

#[test]
fn invalid_folds_criteria_and_pilot_are_rejected() {
    let mut spec = path_spec();
    spec.fold_ids = Some(vec![1; 8]);
    assert!(penalty_path(&spec).is_err());
    spec.fold_ids = Some(vec![1, 2]);
    assert!(penalty_path(&spec).is_err());
    spec.fold_ids = None;
    assert!(penalty_path(&spec).is_err());
    spec.criterion = Some(SearchCriterion::Ebic { gamma: -1. });
    assert!(penalty_path(&spec).is_err());
    spec.criterion = Some(SearchCriterion::Bic);
    spec.data.alpha = 0.;
    assert!(penalty_path(&spec).is_err());
    spec.data.alpha = 1.;
    spec.adaptive.as_mut().unwrap().floor = 0.;
    assert!(penalty_path(&spec).is_err());
}

#[test]
fn ridge_elastic_and_lasso_paths_match_independent_fit_regularized() {
    let mut spec = path_spec();
    spec.adaptive = None;
    spec.post_ols = false;
    for (alpha, x, z) in [
        (0., 1.6, 0.4),
        (0.5, 1.6666666666666667, 0.3333333333333333),
        (1., 1.75, 0.25),
    ] {
        spec.data.alpha = alpha;
        let fit = penalty_path(&spec).unwrap();
        close(fit.fit.path[1].intercept, 10.);
        close(fit.fit.path[1].coefficients[0], x);
        close(fit.fit.path[1].coefficients[1], z);
        close(fit.fit.path[1].kkt_error, 0.);
        assert!(fit.adaptive_weights.is_none());
        assert!(fit.post_ols.is_none());
    }
}

#[test]
fn held_out_and_pending_rows_never_enter_assigned_folds_or_refit() {
    let mut spec = path_spec();
    spec.fold_ids = Some(vec![9, 2, 2, 2, 7, 7, 7, 11]);
    spec.data.splits.holdouts = vec!["a".into()];
    spec.data.splits.rows[7].available = None;
    spec.data.y[0] = None;
    spec.data.y[7] = None;
    spec.adaptive = None;
    spec.data.lambdas = vec![0.25];
    spec.data.impute = true;
    spec.data.x = vec![
        vec![None, None],
        vec![Some(-1.), Some(0.)],
        vec![Some(1.), None],
        vec![Some(1.), Some(0.)],
        vec![Some(-1.), Some(0.)],
        vec![Some(-1.), None],
        vec![Some(1.), Some(0.)],
        vec![None, None],
    ];
    let result = penalty_path(&spec).unwrap();
    assert_eq!(result.fold_labels, [2, 7]);
    assert_eq!(result.refit_fold_ids.unwrap(), [2, 2, 2, 7, 7, 7]);
    assert_eq!(result.fit.splits.holdout, [0]);
    let post = result.post_ols.unwrap();
    assert_eq!(post.rows, [1, 2, 3, 4, 5, 6]);
    assert_eq!(post.names, ["intercept", "x"]);
    close(post.coefficients[0], 10.);
    close(post.coefficients[1], 1.5);
}
