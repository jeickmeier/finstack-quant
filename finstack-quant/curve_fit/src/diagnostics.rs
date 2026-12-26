//! Per-cohort outcomes and diagnostics of a fit, and what its constraints
//! came to.
//!
//! What the data of one cohort cannot support is an outcome recorded here,
//! not an error: one thin cohort does not fail a run. A comparison that
//! could not be made is recorded here too, as skipped with its reason.

use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::constraint::{Comparison, Side};

/// Diagnostics of a fit: one summary per declared cohort, in declared order,
/// and one per comparison of the spec's constraints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostics {
    /// One summary per declared cohort, in the order the spec declares them.
    pub cohorts: Vec<CohortSummary>,
    /// The part of a joint fit's effective degrees of freedom that lies on
    /// the coefficients of its `shared` terms, which no cohort owns. The
    /// cohorts' own `degrees_of_freedom` and this number add up to the trace
    /// of the joint fit. Zero when no term is shared. Present only for a
    /// joint fit that converged.
    pub shared_degrees_of_freedom: Option<f64>,
    /// One summary per plain comparison of the spec's constraints, in
    /// declared order, with each ladder replaced by the comparisons it
    /// stands for. Empty when the spec has no constraint.
    pub constraints: Vec<ConstraintSummary>,
}

/// What a fit recorded about one cohort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CohortSummary {
    /// The cohort's label: a declared level, or the pooled label.
    pub cohort: String,
    /// How the cohort's fit ended.
    pub outcome: Outcome,
    /// Number of training rows in the cohort.
    pub observations: usize,
    /// Sum of the weight column over the cohort's rows, as given.
    pub weight_sum: f64,
    /// Kish effective sample size `(sum w)^2 / sum w^2` of the cohort's
    /// weights; zero for a cohort with no rows.
    pub effective_sample_size: f64,
    /// The knots the cohort's rows give its spline, ascending and in the
    /// units of the spline's `x` column: the spec's `fixed` knots as they
    /// are, or the `support` candidates the rows support. Under `support`
    /// knots a list of fewer than three is the outcome `unidentified` with
    /// the check `knots`, and says which candidates were kept. Empty for a
    /// cohort with no rows.
    pub knots: Vec<f64>,
    /// Number of reweighted solves run. Zero under squared loss, and for a
    /// cohort that was not solved. The cohorts of a joint fit share one
    /// solve and report its count.
    pub iterations: u32,
    /// Effective degrees of freedom `trace((H'WH + P)^-1 H'WH)`, with `W` the
    /// observation weights times the final robustness weights. In a joint
    /// fit it is the part of that trace on the cohort's own coefficients;
    /// the coefficients of shared terms are counted in
    /// [`Diagnostics::shared_degrees_of_freedom`]. Present only for a
    /// converged cohort.
    pub degrees_of_freedom: Option<f64>,
    /// Number of constraint rows that bind at the fit of the cohort's
    /// problem: its own fit, or the one fit of a joint spec, whose cohorts
    /// all report the same count. `degrees_of_freedom` does not subtract
    /// them, so it overstates the freedom of a fit this count is not zero
    /// for. Zero when the spec has no constraint. Present only for a
    /// converged cohort.
    pub binding_rows: Option<usize>,
    /// Residual scale the Huber threshold was last set from, on the fitting
    /// scale: 1.4826 times the weighted median absolute deviation. Absent
    /// under squared loss and for a cohort whose first solve was rejected.
    pub scale: Option<f64>,
    /// Huber threshold `max(floor, multiple * scale)` on the fitting scale.
    /// Absent whenever `scale` is.
    pub threshold: Option<f64>,
    /// Smallest Cholesky pivot of the penalized matrix, scaled to a unit
    /// diagonal and eliminated with diagonal pivoting, over every solve of
    /// the cohort. For an unidentified cohort it is the pivot that failed,
    /// which is negative when the factorization met a negative diagonal.
    /// The cohorts of a joint fit share one matrix and report its pivot.
    /// Absent for a cohort that was not solved.
    pub min_pivot: Option<f64>,
    /// Smallest value of the served base curve over the check grid, in the
    /// response's own units. The grid cuts every interval between two
    /// neighboring nodes of the tabulated curve into eight equal steps. A
    /// negative value flags a curve that goes below zero. Present only for
    /// a converged cohort.
    pub min_curve_value: Option<f64>,
    /// Largest absolute difference over the same check grid between the
    /// served base curve, interpolated through the published nodes, and the
    /// fitted one, in the response's own units. For the natural cubic basis
    /// the tabulation is exact, so this is rounding error. Present only for
    /// a converged cohort.
    pub tabulation_error: Option<f64>,
}

