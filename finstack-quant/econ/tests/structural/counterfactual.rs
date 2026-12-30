//! Counterfactual path tests check signed intervals, binding instrument floors and period
//! discount weights.
//! Analytical controls for the dated projection in reference/counterfactual.md.
use finstack_quant_econ::{
    CounterfactualSpec, ModelEquation, ModelOp::*, ModelSpec, ModelVariable, PolicySource,
    PolicySpec, counterfactual, solve_policy,
};
use serde_json::{Value, json};

fn request(fields: Value) -> CounterfactualSpec {
    let mut data = json!({"decision":0,"vintage":0,"dates":[1,2],"outcomes":["x"],
        "instruments":["rate"],"units":["pp"],"baseline":[1,2],"responses":[[1],[1]]});
    for (key, value) in fields.as_object().unwrap() {
        data[key] = value.clone();
    }
    serde_json::from_value(data).unwrap()
}
fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() < 2e-9, "{a} differs from {b}");
    }
}

#[test]
fn optimal_perturbation_and_signed_interval() {
    let spec = request(
        json!({"interval":{"lower":[[0.5],[0.75]],"upper":[[1.5],[2]]},
        "comparison":[[1,1],[1,0]]}),
    );
    let f = counterfactual(&spec).unwrap();
    close(&f.shifts, &[-1.5]);
    close(&f.path, &[-0.5, 0.5]);
    close(
        &[f.baseline_loss, f.loss, f.spanning_error.unwrap()],
        &[5., 0.5, 0.5],
    );
    close(&f.lower.unwrap(), &[-1.25, -1.]);
    close(&f.upper.unwrap(), &[0.25, 0.875]);
    assert_eq!(f.rank, 1);
    assert!(!f.exact);
}

#[test]
fn binding_floor_and_discount_weights() {
    let f = counterfactual(&request(json!({"lower":[-1]}))).unwrap();
    close(&f.shifts, &[-1.]);
    close(&[f.loss], &[1.]);
    assert_eq!(f.active_lower, [0]);
    let f = counterfactual(&request(json!({"dates":[2,1],"baseline":[2,1],
        "loss":{"discount":0.5,"weights":[[2,0],[0,1]]}})))
    .unwrap();
    close(&f.shifts, &[-1.5]);
    close(&f.path, &[0.5, -0.5]);
}

#[test]
fn exact_and_approximate_rules() {
    let unchanged = counterfactual(&request(json!({"rule":{"outcomes":[[1,0],[0,1]],
        "rhs":[1,2],"exact":true}})))
    .unwrap();
    close(&unchanged.shifts, &[0.]);
    close(&unchanged.path, &[1., 2.]);
    assert!(unchanged.exact);
    let mut spec = request(json!({"rule":{"outcomes":[[1,0],[0,1]],"rhs":[0,0],"exact":false}}));
    let approx = counterfactual(&spec).unwrap();
    assert!(!approx.exact);
    close(&approx.errors, &[-0.5, 0.5]);
    spec.rule.as_mut().unwrap().exact = true;
    assert!(counterfactual(&spec).is_err());
}

fn forward_model(loading: f64) -> PolicySource {
    let model = ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .shock("e")
        .equation(ModelEquation {
            label: "forward".into(),
            residual: vec![
                Current("x".into()),
                Constant(loading),
                Mul,
                Lead("x".into()),
                Constant(0.5),
                Mul,
                Sub,
                Shock("e".into()),
                Sub,
            ],
            ..Default::default()
        });
    let graph = solve_policy(&PolicySpec::new(model)).unwrap();
    PolicySource::Policy {
        fit: Box::new(graph),
        shocks: vec!["e".into(), "e".into()],
    }
}

#[test]
fn news_rule_matches_direct_structural_resolve() {
    let mut spec = request(json!({"instruments":["spot","news"],"units":["pp","pp"],
        "implementation":[1,2],"responses":[],"rule":{"outcomes":[[1,0],[0,1]],
        "direct":[[1,0],[0,1]],"rhs":[0,0],"exact":true}}));
    spec.source = Some(forward_model(1.));
    let f = counterfactual(&spec).unwrap();
    assert_eq!(f.rank, 2);
    close(&f.responses[0], &[1., 0.5]);
    close(&f.shifts, &[-0.25, -1.]);
    close(&f.path, &[0.25, 1.]);
    let mut solved = request(json!({"instruments":["spot","news"],"units":["pp","pp"],
        "implementation":[1,2],"responses":[],"baseline":[0,0],"rule":{"outcomes":[[0,0],[0,0]],
        "direct":[[1,0],[0,1]],"rhs":[0,2],"exact":true}}));
    solved.source = Some(forward_model(2.));
    close(&counterfactual(&solved).unwrap().path, &[0.25, 1.]);
}

