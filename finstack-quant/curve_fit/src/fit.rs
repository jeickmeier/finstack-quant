//! Fitting a spec to a table, and predicting from the fit.

use finstack_quant_core::dates::Date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_core::{Error, Result};

use crate::data::Frame;
use crate::design::{CohortDesign, UnseenLevel};
use crate::diagnostics::{CohortSummary, Diagnostics, IdentifiabilityCheck, Outcome};
use crate::publish::{
    CohortCurve, PublishedCohort, PublishedCurve, PublishedCurveSchema, tabulate,
};
use crate::solve::{System, solve_cohort};
use crate::spec::{Knots, ModelSpec, Term};
use crate::terms::NaturalCubic;
use crate::weights::{fitting_weights, summarize};

/// A spec fitted to a table: per-cohort term states, coefficients and
/// diagnostics.
///
/// Built by [`fit`]. It predicts for any rows whose cohort converged, and
/// reports what happened to every declared cohort through
/// [`Self::get_diagnostics`]. It is an in-memory result, not a persisted
/// contract.
#[derive(Debug, Clone)]
pub struct FittedModel {
    spec: ModelSpec,
    /// One entry per declared cohort, in declared order: the prepared terms
    /// and the coefficients, present only for a converged cohort.
    cohorts: Vec<Option<FittedCohort>>,
    diagnostics: Diagnostics,
}

/// The fit of one converged cohort.
#[derive(Debug, Clone)]
struct FittedCohort {
    design: CohortDesign,
    /// One coefficient per design column, on the fitting scale.
    coefficients: Vec<f64>,
    /// The cohort's curve as it is published.
    curve: CohortCurve,
}

/// Fit `spec` to `data`, one cohort at a time.
///
/// The spec and the whole table are checked before any cohort is fitted.
/// Cohorts are then fitted serially in the order the spec declares them. The
/// fit is a deterministic function of the table as given, row order
/// included: row order fixes the order of floating-point accumulation and
/// breaks ties in the weighted median.
///
/// What the data of one cohort cannot support is not an error. A cohort with
/// no rows, a cohort the data cannot identify and a cohort that runs out of
/// iterations each get an outcome in [`FittedModel::get_diagnostics`], and
/// the other cohorts are fitted as usual.
///
/// # Arguments
///
/// * `spec` - The model to fit. It must pass [`ModelSpec::validate`].
/// * `data` - Training rows. The spec names every column read: the cohort
///   column (when cohorts are independent), the response, the weights, the
///   spline's `x` and each categorical's column. A numeric column is
///   `Float64` or `NullableFloat64`; a cohort or categorical column is
///   `String` or `NullableString`. Other columns are ignored. Nothing is
///   dropped: a null, a non-finite number, a weight that is not positive, an
///   empty level or an undeclared cohort value is an error.
///
/// # Errors
///
/// Returns [`Error::Validation`] when the spec fails validation; when a
/// column the spec names is absent or has another type; or when a value is
/// null, non-finite, a non-positive weight, an empty level or an undeclared
/// cohort, naming the column and the first offending row (counted from
/// zero). Also fails when a cohort's normal equations overflow to a
/// non-finite number.
pub fn fit(spec: &ModelSpec, data: &TableEnvelope) -> Result<FittedModel> {
    spec.validate()?;
    let frame = Frame::training(spec, data)?;
    let basis = NaturalCubic::new(spline_knots(spec)?)?;
    let labels = spec.cohort.labels();
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); labels.len()];
    for (row, cohort) in frame.cohort.iter().enumerate() {
        rows[*cohort].push(row);
    }
    let mut cohorts = Vec::with_capacity(labels.len());
    let mut summaries = Vec::with_capacity(labels.len());
    for (label, rows) in labels.iter().zip(&rows) {
        let (summary, fitted) = fit_cohort(spec, &basis, &frame, label, rows)?;
        summaries.push(summary);
        cohorts.push(fitted);
    }
    Ok(FittedModel {
        spec: spec.clone(),
        cohorts,
        diagnostics: Diagnostics { cohorts: summaries },
    })
}

