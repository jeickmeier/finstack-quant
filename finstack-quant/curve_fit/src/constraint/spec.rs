//! The wire types of a spec's constraints, and the checks that need no
//! data.
//!
//! A constraint compares two hypothetical observations, not coefficients.
//! Each side is a [`RowTemplate`], a cohort with the way every categorical
//! term enters, or a constant. The fit evaluates both sides over a [`Grid`]
//! through the model's own design rows and asks that their difference be at
//! least, or exactly, a gap. An [`OrderedLadder`] is shorthand for the plain
//! comparisons of an order across cohorts and across the levels of one
//! categorical term inside each.

use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::validation::require_with;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::spec::{ModelSpec, Term};

/// How far the declared shares of a `mix` may sum from one.
const SHARE_TOLERANCE: f64 = 1e-9;

/// One constraint on the fitted curves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConstraintSpec {
    /// One comparison of two sides over a grid.
    Compare(Comparison),
    /// An order across cohorts and, inside each, across the levels of one
    /// categorical term. It stands for the plain comparisons it expands
    /// into.
    OrderedLadder(OrderedLadder),
}

/// One comparison: over the grid, `high - low` is at least `gap`, or equal
/// to it.
///
/// ```text
/// pairing same:          value(high, x_j)   - value(low, x_j)  >= gap
/// pairing consecutive:   value(high, x_j+1) - value(low, x_j)  >= gap
/// ```
///
/// A side's value is on the fitting scale and is what the fit serves: the
/// spline is clamped to the supported range of the side's own cohort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    /// Name of the constraint, unique among the spec's constraints. Errors
    /// and diagnostics report it.
    pub name: String,
    /// The side that must not be smaller.
    pub high: Side,
    /// The side that must not be larger.
    pub low: Side,
    /// The points the comparison is made at.
    pub grid: Grid,
    /// Whether the difference is at least the gap or equal to it.
    pub relation: Relation,
    /// The difference `high - low` asked for, on the fitting scale; finite.
    /// Zero asks for an order with no margin.
    pub gap: f64,
}

/// How the difference of a comparison relates to its gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// `high - low >= gap`.
    Ge,
    /// `high - low = gap`.
    Eq,
}

/// One side of a comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Side {
    /// A hypothetical observation.
    Row(RowTemplate),
    /// A fixed number.
    Constant {
        /// The number, on the fitting scale; finite.
        value: f64,
    },
}

/// A hypothetical observation: a cohort, and the way each categorical term
/// enters. The grid supplies the spline's `x`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowTemplate {
    /// Label of the cohort: a declared level, or the pooled label.
    pub cohort: String,
    /// One entry for every categorical term of the spec, in any order.
    /// Nothing is defaulted: a term left out is an error.
    pub effects: Vec<TemplateEffect>,
}

/// How one categorical term enters a hypothetical observation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateEffect {
    /// The term contributes zero: the weighted-average mix of the rows the
    /// term was fitted on. Two cohorts with different mixes are then not
    /// compared like for like.
    Average {
        /// Name of the categorical term.
        term: String,
    },
    /// The effect of one level.
    Level {
        /// Name of the categorical term.
        term: String,
        /// The level, as it appears in the term's column; nonempty.
        level: String,
    },
    /// A weighted sum of level effects: the same hypothetical mix on
    /// whichever cohort it is asked of.
    Mix {
        /// Name of the categorical term.
        term: String,
        /// Share of each level: finite, not negative, summing to one
        /// within `1e-9`. At least one level.
        shares: BTreeMap<String, f64>,
    },
}

/// The points a comparison is made at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    /// Name of the spline's `x` column, which states the units the points
    /// are in. It must be the column the spec's spline term reads.
    pub column: String,
    /// Where the points come from.
    pub points: GridPoints,
    /// Which point of the high side meets which point of the low side.
    pub pairing: Pairing,
}

