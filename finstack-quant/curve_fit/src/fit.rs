//! Fitting a spec to a table, and predicting from the fit.

use finstack_quant_core::dates::Date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_core::{Error, Result};

use crate::constraint::{Comparison, Fitted, Problem, plan, skipped};
use crate::data::Frame;
use crate::design::{CohortDesign, UnseenLevel};
use crate::diagnostics::{
    CohortSummary, ConstraintSummary, Diagnostics, IdentifiabilityCheck, Outcome, SkipReason,
};
use crate::index::CoefficientIndex;
use crate::publish::{
    CohortCurve, PublishedCohort, PublishedConstraint, PublishedCurve, PublishedCurveSchema,
    tabulate,
};
use crate::solve::{Block, Fit, System, solve_problem};
use crate::spec::{Knots, ModelSpec, Scope, Term};
use crate::terms::{CategoricalState, KnotPolicy, NaturalCubic};
use crate::weights::{fitting_weights, summarize};

/// A spec fitted to a table: per-cohort term states, coefficients and
/// diagnostics.
///
/// Built by [`fit`]. It predicts for any rows whose cohort converged, and
/// reports what happened to every declared cohort through
/// [`Self::get_diagnostics`]. It is an in-memory result, not a persisted
/// contract. Whatever the cohort mode, each cohort holds its own prepared
/// terms and coefficients, a shared term's among them.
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
    /// One coefficient per design column, on the fitting scale. The
    /// coefficients of a shared term are the same in every cohort.
    coefficients: Vec<f64>,
    /// The cohort's curve as it is published.
    curve: CohortCurve,
}

/// A declared cohort whose rows can carry a fit.
#[derive(Debug)]
struct Member<'a> {
    /// Position among the declared cohorts.
    cohort: usize,
    /// The cohort's training rows, as row indices of the frame.
    rows: &'a [usize],
    /// The weights the cohort is fitted with.
    weights: Vec<f64>,
    /// The spline basis on the cohort's knots.
    basis: NaturalCubic,
}

/// What every problem of a fit reads.
#[derive(Debug)]
struct Inputs<'a> {
    spec: &'a ModelSpec,
    frame: &'a Frame<'a>,
    /// The declared cohort labels.
    labels: &'a [&'a str],
    /// The plain comparisons of the spec's constraints, in declared order.
    comparisons: &'a [Comparison],
}

/// What the problems of a fit write.
#[derive(Debug)]
struct Outputs {
    /// One summary per declared cohort.
    summaries: Vec<CohortSummary>,
    /// The fit of each declared cohort that converged.
    cohorts: Vec<Option<FittedCohort>>,
    /// What each comparison came to, for those a converged problem holds.
    constraints: Vec<Option<ConstraintSummary>>,
}

