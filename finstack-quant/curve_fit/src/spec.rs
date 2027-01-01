//! The declarative model specification and its strict loader.
//!
//! A [`ModelSpec`] is data: closed, tagged serde types with no unknown
//! fields, ordered maps, and a typed `schema` marker. Equal specs serialize to
//! equal bytes. [`ModelSpec::validate`] holds every rule that does not need
//! the data, so an invalid spec is rejected before any table is read.

use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::contract::{ContractDescriptor, ContractError, LoadLimits};
use finstack_quant_core::validation::require_with;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::constraint::ConstraintSpec;

/// Persistence contract of a [`ModelSpec`].
const MODEL_SPEC_CONTRACT: ContractDescriptor =
    ContractDescriptor::new("finstack_quant.curve_fit_spec");

/// Exact schema marker of a persisted [`ModelSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ModelSpecSchema {
    /// The sole supported model-specification contract.
    #[serde(rename = "finstack_quant.curve_fit_spec/1")]
    CurveFitSpec,
}

/// A penalized additive curve model, stated as data.
///
/// One spec describes one fit path: how rows are grouped into cohorts, which
/// column is the response, how observations are weighted, the additive terms
/// with their penalties, the loss, the hyperparameter values, the solve
/// controls, and the constraints the fitted curves are held to. Nothing in
/// it is defaulted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSpec {
    /// Contract marker; always `"finstack_quant.curve_fit_spec/1"`.
    pub schema: ModelSpecSchema,
    /// How rows are grouped into cohorts, and the order results follow.
    pub cohort: Cohort,
    /// The response column, its transform and its unit label.
    pub response: ResponseSpec,
    /// How the weight column becomes observation weights.
    pub weights: Weights,
    /// Additive terms. Exactly one is a spline, which carries the level.
    pub terms: Vec<Term>,
    /// The loss applied to residuals on the fitting scale.
    pub loss: Loss,
    /// Where every hyperparameter a penalty names takes its value.
    pub search: Search,
    /// Tolerances, iteration budget and identifiability threshold.
    pub control: SolveControl,
    /// Orders, bounds and pins the fitted curves are held to, on the
    /// fitting scale. An empty list means none, and the fit is then the
    /// unconstrained one.
    pub constraints: Vec<ConstraintSpec>,
}

/// How rows are grouped into cohorts.
///
/// Results, diagnostics and published rows follow the declared order in
/// every mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cohort {
    /// One fit per declared level of a string column. Every cohort is
    /// fitted on its own.
    Independent {
        /// Name of the string column holding each row's cohort.
        column: String,
        /// Declared cohorts in output order: nonempty, unique, each nonempty.
        /// A value in the data that is not declared is an error.
        levels: Vec<String>,
    },
    /// One fit over every declared level of a string column, with one
    /// coefficient vector. A term of scope `per_cohort` has one coefficient
    /// block per cohort and a term of scope `shared` one block for all.
    ///
    /// A cohort with no rows, or with fewer than two distinct values of the
    /// spline's `x`, is left out of the fit and reported with that outcome.
    /// Every other cohort shares one solve and so one outcome, one iteration
    /// count and one smallest pivot. The residual scale of a robust loss is
    /// still estimated per cohort.
    Joint {
        /// Name of the string column holding each row's cohort.
        column: String,
        /// Declared cohorts in output order: nonempty, unique, each nonempty.
        /// A value in the data that is not declared is an error.
        levels: Vec<String>,
    },
    /// One fit over every row.
    Pooled {
        /// Name the single cohort takes in every output; nonempty.
        label: String,
    },
}

/// The response column and the scale it is fitted on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResponseSpec {
    /// Name of the numeric column holding the response.
    pub column: String,
    /// Transform from the published scale to the fitting scale.
    pub transform: Transform,
    /// Caller-declared unit label, carried to the outputs unchanged. The
    /// toolkit never converts units.
    pub unit: String,
}

/// Transform of the response from the published scale to the fitting scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Transform {
    /// The response is fitted as given.
    Identity,
}