/// How a cohort's fit ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    /// The stop test passed after the scale was frozen; under squared loss,
    /// the single solve succeeded. Only a converged cohort is predicted and
    /// published.
    Converged {},
    /// The iteration budget ran out before the stop test passed. In a joint
    /// fit one stop test covers every fitted cohort, so all of them end
    /// this way together.
    NotConverged {},
    /// The data cannot identify the cohort's coefficients. A joint fit has
    /// one matrix, so a failed pivot check is the outcome of every cohort
    /// in it.
    Unidentified {
        /// The identifiability check that failed.
        check: IdentifiabilityCheck,
    },
    /// The cohort is declared but the table holds no row for it.
    NoData {},
    /// The fit without the constraints converged, and the solve under them
    /// gave no fit that can be shown to hold every constraint row within
    /// `control.feasibility_tolerance`. The cohort is not predicted or
    /// published, and the comparisons that name it are skipped. In a joint
    /// fit every fitted cohort ends this way together. The constraints are
    /// not shown to be impossible: rows no curve can meet are an error of
    /// the whole fit, which names the constraint.
    SolveFailed {
        /// What the solver did.
        failure: SolveFailure,
    },
}

/// What the solver of a constrained fit did when it gave no fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SolveFailure {
    /// It stopped without a fit and without a proof that the constraints
    /// cannot hold: it used up its own iterations or lost its footing
    /// numerically, or, under the Huber loss, called infeasible under new
    /// weights the rows it had satisfied before.
    Stopped,
    /// Its fit left a constraint row outside
    /// `control.feasibility_tolerance`. That tolerance is an absolute
    /// amount on the fitting scale, and this is the outcome when it is
    /// below what the arithmetic resolves: on a problem close to the pivot
    /// threshold, or under constraints that force very large coefficients.
    RowOutsideTolerance,
}

/// An identifiability check a cohort can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdentifiabilityCheck {
    /// The cohort's rows hold fewer than two distinct values of the spline's
    /// `x`, so not even a straight line is determined.
    DistinctX,
    /// The penalized matrix was rejected by the factorization, or its
    /// smallest scaled pivot fell below `control.min_pivot`.
    Pivot,
    /// The cohort's rows support fewer than three of the spline's candidate
    /// knots, so no natural cubic spline can be built on them. Only under
    /// `support` knots.
    Knots,
}

/// What one comparison of the spec's constraints came to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConstraintSummary {
    /// The comparison: a declared one, or one of those a ladder stands for,
    /// which carries the ladder's name.
    pub comparison: Comparison,
    /// Whether the fit was held to it.
    pub outcome: ConstraintOutcome,
    /// One entry per grid row, in grid order. Empty when the comparison was
    /// skipped.
    pub rows: Vec<ConstraintRow>,
    /// Largest amount by which the fitted curves miss the comparison, on
    /// the fitting scale, and zero when it is met wherever it is measured.
    ///
    /// Under `ge` it is how far `high - low` falls short of the gap on a
    /// finer grid: the comparison's own points and both ends of each side's
    /// supported range, which span the union of the two ranges, with every
    /// interval between them cut into eight equal steps. The fit holds the
    /// comparison at its own grid points only, so this is what the grid
    /// misses: between its points, and from its ends to the ends of the
    /// union. Under the `consecutive` pairing the finer points are compared
    /// neighbor to neighbor with an eighth of the gap, which is the grid's
    /// own requirement only when the gap is zero or the finer points are
    /// the eighths of the grid's own intervals.
    ///
    /// Under `eq` it is how far `high - low` is from the gap at the
    /// comparison's own grid points, which is the largest absolute slack of
    /// its rows and within `control.feasibility_tolerance`. An equality
    /// says nothing about the curve away from its points, and nothing is
    /// measured there.
    ///
    /// Absent when the comparison was skipped.
    pub max_violation: Option<f64>,
}

/// Whether a fit was held to a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConstraintOutcome {
    /// Its rows were part of the fit, which satisfies each of them within
    /// `control.feasibility_tolerance`.
    Enforced {},
    /// It gave no rows, and the fit does not answer for it.
    Skipped {
        /// Why it gave no rows.
        reason: SkipReason,
    },
}

/// Why a comparison gave no rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// A cohort it names has no converged fit: it has no rows, the data
    /// does not identify it, its fit did not converge, with the constraints
    /// or before them, or the solve under the constraints failed. Its
    /// neighbors in a ladder are not compared with one another in its
    /// place.
    CohortNotFitted,
    /// It names a level that the term did not see in the rows it was fitted
    /// on, so there is no estimate of the level's effect to compare. The
    /// term's `unseen` policy governs prediction and serving and does not
    /// change this.
    UnseenLevel,
    /// Its stepped grid has no point, because the supported ranges of its
    /// two sides do not overlap, or has a single point under the
    /// `consecutive` pairing, because the span it covers is one point.
    EmptyGrid,
}