/// Fit `spec` to `data`.
///
/// The spec and the whole table are checked before anything is fitted.
/// Under the `independent` and `pooled` cohort modes each cohort is then
/// fitted on its own, serially and in the order the spec declares them.
/// Under the `joint` mode every cohort with enough data is fitted in one
/// problem with one coefficient vector: a `per_cohort` term has a block of
/// coefficients per cohort and a `shared` term one block for all. The fit is
/// a deterministic function of the table as given, row order included: row
/// order fixes the order of floating-point accumulation and breaks ties in
/// the weighted median.
///
/// What the data of one cohort cannot support is not an error. A cohort with
/// no rows, a cohort the data cannot identify and a fit that runs out of
/// iterations each get an outcome in [`FittedModel::get_diagnostics`]. A
/// cohort with no rows, with fewer than two distinct `x`, or whose rows
/// support fewer than three candidate knots never enters a solve, and the
/// other cohorts are fitted as usual. In a joint fit the
/// cohorts that do enter share one solve, so a rejected pivot, an
/// exhausted budget or a failed solve under the constraints is the outcome
/// of all of them.
///
/// The spec's constraints are held at their grid points. A problem is first
/// fitted without them; when that fit already satisfies every row it is the
/// result, unchanged. Otherwise the fit is the minimizer among the
/// coefficients the rows allow, and under a robust loss the loop goes on at
/// the thresholds the first fit froze. A comparison that names a cohort
/// with no converged fit, a level that cannot be served for its cohort, or
/// a grid with no point gives no rows and is reported as skipped in
/// [`FittedModel::get_diagnostics`].
///
/// # Arguments
///
/// * `spec` - The model to fit. It must pass [`ModelSpec::validate`].
/// * `data` - Training rows. The spec names every column read: the cohort
///   column (when cohorts are independent or joint), the response, the
///   weights, the spline's `x` and each categorical's column. A numeric
///   column is `Float64` or `NullableFloat64`; a cohort or categorical
///   column is `String` or `NullableString`. Other columns are ignored.
///   Nothing is dropped: a null, a non-finite number, a weight that is not
///   positive, an empty level or an undeclared cohort value is an error.
///
/// # Errors
///
/// Returns [`Error::Validation`] when the spec fails validation; when a
/// column the spec names is absent or has another type; or when a value is
/// null, non-finite, a non-positive weight, an empty level or an undeclared
/// cohort, naming the column and the first offending row (counted from
/// zero); when no coefficients satisfy the constraints, or an equality
/// repeats the other equalities and contradicts them, naming the
/// constraint, its two sides and the grid point; or when a stepped grid
/// would have more than 10,000
/// points. Also fails when the normal equations of a solve overflow to a
/// non-finite number, and with a computation error when the solver's
/// library rejects the program it is handed, which no input is known to
/// cause.
///
/// A constrained solve that does not finish, or that leaves a row outside
/// `control.feasibility_tolerance`, is not an error: it is the outcome
/// `solve_failed` of the cohorts of that problem, and the other cohorts are
/// fitted as usual.
pub fn fit(spec: &ModelSpec, data: &TableEnvelope) -> Result<FittedModel> {
    spec.validate()?;
    let frame = Frame::training(spec, data)?;
    let knots = KnotPolicy::new(spline_knots(spec)?)?;
    let labels = spec.cohort.labels();
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); labels.len()];
    for (row, cohort) in frame.cohort.iter().enumerate() {
        rows[*cohort].push(row);
    }
    let mut summaries = Vec::with_capacity(labels.len());
    let mut members = Vec::new();
    for (cohort, (label, rows)) in labels.iter().zip(&rows).enumerate() {
        let (summary, admitted) = admit(spec, &knots, &frame, label, rows)?;
        summaries.push(summary);
        if let Some(Admitted { weights, basis }) = admitted {
            members.push(Member {
                cohort,
                rows,
                weights,
                basis,
            });
        }
    }

    let comparisons = spec.comparisons();
    let inputs = Inputs {
        spec,
        frame: &frame,
        labels: &labels,
        comparisons: &comparisons,
    };
    let mut outputs = Outputs {
        summaries,
        cohorts: labels.iter().map(|_| None).collect(),
        constraints: comparisons.iter().map(|_| None).collect(),
    };
    let mut shared_degrees_of_freedom = None;
    if spec.cohort.is_joint() {
        if !members.is_empty() {
            shared_degrees_of_freedom = fit_problem(&inputs, &members, &mut outputs)?;
        }
    } else {
        for member in members.chunks(1) {
            fit_problem(&inputs, member, &mut outputs)?;
        }
    }
    // A comparison no converged problem holds names a cohort with no fit.
    let constraints = comparisons
        .iter()
        .zip(outputs.constraints)
        .map(|(comparison, summary)| {
            summary.unwrap_or_else(|| skipped(comparison, SkipReason::CohortNotFitted))
        })
        .collect();
    Ok(FittedModel {
        spec: spec.clone(),
        cohorts: outputs.cohorts,
        diagnostics: Diagnostics {
            cohorts: outputs.summaries,
            shared_degrees_of_freedom,
            constraints,
        },
    })
}

/// What a cohort whose rows can carry a fit is fitted with.
#[derive(Debug)]
struct Admitted {
    /// The fitting weights of the cohort's rows, in row order.
    weights: Vec<f64>,
    /// The spline basis on the cohort's knots.
    basis: NaturalCubic,
}

/// The summary a cohort starts with and, when its rows can carry a fit,
/// what it is fitted with. A cohort with no rows, with fewer than two
/// distinct `x`, or whose rows support fewer than three candidate knots
/// gets its outcome here and never enters a solve. Every cohort with rows
/// gets its knots here.
fn admit(
    spec: &ModelSpec,
    knots: &KnotPolicy<'_>,
    frame: &Frame<'_>,
    label: &str,
    rows: &[usize],
) -> Result<(CohortSummary, Option<Admitted>)> {
    let raw: Vec<f64> = rows.iter().map(|row| frame.weights[*row]).collect();
    let weight_summary = summarize(&raw);
    let mut summary = CohortSummary {
        cohort: label.to_string(),
        outcome: Outcome::NoData {},
        observations: rows.len(),
        weight_sum: weight_summary.sum,
        effective_sample_size: weight_summary.effective_sample_size,
        knots: Vec::new(),
        iterations: 0,
        degrees_of_freedom: None,
        binding_rows: None,
        scale: None,
        threshold: None,
        min_pivot: None,
        min_curve_value: None,
        tabulation_error: None,
    };
    if rows.is_empty() {
        return Ok((summary, None));
    }
    let chosen = knots.choose(rows.iter().map(|row| frame.x[*row]))?;
    summary.knots = chosen.knots;
    // A curvature penalty leaves a straight line unpenalized, and a line
    // needs two distinct points.
    let (low, high) = rows
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), row| {
            (low.min(frame.x[*row]), high.max(frame.x[*row]))
        });
    summary.outcome = Outcome::Unidentified {
        check: IdentifiabilityCheck::DistinctX,
    };
    if low >= high {
        return Ok((summary, None));
    }
    let Some(basis) = chosen.basis else {
        summary.outcome = Outcome::Unidentified {
            check: IdentifiabilityCheck::Knots,
        };
        return Ok((summary, None));
    };
    let weights = fitting_weights(&spec.weights, &raw, weight_summary);
    Ok((summary, Some(Admitted { weights, basis })))
}

