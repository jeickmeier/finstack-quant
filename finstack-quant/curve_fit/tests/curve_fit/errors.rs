//! Invalid specs and invalid data are errors, of kind `Validation`, that
//! name the column and the first offending row.

use finstack_quant_core::ErrorKind;
use finstack_quant_core::table::{JsonColumnKind, TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_curve_fit::{Outcome, fit};
use serde_json::{Value, json};

use crate::common::{floats, pooled, spec, strings, table, with, x_only};

const KNOTS: [f64; 3] = [1.0, 4.0, 8.0];
const X: [f64; 6] = [1.0, 2.5, 4.0, 5.5, 7.0, 8.5];
const Y: [f64; 6] = [3.0, 5.0, 4.0, 6.0, 7.0, 6.5];
const W: [f64; 6] = [1.0, 2.0, 1.0, 2.0, 1.0, 2.0];
const RATING: [&str; 6] = ["A", "A", "A", "B", "B", "B"];
const LEVEL: [&str; 6] = ["USD", "EUR", "USD", "EUR", "USD", "EUR"];

/// A spec that reads every kind of column: cohort, response, weights, the
/// spline's `x` and one categorical.
fn full_spec() -> Value {
    let mut value = with(
        pooled(&KNOTS, 1.0),
        "/cohort",
        json!({ "mode": "independent", "column": "rating", "levels": ["A", "B"] }),
    );
    value["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "ccy", "column": "level", "unseen": "error",
        "scope": "per_cohort",
        "penalties": [{ "kind": "ridge", "weight": "ridge" }]
    }));
    value["search"]["values"]["ridge"] = json!({ "scalar": 0.5 });
    value
}

fn columns() -> Vec<TableColumn> {
    vec![
        strings("rating", &RATING),
        floats("x", &X),
        floats("y", &Y),
        floats("w", &W),
        strings("level", &LEVEL),
    ]
}

/// The full table with the column `name` replaced.
fn replacing(name: &str, column: TableColumn) -> TableEnvelope {
    table(
        columns()
            .into_iter()
            .map(|existing| {
                if existing.name == name {
                    column.clone()
                } else {
                    existing
                }
            })
            .collect(),
    )
}

/// Fit the full spec to `data` and return the validation message.
fn rejected(data: &TableEnvelope) -> String {
    let error = fit(&spec(full_spec()), data).expect_err("invalid data");
    assert_eq!(error.kind(), ErrorKind::Validation, "{error}");
    error.to_string()
}

fn names(message: &str, column: &str, row: Option<usize>) {
    assert!(message.contains(&format!("'{column}'")), "{message}");
    if let Some(row) = row {
        assert!(message.contains(&format!("row {row}")), "{message}");
    }
}

#[test]
fn the_full_table_fits() {
    let model = fit(&spec(full_spec()), &table(columns())).expect("fit");
    for cohort in &model.get_diagnostics().cohorts {
        assert_eq!(cohort.outcome, Outcome::Converged {});
    }
}

#[test]
fn an_invalid_spec_is_rejected_before_the_data_is_read() {
    let invalid = with(full_spec(), "/terms/0/knots/values", json!([1.0, 1.0, 2.0]));
    // The table is missing every column; the spec is still what is reported.
    let error = fit(&spec(invalid), &x_only(&X)).expect_err("invalid spec");
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert!(error.to_string().contains("strictly increasing"), "{error}");
}

#[test]
fn an_absent_column_is_named() {
    for name in ["rating", "y", "w", "x", "level"] {
        let data = table(
            columns()
                .into_iter()
                .filter(|column| column.name != name)
                .collect(),
        );
        let message = rejected(&data);
        names(&message, name, None);
        assert!(message.contains("not in the table"), "{message}");
    }
}

#[test]
fn layout_errors_precede_cell_errors_even_in_the_first_row() {
    // The cohort is null and the response is not finite. Resolve all
    // requested columns first, including the missing categorical term.
    let data = table(vec![
        TableColumn::nullable_string("rating", [None::<&str>]),
        floats("y", &[f64::NAN]),
        floats("w", &[1.0]),
        floats("x", &[1.0]),
    ]);
    let message = rejected(&data);
    assert!(
        message.contains("column 'level' is not in the table"),
        "{message}"
    );
}