/// Where the points of a grid come from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GridPoints {
    /// The points as given.
    Fixed {
        /// The points, in the units of the spline's `x` column: finite,
        /// strictly increasing, at least one, and at least two under the
        /// `consecutive` pairing. A point outside a side's supported range
        /// is read at the nearer end of that range.
        values: Vec<f64>,
    },
    /// Points generated from the supported ranges of the two sides once the
    /// data is known: both ends of the span; every end of a side's range
    /// and every knot of either side's cohort strictly inside it, which are
    /// the points where a served curve changes its form; and a point every
    /// `step` from its
    /// lower end. A point closer than `1e-6` of the span to one already
    /// taken, in that order, is not added. More than 10,000 points is an
    /// error.
    Stepped {
        /// Which span of the two sides' supported ranges the points cover.
        /// A constant side has no range, and the span is then the other
        /// side's range.
        over: GridSpan,
        /// Distance between generated points, in the units of the spline's
        /// `x` column; finite and positive.
        step: f64,
    },
}

/// The span of `x` a stepped grid covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GridSpan {
    /// Where both sides have data: from the larger of the two lower ends to
    /// the smaller of the two upper ends. When the ranges do not meet the
    /// grid is empty, and the comparison is reported as skipped.
    Overlap,
    /// Where either side has data: from the smaller lower end to the larger
    /// upper end. Past the end of its own range a side is read flat, as it
    /// is served.
    Union,
}

/// Which point of the high side meets which point of the low side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Pairing {
    /// Both sides at the same point.
    Same,
    /// The high side at each point after the first, the low side at the
    /// point before it. With one template on both sides and a gap of zero
    /// this asks for a curve that does not fall.
    Consecutive,
}

/// An order across cohorts and, inside each, across the levels of one
/// categorical term.
///
/// With `across` the cohorts `c_1 .. c_n` and `within` the levels
/// `l_1 .. l_m`, both tightest first, the ladder stands for these plain
/// comparisons, each with relation `ge`, the ladder's gap and its grid:
///
/// ```text
/// for each cohort c_i, in order:
///     (c_i, l_1)   against (c_i-1, l_m)      when i > 1
///     (c_i, l_j+1) against (c_i,   l_j)      for j = 1 .. m-1
/// ```
///
/// Without `within` it is the first line alone, cohort against cohort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// Every key is required. `within` is listed here rather than carrying
// `#[schemars(required)]` because that attribute also strips the field's
// `null` branch, which would make the schema reject a ladder across cohorts
// only.
#[schemars(extend("required" = ["name", "across", "within", "others", "grid", "gap"]))]
pub struct OrderedLadder {
    /// Name of the constraint, unique among the spec's constraints. Every
    /// comparison the ladder stands for carries it.
    pub name: String,
    /// Cohorts in the order asked for, the one with the lowest values
    /// first: declared, distinct, at least one. `cohort.levels` is an
    /// output order and says nothing here.
    pub across: Vec<String>,
    /// The categorical term ordered inside each cohort, with its levels;
    /// `null` for an order across cohorts only. The key itself is required.
    #[serde(deserialize_with = "present_or_null")]
    pub within: Option<OrderedLevels>,
    /// How every other categorical term enters both sides of every
    /// comparison: one entry for each categorical term but the one `within`
    /// names, in any order.
    pub others: Vec<TemplateEffect>,
    /// The points every comparison is made at.
    pub grid: Grid,
    /// The difference asked for at every step of the ladder, on the fitting
    /// scale; finite.
    pub gap: f64,
}

/// The levels of one categorical term in the order a ladder asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrderedLevels {
    /// Name of the categorical term.
    pub term: String,
    /// Its levels, the one with the lowest values first: nonempty, distinct,
    /// at least one. A categorical's levels sort lexicographically, which
    /// says nothing here.
    pub levels: Vec<String>,
}

/// Read a key that must be present and may be `null`: serde reads an absent
/// `Option` as `None` unless the field names its own reader.
fn present_or_null<'de, D>(deserializer: D) -> std::result::Result<Option<OrderedLevels>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::deserialize(deserializer)
}