/// One grid row of a comparison at the fit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConstraintRow {
    /// Where the high side is read, in the units of the spline's `x`
    /// column.
    pub high_x: f64,
    /// Where the low side is read. Equal to `high_x` under the `same`
    /// pairing, and the grid point before it under `consecutive`.
    pub low_x: f64,
    /// `high - low - gap` at the fit, on the fitting scale: not below minus
    /// `control.feasibility_tolerance` under `ge`, and within it of zero
    /// under `eq`.
    pub slack: f64,
    /// Whether the row binds: its slack is within
    /// `control.feasibility_tolerance` of zero, and the row involves at
    /// least one coefficient. A row both of whose sides are read at the
    /// same clamped point of the same curve involves none and never binds.
    pub binding: bool,
    /// Lagrange multiplier of the row at the weights of the final solve:
    /// the rate at which the fit's objective falls as the gap is relaxed.
    /// Zero for a row that does not bind. Not unique when rows that bind
    /// depend on one another, which a grid denser than the spline produces
    /// as a matter of course; the fitted curves and the slacks are unique
    /// all the same.
    pub multiplier: f64,
}

impl CohortSummary {
    /// The summary of a cohort the table holds no row for. A cohort that
    /// has rows starts from it too.
    pub(crate) fn no_data(cohort: &str) -> Self {
        Self {
            cohort: cohort.to_owned(),
            outcome: Outcome::NoData {},
            observations: 0,
            weight_sum: 0.0,
            effective_sample_size: 0.0,
            knots: Vec::new(),
            iterations: 0,
            degrees_of_freedom: None,
            binding_rows: None,
            scale: None,
            threshold: None,
            min_pivot: None,
            min_curve_value: None,
            tabulation_error: None,
        }
    }
}

impl Outcome {
    /// Label used in messages: the wire value of `status`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Converged {} => "converged",
            Self::NotConverged {} => "not_converged",
            Self::Unidentified { .. } => "unidentified",
            Self::NoData {} => "no_data",
            Self::SolveFailed { .. } => "solve_failed",
        }
    }
}

