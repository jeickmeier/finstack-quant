//! Reading the columns a spec names out of a table.
//!
//! A numeric column is `Float64` or `NullableFloat64`; a cohort or
//! categorical column is `String` or `NullableString`. The nullable variants
//! are accepted because `TableEnvelope::from_json_rows` always builds them,
//! but an actual null in a column the spec reads is an error. The whole
//! table is checked before any cohort is fitted, and nothing is dropped.

use finstack_quant_core::table::TableEnvelope;
use finstack_quant_core::{Error, FxHashMap, Result};

use crate::spec::{Cohort, ModelSpec, Term, no_spline};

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
                let values = table.get_required_column(column)?.get_strings()?;
                // The declared cohorts by label, each with its place in the
                // declaration, so a row's cohort is one lookup however many
                // cohorts are declared.
                let mut places: FxHashMap<&str, usize> = FxHashMap::default();
                for (place, level) in levels.iter().enumerate() {
                    places.entry(level.as_str()).or_insert(place);
                }
                Some((column, values, places))
            }
            Cohort::Pooled { .. } => None,
        };
        let outcome_columns = if training {
            Some((
                table
                    .get_required_column(&spec.response.column)?
                    .get_float64()?,
                table
                    .get_required_column(spec.weights.column())?
                    .get_float64()?,
            ))
        } else {
            None
        };
        let mut x_column = None;
        let mut level_columns = Vec::new();
        for term in &spec.terms {
            match term {
                Term::Spline { x, .. } => {
                    x_column = Some(table.get_required_column(x)?.get_float64()?)
                }
                Term::Categorical { column, .. } => {
                    level_columns.push((column, table.get_required_column(column)?.get_strings()?));
                }
            }
        }
        let x_values = x_column.ok_or_else(no_spline)?;

        let rows = table.get_row_count();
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
                    let value = values.get_required(row)?.as_str();
                    match places.get(value) {
                        Some(place) => *place,
                        None => {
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
                frame.response.push(response.get_finite(row)?);
                let name = spec.weights.column();
                let weight = weights.get_finite(row)?;
                if weight <= 0.0 {
                    return Err(Error::Validation(format!(
                        "column '{name}' holds the weight {weight} at row {row}; a weight must be positive"
                    )));
                }
                frame.weights.push(weight);
            }
            frame.x.push(x_values.get_finite(row)?);
            for ((name, values), column) in level_columns.iter().zip(&mut frame.levels) {
                let level = values.get_required(row)?.as_str();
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