impl ConstraintSpec {
    /// Name of the constraint.
    fn name(&self) -> &str {
        match self {
            Self::Compare(comparison) => &comparison.name,
            Self::OrderedLadder(ladder) => &ladder.name,
        }
    }
}

impl TemplateEffect {
    /// Name of the categorical term the entry is for.
    pub(crate) fn term(&self) -> &str {
        match self {
            Self::Average { term } | Self::Level { term, .. } | Self::Mix { term, .. } => term,
        }
    }
}

impl Side {
    /// The side in words, for an error message.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Constant { value } => format!("the constant {value}"),
            Self::Row(template) => {
                let effects: Vec<String> = template
                    .effects
                    .iter()
                    .map(|effect| match effect {
                        TemplateEffect::Average { term } => format!("{term} at its average"),
                        TemplateEffect::Level { term, level } => format!("{term} '{level}'"),
                        TemplateEffect::Mix { term, .. } => format!("{term} at a declared mix"),
                    })
                    .collect();
                if effects.is_empty() {
                    format!("cohort '{}'", template.cohort)
                } else {
                    format!("cohort '{}' with {}", template.cohort, effects.join(", "))
                }
            }
        }
    }
}

impl ModelSpec {
    /// The plain comparisons the spec's constraints stand for, in declared
    /// order, each ladder replaced by its expansion. The spec has passed
    /// [`Self::validate`].
    pub(crate) fn comparisons(&self) -> Vec<Comparison> {
        let categorical: Vec<&str> = self.categorical_terms().collect();
        let mut plain = Vec::new();
        for constraint in &self.constraints {
            match constraint {
                ConstraintSpec::Compare(comparison) => plain.push(comparison.clone()),
                ConstraintSpec::OrderedLadder(ladder) => ladder.expand(&categorical, &mut plain),
            }
        }
        plain
    }

    /// Names of the spec's categorical terms, in term order.
    fn categorical_terms(&self) -> impl Iterator<Item = &str> {
        self.terms.iter().filter_map(|term| match term {
            Term::Categorical { name, .. } => Some(name.as_str()),
            Term::Spline { .. } => None,
        })
    }

    /// Check every rule of the constraints that does not depend on the
    /// data. `cohorts` is the declared cohort labels.
    pub(crate) fn validate_constraints(&self, cohorts: &[&str]) -> Result<()> {
        let categorical: Vec<&str> = self.categorical_terms().collect();
        let x = self.terms.iter().find_map(|term| match term {
            Term::Spline { x, .. } => Some(x.as_str()),
            Term::Categorical { .. } => None,
        });
        let checks = Checks {
            cohorts,
            categorical: &categorical,
            x,
            joint: self.cohort.is_joint(),
        };
        let mut names = BTreeSet::new();
        for (index, constraint) in self.constraints.iter().enumerate() {
            let name = constraint.name();
            if name.is_empty() {
                return Err(invalid(format!("constraints[{index}].name is empty")));
            }
            if !names.insert(name) {
                return Err(invalid(format!(
                    "constraint name '{name}' is used more than once"
                )));
            }
            match constraint {
                ConstraintSpec::Compare(comparison) => checks.comparison(comparison)?,
                ConstraintSpec::OrderedLadder(ladder) => checks.ladder(ladder)?,
            }
        }
        Ok(())
    }
}

/// What the structural checks of a constraint read from the spec.
struct Checks<'a> {
    /// The declared cohort labels.
    cohorts: &'a [&'a str],
    /// Names of the categorical terms, in term order.
    categorical: &'a [&'a str],
    /// The spline's `x` column.
    x: Option<&'a str>,
    /// Whether the cohorts are fitted in one problem.
    joint: bool,
}