#[test]
fn a_column_of_another_type_is_named() {
    let integers = TableColumnData::Int64(vec![1, 2, 3, 4, 5, 6]);
    for name in ["y", "w", "x"] {
        let message = rejected(&replacing(name, TableColumn::new(name, integers.clone())));
        names(&message, name, None);
        assert!(
            message.contains("float64") && message.contains("int64"),
            "{message}"
        );
    }
    for name in ["rating", "level"] {
        let message = rejected(&replacing(name, floats(name, &X)));
        names(&message, name, None);
        assert!(message.contains("string"), "{message}");
    }
}

#[test]
fn a_null_in_a_nullable_column_is_an_error_naming_its_row() {
    let numbers = |name: &str| {
        let mut values: Vec<Option<f64>> = X.iter().copied().map(Some).collect();
        values[3] = None;
        TableColumn::new(name, TableColumnData::NullableFloat64(values))
    };
    for name in ["y", "w", "x"] {
        let message = rejected(&replacing(name, numbers(name)));
        names(&message, name, Some(3));
        assert!(message.contains("null"), "{message}");
    }
    let texts = |name: &str, source: &[&str]| {
        let mut values: Vec<Option<String>> = source
            .iter()
            .map(|value| Some((*value).to_string()))
            .collect();
        values[4] = None;
        TableColumn::new(name, TableColumnData::NullableString(values))
    };
    names(
        &rejected(&replacing("rating", texts("rating", &RATING))),
        "rating",
        Some(4),
    );
    names(
        &rejected(&replacing("level", texts("level", &LEVEL))),
        "level",
        Some(4),
    );
}

#[test]
fn nullable_columns_without_a_null_fit_exactly_as_plain_columns_do() {
    // `from_json_rows` always builds the nullable variants.
    let rows: Vec<Value> = (0..X.len())
        .map(|index| {
            json!({
                "rating": RATING[index], "x": X[index], "y": Y[index],
                "w": W[index], "level": LEVEL[index]
            })
        })
        .collect();
    let nullable = TableEnvelope::from_json_rows(
        &rows,
        &[
            ("rating", JsonColumnKind::Utf8),
            ("x", JsonColumnKind::Float64),
            ("y", JsonColumnKind::Float64),
            ("w", JsonColumnKind::Float64),
            ("level", JsonColumnKind::Utf8),
        ],
    )
    .expect("rows");
    assert!(matches!(
        nullable.column("x").expect("x").data,
        TableColumnData::NullableFloat64(_)
    ));
    let from_nullable = fit(&spec(full_spec()), &nullable).expect("fit");
    let from_plain = fit(&spec(full_spec()), &table(columns())).expect("fit");
    assert_eq!(
        from_nullable.get_diagnostics(),
        from_plain.get_diagnostics()
    );
    assert_eq!(
        from_nullable.predict(&nullable).expect("predict"),
        from_plain.predict(&table(columns())).expect("predict")
    );
}

#[test]
fn a_non_finite_number_is_an_error_naming_the_first_offending_row() {
    for (name, source) in [("y", Y), ("w", W), ("x", X)] {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut values = source;
            values[2] = bad;
            values[5] = bad;
            let message = rejected(&replacing(name, floats(name, &values)));
            names(&message, name, Some(2));
            assert!(message.contains("non-finite"), "{message}");
        }
    }
}

#[test]
fn a_weight_that_is_not_positive_is_an_error() {
    for bad in [0.0, -1.0] {
        let mut values = W;
        values[1] = bad;
        let message = rejected(&replacing("w", floats("w", &values)));
        names(&message, "w", Some(1));
        assert!(message.contains("positive"), "{message}");
    }
}

#[test]
fn an_empty_level_is_an_error() {
    let mut values = LEVEL;
    values[3] = "";
    let message = rejected(&replacing("level", strings("level", &values)));
    names(&message, "level", Some(3));
    assert!(message.contains("empty"), "{message}");
}

#[test]
fn an_undeclared_cohort_value_is_an_error() {
    // A label that sorts before the declared ones, between them and after
    // them, and one that differs from a declared label by case alone.
    for label in ["0", "AB", "CCC", "a"] {
        let mut values = RATING;
        values[5] = label;
        let message = rejected(&replacing("rating", strings("rating", &values)));
        names(&message, "rating", Some(5));
        assert!(
            message.contains(&format!("'{label}'")) && message.contains("declared"),
            "{message}"
        );
    }
}

