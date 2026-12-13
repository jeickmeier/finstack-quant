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

use finstack_quant_core::Result;

use crate::constraint::TemplateEffect;
use crate::data::Frame;
use crate::spec::{ModelSpec, Term, Unseen};
use crate::terms::{CategoricalState, NaturalCubic, SplineState};

/// One prepared term.
#[derive(Debug, Clone)]
pub(crate) enum TermState {
    /// The spline with the cohort's supported range.
    Spline(SplineState),
    /// A categorical with the cohort's levels and shares.
    Categorical(CategoricalState),
}

/// The prepared terms of one cohort, in the spec's term order, with the
/// layout of their coefficients.
#[derive(Debug, Clone)]
pub(crate) struct CohortDesign {
    terms: Vec<TermState>,
    /// Index of each term's first coefficient.
    offsets: Vec<usize>,
    /// Total number of coefficients.
    width: usize,
    /// The range of `x` the cohort's training rows cover, smallest first.
    range: (f64, f64),
}

/// A level a term's training rows did not hold, met under `unseen: error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnseenLevel {
    /// Index of the term in the spec.
    pub(crate) term: usize,
    /// Position of the term among the categorical terms, which is the
    /// argument the level lookup was called with.
    pub(crate) categorical: usize,
}

impl TermState {
    /// Number of coefficients of the term.
    pub(crate) fn width(&self) -> usize {
        match self {
            Self::Spline(spline) => spline.basis().width(),
            Self::Categorical(levels) => levels.width(),
        }
    }
}