impl Checks<'_> {
    fn comparison(&self, comparison: &Comparison) -> Result<()> {
        let name = &comparison.name;
        finite(name, "gap", comparison.gap)?;
        self.grid(name, &comparison.grid)?;
        let mut named = Vec::new();
        for (label, side) in [("high", &comparison.high), ("low", &comparison.low)] {
            match side {
                Side::Constant { value } => finite(name, &format!("{label}.value"), *value)?,
                Side::Row(template) => {
                    self.cohort(name, &template.cohort)?;
                    self.effects(name, label, &template.effects, None)?;
                    named.push(template.cohort.as_str());
                }
            }
        }
        match named.as_slice() {
            [] => Err(invalid(format!(
                "constraint '{name}': both sides are constants, so it compares nothing"
            ))),
            [high, low] if high != low && !self.joint => Err(invalid(format!(
                "constraint '{name}' compares cohorts '{high}' and '{low}', which needs the cohort mode 'joint'"
            ))),
            _ => Ok(()),
        }
    }

    fn ladder(&self, ladder: &OrderedLadder) -> Result<()> {
        let name = &ladder.name;
        finite(name, "gap", ladder.gap)?;
        self.grid(name, &ladder.grid)?;
        if ladder.across.is_empty() {
            return Err(invalid(format!(
                "constraint '{name}': across names no cohort"
            )));
        }
        let mut seen = BTreeSet::new();
        for cohort in &ladder.across {
            self.cohort(name, cohort)?;
            if !seen.insert(cohort.as_str()) {
                return Err(invalid(format!(
                    "constraint '{name}': across names cohort '{cohort}' more than once"
                )));
            }
        }
        if ladder.across.len() > 1 && !self.joint {
            return Err(invalid(format!(
                "constraint '{name}' orders {} cohorts, which needs the cohort mode 'joint'",
                ladder.across.len()
            )));
        }
        let mut levels = 1;
        if let Some(within) = &ladder.within {
            if !self.categorical.contains(&within.term.as_str()) {
                return Err(invalid(format!(
                    "constraint '{name}': within names '{}', which is not a categorical term",
                    within.term
                )));
            }
            if within.levels.is_empty() {
                return Err(invalid(format!(
                    "constraint '{name}': within names no level"
                )));
            }
            let mut seen = BTreeSet::new();
            for level in &within.levels {
                if level.is_empty() {
                    return Err(invalid(format!(
                        "constraint '{name}': within holds an empty level"
                    )));
                }
                if !seen.insert(level.as_str()) {
                    return Err(invalid(format!(
                        "constraint '{name}': within names level '{level}' more than once"
                    )));
                }
            }
            levels = within.levels.len();
        }
        if ladder.across.len() == 1 && levels == 1 {
            return Err(invalid(format!(
                "constraint '{name}' names one cohort and no second level, so it orders nothing"
            )));
        }
        let within = ladder.within.as_ref().map(|within| within.term.as_str());
        self.effects(name, "others", &ladder.others, within)
    }

    fn cohort(&self, name: &str, cohort: &str) -> Result<()> {
        if self.cohorts.contains(&cohort) {
            Ok(())
        } else {
            Err(invalid(format!(
                "constraint '{name}' names cohort '{cohort}', which the spec does not declare"
            )))
        }
    }

    /// `effects` must hold one entry for each categorical term but `except`.
    fn effects(
        &self,
        name: &str,
        place: &str,
        effects: &[TemplateEffect],
        except: Option<&str>,
    ) -> Result<()> {
        let mut seen = BTreeSet::new();
        for effect in effects {
            let term = effect.term();
            if !self.categorical.contains(&term) || Some(term) == except {
                return Err(invalid(format!(
                    "constraint '{name}': {place} names '{term}', which is not a categorical term it may state"
                )));
            }
            if !seen.insert(term) {
                return Err(invalid(format!(
                    "constraint '{name}': {place} states term '{term}' more than once"
                )));
            }
            match effect {
                TemplateEffect::Average { .. } => {}
                TemplateEffect::Level { level, .. } => {
                    if level.is_empty() {
                        return Err(invalid(format!(
                            "constraint '{name}': {place} names an empty level of term '{term}'"
                        )));
                    }
                }
                TemplateEffect::Mix { shares, .. } => {
                    let valid = !shares.is_empty()
                        && shares.iter().all(|(level, share)| {
                            !level.is_empty() && share.is_finite() && *share >= 0.0
                        })
                        && (shares.values().sum::<f64>() - 1.0).abs() <= SHARE_TOLERANCE;
                    if !valid {
                        return Err(invalid(format!(
                            "constraint '{name}': the shares {place} gives term '{term}' must name at least one level, be finite and not negative, and sum to one"
                        )));
                    }
                }
            }
        }
        match self
            .categorical
            .iter()
            .find(|term| Some(**term) != except && !seen.contains(**term))
        {
            Some(term) => Err(invalid(format!(
                "constraint '{name}': {place} does not say how term '{term}' enters"
            ))),
            None => Ok(()),
        }
    }

    fn grid(&self, name: &str, grid: &Grid) -> Result<()> {
        if Some(grid.column.as_str()) != self.x {
            return Err(invalid(format!(
                "constraint '{name}': grid.column is '{}', which is not the spline's x column",
                grid.column
            )));
        }
        match &grid.points {
            GridPoints::Fixed { values } => {
                if values.is_empty() {
                    return Err(invalid(format!(
                        "constraint '{name}': a fixed grid needs at least one point"
                    )));
                }
                if let Some(value) = values.iter().find(|value| !value.is_finite()) {
                    return Err(invalid(format!(
                        "constraint '{name}': grid point {value} is not finite"
                    )));
                }
                if values.windows(2).any(|pair| pair[0] >= pair[1]) {
                    return Err(invalid(format!(
                        "constraint '{name}': fixed grid points must be strictly increasing"
                    )));
                }
                if grid.pairing == Pairing::Consecutive && values.len() < 2 {
                    return Err(invalid(format!(
                        "constraint '{name}': the consecutive pairing needs at least two fixed grid points"
                    )));
                }
                Ok(())
            }
            GridPoints::Stepped { step, .. } => {
                if step.is_finite() && *step > 0.0 {
                    Ok(())
                } else {
                    Err(invalid(format!(
                        "constraint '{name}': grid step must be finite and positive, found {step}"
                    )))
                }
            }
        }
    }
}

