//! The terms of a spec prepared for one cohort.
//!
//! Preparing is the only step that looks at training data: it freezes the
//! spline's supported range, on the basis the cohort's knots give, and each
//! categorical's levels and shares. After
//! that, fitting and prediction build every design row through
//! [`CohortDesign::row`], so calibration and prediction are one code path.
//!
//! A cohort addresses its coefficients locally, in term order, whether a
//! term is its own or shared with other cohorts of a joint fit. Where those
//! coefficients sit in the fit's one vector is the business of
//! [`CoefficientIndex`](crate::index::CoefficientIndex).
//!
//! A constraint compares hypothetical observations, and reads them through
//! the same prepared terms: [`CohortDesign::template`] gives the entries a
//! [`TemplateEffect`] list has in the categorical terms, and
//! [`CohortDesign::template_row`] the whole row at one `x`, clamped as every
//! other row is.

use std::ops::Range;

use finstack_quant_core::{Error, Result};

use crate::constraint::{RowTemplate, TemplateEffect};
use crate::data::Frame;
use crate::spec::{ModelSpec, Scope, Term, Unseen};
use crate::terms::{CategoricalState, SplineState};

/// The prepared terms of one cohort, with the layout of their coefficients.
#[derive(Debug, Clone)]
pub(crate) struct CohortDesign {
    /// The spline with the cohort's supported range.
    spline: SplineState,
    /// Index of the spline among the spec's terms.
    spline_term: usize,
    /// The categorical terms, in term order: the index of each among the
    /// spec's terms, and its levels and shares.
    categoricals: Vec<(usize, CategoricalState)>,
    /// The coefficients of each of the spec's terms, in term order.
    columns: Vec<Range<usize>>,
}

impl CohortDesign {
    /// Prepare the terms of `spec` on the rows `rows` of `frame`, which are
    /// one cohort's training rows and carry the fitting weights `weights`.
    ///
    /// `spline` is the spline on the cohort's knots and range. `shared` has
    /// one entry per categorical term, in term order: the state a shared
    /// term was prepared with on the rows of every cohort it is shared by,
    /// or `None` for a term the cohort prepares from its own rows.
    pub(crate) fn prepare(
        spec: &ModelSpec,
        spline: &SplineState,
        frame: &Frame<'_>,
        rows: &[usize],
        weights: &[f64],
        shared: &[Option<CategoricalState>],
    ) -> Self {
        let mut spline_term = 0;
        let mut categoricals = Vec::with_capacity(shared.len());
        let mut columns = Vec::with_capacity(spec.terms.len());
        let mut end = 0;
        for (index, term) in spec.terms.iter().enumerate() {
            let first = end;
            match term {
                Term::Spline { .. } => {
                    spline_term = index;
                    end += spline.basis().width();
                }
                Term::Categorical { unseen, .. } => {
                    let levels = &frame.levels[categoricals.len()];
                    let state = match &shared[categoricals.len()] {
                        Some(state) => state.for_cohort(rows.iter().map(|row| levels[*row])),
                        None => CategoricalState::prepare(
                            rows.iter()
                                .zip(weights)
                                .map(|(row, weight)| (levels[*row], *weight)),
                            *unseen,
                        ),
                    };
                    end += state.width();
                    categoricals.push((index, state));
                }
            }
            columns.push(first..end);
        }
        Self {
            spline: spline.clone(),
            spline_term,
            categoricals,
            columns,
        }
    }

    /// Total number of coefficients.
    pub(crate) fn width(&self) -> usize {
        self.columns.last().map_or(0, |columns| columns.end)
    }

    /// The coefficients of the spec's term at `term`.
    pub(crate) fn columns(&self, term: usize) -> Range<usize> {
        self.columns[term].clone()
    }

    /// The spline with the cohort's supported range.
    pub(crate) fn spline(&self) -> &SplineState {
        &self.spline
    }

    /// The coefficients of the spline.
    pub(crate) fn spline_columns(&self) -> Range<usize> {
        self.columns(self.spline_term)
    }

    /// The categorical terms, in term order: the index of each among the
    /// spec's terms, and its levels and shares.
    pub(crate) fn categoricals(&self) -> impl Iterator<Item = (usize, &CategoricalState)> {
        self.categoricals.iter().map(|(term, state)| (*term, state))
    }

    /// Write the design row of the observation at `index` of `frame` into
    /// `row`, which has one entry per coefficient.
    ///
    /// The observation's `x` is clamped to the supported range. A level absent
    /// from the term's training vocabulary (pooled for shared terms) contributes zero under `unseen: zero` and is an
    /// error under `unseen: error`. `spec` is the spec the terms were
    /// prepared from.
    pub(crate) fn row(
        &self,
        spec: &ModelSpec,
        frame: &Frame<'_>,
        index: usize,
        row: &mut [f64],
    ) -> Result<()> {
        self.spline
            .row(frame.x[index], &mut row[self.spline_columns()]);
        for ((term, state), levels) in self.categoricals().zip(&frame.levels) {
            let level = levels[index];
            let out = &mut row[self.columns(term)];
            match state.level_index(level) {
                Some(seen) => state.row(seen, out),
                None if state.unseen() == Unseen::Zero => out.fill(0.0),
                None => return Err(unseen_level(&spec.terms[term], level, index)),
            }
        }
        Ok(())
    }

