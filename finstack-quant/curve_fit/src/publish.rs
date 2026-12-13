//! The published curve: what a fit serves, and a persisted contract.
//!
//! A [`PublishedCurve`] holds, for every declared cohort, the fit's summary
//! and, when the cohort converged, its tabulated base curve and its
//! categorical effects. It embeds the spec that produced it, so it is served
//! on its own: [`PublishedCurve::value`] never needs the training data.
//!
//! The base curve is tabulated at **nodes**: every knot of the cohort (under
//! `support` knots, the candidates it kept) plus the two ends of the
//! cohort's supported range. Serving evaluates the natural cubic
//! interpolant through the nodes, on the fitting scale, with the same basis
//! code the fit uses and the nodes as its knots. That interpolant is the
//! fitted curve, not an approximation of it. The fitted curve is a natural
//! cubic spline on the knots and linear beyond them; the nodes contain every
//! knot, and each outermost node is a boundary knot or a point on a linear
//! tail; so the fitted curve meets the natural end conditions on the node
//! set and is the one natural cubic interpolant of its own node values.

use std::collections::BTreeMap;

use finstack_quant_core::contract::{ContractDescriptor, ContractError, LoadLimits};
use finstack_quant_core::dates::Date;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, InputError, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::constraint::Comparison;
use crate::design::{CohortDesign, TermState};
use crate::diagnostics::{CohortSummary, ConstraintOutcome, Outcome};
use crate::spec::{ModelSpec, Term, Transform, Unseen};
use crate::terms::{NaturalCubic, SplineState};

/// Persistence contract of a [`PublishedCurve`].
const PUBLISHED_CURVE_CONTRACT: ContractDescriptor =
    ContractDescriptor::new("finstack_quant.curve_fit_published_curve");

/// A range end closer than this fraction of the node span to a node already
/// present is not added as a node: two nearly coincident nodes make the
/// interpolation ill-conditioned, and a coincident pair divides by zero.
pub(crate) const NODE_MERGE: f64 = 1e-6;

/// Number of equal steps the check grid cuts every node interval into.
const CHECK_STEPS: u32 = 8;

/// Exact schema marker of a persisted [`PublishedCurve`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PublishedCurveSchema {
    /// The sole supported published-curve contract.
    #[serde(rename = "finstack_quant.curve_fit_published_curve/1")]
    CurveFitPublishedCurve,
}

/// The curves of one fit, as served and as stored.
///
/// Built by [`crate::FittedModel::publish`] or loaded with
/// [`Self::from_slice_strict`]. Every declared cohort is listed in declared
/// order, with a curve only when its fit converged. Equal fits published
/// with equal dates serialize to equal bytes: nothing in the value is
/// ordered by a hash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishedCurve {
    /// Contract marker; always
    /// `"finstack_quant.curve_fit_published_curve/1"`.
    pub schema: PublishedCurveSchema,
    /// Date of the fitted universe, as an ISO `YYYY-MM-DD` string on the
    /// wire. It is a label: the toolkit does no date arithmetic.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// The spec the curves were fitted from. Serving reads the response
    /// transform, the unit label and each term's `unseen` policy from it.
    pub spec: ModelSpec,
    /// One entry per declared cohort, in the order the spec declares them.
    pub cohorts: Vec<PublishedCohort>,
    /// The part of a joint fit's effective degrees of freedom on the
    /// coefficients of its `shared` terms, as
    /// [`Diagnostics::shared_degrees_of_freedom`](crate::Diagnostics::shared_degrees_of_freedom)
    /// reports it. Present exactly when the cohort mode is `joint` and the
    /// fit converged.
    pub shared_degrees_of_freedom: Option<f64>,
    /// Whether the fit was held to each comparison of the spec's
    /// constraints: one entry per plain comparison, in declared order, with
    /// each ladder replaced by the comparisons it stands for. Empty when
    /// the spec has no constraint.
    pub constraints: Vec<PublishedConstraint>,
}