/// Fit the cohort `label`, whose training rows are `rows` of `frame`.
fn fit_cohort(
    spec: &ModelSpec,
    basis: &NaturalCubic,
    frame: &Frame<'_>,
    label: &str,
    rows: &[usize],
) -> Result<(CohortSummary, Option<FittedCohort>)> {
    let raw: Vec<f64> = rows.iter().map(|row| frame.weights[*row]).collect();
    let weight_summary = summarize(&raw);
    let mut summary = CohortSummary {
        cohort: label.to_string(),
        outcome: Outcome::NoData {},
        observations: rows.len(),
        weight_sum: weight_summary.sum,
        effective_sample_size: weight_summary.effective_sample_size,
        iterations: 0,
        degrees_of_freedom: None,
        scale: None,
        threshold: None,
        min_pivot: None,
        min_curve_value: None,
        tabulation_error: None,
    };
    if rows.is_empty() {
        return Ok((summary, None));
    }
    // A curvature penalty leaves a straight line unpenalized, and a line
    // needs two distinct points.
    let (low, high) = rows
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), row| {
            (low.min(frame.x[*row]), high.max(frame.x[*row]))
        });
    if low >= high {
        summary.outcome = Outcome::Unidentified {
            check: IdentifiabilityCheck::DistinctX,
        };
        return Ok((summary, None));
    }

    let weights = fitting_weights(&spec.weights, &raw, weight_summary);
    let design = CohortDesign::prepare(spec, basis, frame, rows, &weights);
    let width = design.width();
    let mut matrix = vec![0.0; rows.len() * width];
    for (row, out) in rows.iter().zip(matrix.chunks_exact_mut(width)) {
        // Every training level was seen when the terms were prepared.
        design
            .row(frame.x[*row], |term| frame.levels[term][*row], out)
            .map_err(|unseen| unseen_level(spec, frame, unseen, *row))?;
    }
    let response: Vec<f64> = rows
        .iter()
        .map(|row| spec.response.transform.forward(frame.response[*row]))
        .collect();
    let penalty = design.penalty(spec, label)?;

    let Some(system) = System::new(
        &matrix,
        &response,
        &weights,
        &penalty,
        spec.control.min_pivot,
    )?
    else {
        summary.outcome = Outcome::Unidentified {
            check: IdentifiabilityCheck::Pivot,
        };
        summary.min_pivot = Some(0.0);
        return Ok((summary, None));
    };
    let solve = solve_cohort(&system, &spec.loss, &spec.control)?;
    summary.outcome = solve.outcome;
    summary.iterations = solve.iterations;
    summary.degrees_of_freedom = solve.degrees_of_freedom;
    summary.scale = solve.scale;
    summary.threshold = solve.threshold;
    summary.min_pivot = solve.min_pivot;
    let Some(coefficients) = solve.coefficients else {
        return Ok((summary, None));
    };
    let tabulated = tabulate(spec, &design, &coefficients)?;
    summary.min_curve_value = Some(tabulated.min_value);
    summary.tabulation_error = Some(tabulated.tabulation_error);
    let fitted = FittedCohort {
        design,
        coefficients,
        curve: tabulated.curve,
    };
    Ok((summary, Some(fitted)))
}

impl FittedModel {
    /// The spec the model was fitted from.
    ///
    /// A host that builds a table for [`Self::predict`] from a wider data
    /// frame takes the column names from it
    /// ([`ModelSpec::get_columns`]).
    pub fn get_spec(&self) -> &ModelSpec {
        &self.spec
    }