/// How the weight column becomes observation weights.
///
/// Either scheme is applied per cohort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Weights {
    /// The column as given, with no rescaling.
    Raw {
        /// Name of the numeric column of strictly positive weights.
        column: String,
    },
    /// The column rescaled, per cohort, to sum to the cohort's Kish
    /// effective sample size `(sum w)^2 / sum w^2`.
    EffectiveSampleSize {
        /// Name of the numeric column of strictly positive weights.
        column: String,
    },
}

/// One additive component of the prediction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Term {
    /// A smooth curve in one numeric column. Its coefficients are the
    /// curve's values at the knots, and it carries the cohort's level.
    Spline {
        /// Term name, unique within the spec.
        name: String,
        /// Name of the numeric column the curve is a function of.
        x: String,
        /// The spline basis.
        basis: Basis,
        /// Where the knots come from.
        knots: Knots,
        /// Whether each cohort has its own curve or all cohorts share one.
        /// Each cohort is evaluated on its own supported range either way.
        scope: Scope,
        /// Penalties on this term; only `curvature` applies to a spline.
        penalties: Vec<Penalty>,
    },
    /// A level effect per value of a string column, centered so the
    /// weighted effects of the term's training rows sum to zero: a cohort's
    /// rows under scope `per_cohort`, the rows of every fitted cohort under
    /// scope `shared`.
    Categorical {
        /// Term name, unique within the spec.
        name: String,
        /// Name of the string column holding each row's level.
        column: String,
        /// What a level absent from the term's training rows means at
        /// prediction and serving.
        unseen: Unseen,
        /// Whether each cohort has its own effects or all cohorts share one
        /// set.
        scope: Scope,
        /// Penalties on this term; only `ridge` applies to a categorical.
        penalties: Vec<Penalty>,
    },
}

/// Whether a term's coefficients belong to one cohort or to all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// One coefficient block per cohort, fitted from that cohort's rows.
    PerCohort,
    /// One coefficient block for every cohort of a `joint` fit. A
    /// hyperparameter that weights a penalty of a shared term is a scalar.
    /// Not valid under the `independent` and `pooled` cohort modes.
    Shared,
}

/// Basis of a spline term.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// Natural cubic spline in its knot-value (cardinal) form: linear
    /// beyond the boundary knots, coefficients equal to the knot values.
    NaturalCubic,
}

/// Where a spline's knots come from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Knots {
    /// The knots as given, the same for every cohort.
    Fixed {
        /// Knot positions in the units of the spline's `x` column: finite,
        /// strictly increasing, at least three.
        values: Vec<f64>,
    },
    /// Knots chosen for each cohort from a list of candidates, by where the
    /// cohort's training rows lie.
    ///
    /// Each candidate has a cell: the values of `x` from the midpoint with
    /// the candidate below it up to, and not including, the midpoint with
    /// the candidate above it. The first cell has no lower end and the last
    /// no upper end. A binary64 midpoint rounded down onto the lower
    /// candidate moves to its next representable neighbor, so every
    /// candidate owns its own coordinate. Other rounded midpoints stand.
    /// The cells come from the list as declared and do not
    /// depend on the data. A cohort keeps a candidate when the candidate
    /// lies inside the range of `x` of the cohort's training rows, ends
    /// included, and its cell holds at least `min_count` of those rows.
    /// Rows are counted, whatever their weights. A cohort that keeps fewer
    /// than three candidates is not fitted: its outcome is `unidentified`
    /// with the check `knots`.
    ///
    /// Every kept knot lies inside the cohort's supported range. Not valid
    /// on a spline of scope `shared`, which has one set of knots for every
    /// cohort.
    Support {
        /// Candidate knot positions in the units of the spline's `x`
        /// column: finite, strictly increasing, at least three.
        candidates: Vec<f64>,
        /// Fewest training rows of a cohort a candidate's cell must hold
        /// for the cohort to keep the candidate. At least one.
        min_count: u32,
    },
}