/// What one comparison of the spec's constraints came to at the fit a
/// [`PublishedCurve`] holds.
///
/// It is the comparison's entry in the fit's
/// [`Diagnostics`](crate::Diagnostics) without its grid rows: a reader of
/// the stored curve learns which comparisons the curves were held to and
/// which were skipped, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishedConstraint {
    /// The comparison: a declared one, or one of those a ladder stands for,
    /// which carries the ladder's name.
    pub comparison: Comparison,
    /// Whether the fit was held to it.
    pub outcome: ConstraintOutcome,
    /// Largest amount by which the fitted curves miss the comparison, on
    /// the fitting scale, as
    /// [`ConstraintSummary::max_violation`](crate::ConstraintSummary::max_violation)
    /// measures it: on a finer grid over the union of the two ranges under
    /// `ge`, and at the comparison's own points under `eq`. Present exactly
    /// when the outcome is `enforced`.
    pub max_violation: Option<f64>,
}

/// One declared cohort of a [`PublishedCurve`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishedCohort {
    /// What the fit recorded about the cohort; `summary.cohort` is its
    /// label.
    pub summary: CohortSummary,
    /// The cohort's curve; present exactly when the outcome is `converged`.
    pub curve: Option<CohortCurve>,
}

/// The tabulated curve of one converged cohort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CohortCurve {
    /// Smallest `x` among the cohort's training rows. Serving clamps `x` to
    /// `[x_min, x_max]`, so the curve is flat below it.
    pub x_min: f64,
    /// Largest `x` among the cohort's training rows; the curve is flat above
    /// it.
    pub x_max: f64,
    /// The base curve at its nodes, `x` strictly ascending: every knot of
    /// the cohort (under `support` knots, the candidates it kept), plus each
    /// range end that is not within `1e-6` of the node span of a node
    /// already present. A node outside `[x_min, x_max]` is an interpolation
    /// node only; the curve is never served there.
    pub nodes: Vec<CurvePoint>,
    /// Every level's effect in every categorical term, in term order and
    /// then in level order. The levels of a term are those its training
    /// rows held: the cohort's own rows, or the rows of every fitted cohort
    /// for a `shared` term, whose effects each cohort repeats so that it is
    /// served on its own.
    pub effects: Vec<Effect>,
}

/// One node of a tabulated base curve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurvePoint {
    /// Position of the node, in the units of the spline's `x` column.
    pub x: f64,
    /// The base curve at the node, in the response's own units: the value
    /// at the weighted-average mix of the rows each categorical term was
    /// fitted on (the cohort's own, or every fitted cohort's for a `shared`
    /// term).
    pub value: f64,
}

/// The effect of one level of one categorical term in one cohort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    /// Name of the categorical term.
    pub term: String,
    /// The level, as it appeared in the term's column.
    pub level: String,
    /// The level's offset from the base curve, on the fitting scale. Under
    /// the identity transform that is the response's own unit.
    pub value: f64,
}

/// One point to read from a [`PublishedCurve`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurveQuery {
    /// Label of the cohort to read: a declared level, or the pooled label.
    pub cohort: String,
    /// Where to read the curve, in the units of the spline's `x` column. It
    /// is clamped to the cohort's supported range.
    pub x: f64,
    /// Level of each categorical term to add, keyed by term name. A term the
    /// map omits contributes zero, which is the cohort's weighted-average
    /// mix, so an empty map asks for the base curve.
    pub levels: BTreeMap<String, String>,
}

impl PublishedCurve {
    /// Load a persisted curve, rejecting anything the contract does not
    /// allow.
    ///
    /// The bytes are parsed under `limits`, the root `schema` marker must be
    /// exactly `"finstack_quant.curve_fit_published_curve/1"`, unknown
    /// fields are rejected at every level, and the decoded value must pass
    /// [`Self::validate`].
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete UTF-8 JSON document in the serde shape of
    ///   [`PublishedCurve`].
    /// * `limits` - Resource policy bounding input size, JSON depth and
    ///   retained diagnostics.
    ///
    /// # Errors
    ///
    /// * [`ContractError::LimitExceeded`] when the input is longer or more
    ///   deeply nested than `limits` allows.
    /// * [`ContractError::Report`] for malformed JSON, a missing, malformed
    ///   or unsupported marker, or a document that does not match the
    ///   published-curve shape.
    /// * [`ContractError::Report`] in the semantic phase, with code
    ///   `contract/semantic-invalid`, when the decoded value fails
    ///   [`Self::validate`].
    pub fn from_slice_strict(
        bytes: &[u8],
        limits: &LoadLimits,
    ) -> std::result::Result<Self, ContractError> {
        let curve: Self = PUBLISHED_CURVE_CONTRACT.decode(bytes, limits)?;
        curve
            .validate()
            .map_err(|error| PUBLISHED_CURVE_CONTRACT.semantic_error(error, limits))?;
        Ok(curve)
    }