    /// Predicted values for `data`, one per row and in row order, on the
    /// response's own scale.
    ///
    /// Each row is predicted from its own cohort's fit: the spline at the
    /// row's `x`, clamped to the range of `x` the cohort was fitted on, plus
    /// the effect of the row's level in each categorical term. A level the
    /// cohort's training rows did not hold contributes zero when the term's
    /// `unseen` policy is `zero` and is an error when it is `error`.
    ///
    /// # Arguments
    ///
    /// * `data` - Rows to predict. The cohort column (when cohorts are
    ///   independent), the spline's `x` and each categorical's column are
    ///   read, with the same column types as [`fit`] takes. The response and
    ///   weight columns are not read and may be absent.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when a column is absent or has another
    /// type; when a value is null, non-finite, an empty level or an
    /// undeclared cohort; when a row's cohort has no converged fit; or when
    /// a row holds a level its cohort did not see in a term whose `unseen`
    /// policy is `error`. The message names the column and the first
    /// offending row, counted from zero.
    pub fn predict(&self, data: &TableEnvelope) -> Result<Vec<f64>> {
        let frame = Frame::prediction(&self.spec, data)?;
        let mut values = Vec::with_capacity(frame.rows());
        let mut design_row = Vec::new();
        for row in 0..frame.rows() {
            let cohort = frame.cohort[row];
            let Some(fitted) = &self.cohorts[cohort] else {
                let summary = &self.diagnostics.cohorts[cohort];
                return Err(Error::Validation(format!(
                    "row {row} is in cohort '{}', which has no converged fit (outcome: {})",
                    summary.cohort,
                    summary.outcome.label()
                )));
            };
            design_row.clear();
            design_row.resize(fitted.design.width(), 0.0);
            fitted
                .design
                .row(
                    frame.x[row],
                    |term| frame.levels[term][row],
                    &mut design_row,
                )
                .map_err(|unseen| unseen_level(&self.spec, &frame, unseen, row))?;
            let fitted_value: f64 = design_row
                .iter()
                .zip(&fitted.coefficients)
                .map(|(entry, coefficient)| entry * coefficient)
                .sum();
            values.push(self.spec.response.transform.inverse(fitted_value));
        }
        Ok(values)
    }

    /// What the fit recorded about every declared cohort, in declared order:
    /// its outcome, counts, iterations, degrees of freedom, robust scale and
    /// threshold, smallest pivot, and the two check-grid numbers of its
    /// tabulated curve.
    pub fn get_diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// The fit as a [`PublishedCurve`]: every declared cohort in declared
    /// order with its summary, and the tabulated curve and categorical
    /// effects of each cohort that converged.
    ///
    /// The result embeds the spec, so it is served and stored on its own.
    /// Equal fits published with equal dates serialize to equal bytes.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Date of the fitted universe. It is a label carried on the
    ///   artifact: nothing is computed from it.
    pub fn publish(&self, as_of: Date) -> PublishedCurve {
        PublishedCurve {
            schema: PublishedCurveSchema::CurveFitPublishedCurve,
            as_of,
            spec: self.spec.clone(),
            cohorts: self
                .diagnostics
                .cohorts
                .iter()
                .zip(&self.cohorts)
                .map(|(summary, fitted)| PublishedCohort {
                    summary: summary.clone(),
                    curve: fitted.as_ref().map(|fitted| fitted.curve.clone()),
                })
                .collect(),
        }
    }
}

/// The fixed knots of the spec's spline term.
fn spline_knots(spec: &ModelSpec) -> Result<&[f64]> {
    spec.terms
        .iter()
        .find_map(|term| match term {
            Term::Spline {
                knots: Knots::Fixed { values },
                ..
            } => Some(values.as_slice()),
            Term::Categorical { .. } => None,
        })
        .ok_or_else(|| {
            Error::Validation(
                "curve-fit spec: a spec needs exactly one spline term to carry the level"
                    .to_string(),
            )
        })
}

/// The error for a row whose level its cohort did not see, in a term whose
/// `unseen` policy is `error`.
fn unseen_level(spec: &ModelSpec, frame: &Frame<'_>, unseen: UnseenLevel, row: usize) -> Error {
    let (name, column) = match &spec.terms[unseen.term] {
        Term::Categorical { name, column, .. } => (name.as_str(), column.as_str()),
        Term::Spline { name, x, .. } => (name.as_str(), x.as_str()),
    };
    let level = frame.levels[unseen.categorical][row];
    Error::Validation(format!(
        "column '{column}' holds '{level}' at row {row}, a level term '{name}' did not see in the row's cohort; the term's unseen policy is 'error'"
    ))
}
