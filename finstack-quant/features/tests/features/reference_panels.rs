//! Fixed multi-column references shared with the two host suites.
use finstack_quant_core::{ErrorKind, Result};
use finstack_quant_features::{
    CrossSectionalOp, PairwiseOp, PanelTransformColumn, TimeSeriesOp, combine_columns, neutralize,
    rolling_regression, transform_cross_sectional, transform_timeseries,
    transform_timeseries_pairwise,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

type Column = Vec<Option<f64>>;

#[derive(Deserialize)]
struct Reference {
    /// Allowed gap per function, relative above one and absolute below it.
    tolerance: BTreeMap<String, f64>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    function: String,
    #[serde(default)]
    columns: Vec<Column>,
    #[serde(default)]
    values: Column,
    #[serde(default)]
    other: Column,
    #[serde(default)]
    time_key: Vec<String>,
    #[serde(default)]
    entity: Vec<String>,
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    exposures: Vec<Column>,
    #[serde(default)]
    factors: Vec<PanelTransformColumn>,
    groups: Option<Vec<String>>,
    weights: Option<Column>,
    params: Option<Value>,
    y: Option<Column>,
    result: Option<Vec<PanelTransformColumn>>,
    error: Option<String>,
}

fn run(case: &Case) -> Result<Vec<PanelTransformColumn>> {
    let params = case.params.as_ref();
    let values = match case.function.as_str() {
        "combine_columns" => combine_columns(&case.columns, params),
        "neutralize" => neutralize(
            &case.values,
            &case.time_key,
            &case.exposures,
            params,
            case.groups.as_deref(),
            case.weights.as_deref(),
        ),
        "rolling_robust_zscore" => transform_timeseries(
            &case.values,
            &case.entity,
            &case.order,
            TimeSeriesOp::RollingRobustZscore,
            params,
        ),
        "ewma_corr" => transform_timeseries_pairwise(
            &case.values,
            &case.other,
            &case.entity,
            &case.order,
            PairwiseOp::EwmaCorr,
            params,
        ),
        "rolling_regression" => {
            return rolling_regression(
                &case.values,
                &case.factors,
                &case.entity,
                &case.order,
                params,
            )
            .map(|fit| fit.into_columns());
        }
        other => panic!("no runner for {other}"),
    }?;
    Ok(vec![single(values)])
}

/// The one output column of the functions that return a plain vector.
fn single(values: Column) -> PanelTransformColumn {
    PanelTransformColumn {
        name: "y".to_string(),
        values,
    }
}

fn reference() -> Reference {
    serde_json::from_str(include_str!("../data/reference_panels.json")).unwrap()
}

fn case(id: &str) -> Case {
    let found = reference().cases.into_iter().find(|case| case.id == id);
    found.unwrap()
}

fn assert_close(what: &str, left: &[Option<f64>], right: &[Option<f64>], tolerance: f64) {
    assert_eq!(left.len(), right.len(), "{what}");
    for (row, (a, b)) in left.iter().zip(right).enumerate() {
        match (a, b) {
            (Some(a), Some(b)) => {
                assert!((a - b).abs() <= tolerance, "{what} row {row}: {a} vs {b}");
            }
            _ => assert_eq!(a, b, "{what} row {row}"),
        }
    }
}

#[test]
fn neutralize_agrees_with_its_special_cases() {
    let Case {
        values: y,
        time_key: t,
        exposures: x,
        groups,
        ..
    } = case("sectors_and_two_exposures");
    let sectors = groups.as_deref();

    let plain = neutralize(&y, &t, &x, None, None, None).unwrap();
    let one = vec!["all".to_string(); y.len()];
    assert_eq!(
        neutralize(&y, &t, &x, None, Some(&one), None).unwrap(),
        plain,
        "one group for everyone"
    );

    let equal = vec![Some(3.0); y.len()];
    for groups in [None, sectors] {
        assert_close(
            "equal weights",
            &neutralize(&y, &t, &x, None, groups, Some(&equal)).unwrap(),
            &neutralize(&y, &t, &x, None, groups, None).unwrap(),
            1e-11,
        );
    }

    assert_close(
        "groups alone",
        &neutralize(&y, &t, &[], None, sectors, None).unwrap(),
        &transform_cross_sectional(&y, &t, CrossSectionalOp::Demean, None, sectors).unwrap(),
        1e-11,
    );
}

#[test]
fn a_bad_print_passes_the_cap_of_the_plain_rolling_score() {
    let print = case("bad_print_in_a_short_window");
    let score = |op| {
        transform_timeseries(
            &print.values,
            &print.entity,
            &print.order,
            op,
            print.params.as_ref(),
        )
        .unwrap()[5]
            .unwrap()
    };
    // (n - 1) / sqrt(n) for the six values of the window.
    assert!(score(TimeSeriesOp::RollingZscore) <= 2.041_241_452_319_315);
    assert!(score(TimeSeriesOp::RollingRobustZscore) > 30.0);
}

#[test]
fn a_thin_date_is_named_with_its_rows_and_terms() {
    let thin = case("too_few_names");
    let message = run(&thin).unwrap_err().to_string();
    assert!(message.contains("time_key 'd'"), "{message}");
    assert!(message.contains("4 rows, 5 terms"), "{message}");
}

#[test]
fn reference_panels() {
    let reference = reference();
    for case in &reference.cases {
        let result = run(case);
        if let Some(kind) = &case.error {
            assert_eq!(kind, "validation");
            assert_eq!(
                result.unwrap_err().kind(),
                ErrorKind::Validation,
                "{}",
                case.id
            );
            continue;
        }
        let actual = result.unwrap_or_else(|err| panic!("{}: {err}", case.id));
        let expected = match (&case.y, &case.result) {
            (Some(values), None) => vec![single(values.clone())],
            (None, Some(columns)) => columns.clone(),
            _ => panic!("{} needs one of y and result", case.id),
        };
        let tolerance = reference.tolerance[&case.function];
        let names = |columns: &[PanelTransformColumn]| {
            let names = columns.iter().map(|column| column.name.clone());
            names.collect::<Vec<_>>()
        };
        assert_eq!(names(&actual), names(&expected), "{}", case.id);
        for (column, target) in actual.iter().zip(&expected) {
            let what = format!("{} {}", case.id, column.name);
            assert_eq!(column.values.len(), target.values.len(), "{what}");
            for (row, (&a, &e)) in column.values.iter().zip(&target.values).enumerate() {
                match (a, e) {
                    (Some(a), Some(e)) => assert!(
                        (a - e).abs() <= tolerance * e.abs().max(1.0),
                        "{what} row {row}: {a} vs {e}"
                    ),
                    _ => assert_eq!(a, e, "{what} row {row}"),
                }
            }
        }
    }
}

#[test]
fn one_factor_gives_the_rolling_beta() {
    let Case {
        values: y,
        factors,
        entity,
        order,
        params,
        ..
    } = case("two_correlated_factors");
    let params = params.as_ref();
    for factor in factors {
        let beta = PairwiseOp::RollingBeta;
        let beta = transform_timeseries_pairwise(&y, &factor.values, &entity, &order, beta, params)
            .unwrap();
        let name = format!("beta_{}", factor.name);
        let fit = rolling_regression(&y, &[factor], &entity, &order, params).unwrap();
        assert_close(&name, fit.get_column(&name).unwrap(), &beta, 1e-12);
    }
}

#[test]
fn combine_columns_keeps_tiny_shares_and_the_largest_values() {
    let run = |values: [f64; 2], weights: [f64; 2]| {
        let columns = values.map(|value| vec![Some(value)]);
        combine_columns(&columns, Some(&serde_json::json!({ "weights": weights }))).unwrap()
    };
    // 1e200 * 1e-200 / 1e200, whose share 1e-400 is below every f64.
    let tiny = run([0.0, 1e200], [1e200, 1e-200])[0].unwrap();
    assert!((tiny / 1e-200 - 1.0).abs() < 1e-15, "{tiny}");
    assert_eq!(run([f64::MAX; 2], [2.0, 3.0]), [Some(f64::MAX)]);
    // Integer products that cancel leave nothing behind.
    assert_eq!(run([3e16, -1e16], [1.0, 3.0]), [Some(0.0)]);
}

#[test]
fn combine_columns_rejects_a_mean_below_every_value_at_any_weight_scale() {
    let columns = [vec![Some(f64::from_bits(1))], vec![Some(0.0)]];
    for weight in [1.0, 2_f64.powi(1000)] {
        let params = serde_json::json!({ "weights": [weight, weight] });
        let error = combine_columns(&columns, Some(&params)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Validation);
        assert!(error.to_string().contains("row 0"), "{error}");
    }
}

#[test]
fn neutralize_names_the_date_whose_weights_are_too_far_apart() {
    let dates = vec!["d1".to_string(); 2];
    let weights = [Some(1e300), Some(1e-300)];
    let values = [Some(1.0), Some(2.0)];
    let error = neutralize(&values, &dates, &[], None, None, Some(&weights)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert!(error.to_string().contains("'d1'"), "{error}");
}