    /// Check that the value is one a fit can have published.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the first failure: an embedded
    /// spec that fails [`ModelSpec::validate`]; cohorts that are not the
    /// spec's declared cohorts in declared order; a curve on a cohort that
    /// did not converge, or none on one that did; a supported range that is
    /// not finite with `x_min` below `x_max`; fewer than three nodes, or
    /// nodes that are not finite and strictly ascending in `x`; an effect
    /// that names no categorical term of the spec, has an empty level or a
    /// value that is not finite; effects that are not in term order and
    /// then strictly ascending level order; or a
    /// `shared_degrees_of_freedom` that is absent from a joint fit with a
    /// curve, present on any other fit, or not finite.
    pub fn validate(&self) -> Result<()> {
        self.spec.validate()?;
        let labels = self.spec.cohort.labels();
        let listed = self.cohorts.iter().map(|cohort| &cohort.summary.cohort);
        if self.cohorts.len() != labels.len()
            || listed.zip(&labels).any(|(left, right)| left != right)
        {
            return Err(invalid(format!(
                "cohorts must be the spec's declared cohorts in declared order: {}",
                labels.join(", ")
            )));
        }
        for cohort in &self.cohorts {
            let label = &cohort.summary.cohort;
            let outcome = cohort.summary.outcome;
            let knots = &cohort.summary.knots;
            if knots.iter().any(|knot| !knot.is_finite())
                || knots.windows(2).any(|pair| pair[0] >= pair[1])
            {
                return Err(invalid(format!(
                    "cohort '{label}': knots must be finite and strictly ascending"
                )));
            }
            match (&cohort.curve, outcome) {
                (Some(curve), Outcome::Converged {}) => {
                    curve.validate(&self.spec, label)?;
                    let node = |knot: &f64| {
                        curve
                            .nodes
                            .iter()
                            .any(|node| node.x.total_cmp(knot).is_eq())
                    };
                    if knots.len() < 3 || !knots.iter().all(node) {
                        return Err(invalid(format!(
                            "cohort '{label}': a curve has at least three knots, each of them one of its nodes"
                        )));
                    }
                }
                (None, Outcome::Converged {}) => {
                    return Err(invalid(format!(
                        "cohort '{label}' converged but has no curve"
                    )));
                }
                (Some(_), _) => {
                    return Err(invalid(format!(
                        "cohort '{label}' has a curve but its outcome is {}",
                        outcome.label()
                    )));
                }
                (None, _) => {}
            }
        }
        let comparisons = self.spec.comparisons();
        let listed = self.constraints.iter().map(|held| &held.comparison);
        if self.constraints.len() != comparisons.len()
            || listed.zip(&comparisons).any(|(left, right)| left != right)
        {
            return Err(invalid(format!(
                "constraints must be the {} comparisons of the spec's constraints in declared order",
                comparisons.len()
            )));
        }
        for held in &self.constraints {
            let stated = match (held.outcome, held.max_violation) {
                (ConstraintOutcome::Enforced {}, Some(value)) => value.is_finite() && value >= 0.0,
                (ConstraintOutcome::Skipped { .. }, None) => true,
                _ => false,
            };
            if !stated {
                return Err(invalid(format!(
                    "constraint '{}': max_violation must be a finite number that is not negative for an enforced comparison, and absent for a skipped one",
                    held.comparison.name
                )));
            }
        }
        // The cohorts of a joint fit converge together, so one curve means
        // the fit converged.
        let joint =
            self.spec.cohort.is_joint() && self.cohorts.iter().any(|cohort| cohort.curve.is_some());
        match self.shared_degrees_of_freedom {
            None if joint => Err(invalid(
                "a joint fit that converged must state shared_degrees_of_freedom".to_string(),
            )),
            Some(_) if !joint => Err(invalid(
                "shared_degrees_of_freedom is stated, but only a joint fit that converged has one"
                    .to_string(),
            )),
            Some(value) if !value.is_finite() => Err(invalid(format!(
                "shared_degrees_of_freedom must be finite, got {value}"
            ))),
            _ => Ok(()),
        }
    }