    /// The entries a hypothetical observation has in the categorical terms,
    /// one entry per coefficient, with zero in the spline's.
    ///
    /// `observation.effects` says how each categorical term of `spec` enters: `average`
    /// leaves the term's entries zero, `level` gives them the level's design
    /// row, and `mix` the share-weighted sum of its levels' rows. The result
    /// is `None` if any named level is absent from this cohort, even for a
    /// shared term. `opposite` identifies a comparison with the same block's average.
    pub(crate) fn template(
        &self,
        spec: &ModelSpec,
        observation: &RowTemplate,
        opposite: Option<&RowTemplate>,
    ) -> Option<Vec<f64>> {
        let mut template = vec![0.0; self.width()];
        for (term, state) in self.categoricals() {
            let name = spec.terms[term].name();
            let out = &mut template[self.columns(term)];
            match observation
                .effects
                .iter()
                .find(|effect| effect.term() == name)
            {
                Some(TemplateEffect::Average { .. }) | None => {}
                Some(TemplateEffect::Level { level, .. }) => {
                    state.row(state.local_index(level)?, out);
                }
                Some(TemplateEffect::Mix { shares, .. }) => {
                    let mut row = vec![0.0; state.width()];
                    let mut magnitudes = vec![0.0; state.width()];
                    for (level, share) in shares {
                        state.row(state.local_index(level)?, &mut row);
                        for ((entry, magnitude), value) in
                            out.iter_mut().zip(&mut magnitudes).zip(&row)
                        {
                            let contribution = share * value;
                            *entry += contribution;
                            *magnitude += contribution.abs();
                        }
                    }
                    // Each coordinate has at most two nonzero summands, its
                    // own share and the dependent level's contribution.
                    // CURVE-FIT-009 §7 allows for roundoff only when identifying
                    // the whole mix with the average it is compared against.
                    let own_average = opposite.is_some_and(|other| {
                        (other.cohort == observation.cohort || spec.terms[term].scope() == Scope::Shared)
                            && other.effects.iter().any(|effect| {
                                matches!(effect, TemplateEffect::Average { term } if term == name)
                            })
                    });
                    if own_average
                        && out
                            .iter()
                            .zip(magnitudes)
                            .all(|(entry, magnitude)| entry.abs() <= 4.0 * f64::EPSILON * magnitude)
                    {
                        out.fill(0.0);
                    }
                }
            }
        }
        Some(template)
    }

    /// Write into `row` the design row of the hypothetical observation
    /// `template` (from [`Self::template`]) at `x`: the template's entries,
    /// with the spline's at `x` clamped to the supported range.
    pub(crate) fn template_row(&self, template: &[f64], x: f64, row: &mut [f64]) {
        row.copy_from_slice(template);
        self.spline.row(x, &mut row[self.spline_columns()]);
    }

    /// The penalty of the cohort, `sum_j lambda_j P_j`, row-major over every
    /// coefficient, with each hyperparameter read from `spec` for `cohort`.
    pub(crate) fn penalty(&self, spec: &ModelSpec, cohort: &str) -> Result<Vec<f64>> {
        let width = self.width();
        let mut penalty = vec![0.0; width * width];
        // A validated spec gives a spline only curvature penalties and a
        // categorical only ridge penalties.
        let curvature = (self.spline_term, self.spline.basis().penalty());
        let ridges = self
            .categoricals()
            .map(|(term, state)| (term, state.ridge()));
        for (term, block) in std::iter::once(curvature).chain(ridges) {
            let columns = self.columns(term);
            let size = columns.len();
            for item in spec.terms[term].penalties() {
                let lambda = spec.hyperparameter(item.weight(), cohort)?;
                for row in 0..size {
                    for column in 0..size {
                        penalty[(columns.start + row) * width + columns.start + column] +=
                            lambda * block[row * size + column];
                    }
                }
            }
        }
        Ok(penalty)
    }
}

/// The error for `level`, held at `row` by the column of `term`, which did
/// not see it and whose `unseen` policy is `error`.
fn unseen_level(term: &Term, level: &str, row: usize) -> Error {
    let seen_by = match term.scope() {
        Scope::PerCohort => "in the row's cohort",
        Scope::Shared => "in any fitted cohort",
    };
    Error::Validation(format!(
        "column '{}' holds '{level}' at row {row}, a level term '{}' did not see {seen_by}; the term's unseen policy is 'error'",
        term.column(),
        term.name()
    ))
}
