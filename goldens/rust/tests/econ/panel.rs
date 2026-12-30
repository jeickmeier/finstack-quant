//! Fixed effects checks against indicator regressions. Cases track original row order
//! through singleton pruning and cover repeated cells and disconnected panels.

use finstack_quant_econ::{Covariance, FeSpec, LinearSpec, PanelIndex, fixed_effects, linear};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

const METHODS: [Covariance; 3] = [Covariance::Classical, Covariance::Cr0, Covariance::Cr1];

fn close(actual: f64, expected: f64) {
    let tolerance = 1e-10 * (1.0 + expected.abs());
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}

fn spec(entities: &[i32], periods: &[i32], time_effects: bool) -> FeSpec {
    FeSpec {
        names: vec!["x".into()],
        panel: PanelIndex {
            entities: entities.to_vec(),
            periods: periods.to_vec(),
            time_effects,
        },
        covariance: Covariance::Classical,
        level: 0.95,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelCase {
    id: String,
    names: Vec<String>,
    level: f64,
    panel: PanelIndex,
    x: Vec<f64>,
    y: Vec<f64>,
    rows: Vec<usize>,
    singleton_rows: Vec<usize>,
    entities: usize,
    periods: usize,
    components: usize,
    absorbed_rank: usize,
    rank: usize,
    residual_df: usize,
    coefficients: [f64; 2],
    residuals: Vec<f64>,
    rss: f64,
    inference: [Inference; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inference {
    method: Covariance,
    covariance: [[f64; 2]; 2],
    std_errors: [f64; 2],
    reference_df: usize,
    cluster_count: Option<usize>,
    statistics: [f64; 2],
    p_values: [f64; 2],
    lower: [f64; 2],
    upper: [f64; 2],
}

#[test]
fn fixed_effects_and_entity_inference_match_r_dummy_regressions() {
    let suite =
        load_suite_from_str::<PanelCase>(include_str!("../../../data/econ/panel.json")).unwrap();
    let ids = ["disconnected", "connected", "entity_only"];
    assert_eq!(suite.cases.len(), ids.len());
    for (case, id) in suite.cases.into_iter().zip(ids) {
        assert_eq!(case.id, id);
        let mut fe = FeSpec {
            names: case.names,
            panel: case.panel,
            level: case.level,
            covariance: Covariance::Classical,
        };
        for (reference, method) in case.inference.into_iter().zip(METHODS) {
            assert_eq!(reference.method, method);
            fe.covariance = method;
            let result = fixed_effects(&case.x, &case.y, &fe).unwrap();
            let panel = result.panel;
            assert_eq!(panel.rows, case.rows);
            assert_eq!(panel.singleton_rows, case.singleton_rows);
            assert_eq!(panel.entities, case.entities);
            assert_eq!(panel.periods, case.periods);
            assert_eq!(panel.components, case.components);
            assert_eq!(panel.time_effects, fe.panel.time_effects);
            assert_eq!(panel.absorbed_rank, case.absorbed_rank);
            let fit = result.fit;
            assert_eq!(fit.rows, case.rows);
            assert_eq!(fit.n_obs, case.rows.len());
            assert_eq!(fit.names, fe.names);
            assert_eq!(fit.method, method);
            assert_eq!(fit.rank, case.rank);
            assert_eq!(fit.residual_df, case.residual_df);
            assert_eq!(fit.reference_df, reference.reference_df);
            assert_eq!(fit.cluster_count, reference.cluster_count);
            assert_eq!(fit.residuals.len(), case.residuals.len());
            close(fit.rss, case.rss);
            for (&actual, &expected) in fit.residuals.iter().zip(&case.residuals) {
                close(actual, expected);
            }
            for (i, &beta) in case.coefficients.iter().enumerate() {
                close(fit.coefficients[i], beta);
                close(fit.std_errors[i], reference.std_errors[i]);
                close(fit.statistics[i].unwrap(), reference.statistics[i]);
                close(fit.lower[i].unwrap(), reference.lower[i]);
                close(fit.upper[i].unwrap(), reference.upper[i]);
                let p = fit.p_values[i].unwrap();
                let expected = reference.p_values[i];
                assert!(
                    (p / expected - 1.).abs() <= 1e-9,
                    "{id} {method:?} p[{i}] expected {expected}, got {p}"
                );
                for (j, &cov) in reference.covariance[i].iter().enumerate() {
                    close(fit.covariance[i][j], cov);
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TwoWayCase {
    effects: String,
    entities: Vec<i32>,
    periods: Vec<i32>,
    x: Vec<f64>,
    y: Vec<f64>,
    weights: Option<Vec<f64>>,
    rank: usize,
    coefficients: Vec<f64>,
    reference_df: usize,
    inference: [TwoWayInference; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TwoWayInference {
    method: Covariance,
    covariance: Vec<Vec<f64>>,
    p_values: Vec<f64>,
}

#[test]
fn two_way_matches_r_sandwich_for_weighted_repeated_cells_and_explicit_dummies() {
    let suite =
        load_suite_from_str::<TwoWayCase>(include_str!("../../../data/econ/two_way.json")).unwrap();
    assert_eq!(suite.cases.len(), 3);
    // Native standard errors from the R sandwich::vcovCL tables in goldens/data/econ/two_way.json.
    let standard_errors = [
        [
            vec![1.4651872214621557, 0.2514876013959512],
            vec![1.8978179421246242, 0.3312538287562091],
        ],
        [vec![0.2846563809486139], vec![0.42847443037599386]],
        [vec![0.28169165952857755], vec![0.4893822249195024]],
    ];
    for (mut case, errors) in suite.cases.into_iter().zip(standard_errors) {
        let weighted = case.effects == "none";
        let both = case.effects == "both";
        if both {
            // A new singleton entity peels, then its period, then entity 9.
            // These cells cannot enter either marginal or the joint count.
            case.entities.extend([9, 9, 10]);
            case.periods.extend([80, 90, 90]);
            case.x.extend([3., 6., 8.]);
            case.y.extend([7., 9., 1.]);
        }
        assert_eq!(case.inference.len(), errors.len());
        for _ in 0..2 {
            for (check, se) in case.inference.iter().zip(&errors) {
                let fit = if weighted {
                    linear(
                        &case.x,
                        &case.y,
                        &LinearSpec {
                            periods: None,
                            names: vec!["x".into()],
                            intercept: true,
                            covariance: check.method,
                            level: 0.95,
                            weights: case.weights.clone(),
                            clusters: Some(case.entities.clone()),
                            other_clusters: Some(case.periods.clone()),
                        },
                    )
                    .unwrap()
                } else {
                    let mut fe = spec(&case.entities, &case.periods, both);
                    fe.covariance = check.method;
                    let fitted = fixed_effects(&case.x, &case.y, &fe).unwrap();
                    assert_eq!(fitted.panel.singleton_rows.len(), if both { 3 } else { 0 });
                    fitted.fit
                };
                assert_eq!(fit.cluster_count, Some(if weighted { 4 } else { 5 }));
                assert_eq!(fit.other_cluster_count, Some(if weighted { 3 } else { 4 }));
                assert_eq!(fit.intersection_count, Some(if weighted { 12 } else { 17 }));
                assert_eq!(fit.rank, case.rank);
                assert_eq!(fit.reference_df, case.reference_df);
                assert_eq!(fit.coefficients.len(), case.coefficients.len());
                for (i, &coefficient) in case.coefficients.iter().enumerate() {
                    close(fit.coefficients[i], coefficient);
                    close(fit.std_errors[i], se[i]);
                    close(fit.p_values[i].unwrap(), check.p_values[i]);
                    for (j, &covariance) in check.covariance[i].iter().enumerate() {
                        close(fit.covariance[i][j], covariance);
                    }
                }
            }
            case.x.reverse();
            case.y.reverse();
            case.entities.reverse();
            case.periods.reverse();
            if let Some(weights) = &mut case.weights {
                weights.reverse();
            }
        }
    }
}