    /// The curve's value at one point, in the response's own units.
    ///
    /// The cohort's base curve is read at `query.x`, clamped to the
    /// cohort's supported range, by natural cubic interpolation through the
    /// nodes on the fitting scale. The effect of each level the query names
    /// is added, and the result is taken back to the response's scale. A
    /// level the cohort's curve lists no effect for contributes zero when
    /// its term's `unseen` policy is `zero`.
    ///
    /// # Arguments
    ///
    /// * `query` - The cohort, the point `x` and the level of each
    ///   categorical term to add. A term the query omits contributes zero:
    ///   the value is then at the weighted-average mix of the rows that
    ///   term was fitted on.
    ///
    /// # Errors
    ///
    /// * [`Error::Validation`] when `query.x` is not finite; when the cohort
    ///   is listed without a curve, with its outcome in the message; or
    ///   when the cohort's stored curve fails the checks of
    ///   [`Self::validate`].
    /// * [`InputError::NotFound`] when the curve lists no cohort of that
    ///   label; when the query names a term that is not a categorical term
    ///   of the spec; or when it names a level the cohort's curve lists no
    ///   effect for, in a term whose `unseen` policy is `error`.
    pub fn value(&self, query: &CurveQuery) -> Result<f64> {
        if !query.x.is_finite() {
            return Err(Error::Validation(format!(
                "curve query: x must be finite, got {}",
                query.x
            )));
        }
        let cohort = self
            .cohorts
            .iter()
            .find(|cohort| cohort.summary.cohort == query.cohort)
            .ok_or_else(|| not_found(format!("cohort '{}'", query.cohort)))?;
        let Some(curve) = &cohort.curve else {
            return Err(Error::Validation(format!(
                "cohort '{}' is not published (outcome: {})",
                query.cohort,
                cohort.summary.outcome.label()
            )));
        };
        let transform = self.spec.response.transform;
        let interpolant = Interpolant::new(curve, transform, &query.cohort)?;
        let mut row = vec![0.0; curve.nodes.len()];
        let mut fitted = interpolant.at(query.x, &mut row);
        for (name, level) in &query.levels {
            let unseen = self
                .spec
                .terms
                .iter()
                .find_map(|term| match term {
                    Term::Categorical {
                        name: term, unseen, ..
                    } if term == name => Some(*unseen),
                    _ => None,
                })
                .ok_or_else(|| not_found(format!("categorical term '{name}'")))?;
            let effect = curve
                .effects
                .iter()
                .find(|effect| effect.term == *name && effect.level == *level);
            match effect {
                Some(effect) => fitted += effect.value,
                None if unseen == Unseen::Zero => {}
                None => {
                    return Err(not_found(format!(
                        "level '{level}' of term '{name}' in cohort '{}'",
                        query.cohort
                    )));
                }
            }
        }
        Ok(transform.inverse(fitted))
    }

    /// Every node of every published cohort as rows: `cohort` (string), `x`
    /// and `value` (both `Float64`), in cohort order and then ascending `x`.
    ///
    /// The rows are a view for stores that keep rows. They do not hold the
    /// supported range, the transform or the `unseen` policies, so a
    /// [`PublishedCurve`] is not rebuilt from them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] only if the table cannot be assembled,
    /// which equal-length columns built here do not cause.
    pub fn get_curve_rows(&self) -> Result<TableEnvelope> {
        let mut cohorts = Vec::new();
        let mut positions = Vec::new();
        let mut values = Vec::new();
        for (label, curve) in self.curves() {
            for node in &curve.nodes {
                cohorts.push(label.to_string());
                positions.push(node.x);
                values.push(node.value);
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("cohort", TableColumnData::String(cohorts)),
                TableColumn::new("x", TableColumnData::Float64(positions)),
                TableColumn::new("value", TableColumnData::Float64(values)),
            ],
            Default::default(),
        )
    }