/// A quadratic penalty on one term's coefficients.
///
/// A penalty weight is not scale-free: the data term scales with the
/// observation weights, and the curvature penalty integrates over `x`, so a
/// weight chosen for one weight scheme and one unit of `x` is wrong for
/// another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Penalty {
    /// The exact integral of the squared second derivative of a spline.
    Curvature {
        /// Key of the hyperparameter in `search` that weights this penalty.
        weight: String,
    },
    /// The sum of squared level effects of a categorical, over every level.
    Ridge {
        /// Key of the hyperparameter in `search` that weights this penalty.
        weight: String,
    },
}

/// What predicting or serving a categorical level absent from the term's
/// training rows means: a cohort's rows under scope `per_cohort`, the rows of
/// every fitted cohort under scope `shared`. A constraint that names such a
/// level is skipped under either policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Unseen {
    /// Predicting or serving the level is an error.
    Error,
    /// The level has an effect of zero: the average mix of the term's
    /// training rows.
    Zero,
}

/// Loss applied to residuals on the fitting scale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Loss {
    /// Squared residuals: one weighted penalized least-squares solve.
    Squared {},
    /// Huber loss with a threshold set from the cohort's residual scale,
    /// `max(floor, multiple * scale)`, by iteratively reweighted least
    /// squares.
    Huber {
        /// Threshold as a multiple of the residual scale; finite and
        /// positive.
        multiple: f64,
        /// Smallest threshold, on the fitting scale; finite and positive.
        floor: f64,
        /// Number of reweighted solves after which the scale is frozen. Zero
        /// takes the scale from the squared-loss residuals and never updates
        /// it. Must be below `control.max_iterations`. The fit depends on
        /// it, so it is part of the model.
        burn_in: u32,
    },
}

/// Where hyperparameters take their values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Search {
    /// Every hyperparameter is given.
    Fixed {
        /// Value of each hyperparameter, by the key penalties name. Every
        /// key a penalty names must be present, and no other.
        values: BTreeMap<String, Hyperparameter>,
    },
}

/// Value of one hyperparameter: finite and not negative. Zero switches the
/// penalty off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Hyperparameter {
    /// One value for every cohort.
    Scalar(f64),
    /// One value per cohort; the keys must be exactly the declared cohorts.
    /// Not valid for a hyperparameter that weights a penalty of a `shared`
    /// term.
    PerCohort(BTreeMap<String, f64>),
}

/// Numerical controls of a fit. None has a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SolveControl {
    /// Convergence tolerance of the reweighting loop: the largest absolute
    /// coefficient change relative to the largest absolute coefficient.
    /// Strictly between zero and one.
    pub tolerance: f64,
    /// Largest number of reweighted solves; at least one.
    pub max_iterations: u32,
    /// Smallest Cholesky pivot accepted for the penalized matrix, after it
    /// is scaled to a unit diagonal and with its coefficients eliminated in
    /// the order of diagonal pivoting. A cohort below it is reported as
    /// unidentified. Strictly between zero and one.
    pub min_pivot: f64,
    /// How far a constraint row may be from satisfied, on the fitting
    /// scale: an inequality holds when its slack is no less than minus this
    /// tolerance, an equality when its slack is within it of zero, and a
    /// row binds when its slack is within it of zero. Finite and positive.
    /// Required even when the spec has no constraints.
    ///
    /// It is an absolute amount in the response's fitting units, not a
    /// fraction of anything, and it cannot sit below the rounding of the
    /// fitted values themselves: a solve that cannot bring every row within
    /// it ends its cohorts with the outcome `solve_failed`. That is reached
    /// when the coefficients are large and the problem is close to the pivot
    /// threshold; `1e-9` against coefficients near `4e5` is a dozen units
    /// in the last place.
    pub feasibility_tolerance: f64,
}

