//! Reading the columns a spec names out of a table.
//!
//! A numeric column is `Float64` or `NullableFloat64`; a cohort or
//! categorical column is `String` or `NullableString`. The nullable variants
//! are accepted because `TableEnvelope::from_json_rows` always builds them,
//! but an actual null in a column the spec reads is an error. The whole
//! table is checked before any cohort is fitted, and nothing is dropped.

use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

use crate::spec::{Cohort, ModelSpec, Term};

/// The validated columns a spec reads, one entry per table row.
#[derive(Debug)]
pub(crate) struct Frame<'a> {
    /// Index of each row's cohort among the declared cohorts.
    pub(crate) cohort: Vec<usize>,
    /// The spline's `x`, finite.
    pub(crate) x: Vec<f64>,
    /// One column per categorical term, in term order: each row's level.
    pub(crate) levels: Vec<Vec<&'a str>>,
    /// The response as given, finite. Empty for a prediction frame.
    pub(crate) response: Vec<f64>,
    /// The weight column as given, finite and positive. Empty for a
    /// prediction frame.
    pub(crate) weights: Vec<f64>,
}

/// A numeric column in either accepted representation.
enum Numbers<'a> {
    Plain(&'a [f64]),
    Nullable(&'a [Option<f64>]),
}

/// A string column in either accepted representation.
enum Texts<'a> {
    Plain(&'a [String]),
    Nullable(&'a [Option<String>]),
}

impl Numbers<'_> {
    fn get(&self, row: usize) -> Option<f64> {
        match self {
            Self::Plain(values) => Some(values[row]),
            Self::Nullable(values) => values[row],
        }
    }
}

impl<'a> Texts<'a> {
    fn get(&self, row: usize) -> Option<&'a str> {
        match self {
            Self::Plain(values) => Some(values[row].as_str()),
            Self::Nullable(values) => values[row].as_deref(),
        }
    }
}

impl<'a> Frame<'a> {
    /// The columns a fit reads: cohort, response, weights, the spline's `x`
    /// and every categorical column.
    pub(crate) fn training(spec: &ModelSpec, table: &'a TableEnvelope) -> Result<Self> {
        Self::read(spec, table, true)
    }

    /// The columns a prediction reads: cohort, the spline's `x` and every
    /// categorical column. The response and weight columns are not needed.
    pub(crate) fn prediction(spec: &ModelSpec, table: &'a TableEnvelope) -> Result<Self> {
        Self::read(spec, table, false)
    }

    /// Number of rows.
    pub(crate) fn rows(&self) -> usize {
        self.x.len()
    }