    /// Every published categorical effect as rows: `cohort`, `term`, `level`
    /// (strings), `value` (`Float64`) and `unit` (string), in cohort order,
    /// then term order, then level order.
    ///
    /// `value` is the level's offset from the base curve and `unit` is the
    /// response's unit label from the spec.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] only if the table cannot be assembled,
    /// which equal-length columns built here do not cause.
    pub fn get_effect_rows(&self) -> Result<TableEnvelope> {
        let mut cohorts = Vec::new();
        let mut terms = Vec::new();
        let mut levels = Vec::new();
        let mut values = Vec::new();
        for (label, curve) in self.curves() {
            for effect in &curve.effects {
                cohorts.push(label.to_string());
                terms.push(effect.term.clone());
                levels.push(effect.level.clone());
                values.push(effect.value);
            }
        }
        let units = vec![self.spec.response.unit.clone(); values.len()];
        TableEnvelope::new(
            vec![
                TableColumn::new("cohort", TableColumnData::String(cohorts)),
                TableColumn::new("term", TableColumnData::String(terms)),
                TableColumn::new("level", TableColumnData::String(levels)),
                TableColumn::new("value", TableColumnData::Float64(values)),
                TableColumn::new("unit", TableColumnData::String(units)),
            ],
            Default::default(),
        )
    }

    /// Label and curve of every cohort that has one, in declared order.
    fn curves(&self) -> impl Iterator<Item = (&str, &CohortCurve)> {
        self.cohorts.iter().filter_map(|cohort| {
            cohort
                .curve
                .as_ref()
                .map(|curve| (cohort.summary.cohort.as_str(), curve))
        })
    }
}

impl CohortCurve {
    /// The checks [`PublishedCurve::validate`] lists for one cohort's curve.
    fn validate(&self, spec: &ModelSpec, cohort: &str) -> Result<()> {
        self.validate_nodes(cohort)?;
        let mut previous: Option<(usize, &str)> = None;
        for effect in &self.effects {
            let position = spec
                .terms
                .iter()
                .position(|term| {
                    matches!(term, Term::Categorical { name, .. } if *name == effect.term)
                })
                .ok_or_else(|| {
                    invalid(format!(
                        "cohort '{cohort}': effect names '{}', which is not a categorical term of the spec",
                        effect.term
                    ))
                })?;
            if effect.level.is_empty() || !effect.value.is_finite() {
                return Err(invalid(format!(
                    "cohort '{cohort}': an effect of term '{}' has an empty level or a value that is not finite",
                    effect.term
                )));
            }
            let key = (position, effect.level.as_str());
            if previous.is_some_and(|previous| previous >= key) {
                return Err(invalid(format!(
                    "cohort '{cohort}': effects must be in term order and then strictly ascending level order"
                )));
            }
            previous = Some(key);
        }
        Ok(())
    }

    /// The range and node checks, which serving needs before it interpolates.
    fn validate_nodes(&self, cohort: &str) -> Result<()> {
        if !(self.x_min.is_finite() && self.x_max.is_finite() && self.x_min < self.x_max) {
            return Err(invalid(format!(
                "cohort '{cohort}': the supported range must be finite with x_min below x_max"
            )));
        }
        let finite = self
            .nodes
            .iter()
            .all(|node| node.x.is_finite() && node.value.is_finite());
        let ascending = self.nodes.windows(2).all(|pair| pair[0].x < pair[1].x);
        if self.nodes.len() < 3 || !finite || !ascending {
            return Err(invalid(format!(
                "cohort '{cohort}': a curve needs at least three finite nodes, strictly ascending in x"
            )));
        }
        Ok(())
    }
}

/// The natural cubic interpolant through one cohort's nodes, on the fitting
/// scale, clamped to the cohort's supported range.
struct Interpolant {
    /// The fit's own basis, with the nodes as its knots, and the range.
    spline: SplineState,
    /// Node values on the fitting scale.
    values: Vec<f64>,
}

impl Interpolant {
    fn new(curve: &CohortCurve, transform: Transform, cohort: &str) -> Result<Self> {
        curve.validate_nodes(cohort)?;
        let positions: Vec<f64> = curve.nodes.iter().map(|node| node.x).collect();
        Ok(Self {
            spline: SplineState::new(NaturalCubic::new(&positions)?, curve.x_min, curve.x_max),
            values: curve
                .nodes
                .iter()
                .map(|node| transform.forward(node.value))
                .collect(),
        })
    }

    /// The interpolant at `x`, on the fitting scale. `row` is scratch space
    /// with one entry per node.
    fn at(&self, x: f64, row: &mut [f64]) -> f64 {
        self.spline.row(x, row);
        dot(row, &self.values)
    }
}