impl ModelSpec {
    /// Load a persisted spec, rejecting anything the contract does not allow.
    ///
    /// The bytes are parsed under `limits`, the root `schema` marker must be
    /// exactly `"finstack_quant.curve_fit_spec/1"`, unknown fields are
    /// rejected at every level, and the decoded spec must pass
    /// [`Self::validate`].
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete UTF-8 JSON document in the serde shape of
    ///   [`ModelSpec`].
    /// * `limits` - Resource policy bounding input size, JSON depth and
    ///   retained diagnostics.
    ///
    /// # Errors
    ///
    /// * [`ContractError::LimitExceeded`] when the input is longer or more
    ///   deeply nested than `limits` allows.
    /// * [`ContractError::Report`] for malformed JSON, a missing, malformed
    ///   or unsupported marker, or a document that does not match the spec
    ///   shape.
    /// * [`ContractError::Report`] in the semantic phase, with code
    ///   `contract/semantic-invalid`, when the decoded spec fails
    ///   [`Self::validate`].
    pub fn from_slice_strict(
        bytes: &[u8],
        limits: &LoadLimits,
    ) -> std::result::Result<Self, ContractError> {
        let spec: Self = MODEL_SPEC_CONTRACT.decode(bytes, limits)?;
        spec.validate()
            .map_err(|error| MODEL_SPEC_CONTRACT.semantic_error(error, limits))?;
        Ok(spec)
    }

    /// Check every rule of the spec that does not depend on the data.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the first failure: an empty
    /// column name, cohort label, term name or unit; duplicate cohort levels
    /// or term names; no spline term or more than one; fixed or candidate
    /// knots that are not finite, not strictly increasing or fewer than
    /// three; support knots with a `min_count` of zero or on a `shared`
    /// spline; a penalty
    /// kind its term does not support; a `shared` term under a cohort mode
    /// other than `joint`; a hyperparameter that is negative, not finite,
    /// named by a penalty but not supplied, or supplied but not named; a
    /// per-cohort value whose keys are not exactly the declared cohorts, or
    /// that weights a penalty of a `shared` term; a Huber `multiple` or
    /// `floor` that is not finite and
    /// positive; `burn_in` not below `max_iterations`; `max_iterations` of
    /// zero; a `tolerance` or `min_pivot` outside `(0, 1)`; a
    /// `feasibility_tolerance` that is not finite and positive; or a
    /// constraint with an empty or repeated name, a gap or constant that is
    /// not finite, two constant sides, a cohort the spec does not declare,
    /// two different cohorts under a cohort mode other than `joint`, a
    /// template or ladder that does not state every categorical term once,
    /// an empty level, shares that are negative, not finite or do not sum
    /// to one within `1e-9`, a grid column that is not the spline's `x`,
    /// fixed grid points that are not finite and strictly increasing or
    /// are fewer than the pairing needs, a grid step that is not finite and
    /// positive, or a ladder that repeats a cohort or a level or orders
    /// nothing.
    pub fn validate(&self) -> Result<()> {
        let cohorts = self.cohort.validate()?;
        nonempty("response.column", &self.response.column)?;
        nonempty("response.unit", &self.response.unit)?;
        nonempty("weights.column", self.weights.column())?;
        self.validate_terms()?;
        self.control.validate()?;
        self.loss.validate(&self.control)?;
        self.validate_search(&cohorts)?;
        self.validate_constraints(&cohorts)
    }

    /// Names of the table columns the spec reads, without repeats: the
    /// cohort column when cohorts are independent or joint, the response,
    /// the weights, then each term's column in term order.
    ///
    /// `fit` reads all of them. `predict` reads fewer:
    /// [`Self::get_prediction_columns`]. A host that builds the table from a
    /// wider data frame converts the columns of the call it makes and no
    /// other.
    pub fn get_columns(&self) -> Vec<&str> {
        let mut columns: Vec<&str> = self.cohort_column().into_iter().collect();
        columns.push(&self.response.column);
        columns.push(self.weights.column());
        columns.extend(self.term_columns());
        without_repeats(columns)
    }

    /// Names of the table columns a prediction reads, without repeats: the
    /// cohort column when cohorts are independent or joint, then each
    /// term's column in term order.
    ///
    /// The response and the weights are not among them unless a term reads
    /// the same column. A host that builds the table for `predict` from a
    /// wider data frame converts these columns and no other, so a response
    /// or weight column the frame still holds costs nothing and is not
    /// checked.
    pub fn get_prediction_columns(&self) -> Vec<&str> {
        let mut columns: Vec<&str> = self.cohort_column().into_iter().collect();
        columns.extend(self.term_columns());
        without_repeats(columns)
    }