impl OrderedLadder {
    /// Append the plain comparisons the ladder stands for. `categorical` is
    /// the spec's categorical terms in term order, which is the order each
    /// template states them in.
    fn expand(&self, categorical: &[&str], plain: &mut Vec<Comparison>) {
        let levels: Vec<Option<&str>> = match &self.within {
            Some(within) => within
                .levels
                .iter()
                .map(|level| Some(level.as_str()))
                .collect(),
            None => vec![None],
        };
        let side = |cohort: &str, level: Option<&str>| {
            let effects = categorical
                .iter()
                .filter_map(|term| match (&self.within, level) {
                    (Some(within), Some(level)) if within.term == *term => {
                        Some(TemplateEffect::Level {
                            term: (*term).to_string(),
                            level: level.to_string(),
                        })
                    }
                    _ => self
                        .others
                        .iter()
                        .find(|effect| effect.term() == *term)
                        .cloned(),
                })
                .collect();
            Side::Row(RowTemplate {
                cohort: cohort.to_string(),
                effects,
            })
        };
        let mut push = |high: Side, low: Side| {
            plain.push(Comparison {
                name: self.name.clone(),
                high,
                low,
                grid: self.grid.clone(),
                relation: Relation::Ge,
                gap: self.gap,
            });
        };
        let (first, last) = (levels[0], levels[levels.len() - 1]);
        for (index, cohort) in self.across.iter().enumerate() {
            if index > 0 {
                push(side(cohort, first), side(&self.across[index - 1], last));
            }
            for pair in levels.windows(2) {
                push(side(cohort, pair[1]), side(cohort, pair[0]));
            }
        }
    }
}

fn finite(name: &str, what: &str, value: f64) -> Result<()> {
    require_with(value.is_finite(), || {
        format!("curve-fit spec: constraint '{name}': {what} must be finite, found {value}")
    })
}

fn invalid(message: String) -> Error {
    Error::Validation(format!("curve-fit spec: {message}"))
}