impl Diagnostics {
    /// One row per declared cohort, in declared order: `cohort` and `status`
    /// (the outcome's wire value), `check` (the failed identifiability check
    /// of an `unidentified` cohort, else null), `failure` (what the solver
    /// did for a `solve_failed` cohort, else null), `observations`,
    /// `weight_sum`, `effective_sample_size`, `knots` (the cohort's knots as
    /// text, ascending and comma-separated, empty for a cohort with no rows),
    /// `iterations`, and the nullable `degrees_of_freedom`, `binding_rows`,
    /// `scale`, `threshold`, `min_pivot`, `min_curve_value` and
    /// `tabulation_error` of [`CohortSummary`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] only if the table
    /// cannot be assembled, which equal-length columns built here do not
    /// cause.
    pub fn get_cohort_rows(&self) -> Result<TableEnvelope> {
        let rows = &self.cohorts;
        let columns = vec![
            text(rows, "cohort", |c| c.cohort.clone()),
            text(rows, "status", |c| c.outcome.label().to_owned()),
            optional_label(rows, "check", |c| match c.outcome {
                Outcome::Unidentified { check } => Some(check),
                _ => None,
            })?,
            optional_label(rows, "failure", |c| match c.outcome {
                Outcome::SolveFailed { failure } => Some(failure),
                _ => None,
            })?,
            count(rows, "observations", |c| c.observations),
            number(rows, "weight_sum", |c| c.weight_sum),
            number(rows, "effective_sample_size", |c| c.effective_sample_size),
            text(rows, "knots", |c| {
                let knots: Vec<String> = c.knots.iter().map(f64::to_string).collect();
                knots.join(", ")
            }),
            TableColumn::new(
                "iterations",
                TableColumnData::UInt32(rows.iter().map(|c| c.iterations).collect()),
            ),
            optional_number(rows, "degrees_of_freedom", |c| c.degrees_of_freedom),
            TableColumn::new(
                "binding_rows",
                TableColumnData::NullableInt64(
                    rows.iter()
                        .map(|c| c.binding_rows.map(|n| n as i64))
                        .collect(),
                ),
            ),
            optional_number(rows, "scale", |c| c.scale),
            optional_number(rows, "threshold", |c| c.threshold),
            optional_number(rows, "min_pivot", |c| c.min_pivot),
            optional_number(rows, "min_curve_value", |c| c.min_curve_value),
            optional_number(rows, "tabulation_error", |c| c.tabulation_error),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// One row per comparison of the spec's constraints, in the order of
    /// [`Diagnostics::constraints`]: `name`, `high` and `low` (the cohort a
    /// side reads, null for a constant side), `relation` (`ge` or `eq`),
    /// `gap` on the fitting scale, `status` (`enforced` or `skipped`),
    /// `reason` (why a skipped comparison gave no rows, else null),
    /// `grid_points` (number of grid rows), `binding_points` (how many of
    /// them bind) and the nullable `max_violation` on the fitting scale.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] only if the table
    /// cannot be assembled, which equal-length columns built here do not
    /// cause.
    pub fn get_constraint_rows(&self) -> Result<TableEnvelope> {
        let rows = &self.constraints;
        let columns = vec![
            text(rows, "name", |c| c.comparison.name.clone()),
            optional_text(rows, "high", |c| side_cohort(&c.comparison.high)),
            optional_text(rows, "low", |c| side_cohort(&c.comparison.low)),
            TableColumn::new(
                "relation",
                TableColumnData::String(
                    rows.iter()
                        .map(|c| serde_label(&c.comparison.relation))
                        .collect::<Result<_>>()?,
                ),
            ),
            number(rows, "gap", |c| c.comparison.gap),
            text(rows, "status", |c| match c.outcome {
                ConstraintOutcome::Enforced {} => "enforced".to_owned(),
                ConstraintOutcome::Skipped { .. } => "skipped".to_owned(),
            }),
            optional_label(rows, "reason", |c| match c.outcome {
                ConstraintOutcome::Skipped { reason } => Some(reason),
                ConstraintOutcome::Enforced {} => None,
            })?,
            count(rows, "grid_points", |c| c.rows.len()),
            count(rows, "binding_points", |c| {
                c.rows.iter().filter(|row| row.binding).count()
            }),
            optional_number(rows, "max_violation", |c| c.max_violation),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Every grid row of every comparison, in comparison order and then grid
    /// order: `name`, `high` and `low` (the cohort a side reads, null for a
    /// constant side), `high_x` and `low_x` (where each side is read, in the
    /// units of the spline's `x`), `slack` (`high - low - gap` on the fitting
    /// scale), `binding` and `multiplier`. A skipped comparison has no rows.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] only if the table
    /// cannot be assembled, which equal-length columns built here do not
    /// cause.
    pub fn get_constraint_grid_rows(&self) -> Result<TableEnvelope> {
        let rows: Vec<(&ConstraintSummary, &ConstraintRow)> = self
            .constraints
            .iter()
            .flat_map(|summary| summary.rows.iter().map(move |row| (summary, row)))
            .collect();
        let columns = vec![
            text(&rows, "name", |(c, _)| c.comparison.name.clone()),
            optional_text(&rows, "high", |(c, _)| side_cohort(&c.comparison.high)),
            optional_text(&rows, "low", |(c, _)| side_cohort(&c.comparison.low)),
            number(&rows, "high_x", |(_, row)| row.high_x),
            number(&rows, "low_x", |(_, row)| row.low_x),
            number(&rows, "slack", |(_, row)| row.slack),
            TableColumn::new(
                "binding",
                TableColumnData::Boolean(rows.iter().map(|(_, row)| row.binding).collect()),
            ),
            number(&rows, "multiplier", |(_, row)| row.multiplier),
        ];
        TableEnvelope::new(columns, Default::default())
    }
}

/// Cohort a comparison side reads; `None` for a constant side.
fn side_cohort(side: &Side) -> Option<String> {
    match side {
        Side::Row(template) => Some(template.cohort.clone()),
        Side::Constant { .. } => None,
    }
}

fn text<R>(rows: &[R], name: &str, value: impl Fn(&R) -> String) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::String(rows.iter().map(value).collect()),
    )
}

fn optional_text<R>(rows: &[R], name: &str, value: impl Fn(&R) -> Option<String>) -> TableColumn {
    TableColumn::nullable_string(name, rows.iter().map(value))
}

/// The wire value of a unit-variant enum, or null.
fn optional_label<R, T: Serialize>(
    rows: &[R],
    name: &str,
    value: impl Fn(&R) -> Option<T>,
) -> Result<TableColumn> {
    let labels: Vec<Option<String>> = rows
        .iter()
        .map(|row| value(row).as_ref().map(serde_label).transpose())
        .collect::<Result<_>>()?;
    Ok(TableColumn::nullable_string(name, labels))
}

fn number<R>(rows: &[R], name: &str, value: impl Fn(&R) -> f64) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::Float64(rows.iter().map(value).collect()),
    )
}

/// Not core's `nullable_finite_f64`, which reports a non-finite value as
/// missing: here a null means only that the number does not apply.
fn optional_number<R>(rows: &[R], name: &str, value: impl Fn(&R) -> Option<f64>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableFloat64(rows.iter().map(value).collect()),
    )
}

fn count<R>(rows: &[R], name: &str, value: impl Fn(&R) -> usize) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::Int64(rows.iter().map(|row| value(row) as i64).collect()),
    )
}