    /// The column that names each row's cohort, when cohorts are
    /// independent or joint.
    fn cohort_column(&self) -> Option<&str> {
        match &self.cohort {
            Cohort::Independent { column, .. } | Cohort::Joint { column, .. } => Some(column),
            Cohort::Pooled { .. } => None,
        }
    }

    /// The column each term reads, in term order.
    fn term_columns(&self) -> impl Iterator<Item = &str> {
        self.terms.iter().map(Term::column)
    }

    /// The `x` column of the spline term, and where its knots come from.
    /// Fails only for a spec that has not passed [`Self::validate`].
    pub(crate) fn spline(&self) -> Result<(&str, &Knots)> {
        self.terms
            .iter()
            .find_map(|term| match term {
                Term::Spline { x, knots, .. } => Some((x.as_str(), knots)),
                Term::Categorical { .. } => None,
            })
            .ok_or_else(no_spline)
    }

    /// Value of the hyperparameter `key` for the cohort `cohort`.
    pub(crate) fn hyperparameter(&self, key: &str, cohort: &str) -> Result<f64> {
        let Search::Fixed { values } = &self.search;
        let value = match values.get(key) {
            Some(Hyperparameter::Scalar(value)) => Some(*value),
            Some(Hyperparameter::PerCohort(values)) => values.get(cohort).copied(),
            None => None,
        };
        value.ok_or_else(|| {
            invalid(format!(
                "search does not supply hyperparameter '{key}' for cohort '{cohort}'"
            ))
        })
    }

    fn validate_terms(&self) -> Result<()> {
        let mut names = BTreeSet::new();
        let mut splines = 0_usize;
        for (index, term) in self.terms.iter().enumerate() {
            let name = term.name();
            nonempty(&format!("terms[{index}].name"), name)?;
            if !names.insert(name) {
                return Err(invalid(format!(
                    "term name '{name}' is used more than once"
                )));
            }
            if term.scope() == Scope::Shared && !self.cohort.is_joint() {
                return Err(invalid(format!(
                    "term '{name}': scope 'shared' needs the cohort mode 'joint'"
                )));
            }
            match term {
                Term::Spline {
                    x,
                    knots,
                    scope,
                    penalties,
                    ..
                } => {
                    splines += 1;
                    nonempty(&format!("term '{name}': x"), x)?;
                    knots.validate(name, *scope)?;
                    for penalty in penalties {
                        if !matches!(penalty, Penalty::Curvature { .. }) {
                            return Err(invalid(format!(
                                "term '{name}': a spline takes only a curvature penalty"
                            )));
                        }
                    }
                }
                Term::Categorical {
                    column, penalties, ..
                } => {
                    nonempty(&format!("term '{name}': column"), column)?;
                    for penalty in penalties {
                        if !matches!(penalty, Penalty::Ridge { .. }) {
                            return Err(invalid(format!(
                                "term '{name}': a categorical takes only a ridge penalty"
                            )));
                        }
                    }
                }
            }
        }
        if splines != 1 {
            return Err(invalid(format!(
                "a spec needs exactly one spline term to carry the level, found {splines}"
            )));
        }
        Ok(())
    }

    fn validate_search(&self, cohorts: &[&str]) -> Result<()> {
        let Search::Fixed { values } = &self.search;
        let mut named = BTreeSet::new();
        for term in &self.terms {
            for penalty in term.penalties() {
                let key = penalty.weight();
                nonempty(&format!("term '{}': penalty weight", term.name()), key)?;
                if !values.contains_key(key) {
                    return Err(invalid(format!(
                        "term '{}' names hyperparameter '{key}', which search does not supply",
                        term.name()
                    )));
                }
                if term.scope() == Scope::Shared
                    && matches!(values.get(key), Some(Hyperparameter::PerCohort(_)))
                {
                    return Err(invalid(format!(
                        "hyperparameter '{key}' weights a penalty of the shared term '{}' and must be a scalar",
                        term.name()
                    )));
                }
                named.insert(key);
            }
        }
        for (key, value) in values {
            if !named.contains(key.as_str()) {
                return Err(invalid(format!(
                    "search supplies hyperparameter '{key}', which no penalty names"
                )));
            }
            value.validate(key, cohorts)?;
        }
        Ok(())
    }
}

