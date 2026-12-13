//! The layout of the coefficient vector of one problem.
//!
//! A problem is the cohorts solved together: one cohort of an independent or
//! pooled fit, or every fitted cohort of a joint fit. Each cohort keeps its
//! own prepared terms and addresses its coefficients locally, in term order.
//! The index gives each of them a position in the problem's one vector:
//!
//! ```text
//! [ cohort 1: its per-cohort terms, in term order ]
//! [ cohort 2: its per-cohort terms, in term order ]
//!   ...
//! [ the shared terms, in term order ]
//! ```
//!
//! With no shared term the vector is the cohorts' own vectors end to end,
//! and with one cohort it is that cohort's vector unchanged.

use finstack_quant_core::Result;

use crate::design::CohortDesign;
use crate::spec::{ModelSpec, Scope};

/// Where each coefficient of each cohort sits in a problem's vector, and
/// which cohort each position belongs to.
#[derive(Debug)]
pub(crate) struct CoefficientIndex {
    /// For each cohort of the problem, the position in the problem's vector
    /// of each of its local coefficients.
    columns: Vec<Vec<usize>>,
    /// For each position, the cohort that owns it, counted within the
    /// problem; the number of cohorts for a coefficient of a shared term.
    owners: Vec<usize>,
}

impl CoefficientIndex {
    /// Lay out the coefficients of `designs`, the prepared terms of the
    /// problem's cohorts in order, under the term scopes of `spec`. A shared
    /// term has the same width in every design.
    pub(crate) fn new(spec: &ModelSpec, designs: &[CohortDesign]) -> Self {
        let mut columns: Vec<Vec<usize>> = designs
            .iter()
            .map(|design| vec![0; design.width()])
            .collect();
        let mut owners = Vec::new();
        for (cohort, design) in designs.iter().enumerate() {
            for ((state, offset), term) in design.terms().zip(&spec.terms) {
                if term.scope() == Scope::PerCohort {
                    for column in &mut columns[cohort][offset..offset + state.width()] {
                        *column = owners.len();
                        owners.push(cohort);
                    }
                }
            }
        }
        for (position, term) in spec.terms.iter().enumerate() {
            if term.scope() != Scope::Shared {
                continue;
            }
            let first = owners.len();
            let mut width = 0;
            for (cohort, design) in designs.iter().enumerate() {
                if let Some((state, offset)) = design.terms().nth(position) {
                    width = state.width();
                    for (step, column) in columns[cohort][offset..offset + width]
                        .iter_mut()
                        .enumerate()
                    {
                        *column = first + step;
                    }
                }
            }
            owners.resize(first + width, designs.len());
        }
        Self { columns, owners }
    }

    /// Number of coefficients of the problem.
    pub(crate) fn width(&self) -> usize {
        self.owners.len()
    }

    /// The position in the problem's vector of each local coefficient of
    /// the cohort at `cohort` within the problem.
    pub(crate) fn columns(&self, cohort: usize) -> &[usize] {
        &self.columns[cohort]
    }

    /// For each position, the cohort that owns it, counted within the
    /// problem; the number of cohorts for a coefficient of a shared term.
    pub(crate) fn owners(&self) -> &[usize] {
        &self.owners
    }

    /// The penalty of the problem, row-major over every coefficient:
    /// each cohort's own penalty at its positions, with the penalty of a
    /// shared term entered once.
    ///
    /// `cohorts` gives the label and the prepared terms of each cohort of
    /// the problem, in the order the index was built from.
    pub(crate) fn penalty(
        &self,
        spec: &ModelSpec,
        cohorts: &[(&str, &CohortDesign)],
    ) -> Result<Vec<f64>> {
        let width = self.width();
        let mut penalty = vec![0.0; width * width];
        for (cohort, (label, design)) in cohorts.iter().enumerate() {
            let local = design.penalty(spec, label)?;
            let columns = &self.columns[cohort];
            let size = columns.len();
            for row in 0..size {
                // A penalty couples coefficients of one term only, and a
                // shared term's penalty is the same in every cohort.
                if cohort > 0 && self.owners[columns[row]] == cohorts.len() {
                    continue;
                }
                for column in 0..size {
                    penalty[columns[row] * width + columns[column]] += local[row * size + column];
                }
            }
        }
        Ok(penalty)
    }
}