#[test]
fn anticipation_uses_tenor_not_column_position() {
    let f = counterfactual(&request(
        json!({"dates":[2,1],"instruments":["news","spot"],"units":["pp","pp"],
        "implementation":[2,1],"responses":[[1,0],[0.5,1]],"baseline":[2,1],
        "information":{"cognition":0.5,"sticky":0.5}}),
    ))
    .unwrap();
    close(&f.responses[0], &[1., 0.]);
    close(&f.responses[1], &[0.125, 1.]);
    close(&f.shifts, &[-2., -0.75]);
}

#[test]
fn paired_forecasts_use_a_single_ex_ante_choice() {
    let f = counterfactual(&request(json!({"draws":[
        {"weight":1,"responses":[[1],[1]]},
        {"weight":1,"responses":[[1],[1]],"baseline":[3,4]}]})))
    .unwrap();
    close(&f.shifts, &[-2.5]);
    close(&[f.loss], &[2.5]);
    let risk = f.uncertainty.unwrap();
    close(&risk.parameter_variance, &[1., 1.]);
    close(&risk.model_variance, &[0., 0.]);
    close(&[risk.regret], &[2.]);
    close(&risk.conditional_shifts[0], &[-1.5]);
    close(&risk.conditional_shifts[1], &[-3.5]);
}

#[test]
fn equal_evidence_does_not_identify_long_run_effects() {
    let mut spec = request(json!({"bank":{
        "models":[
            {"name":"short","dates":[1,2],"instruments":["rate"],"units":["pp"],"outcomes":["x"],
             "prior":1,"draws":[{"weight":1,"responses":[[1],[1]]}]},
            {"name":"long","dates":[1,2],"instruments":["rate"],"units":["pp"],"outcomes":["x"],
             "prior":1,"draws":[{"weight":1,"responses":[[1],[2]]}]}],
        "rows":[0],"target":[2],"covariance":[[1]],"loading_columns":[0],
        "bandwidth":1,"ridge":0,"samples":8,"seed":54}}));
    let f = counterfactual(&spec).unwrap();
    let bank = f.bank.unwrap();
    assert_eq!(bank.samples.len(), 8);
    for m in bank.models {
        close(
            &[m.probability, m.log_evidence],
            &[0.5, -0.9189385332046727],
        );
        close(&m.loadings[0], &[2.]);
    }
    close(&f.shifts, &[-1.1428571428571428]);
    close(&[f.loss], &[0.42857142857142855]);
    let risk = f.uncertainty.unwrap();
    close(&risk.model_variance, &[0., 0.32653061224489793]);
    close(&risk.parameter_variance, &[0., 0.]);
    spec.bank.as_mut().unwrap().models[0].dates = vec![2, 1];
    assert!(counterfactual(&spec).is_err());
}

#[test]
fn restricted_gls_tapers_empirical_covariance_and_reports_ridge() {
    let f=counterfactual(&request(json!({"bank":{
        "models":[{"name":"one","dates":[1,2],"instruments":["rate"],"units":["pp"],"outcomes":["x"],
          "prior":1,"draws":[{"weight":1,"responses":[[1],[1]]}]}],
        "rows":[0,1],"target":[1,3],"target_draws":[[0,2],[1,3],[2,4]],"loading_columns":[0],
        "bandwidth":2,"ridge":0.25,"samples":0,"seed":0}}))).unwrap();
    let b = f.bank.unwrap();
    close(&b.covariance[0], &[1.25, 0.5]);
    close(&b.covariance[1], &[0.5, 1.25]);
    close(&b.models[0].loadings[0], &[2.]);
}

#[test]
fn finite_wold_moments_history_and_forecast_span() {
    let f = counterfactual(&request(json!({"wold":{
        "draws":[{"weight":1,"impulses":[[1],[0.5]],"covariance":[[4]]},
            {"weight":1,"impulses":[[1],[0.5]],"covariance":[[2]],"responses":[[1],[0]]}],
        "history":[[2],[1],[0]],"signals":[[0]]}})))
    .unwrap();
    let m = f.moments.unwrap();
    close(&m.baseline[0], &[3.75]);
    close(&m.covariance[0], &[0.5]);
    close(&[m.sufficiency_error.unwrap()], &[1.5]);
    let h = m.history.unwrap();
    close(&h.baseline[1], &[2.]);
    close(&h.path[0], &[0.25]);
    close(&h.path[1], &[0.375]);
    close(&h.path[2], &[0.125]);
}

#[test]
fn revisions_keep_implemented_decisions() {
    let f = counterfactual(&request(
        json!({"instruments":["spot","news"],"units":["pp","pp"],
        "implementation":[1,2],"responses":[[1,0],[0,1]],"revisions":[
        {"decision":1,"vintage":1,"dates":[1,2],"baseline":[3,4],"responses":[[1,0],[0,1]]}]}),
    ))
    .unwrap();
    close(&f.shifts, &[-1., -2.]);
    close(&f.plans[0].shifts, &[-1., -4.]);
    close(&f.plans[0].path, &[3., 0.]);
    close(&f.plans[0].revision, &[0., -2.]);
    assert!(!f.plans[0].consistent);
}