impl Cohort {
    /// The declared cohort labels, in output order.
    pub(crate) fn labels(&self) -> Vec<&str> {
        match self {
            Self::Independent { levels, .. } | Self::Joint { levels, .. } => {
                levels.iter().map(String::as_str).collect()
            }
            Self::Pooled { label } => vec![label.as_str()],
        }
    }

    /// Whether every cohort is fitted in one problem.
    pub(crate) fn is_joint(&self) -> bool {
        matches!(self, Self::Joint { .. })
    }

    /// The declared cohort labels, in output order, after checking them.
    fn validate(&self) -> Result<Vec<&str>> {
        match self {
            Self::Independent { column, levels } | Self::Joint { column, levels } => {
                nonempty("cohort.column", column)?;
                if levels.is_empty() {
                    return Err(invalid("cohort.levels declares no cohort".to_string()));
                }
                let mut seen = BTreeSet::new();
                for level in levels {
                    nonempty("cohort.levels entry", level)?;
                    if !seen.insert(level.as_str()) {
                        return Err(invalid(format!(
                            "cohort level '{level}' is declared more than once"
                        )));
                    }
                }
            }
            Self::Pooled { label } => nonempty("cohort.label", label)?,
        }
        Ok(self.labels())
    }
}

impl Transform {
    /// From the response's own scale to the fitting scale.
    pub(crate) fn forward(self, value: f64) -> f64 {
        match self {
            Self::Identity => value,
        }
    }

    /// From the fitting scale back to the response's own scale.
    pub(crate) fn inverse(self, value: f64) -> f64 {
        match self {
            Self::Identity => value,
        }
    }
}

impl Weights {
    /// Name of the weight column, whichever scheme reads it.
    pub(crate) fn column(&self) -> &str {
        match self {
            Self::Raw { column } | Self::EffectiveSampleSize { column } => column,
        }
    }
}

impl Term {
    /// The term's name.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Spline { name, .. } | Self::Categorical { name, .. } => name,
        }
    }

    /// The table column the term reads.
    pub(crate) fn column(&self) -> &str {
        match self {
            Self::Spline { x, .. } => x,
            Self::Categorical { column, .. } => column,
        }
    }

    /// Whether the term has one coefficient block per cohort or one for
    /// all.
    pub(crate) fn scope(&self) -> Scope {
        match self {
            Self::Spline { scope, .. } | Self::Categorical { scope, .. } => *scope,
        }
    }

    /// The term's penalties, in declared order.
    pub(crate) fn penalties(&self) -> &[Penalty] {
        match self {
            Self::Spline { penalties, .. } | Self::Categorical { penalties, .. } => penalties,
        }
    }
}

impl Penalty {
    /// Key of the hyperparameter that weights this penalty.
    pub(crate) fn weight(&self) -> &str {
        match self {
            Self::Curvature { weight } | Self::Ridge { weight } => weight,
        }
    }
}

impl Knots {
    fn validate(&self, term: &str, scope: Scope) -> Result<()> {
        let (what, values) = match self {
            Self::Fixed { values } => ("fixed knots", values),
            Self::Support {
                candidates,
                min_count,
            } => {
                if scope == Scope::Shared {
                    return Err(invalid(format!(
                        "term '{term}': support knots are chosen for each cohort and need the scope 'per_cohort'"
                    )));
                }
                if *min_count == 0 {
                    return Err(invalid(format!(
                        "term '{term}': min_count must be at least 1"
                    )));
                }
                ("candidate knots", candidates)
            }
        };
        if values.len() < 3 {
            return Err(invalid(format!(
                "term '{term}': {what} need at least three values, found {}",
                values.len()
            )));
        }
        require_increasing(&format!("term '{term}'"), "knot", what, values)
    }
}