/// Fit the cohorts `problem` in one solve under the comparisons that name
/// them, writing each cohort's outcome into its summary and, when the solve
/// converged, its fit and what each comparison came to.
///
/// Returns the part of the effective degrees of freedom on the coefficients
/// of shared terms when the solve converged.
fn fit_problem(
    inputs: &Inputs<'_>,
    problem: &[Member<'_>],
    outputs: &mut Outputs,
) -> Result<Option<f64>> {
    let Inputs {
        spec,
        frame,
        labels,
        comparisons,
    } = *inputs;
    let Outputs {
        summaries,
        cohorts,
        constraints,
    } = outputs;
    let shared = shared_levels(spec, frame, problem);
    let designs: Vec<CohortDesign> = problem
        .iter()
        .map(|member| {
            CohortDesign::prepare(
                spec,
                &member.basis,
                frame,
                member.rows,
                &member.weights,
                &shared,
            )
        })
        .collect();
    let index = CoefficientIndex::new(spec, &designs);

    let mut matrices = Vec::with_capacity(problem.len());
    let mut responses = Vec::with_capacity(problem.len());
    for (member, design) in problem.iter().zip(&designs) {
        let width = design.width();
        let mut matrix = vec![0.0; member.rows.len() * width];
        for (row, out) in member.rows.iter().zip(matrix.chunks_exact_mut(width)) {
            // Every training level was seen when the terms were prepared.
            design
                .row(frame.x[*row], |term| frame.levels[term][*row], out)
                .map_err(|unseen| unseen_level(spec, frame, unseen, *row))?;
        }
        matrices.push(matrix);
        let response: Vec<f64> = member
            .rows
            .iter()
            .map(|row| spec.response.transform.forward(frame.response[*row]))
            .collect();
        responses.push(response);
    }
    let labelled: Vec<(&str, &CohortDesign)> = problem
        .iter()
        .zip(&designs)
        .map(|(member, design)| (labels[member.cohort], design))
        .collect();
    let penalty = index.penalty(spec, &labelled)?;
    let blocks = problem
        .iter()
        .enumerate()
        .map(|(position, member)| Block {
            design: &matrices[position],
            response: &responses[position],
            weights: &member.weights,
            columns: index.columns(position).to_vec(),
        })
        .collect();

    let Some(system) = System::new(blocks, &penalty, spec.control.min_pivot)? else {
        for member in problem {
            let summary = &mut summaries[member.cohort];
            summary.outcome = Outcome::Unidentified {
                check: IdentifiabilityCheck::Pivot,
            };
            summary.min_pivot = Some(0.0);
        }
        return Ok(None);
    };
    let held = Problem {
        spec,
        labels: problem.iter().map(|member| labels[member.cohort]).collect(),
        designs: &designs,
        index: &index,
    };
    let plan = plan(&held, comparisons)?;
    let solve = match solve_problem(&system, &spec.loss, &spec.control, &plan.rows)? {
        Fit::Ended(solve) => *solve,
        Fit::Refused(refusal) => return Err(plan.refusal(comparisons, refusal)),
    };
    for (position, member) in problem.iter().enumerate() {
        let summary = &mut summaries[member.cohort];
        summary.outcome = solve.outcome;
        summary.iterations = solve.iterations;
        summary.min_pivot = solve.min_pivot;
        if let Some(scales) = &solve.scales {
            let (scale, threshold) = scales[position];
            summary.scale = Some(scale);
            summary.threshold = Some(threshold);
        }
    }
    let Some(solution) = solve.solution else {
        return Ok(None);
    };
    let (slacks, multipliers) = solve
        .rows
        .map(|rows| (rows.slacks, rows.multipliers))
        .unwrap_or_default();
    let reports = plan.report(
        &held,
        comparisons,
        &Fitted {
            coefficients: &solution.coefficients,
            slacks: &slacks,
            multipliers: &multipliers,
            tolerance: spec.control.feasibility_tolerance,
        },
    );
    let binding = reports
        .iter()
        .flat_map(|(_, summary)| &summary.rows)
        .filter(|row| row.binding)
        .count();
    for (comparison, summary) in reports {
        constraints[comparison] = Some(summary);
    }
    let trace = solution.degrees_of_freedom(index.owners(), problem.len() + 1)?;
    for (position, (member, design)) in problem.iter().zip(designs).enumerate() {
        let coefficients: Vec<f64> = index
            .columns(position)
            .iter()
            .map(|column| solution.coefficients[*column])
            .collect();
        let tabulated = tabulate(spec, &design, &coefficients)?;
        let summary = &mut summaries[member.cohort];
        summary.degrees_of_freedom = Some(trace[position]);
        summary.binding_rows = Some(binding);
        summary.min_curve_value = Some(tabulated.min_value);
        summary.tabulation_error = Some(tabulated.tabulation_error);
        cohorts[member.cohort] = Some(FittedCohort {
            design,
            coefficients,
            curve: tabulated.curve,
        });
    }
    Ok(Some(trace[problem.len()]))
}

/// The state of each categorical term that is shared, prepared on the rows
/// of every cohort of `problem` in cohort order and then row order; `None`
/// for a term each cohort prepares from its own rows. One entry per
/// categorical term, in term order.
fn shared_levels(
    spec: &ModelSpec,
    frame: &Frame<'_>,
    problem: &[Member<'_>],
) -> Vec<Option<CategoricalState>> {
    let mut states = Vec::new();
    for term in &spec.terms {
        let Term::Categorical { unseen, scope, .. } = term else {
            continue;
        };
        let levels = &frame.levels[states.len()];
        states.push((*scope == Scope::Shared).then(|| {
            CategoricalState::prepare(
                problem.iter().flat_map(|member| {
                    member
                        .rows
                        .iter()
                        .zip(&member.weights)
                        .map(|(row, weight)| (levels[*row], *weight))
                }),
                *unseen,
            )
        }));
    }
    states
}

impl FittedModel {
    /// The spec the model was fitted from.
    ///
    /// A host that builds a table for [`Self::predict`] from a wider data
    /// frame takes the column names from it
    /// ([`ModelSpec::get_prediction_columns`]).
    pub fn get_spec(&self) -> &ModelSpec {
        &self.spec
    }

    /// Predicted values for `data`, one per row and in row order, on the
    /// response's own scale.
    ///
    /// Each row is predicted from its own cohort's fit: the spline at the
    /// row's `x`, clamped to the range of `x` the cohort was fitted on, plus
    /// the effect of the row's level in each categorical term. A level the
    /// term's training rows did not hold (the cohort's own rows, or the rows
    /// of every fitted cohort for a `shared` term) contributes zero when the
    /// term's `unseen` policy is `zero` and is an error when it is `error`.
    ///
    /// # Arguments
    ///
    /// * `data` - Rows to predict. The cohort column (when cohorts are
    ///   independent or joint), the spline's `x` and each categorical's
    ///   column are
    ///   read, with the same column types as [`fit`] takes. The response and
    ///   weight columns are not read and may be absent.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when a column is absent or has another
    /// type; when a value is null, non-finite, an empty level or an
    /// undeclared cohort; when a row's cohort has no converged fit; or when
    /// a row holds a level its term did not see in training and the term's
    /// `unseen` policy is `error`. The message names the column and the
    /// first offending row, counted from zero.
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
    /// knots, threshold, smallest pivot, and the two check-grid numbers of
    /// its tabulated curve; and what each comparison of the spec's
    /// constraints came to.
    pub fn get_diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// The fit as a [`PublishedCurve`]: every declared cohort in declared
    /// order with its summary, the tabulated curve and categorical effects
    /// of each cohort that converged, and whether the fit was held to each
    /// comparison of the spec's constraints.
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
            shared_degrees_of_freedom: self.diagnostics.shared_degrees_of_freedom,
            constraints: self
                .diagnostics
                .constraints
                .iter()
                .map(|summary| PublishedConstraint {
                    comparison: summary.comparison.clone(),
                    outcome: summary.outcome,
                    max_violation: summary.max_violation,
                })
                .collect(),
        }
    }
}

/// Where the spec's spline term takes its knots from.
fn spline_knots(spec: &ModelSpec) -> Result<&Knots> {
    spec.terms
        .iter()
        .find_map(|term| match term {
            Term::Spline { knots, .. } => Some(knots),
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
    let seen_by = match spec.terms[unseen.term].scope() {
        Scope::PerCohort => "in the row's cohort",
        Scope::Shared => "in any fitted cohort",
    };
    Error::Validation(format!(
        "column '{column}' holds '{level}' at row {row}, a level term '{name}' did not see {seen_by}; the term's unseen policy is 'error'"
    ))
}