impl CohortDesign {
    /// Prepare the terms of `spec` on the rows `rows` of `frame`, which are
    /// one cohort's training rows and carry the fitting weights `weights`.
    /// `rows` is not empty.
    ///
    /// `basis` is the spline basis on the cohort's knots. `shared` has one
    /// entry per categorical term, in term order: the state a shared term
    /// was prepared with on the rows of every cohort it is shared by, or
    /// `None` for a term the cohort prepares from its own rows.
    pub(crate) fn prepare(
        spec: &ModelSpec,
        basis: &NaturalCubic,
        frame: &Frame<'_>,
        rows: &[usize],
        weights: &[f64],
        shared: &[Option<CategoricalState>],
    ) -> Self {
        let mut terms = Vec::with_capacity(spec.terms.len());
        let mut offsets = Vec::with_capacity(spec.terms.len());
        let mut width = 0;
        let mut categorical = 0;
        let range = rows
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), row| {
                (low.min(frame.x[*row]), high.max(frame.x[*row]))
            });
        for term in &spec.terms {
            let state = match term {
                Term::Spline { .. } => {
                    TermState::Spline(SplineState::new(basis.clone(), range.0, range.1))
                }
                Term::Categorical { unseen, .. } => {
                    let levels = &frame.levels[categorical];
                    let state = shared[categorical].clone().unwrap_or_else(|| {
                        CategoricalState::prepare(
                            rows.iter()
                                .zip(weights)
                                .map(|(row, weight)| (levels[*row], *weight)),
                            *unseen,
                        )
                    });
                    categorical += 1;
                    TermState::Categorical(state)
                }
            };
            offsets.push(width);
            width += state.width();
            terms.push(state);
        }
        Self {
            terms,
            offsets,
            width,
            range,
        }
    }

    /// Total number of coefficients.
    pub(crate) fn width(&self) -> usize {
        self.width
    }

    /// The range of `x` the cohort's training rows cover, smallest first:
    /// the range the spline is clamped to.
    pub(crate) fn range(&self) -> (f64, f64) {
        self.range
    }

    /// The knots of the cohort's spline, ascending; empty when the spec has
    /// no spline term, which a validated spec always has.
    pub(crate) fn knots(&self) -> &[f64] {
        self.terms
            .iter()
            .find_map(|state| match state {
                TermState::Spline(spline) => Some(spline.basis().knots()),
                TermState::Categorical(_) => None,
            })
            .unwrap_or(&[])
    }

    /// The prepared terms with the index of each one's first coefficient.
    pub(crate) fn terms(&self) -> impl Iterator<Item = (&TermState, usize)> {
        self.terms.iter().zip(self.offsets.iter().copied())
    }

    /// Write the design row of one observation into `row`, which has one
    /// entry per coefficient.
    ///
    /// `x` is the spline's input and is clamped to the supported range.
    /// `level` gives the observation's level for the categorical term at a
    /// position counted among the categorical terms only. A level the cohort
    /// did not see contributes zero under `unseen: zero` and is returned as
    /// an error under `unseen: error`.
    pub(crate) fn row<'a>(
        &self,
        x: f64,
        level: impl Fn(usize) -> &'a str,
        row: &mut [f64],
    ) -> std::result::Result<(), UnseenLevel> {
        let mut categorical = 0;
        for (index, (state, offset)) in self.terms().enumerate() {
            match state {
                TermState::Spline(spline) => {
                    let width = spline.basis().width();
                    spline.row(x, &mut row[offset..offset + width]);
                }
                TermState::Categorical(levels) => {
                    let out = &mut row[offset..offset + levels.width()];
                    match levels.level_index(level(categorical)) {
                        Some(seen) => levels.row(seen, out),
                        None if levels.unseen() == Unseen::Zero => out.fill(0.0),
                        None => {
                            return Err(UnseenLevel {
                                term: index,
                                categorical,
                            });
                        }
                    }
                    categorical += 1;
                }
            }
        }
        Ok(())
    }

    /// The entries a hypothetical observation has in the categorical terms,
    /// one entry per coefficient, with zero in the spline's.
    ///
    /// `effects` says how each categorical term enters, one entry per
    /// categorical term in term order: `average` leaves the term's entries
    /// zero, `level` gives them the level's design row, and `mix` the
    /// share-weighted sum of its levels' rows. A level the term did not see
    /// contributes zero under `unseen: zero` and is returned as an error
    /// under `unseen: error`, as in [`Self::row`].
    pub(crate) fn template(
        &self,
        effects: &[&TemplateEffect],
    ) -> std::result::Result<Vec<f64>, UnseenLevel> {
        let mut template = vec![0.0; self.width];
        let mut categorical = 0;
        for (index, (state, offset)) in self.terms().enumerate() {
            let TermState::Categorical(levels) = state else {
                continue;
            };
            let out = &mut template[offset..offset + levels.width()];
            let unseen = UnseenLevel {
                term: index,
                categorical,
            };
            let seen = |level: &str| match levels.level_index(level) {
                Some(seen) => Ok(Some(seen)),
                None if levels.unseen() == Unseen::Zero => Ok(None),
                None => Err(unseen),
            };
            match effects.get(categorical) {
                Some(TemplateEffect::Average { .. }) | None => {}
                Some(TemplateEffect::Level { level, .. }) => {
                    if let Some(seen) = seen(level)? {
                        levels.row(seen, out);
                    }
                }
                Some(TemplateEffect::Mix { shares, .. }) => {
                    let mut row = vec![0.0; levels.width()];
                    for (level, share) in shares {
                        if let Some(seen) = seen(level)? {
                            levels.row(seen, &mut row);
                            for (entry, value) in out.iter_mut().zip(&row) {
                                *entry += share * value;
                            }
                        }
                    }
                }
            }
            categorical += 1;
        }
        Ok(template)
    }

    /// Write into `row` the design row of the hypothetical observation
    /// `template` (from [`Self::template`]) at `x`: the template's entries,
    /// with the spline's at `x` clamped to the supported range.
    pub(crate) fn template_row(&self, template: &[f64], x: f64, row: &mut [f64]) {
        row.copy_from_slice(template);
        for (state, offset) in self.terms() {
            if let TermState::Spline(spline) = state {
                let width = spline.basis().width();
                spline.row(x, &mut row[offset..offset + width]);
            }
        }
    }

    /// The penalty of the cohort, `sum_j lambda_j P_j`, row-major over every
    /// coefficient, with each hyperparameter read from `spec` for `cohort`.
    pub(crate) fn penalty(&self, spec: &ModelSpec, cohort: &str) -> Result<Vec<f64>> {
        let width = self.width;
        let mut penalty = vec![0.0; width * width];
        for ((state, offset), term) in self.terms().zip(&spec.terms) {
            for item in term.penalties() {
                let lambda = spec.hyperparameter(item.weight(), cohort)?;
                // A validated spec gives a spline only curvature penalties
                // and a categorical only ridge penalties.
                let (block, size) = match state {
                    TermState::Spline(spline) => (spline.basis().penalty(), spline.basis().width()),
                    TermState::Categorical(levels) => (levels.ridge(), levels.width()),
                };
                for row in 0..size {
                    for column in 0..size {
                        penalty[(offset + row) * width + offset + column] +=
                            lambda * block[row * size + column];
                    }
                }
            }
        }
        Ok(penalty)
    }
}