    fn read(spec: &ModelSpec, table: &'a TableEnvelope, training: bool) -> Result<Self> {
        table.validate()?;
        // Resolve every column first, in a fixed order, so a missing or
        // mistyped column is reported before any value.
        let cohort_column = match &spec.cohort {
            Cohort::Independent { column, levels } | Cohort::Joint { column, levels } => {
                let values = texts(table, column)?;
                // The declared cohorts by label, each with its place in the
                // declaration, so a row's cohort is found by a search and
                // not by a walk of the declared list.
                let mut places: Vec<(&str, usize)> = levels
                    .iter()
                    .enumerate()
                    .map(|(place, level)| (level.as_str(), place))
                    .collect();
                places.sort_unstable();
                Some((column, values, places))
            }
            Cohort::Pooled { .. } => None,
        };
        let outcome_columns = if training {
            Some((
                numbers(table, &spec.response.column)?,
                numbers(table, spec.weights.column())?,
            ))
        } else {
            None
        };
        let mut x_column = None;
        let mut level_columns = Vec::new();
        for term in &spec.terms {
            match term {
                Term::Spline { x, .. } => x_column = Some((x, numbers(table, x)?)),
                Term::Categorical { column, .. } => {
                    level_columns.push((column, texts(table, column)?));
                }
            }
        }
        let Some((x_name, x_values)) = x_column else {
            return Err(Error::Validation(
                "curve-fit spec: a spec needs exactly one spline term".to_string(),
            ));
        };

        let rows = table.row_count;
        let mut frame = Self {
            cohort: Vec::with_capacity(rows),
            x: Vec::with_capacity(rows),
            levels: level_columns
                .iter()
                .map(|_| Vec::with_capacity(rows))
                .collect(),
            response: Vec::with_capacity(if training { rows } else { 0 }),
            weights: Vec::with_capacity(if training { rows } else { 0 }),
        };
        // Then every value, row by row, so the first offending row is the
        // one reported.
        for row in 0..rows {
            let cohort = match &cohort_column {
                Some((name, values, places)) => {
                    let value = values.get(row).ok_or_else(|| null(name, row))?;
                    // The first entry at or after the label: the label
                    // itself when it is declared.
                    let at = places.partition_point(|(label, _)| *label < value);
                    match places.get(at) {
                        Some((label, place)) if *label == value => *place,
                        _ => {
                            return Err(Error::Validation(format!(
                                "column '{name}' holds '{value}' at row {row}, which is not a declared cohort"
                            )));
                        }
                    }
                }
                None => 0,
            };
            frame.cohort.push(cohort);
            if let Some((response, weights)) = &outcome_columns {
                frame
                    .response
                    .push(finite(response, &spec.response.column, row)?);
                let name = spec.weights.column();
                let weight = finite(weights, name, row)?;
                if weight <= 0.0 {
                    return Err(Error::Validation(format!(
                        "column '{name}' holds the weight {weight} at row {row}; a weight must be positive"
                    )));
                }
                frame.weights.push(weight);
            }
            frame.x.push(finite(&x_values, x_name, row)?);
            for ((name, values), column) in level_columns.iter().zip(&mut frame.levels) {
                let level = values.get(row).ok_or_else(|| null(name, row))?;
                if level.is_empty() {
                    return Err(Error::Validation(format!(
                        "column '{name}' holds an empty level at row {row}"
                    )));
                }
                column.push(level);
            }
        }
        Ok(frame)
    }
}

fn numbers<'a>(table: &'a TableEnvelope, name: &str) -> Result<Numbers<'a>> {
    match &column(table, name)?.data {
        TableColumnData::Float64(values) => Ok(Numbers::Plain(values)),
        TableColumnData::NullableFloat64(values) => Ok(Numbers::Nullable(values)),
        other => Err(wrong_type(name, "a float64", other)),
    }
}

fn texts<'a>(table: &'a TableEnvelope, name: &str) -> Result<Texts<'a>> {
    match &column(table, name)?.data {
        TableColumnData::String(values) => Ok(Texts::Plain(values)),
        TableColumnData::NullableString(values) => Ok(Texts::Nullable(values)),
        other => Err(wrong_type(name, "a string", other)),
    }
}

fn column<'a>(
    table: &'a TableEnvelope,
    name: &str,
) -> Result<&'a finstack_quant_core::table::TableColumn> {
    table
        .column(name)
        .ok_or_else(|| Error::Validation(format!("column '{name}' is not in the table")))
}

fn finite(values: &Numbers<'_>, name: &str, row: usize) -> Result<f64> {
    let value = values.get(row).ok_or_else(|| null(name, row))?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Validation(format!(
            "column '{name}' holds the non-finite value {value} at row {row}"
        )))
    }
}

fn null(name: &str, row: usize) -> Error {
    Error::Validation(format!("column '{name}' holds a null at row {row}"))
}

fn wrong_type(name: &str, expected: &str, found: &TableColumnData) -> Error {
    let found = match found {
        TableColumnData::String(_) | TableColumnData::NullableString(_) => "string",
        TableColumnData::Float64(_) | TableColumnData::NullableFloat64(_) => "float64",
        TableColumnData::UInt32(_) | TableColumnData::NullableUInt32(_) => "uint32",
        TableColumnData::Int64(_) | TableColumnData::NullableInt64(_) => "int64",
        TableColumnData::Boolean(_) | TableColumnData::NullableBoolean(_) => "boolean",
        TableColumnData::Date(_) | TableColumnData::NullableDate(_) => "date",
    };
    Error::Validation(format!(
        "column '{name}' must be {expected} column, found a {found} column"
    ))
}