impl Loss {
    fn validate(&self, control: &SolveControl) -> Result<()> {
        let Self::Huber {
            multiple,
            floor,
            burn_in,
        } = self
        else {
            return Ok(());
        };
        if !(multiple.is_finite() && *multiple > 0.0) {
            return Err(invalid(format!(
                "loss.multiple must be finite and positive, found {multiple}"
            )));
        }
        if !(floor.is_finite() && *floor > 0.0) {
            return Err(invalid(format!(
                "loss.floor must be finite and positive, found {floor}"
            )));
        }
        if *burn_in >= control.max_iterations {
            return Err(invalid(format!(
                "loss.burn_in ({burn_in}) must be below control.max_iterations ({})",
                control.max_iterations
            )));
        }
        Ok(())
    }
}

impl Hyperparameter {
    fn validate(&self, key: &str, cohorts: &[&str]) -> Result<()> {
        let check = |value: f64, place: &str| {
            if value.is_finite() && value >= 0.0 {
                Ok(())
            } else {
                Err(invalid(format!(
                    "hyperparameter '{key}'{place} must be finite and not negative, found {value}"
                )))
            }
        };
        match self {
            Self::Scalar(value) => check(*value, ""),
            Self::PerCohort(values) => {
                let declared: BTreeSet<&str> = cohorts.iter().copied().collect();
                let supplied: BTreeSet<&str> = values.keys().map(String::as_str).collect();
                if declared != supplied {
                    return Err(invalid(format!(
                        "hyperparameter '{key}' must give one value for each declared cohort and no other"
                    )));
                }
                for (cohort, value) in values {
                    check(*value, &format!(" for cohort '{cohort}'"))?;
                }
                Ok(())
            }
        }
    }
}

impl SolveControl {
    fn validate(&self) -> Result<()> {
        let unit_interval = |name: &str, value: f64| {
            if value.is_finite() && value > 0.0 && value < 1.0 {
                Ok(())
            } else {
                Err(invalid(format!(
                    "control.{name} must lie strictly between 0 and 1, found {value}"
                )))
            }
        };
        unit_interval("tolerance", self.tolerance)?;
        unit_interval("min_pivot", self.min_pivot)?;
        if self.max_iterations == 0 {
            return Err(invalid(
                "control.max_iterations must be at least one".to_string(),
            ));
        }
        if !(self.feasibility_tolerance.is_finite() && self.feasibility_tolerance > 0.0) {
            return Err(invalid(format!(
                "control.feasibility_tolerance must be finite and positive, found {}",
                self.feasibility_tolerance
            )));
        }
        Ok(())
    }
}

/// `names` in order, each kept where it first appears.
fn without_repeats(mut names: Vec<&str>) -> Vec<&str> {
    let mut seen = BTreeSet::new();
    names.retain(|name| seen.insert(*name));
    names
}

pub(crate) fn invalid(message: String) -> Error {
    Error::Validation(format!("curve-fit spec: {message}"))
}

/// The error for a spec without the spline term a validated one has.
pub(crate) fn no_spline() -> Error {
    invalid("a spec needs exactly one spline term to carry the level".to_string())
}

/// Check that `values` are finite and strictly increasing. A message opens
/// with `place`, and calls one of the values `one` and the list `all`.
pub(crate) fn require_increasing(place: &str, one: &str, all: &str, values: &[f64]) -> Result<()> {
    if let Some(value) = values.iter().find(|value| !value.is_finite()) {
        return Err(invalid(format!("{place}: {one} {value} is not finite")));
    }
    if values.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(invalid(format!(
            "{place}: {all} must be strictly increasing"
        )));
    }
    Ok(())
}

fn nonempty(what: &str, value: &str) -> Result<()> {
    require_with(!value.is_empty(), || {
        format!("curve-fit spec: {what} is empty")
    })
}