#[test]
fn reject_lookahead_unsupported_dates_and_invalid_domains() {
    for fields in [
        json!({"vintage":1}),
        json!({"dates":[1,3]}),
        json!({"dates":[2,2]}),
        json!({"units":[]}),
        json!({"implementation":[3]}),
        json!({"lower":[0],"upper":[-1]}),
        json!({"loss":{"discount":1,"weights":[[1,2],[2,1]]}}),
        json!({"responses":[[1]]}),
        json!({"information":{"cognition":0.7,"sticky":0.2}}),
        json!({"draws":[{"weight":0,"responses":[[1],[1]]}]}),
        json!({"wold":{"draws":[{"weight":1,"impulses":[[1],[0]],"covariance":[[-1]]}]}}),
        json!({"revisions":[{"decision":1,"vintage":2,"dates":[1,2],"baseline":[1,2],"responses":[[1],[1]]}]}),
    ] {
        assert!(counterfactual(&request(fields)).is_err());
    }
}

#[test]
fn identified_var_impulses_start_at_impact_and_follow_the_requested_dates() {
    use finstack_quant_econ::{IdentificationMethod, ShockSource, ShockSpec, VarSpec, shocks};
    let fit = shocks(&ShockSpec {
        spec: VarSpec {
            names: vec!["output".into(), "prices".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        source: ShockSource::Fixed {
            coefficients: vec![0.4, 0.2, 0., 0.5],
            covariance: vec![4., 2., 2., 2.],
            history: None,
        },
        method: IdentificationMethod::Cholesky,
        scales: vec![],
        cumulative: false,
        bands: vec![],
        events: vec![],
        inference: None,
    })
    .unwrap();
    let mut spec = request(json!({"dates":[2,1],"outcomes":["output"],"responses":[]}));
    spec.source = Some(PolicySource::Identified {
        fit: Box::new(fit),
        columns: vec![0],
    });
    let f = counterfactual(&spec).unwrap();
    close(&f.responses[0], &[1.]);
    close(&f.responses[1], &[2.]);
    close(&f.shifts, &[-1.]);
}

#[test]
fn empirical_effects_use_explicit_identification_and_horizon_labels() {
    use finstack_quant_econ::{LocalProjectionSpec, local_projection};
    let source: LocalProjectionSpec = serde_json::from_value(json!({
    "spec":{"horizons":[0],"lags":0,"cumulative":false,"level":0.95,"bandwidth":0,
        "identification":"randomized instrument"},
    "rows":[
        {"period":-7,"outcome":1,"shock":1,"controls":[]},
        {"period":-6,"outcome":2,"shock":1,"controls":[]},
        {"period":-5,"outcome":3,"shock":1,"controls":[]},
        {"period":-4,"outcome":2,"shock":1,"controls":[]},
        {"period":-3,"outcome":1,"shock":0,"controls":[]},
        {"period":-2,"outcome":-1,"shock":0,"controls":[]},
        {"period":-1,"outcome":0,"shock":0,"controls":[]},
        {"period":0,"outcome":0,"shock":0,"controls":[]}
    ]}))
    .unwrap();
    let fit = local_projection(&source).unwrap();
    let mut spec = request(json!({"dates":[1],"baseline":[3],"responses":[]}));
    spec.source = Some(PolicySource::Local {
        fits: vec![fit],
        state: None,
    });
    let f = counterfactual(&spec).unwrap();
    close(&f.responses[0], &[2.]);
    close(&f.shifts, &[-1.5]);
    spec.dates = vec![1, 2];
    spec.baseline = vec![3., 3.];
    assert!(counterfactual(&spec).is_err());
}

#[test]
fn heterogeneous_households_use_the_declared_transfer_date() {
    use finstack_quant_econ::{HouseholdInput, HouseholdSpec, household};
    let source: HouseholdSpec = serde_json::from_value(json!({
        "grid":[0,0.25,0.5,1,2,4,8],"income":[0.4,1.4],
        "transition":[[0.82,0.18],[0.02,0.98]],"beta":0.9,"risk_aversion":2.0,"rate":0.02,
        "horizon":3,"inputs":["transfer"]}))
    .unwrap();
    let fit = household(&source).unwrap();
    let mut spec = request(json!({"dates":[1,2,3],"baseline":[0,0,0],"responses":[],
        "outcomes":["consumption"],"instruments":["transfer"],"units":["income"],"implementation":[2]}));
    spec.source = Some(PolicySource::Household {
        fit: Box::new(fit),
        inputs: vec![HouseholdInput::Transfer],
    });
    let f = counterfactual(&spec).unwrap();
    assert!((f.responses[0][0] - 0.219253762867577).abs() < 2e-8);
    assert!((f.responses[1][0] - 0.238214481707022).abs() < 2e-8);
    assert!((f.responses[2][0] - 0.136911951487129).abs() < 2e-8);
}