/// A converged cohort's curve with the two numbers measured on its check
/// grid.
#[derive(Debug, Clone)]
pub(crate) struct Tabulated {
    /// The curve to publish.
    pub(crate) curve: CohortCurve,
    /// Smallest served value of the base curve over the check grid.
    pub(crate) min_value: f64,
    /// Largest absolute difference over the check grid between the served
    /// base curve and the fitted one.
    pub(crate) tabulation_error: f64,
}

/// Tabulate the fit of one converged cohort: its nodes, its effects, and the
/// check-grid diagnostics.
///
/// `design` holds the cohort's prepared terms in the term order of `spec`,
/// and `coefficients` the fitted value of every design column.
pub(crate) fn tabulate(
    spec: &ModelSpec,
    design: &CohortDesign,
    coefficients: &[f64],
) -> Result<Tabulated> {
    let transform = spec.response.transform;
    let mut curve = CohortCurve {
        x_min: f64::NAN,
        x_max: f64::NAN,
        nodes: Vec::new(),
        effects: Vec::new(),
    };
    let mut fitted_spline = None;
    for ((state, offset), term) in design.terms().zip(&spec.terms) {
        match state {
            TermState::Spline(spline) => {
                let basis = spline.basis();
                let values = &coefficients[offset..offset + basis.width()];
                (curve.x_min, curve.x_max) = spline.range();
                let mut row = vec![0.0; basis.width()];
                for x in node_positions(basis.knots(), curve.x_min, curve.x_max) {
                    // Not clamped: a knot beyond the range is an
                    // interpolation node and carries the spline's own value.
                    basis.row(x, &mut row);
                    curve.nodes.push(CurvePoint {
                        x,
                        value: transform.inverse(dot(&row, values)),
                    });
                }
                fitted_spline = Some((spline, values));
            }
            TermState::Categorical(levels) => {
                let free = &coefficients[offset..offset + levels.width()];
                for (level, value) in levels.levels().iter().zip(levels.expand(free)) {
                    curve.effects.push(Effect {
                        term: term.name().to_string(),
                        level: level.clone(),
                        value,
                    });
                }
            }
        }
    }
    let Some((spline, values)) = fitted_spline else {
        return Err(invalid(
            "a fitted cohort has no spline term to tabulate".to_string(),
        ));
    };

    // The check grid: every node interval in equal steps, end points
    // included. The served value is the interpolant through the nodes; the
    // fitted value is the cohort's own spline. Both clamp to the range.
    let interpolant = Interpolant::new(&curve, transform, "fitted")?;
    let mut served_row = vec![0.0; curve.nodes.len()];
    let mut fitted_row = vec![0.0; values.len()];
    let mut min_value = f64::INFINITY;
    let mut tabulation_error = 0.0_f64;
    for pair in curve.nodes.windows(2) {
        for step in 0..=CHECK_STEPS {
            let x = pair[0].x + (pair[1].x - pair[0].x) * f64::from(step) / f64::from(CHECK_STEPS);
            let served = transform.inverse(interpolant.at(x, &mut served_row));
            spline.row(x, &mut fitted_row);
            let fitted = transform.inverse(dot(&fitted_row, values));
            min_value = min_value.min(served);
            tabulation_error = tabulation_error.max((served - fitted).abs());
        }
    }
    Ok(Tabulated {
        curve,
        min_value,
        tabulation_error,
    })
}

/// The node positions of a cohort: every knot, plus each end of the
/// supported range `[x_min, x_max]` that is farther than [`NODE_MERGE`]
/// times the node span from every node already present. Ascending.
fn node_positions(knots: &[f64], x_min: f64, x_max: f64) -> Vec<f64> {
    let low = knots.iter().copied().fold(x_min, f64::min);
    let high = knots.iter().copied().fold(x_max, f64::max);
    let tolerance = NODE_MERGE * (high - low);
    let mut nodes = knots.to_vec();
    for end in [x_min, x_max] {
        if nodes.iter().all(|node| (node - end).abs() > tolerance) {
            nodes.push(end);
        }
    }
    nodes.sort_by(f64::total_cmp);
    nodes
}

fn dot(left: &[f64], right: &[f64]) -> f64 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

fn invalid(message: String) -> Error {
    Error::Validation(format!("published curve: {message}"))
}

fn not_found(id: String) -> Error {
    Error::from(InputError::NotFound { id })
}