#[test]
fn the_whole_table_is_checked_before_any_cohort_is_fitted() {
    // The bad value is in the last row, which belongs to the second cohort;
    // nothing is returned for the first.
    let mut values = Y;
    values[5] = f64::NAN;
    names(
        &rejected(&replacing("y", floats("y", &values))),
        "y",
        Some(5),
    );
}

#[test]
fn the_first_offending_row_wins_across_columns() {
    // A bad weight in row 1 and a bad response in row 4.
    let mut weights = W;
    weights[1] = 0.0;
    let mut response = Y;
    response[4] = f64::NAN;
    let data = table(vec![
        strings("rating", &RATING),
        floats("x", &X),
        floats("y", &response),
        floats("w", &weights),
        strings("level", &LEVEL),
    ]);
    names(&rejected(&data), "w", Some(1));
}

#[test]
fn a_mismatched_table_is_rejected() {
    let mut wire = serde_json::to_value(table(columns())).expect("valid input");
    wire["row_count"] = 5.into();
    assert!(serde_json::from_value::<TableEnvelope>(wire).is_err());
}

fn prediction_columns(rating: &[&str], x: &[f64], level: &[&str]) -> TableEnvelope {
    table(vec![
        strings("rating", rating),
        floats("x", x),
        strings("level", level),
    ])
}

#[test]
fn predict_reads_neither_the_response_nor_the_weights() {
    let model = fit(&spec(full_spec()), &table(columns())).expect("fit");
    let values = model
        .predict(&prediction_columns(
            &["A", "B"],
            &[2.0, 6.0],
            &["USD", "EUR"],
        ))
        .expect("predict");
    assert_eq!(values.len(), 2);
    assert!(values.iter().all(|value| value.is_finite()));
}

#[test]
fn predict_rejects_an_unseen_level_under_the_error_policy() {
    let model = fit(&spec(full_spec()), &table(columns())).expect("fit");
    let error = model
        .predict(&prediction_columns(
            &["A", "A"],
            &[2.0, 3.0],
            &["USD", "JPY"],
        ))
        .expect_err("unseen level");
    assert_eq!(error.kind(), ErrorKind::Validation);
    let message = error.to_string();
    names(&message, "level", Some(1));
    assert!(
        message.contains("'JPY'") && message.contains("'ccy'"),
        "{message}"
    );
}

#[test]
fn predict_rejects_invalid_rows_as_fit_does() {
    let model = fit(&spec(full_spec()), &table(columns())).expect("fit");
    let check = |data: TableEnvelope, column: &str, row: usize| {
        let error = model.predict(&data).expect_err("invalid row");
        assert_eq!(error.kind(), ErrorKind::Validation);
        names(&error.to_string(), column, Some(row));
    };
    check(
        prediction_columns(&["A", "A"], &[2.0, f64::NAN], &["USD", "USD"]),
        "x",
        1,
    );
    check(
        prediction_columns(&["A", "Z"], &[2.0, 3.0], &["USD", "USD"]),
        "rating",
        1,
    );
    check(
        prediction_columns(&["A", "A"], &[2.0, 3.0], &["", "USD"]),
        "level",
        0,
    );
    let error = model
        .predict(&table(vec![strings("rating", &["A"]), floats("x", &[2.0])]))
        .expect_err("no level column");
    names(&error.to_string(), "level", None);
}

#[test]
fn predict_names_the_row_whose_cohort_has_no_converged_fit() {
    // Cohort B has a single distinct x and is unidentified.
    let mut x = X;
    x[3] = 7.0;
    x[4] = 7.0;
    x[5] = 7.0;
    let model = fit(&spec(full_spec()), &replacing("x", floats("x", &x))).expect("fit");
    let error = model
        .predict(&prediction_columns(
            &["A", "B"],
            &[2.0, 7.0],
            &["USD", "USD"],
        ))
        .expect_err("cohort B has no fit");
    assert_eq!(error.kind(), ErrorKind::Validation);
    let message = error.to_string();
    assert!(
        message.contains("row 1") && message.contains("'B'"),
        "{message}"
    );
}
