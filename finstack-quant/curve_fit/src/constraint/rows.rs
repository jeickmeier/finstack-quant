//! The rows a problem's comparisons give, and what they came to at the fit.
//!
//! A comparison becomes rows only once the terms are prepared, because its
//! grid and its sides depend on the data: the supported range of each
//! cohort, and the levels each categorical term saw. Each side is read
//! through the cohort's own design row, so a row compares what the fit
//! serves, clamp included:
//!
//! ```text
//! pairing same:          [h(high, x_j)   - h(low, x_j)] theta  >=  gap
//! pairing consecutive:   [h(high, x_j+1) - h(low, x_j)] theta  >=  gap
//! ```
//!
//! with a constant side moved to the right-hand side. A mix compared to
//! its average is checked in the categorical block before subtraction.
//! A comparison that cannot be made gives no rows and is
//! reported as skipped: its grid is empty, or it names a level its cohort's
//! training rows did not hold.

use finstack_quant_core::{Error, Result};

use super::spec::{
    Comparison, GridPoints, GridSpan, Pairing, Relation, RowTemplate, Side, TemplateEffect,
};
use crate::design::CohortDesign;
use crate::diagnostics::{ConstraintOutcome, ConstraintRow, ConstraintSummary, SkipReason};
use crate::index::CoefficientIndex;
use crate::publish::{NODE_MERGE, Tabulated};
use crate::solve::{Refusal, Row, RowValues};
use crate::spec::ModelSpec;

/// Most points the stepped grid of one comparison may have.
const GRID_LIMIT: u32 = 10_000;

/// Number of equal steps the finer grid cuts every interval of a
/// comparison's own grid into.
const FINE_STEPS: u32 = 8;

/// The cohorts solved together, as a comparison reads them.
#[derive(Debug)]
pub(crate) struct Problem<'a> {
    /// The spec being fitted.
    pub(crate) spec: &'a ModelSpec,
    /// Label of each cohort of the problem, in problem order.
    pub(crate) labels: Vec<&'a str>,
    /// The prepared terms of each cohort, in problem order.
    pub(crate) designs: &'a [CohortDesign],
    /// Where each cohort's coefficients sit in the problem's vector.
    pub(crate) index: &'a CoefficientIndex,
}

/// The rows of a problem, with the comparison each of them belongs to.
#[derive(Debug)]
pub(crate) struct Plan {
    /// The rows, comparison by comparison and then in grid order.
    pub(crate) rows: Vec<Row>,
    /// One entry per comparison of the problem, in declared order.
    entries: Vec<Entry>,
}

/// One comparison of a problem.
#[derive(Debug)]
struct Entry {
    /// Position of the comparison among the spec's plain comparisons.
    comparison: usize,
    /// Its rows, or why it has none.
    state: State,
}

#[derive(Debug)]
enum State {
    /// The comparison gave no rows.
    Skipped(SkipReason),
    /// The comparison's rows are part of the plan.
    Enforced(Enforced),
}

/// A comparison whose rows are part of a plan.
#[derive(Debug)]
struct Enforced {
    /// Position of its first row among the plan's rows.
    first: usize,
    /// Where each row reads the high side and the low side.
    points: Vec<(f64, f64)>,
    /// Both ends of each side's supported range; a constant side has none,
    /// and the other side's are then held twice.
    ends: [f64; 4],
}

/// One side of a comparison, ready to be read at any `x`.
#[derive(Debug)]
enum Resolved {
    /// A fixed number.
    Constant(f64),
    /// A hypothetical observation of one cohort.
    Row {
        /// Position of the cohort in the problem.
        cohort: usize,
        /// The entries of the observation in the categorical terms.
        template: Vec<f64>,
    },
}

impl Resolved {
    /// What the side adds to the right-hand side of a row: a constant's
    /// value, and nothing for a hypothetical observation.
    fn constant(&self) -> f64 {
        match self {
            Self::Constant(value) => *value,
            Self::Row { .. } => 0.0,
        }
    }
}

/// The fit a plan's rows are reported at.
#[derive(Debug)]
pub(crate) struct Fitted<'a> {
    /// Published nodes, interpolants and effects in problem order.
    pub(crate) curves: &'a [Tabulated],
    /// The plan's rows at the solver's coefficients.
    pub(crate) rows: &'a RowValues,
    /// The feasibility tolerance a row binds within.
    pub(crate) tolerance: f64,
}

/// The rows the comparisons `comparisons` give `problem`.
///
/// A comparison belongs to the problem that holds every cohort it names;
/// any other is left to its own problem, or to none. Fails when a stepped
/// grid would have more than [`GRID_LIMIT`] points.
pub(crate) fn plan(problem: &Problem<'_>, comparisons: &[Comparison]) -> Result<Plan> {
    let mut plan = Plan {
        rows: Vec::new(),
        entries: Vec::new(),
    };
    for (index, comparison) in comparisons.iter().enumerate() {
        let (Some(high), Some(low)) = (
            problem.place(&comparison.high),
            problem.place(&comparison.low),
        ) else {
            continue;
        };
        let state = match (problem.resolve(high, low), problem.resolve(low, high)) {
            (Some(high), Some(low)) => problem.rows(comparison, high, low, &mut plan.rows)?,
            _ => State::Skipped(SkipReason::UnseenLevel),
        };
        plan.entries.push(Entry {
            comparison: index,
            state,
        });
    }
    Ok(plan)
}

/// One side of a comparison in a problem that holds its cohort.
#[derive(Debug, Clone, Copy)]
enum Placed<'a> {
    /// A fixed number.
    Constant(f64),
    /// A hypothetical observation of the cohort at a position of the
    /// problem.
    Row(usize, &'a RowTemplate),
}

impl Problem<'_> {
    /// `side` in this problem; `None` when it names a cohort the problem
    /// does not hold.
    fn place<'a>(&self, side: &'a Side) -> Option<Placed<'a>> {
        match side {
            Side::Constant { value } => Some(Placed::Constant(*value)),
            Side::Row(template) => self
                .labels
                .iter()
                .position(|label| *label == template.cohort)
                .map(|cohort| Placed::Row(cohort, template)),
        }
    }

    /// One side ready to be read; `None` when it names a level its cohort's
    /// training rows did not hold.
    fn resolve(&self, side: Placed<'_>, opposite: Placed<'_>) -> Option<Resolved> {
        let (cohort, template) = match side {
            Placed::Constant(value) => return Some(Resolved::Constant(value)),
            Placed::Row(cohort, template) => (cohort, template),
        };
        let other = match opposite {
            Placed::Constant(_) => None,
            Placed::Row(_, other) => Some(other),
        };
        self.designs[cohort]
            .template(self.spec, template, other)
            .map(|template| Resolved::Row { cohort, template })
    }

    /// The supported range of a side's cohort; `None` for a constant.
    fn range(&self, side: &Resolved) -> Option<(f64, f64)> {
        match side {
            Resolved::Row { cohort, .. } => Some(self.designs[*cohort].spline().range()),
            Resolved::Constant(_) => None,
        }
    }

    /// The knots of a side's cohort; none for a constant.
    fn knots(&self, side: &Resolved) -> &[f64] {
        match side {
            Resolved::Row { cohort, .. } => self.designs[*cohort].spline().basis().knots(),
            Resolved::Constant(_) => &[],
        }
    }

    /// Append the rows of one comparison to `rows`, or say why it has none.
    fn rows(
        &self,
        comparison: &Comparison,
        high: Resolved,
        low: Resolved,
        rows: &mut Vec<Row>,
    ) -> Result<State> {
        let ranges = [self.range(&high), self.range(&low)];
        let ranges = || ranges.iter().flatten();
        let overlap = ranges().fold((f64::NEG_INFINITY, f64::INFINITY), |held, range| {
            (held.0.max(range.0), held.1.min(range.1))
        });
        let union = ranges().fold((f64::INFINITY, f64::NEG_INFINITY), |held, range| {
            (held.0.min(range.0), held.1.max(range.1))
        });
        // The knots of both sides: each is where one side's curve can turn.
        let mut knots: Vec<f64> = [&high, &low]
            .into_iter()
            .flat_map(|side| self.knots(side))
            .copied()
            .collect();
        knots.sort_by(f64::total_cmp);
        knots.dedup();
        let grid = grid_points(comparison, overlap, union, &knots)?;
        let points: Vec<(f64, f64)> = match comparison.grid.pairing {
            Pairing::Same => grid.iter().map(|x| (*x, *x)).collect(),
            Pairing::Consecutive => grid.windows(2).map(|pair| (pair[1], pair[0])).collect(),
        };
        if points.is_empty() {
            return Ok(State::Skipped(SkipReason::EmptyGrid));
        }
        let first = rows.len();
        // A constant side moves to the right-hand side.
        let bound = comparison.gap + low.constant() - high.constant();
        for (high_x, low_x) in &points {
            let mut coefficients = vec![0.0; self.index.width()];
            self.add(&high, *high_x, 1.0, &mut coefficients);
            self.add(&low, *low_x, -1.0, &mut coefficients);
            rows.push(Row {
                coefficients,
                bound,
                equality: comparison.relation == Relation::Eq,
            });
        }
        Ok(State::Enforced(Enforced {
            first,
            points,
            ends: [overlap.0, overlap.1, union.0, union.1],
        }))
    }

    /// Add `sign` times the design row of `side` at `x` to `coefficients`,
    /// which runs over the problem's vector. A constant has no row.
    fn add(&self, side: &Resolved, x: f64, sign: f64, coefficients: &mut [f64]) {
        let Resolved::Row { cohort, template } = side else {
            return;
        };
        let mut row = vec![0.0; template.len()];
        self.designs[*cohort].template_row(template, x, &mut row);
        for (entry, column) in row.iter().zip(self.index.columns(*cohort)) {
            coefficients[*column] += sign * entry;
        }
    }

    /// Prepare the served side once for the whole diagnostic grid.
    fn served<'a>(&self, side: &Side, curves: &'a [Tabulated]) -> Result<Served<'a>> {
        let (cohort, template) = match self.place(side) {
            Some(Placed::Constant(value)) => return Ok(Served::Constant(value)),
            Some(Placed::Row(cohort, template)) => (cohort, template),
            None => {
                return Err(Error::Internal(
                    "enforced comparison lacks a fitted cohort".into(),
                ));
            }
        };
        let tabulated = &curves[cohort];
        // Match the order in which PublishedCurve::value adds named effects.
        let mut terms: Vec<_> = template.effects.iter().collect();
        terms.sort_unstable_by_key(|effect| effect.term());
        let mut offsets = Vec::with_capacity(terms.len());
        for effect in terms {
            let offset = |level: &str| {
                tabulated.curve.effect(effect.term(), level).ok_or_else(|| {
                    Error::Internal(format!(
                        "enforced comparison lacks level '{level}' of term '{}'",
                        effect.term()
                    ))
                })
            };
            match effect {
                TemplateEffect::Average { .. } => {}
                TemplateEffect::Level { level, .. } => offsets.push(offset(level)?),
                TemplateEffect::Mix { shares, .. } => {
                    let mut value = 0.0;
                    for (level, share) in shares {
                        value += share * offset(level)?;
                    }
                    offsets.push(value);
                }
            }
        }
        Ok(Served::Row {
            tabulated,
            row: vec![0.0; tabulated.curve.nodes.len()],
            offsets,
        })
    }

    /// Largest amount by which the served curves miss `comparison`.
    ///
    /// An equality is measured at its own points. An inequality is measured
    /// on the finer grid: its own points and both ends of each side's
    /// supported range, which span the union of the two ranges, every
    /// interval between them in [`FINE_STEPS`] equal steps.
    fn max_violation(
        &self,
        comparison: &Comparison,
        held: &Enforced,
        curves: &[Tabulated],
    ) -> Result<f64> {
        let mut high = self.served(&comparison.high, curves)?;
        let mut low = self.served(&comparison.low, curves)?;
        let mut difference = |high_x: f64, low_x: f64| high.at(high_x) - low.at(low_x);
        if comparison.relation == Relation::Eq {
            return Ok(held
                .points
                .iter()
                .map(|(high_x, low_x)| (difference(*high_x, *low_x) - comparison.gap).abs())
                .fold(0.0, f64::max));
        }
        let mut nodes: Vec<f64> = held
            .points
            .iter()
            .flat_map(|(high_x, low_x)| [*high_x, *low_x])
            .chain(held.ends)
            .collect();
        nodes.sort_by(f64::total_cmp);
        nodes.dedup();
        let mut fine: Vec<f64> = nodes
            .windows(2)
            .flat_map(|pair| {
                (0..FINE_STEPS).map(move |step| {
                    pair[0] + (pair[1] - pair[0]) * f64::from(step) / f64::from(FINE_STEPS)
                })
            })
            .collect();
        fine.extend(nodes.last());
        let mut miss =
            |high_x: f64, low_x: f64, gap: f64| (gap - difference(high_x, low_x)).max(0.0);
        Ok(match comparison.grid.pairing {
            Pairing::Same => fine
                .iter()
                .map(|x| miss(*x, *x, comparison.gap))
                .fold(0.0, f64::max),
            Pairing::Consecutive => fine
                .windows(2)
                .map(|pair| miss(pair[1], pair[0], comparison.gap / f64::from(FINE_STEPS)))
                .fold(0.0, f64::max),
        })
    }
}

/// A comparison side evaluated from published values on the fitting scale.
enum Served<'a> {
    Constant(f64),
    Row {
        tabulated: &'a Tabulated,
        row: Vec<f64>,
        offsets: Vec<f64>,
    },
}

impl Served<'_> {
    fn at(&mut self, x: f64) -> f64 {
        match self {
            Self::Constant(value) => *value,
            Self::Row {
                tabulated,
                row,
                offsets,
            } => {
                let mut value = tabulated.interpolant.at(x, row);
                for offset in offsets.iter() {
                    value += offset;
                }
                value
            }
        }
    }
}

/// The points of a comparison's grid, ascending and distinct. `overlap` and
/// `union` are the two spans a stepped grid may cover, each lower end first;
/// an overlap whose lower end is above its upper end is empty. Between
/// them they hold both ends of each side's supported range. `knots` are
/// the knots of both sides' cohorts, ascending.
///
/// A stepped grid holds both ends of its span; then each end of a side's
/// range and each knot strictly inside it, which are the points where a
/// served curve changes its form; then a point every `step` from the lower
/// end. Each is taken only when it is farther than [`NODE_MERGE`] times the
/// span from every point already taken. A step that lands a rounding error
/// away from a knot or from the upper end is therefore that knot or that
/// end, not a second point beside it: under the `consecutive` pairing two
/// such points would make a row whose coefficients are rounding noise.
fn grid_points(
    comparison: &Comparison,
    overlap: (f64, f64),
    union: (f64, f64),
    knots: &[f64],
) -> Result<Vec<f64>> {
    let ((low, high), step) = match &comparison.grid.points {
        GridPoints::Fixed { values } => return Ok(values.clone()),
        GridPoints::Stepped {
            over: GridSpan::Overlap,
            step,
        } => (overlap, *step),
        GridPoints::Stepped {
            over: GridSpan::Union,
            step,
        } => (union, *step),
    };
    if low > high {
        return Ok(Vec::new());
    }
    let too_many = || {
        Error::Validation(format!(
            "curve-fit: constraint '{}': a grid step of {step} over [{low}, {high}] gives more than {GRID_LIMIT} points",
            comparison.name
        ))
    };
    let span = high - low;
    let tolerance = NODE_MERGE * span;
    // Count distinct points, not nominal steps. For more than 4N steps
    // (N = the cap), a span wider than 2N of its largest binary64 spacing
    // must overflow: even a step plus one spacing and two merge distances
    // is shorter than span/N. Otherwise the span is so narrow that the
    // spacing varies by at most a factor of two. Each step is then shorter
    // than the smallest spacing, so every representable coordinate occurs.
    const STEP_BUDGET: u32 = 4 * GRID_LIMIT;
    let dense = span / step > f64::from(STEP_BUDGET);
    if dense {
        let spacing = (low.next_up() - low).max(high - high.next_down());
        if span / spacing > f64::from(2 * GRID_LIMIT) {
            return Err(too_many());
        }
    }
    let apart = |taken: &[f64], x: f64| taken.iter().all(|point| (point - x).abs() > tolerance);
    let mut grid = vec![low];
    let ends = [high, overlap.0, overlap.1, union.0, union.1];
    for x in ends.into_iter().chain(knots.iter().copied()) {
        if low < x && x <= high && apart(&grid, x) {
            grid.push(x);
            if grid.len() > GRID_LIMIT as usize {
                return Err(too_many());
            }
        }
    }
    // The steps arrive in order. Only the last one taken and the anchors
    // can be close enough to merge with the next one.
    let anchors = grid.len();
    let mut x = low;
    let mut previous = low;
    for count in 1..=STEP_BUDGET {
        x = if dense {
            x.next_up()
        } else {
            low + f64::from(count) * step
        };
        if x >= high {
            break;
        }
        if x - previous > tolerance && apart(&grid[..anchors], x) {
            grid.push(x);
            previous = x;
            if grid.len() > GRID_LIMIT as usize {
                return Err(too_many());
            }
        }
    }
    grid.sort_by(f64::total_cmp);
    Ok(grid)
}

impl Plan {
    /// What each comparison of the plan came to at a converged fit of
    /// `problem`, with its position among the spec's plain comparisons.
    pub(crate) fn report(
        &self,
        problem: &Problem<'_>,
        comparisons: &[Comparison],
        fitted: &Fitted<'_>,
    ) -> Result<Vec<(usize, ConstraintSummary)>> {
        self.entries
            .iter()
            .map(|entry| {
                let comparison = &comparisons[entry.comparison];
                let summary = match &entry.state {
                    State::Skipped(reason) => skipped(comparison, *reason),
                    State::Enforced(held) => ConstraintSummary {
                        comparison: comparison.clone(),
                        outcome: ConstraintOutcome::Enforced {},
                        rows: self.rows_at(held, fitted),
                        max_violation: Some(problem.max_violation(
                            comparison,
                            held,
                            fitted.curves,
                        )?),
                    },
                };
                Ok((entry.comparison, summary))
            })
            .collect()
    }

    /// The rows of one comparison at the fit.
    fn rows_at(&self, held: &Enforced, fitted: &Fitted<'_>) -> Vec<ConstraintRow> {
        held.points
            .iter()
            .enumerate()
            .map(|(offset, (high_x, low_x))| {
                let row = held.first + offset;
                let slack = fitted.rows.slacks[row];
                let binding = slack.abs() <= fitted.tolerance
                    && self.rows[row]
                        .coefficients
                        .iter()
                        .any(|value| *value != 0.0);
                ConstraintRow {
                    high_x: *high_x,
                    low_x: *low_x,
                    slack,
                    binding,
                    // The solver leaves a residue on a row that does not
                    // bind.
                    multiplier: if binding {
                        fitted.rows.multipliers[row]
                    } else {
                        0.0
                    },
                }
            })
            .collect()
    }

    /// The error for rows no point satisfies, naming the comparison and the
    /// grid point of the row `refusal` holds.
    pub(crate) fn refusal(&self, comparisons: &[Comparison], refusal: Refusal) -> Error {
        let (row, what) = match refusal {
            Refusal::Inconsistent { row } => (
                row,
                "is an equality that contradicts the other equalities: its bound conflicts \
                 with an exactly proportional row or its coefficients are all zero",
            ),
            Refusal::Infeasible { row } => (
                row,
                "is where the solver reports that the constraints cannot all hold",
            ),
        };
        let located = self.entries.iter().find_map(|entry| match &entry.state {
            State::Enforced(held) => row
                .checked_sub(held.first)
                .and_then(|offset| held.points.get(offset))
                .map(|point| (&comparisons[entry.comparison], *point)),
            State::Skipped(_) => None,
        });
        let Some((comparison, (high_x, low_x))) = located else {
            return Error::Validation(format!("curve-fit: constraint row {row} {what}"));
        };
        let column = &comparison.grid.column;
        let at = match comparison.grid.pairing {
            Pairing::Same => format!("{column} {high_x}"),
            Pairing::Consecutive => format!("{column} {high_x} against {low_x}"),
        };
        Error::Validation(format!(
            "curve-fit: constraint '{}' ({} against {}) at {at} {what}",
            comparison.name,
            comparison.high.describe(),
            comparison.low.describe(),
        ))
    }
}

/// The summary of a comparison the fit was not held to.
pub(crate) fn skipped(comparison: &Comparison, reason: SkipReason) -> ConstraintSummary {
    ConstraintSummary {
        comparison: comparison.clone(),
        outcome: ConstraintOutcome::Skipped { reason },
        rows: Vec::new(),
        max_violation: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constraint::Grid;

    /// A comparison of two constants over `points`; only its grid is read.
    fn comparison(points: GridPoints) -> Comparison {
        Comparison {
            name: "order".into(),
            high: Side::Constant { value: 1.0 },
            low: Side::Constant { value: 0.0 },
            grid: Grid {
                column: "x".into(),
                points,
                pairing: Pairing::Same,
            },
            relation: Relation::Ge,
            gap: 0.0,
        }
    }

    fn stepped(over: GridSpan, step: f64) -> Comparison {
        comparison(GridPoints::Stepped { over, step })
    }

    const KNOTS: [f64; 5] = [1.0, 3.0, 5.0, 7.0, 10.0];

    #[test]
    fn a_stepped_grid_holds_both_ends_the_knots_inside_and_every_step() {
        let grid = grid_points(
            &stepped(GridSpan::Overlap, 1.5),
            (2.5, 7.25),
            (0.5, 12.0),
            &KNOTS,
        )
        .expect("a short grid");
        // Ends 2.5 and 7.25; knots 3, 5 and 7; steps 4, 5.5 and 7. The knot
        // at 7 and the step at 7 are one point.
        assert_eq!(grid, [2.5, 3.0, 4.0, 5.0, 5.5, 7.0, 7.25]);

        let grid = grid_points(
            &stepped(GridSpan::Union, 4.0),
            (2.5, 7.25),
            (0.5, 12.0),
            &KNOTS,
        )
        .expect("a short grid");
        // The ends of the shorter range, 2.5 and 7.25, are where its curve
        // turns flat, and are points of the grid over the union.
        assert_eq!(
            grid,
            [0.5, 1.0, 2.5, 3.0, 4.5, 5.0, 7.0, 7.25, 8.5, 10.0, 12.0]
        );

        // Two ranges that do not meet: each one's inner end is a point.
        let grid = grid_points(
            &stepped(GridSpan::Union, 4.0),
            (6.0, 2.0),
            (0.5, 9.0),
            &KNOTS,
        )
        .expect("a short grid");
        assert_eq!(grid, [0.5, 1.0, 2.0, 3.0, 4.5, 5.0, 6.0, 7.0, 8.5, 9.0]);
    }

    #[test]
    fn a_step_that_rounds_beside_a_knot_or_the_end_is_that_point() {
        // 0.5 + 7 * 0.1 is one unit in the last place above 1.2.
        let beside = 0.5 + 7.0 * 0.1;
        assert!(beside > 1.2 && beside < 1.2 + 1e-15);
        let grid = grid_points(
            &stepped(GridSpan::Union, 0.1),
            (0.7, 0.8),
            (0.5, 1.5),
            &[0.2, 1.2, 9.0],
        )
        .expect("a short grid");
        assert_eq!(grid.len(), 11);
        assert!(grid.contains(&1.2) && !grid.contains(&beside));
        assert!(grid.windows(2).all(|pair| pair[1] - pair[0] > 0.09));

        // 0.7 + 0.1 is one unit in the last place below 0.8, the upper end.
        let beside = 0.7 + 0.1;
        assert!(beside < 0.8 && beside > 0.8 - 1e-15);
        let grid = grid_points(
            &stepped(GridSpan::Overlap, 0.1),
            (0.7, 0.8),
            (0.5, 1.5),
            &[0.2, 1.2, 9.0],
        )
        .expect("a short grid");
        assert_eq!(grid, [0.7, 0.8]);
    }

    #[test]
    fn a_knot_at_an_end_of_the_span_is_not_repeated() {
        let grid = grid_points(
            &stepped(GridSpan::Overlap, 10.0),
            (3.0, 7.0),
            (3.0, 7.0),
            &KNOTS,
        )
        .expect("a short grid");
        assert_eq!(grid, [3.0, 5.0, 7.0]);
    }

    #[test]
    fn ranges_that_do_not_meet_give_an_empty_overlap_grid() {
        let grid = grid_points(
            &stepped(GridSpan::Overlap, 1.0),
            (6.0, 4.0),
            (1.0, 9.0),
            &KNOTS,
        )
        .expect("no grid");
        assert!(grid.is_empty());
    }

    #[test]
    fn ranges_that_meet_at_one_point_give_that_point() {
        let grid = grid_points(
            &stepped(GridSpan::Overlap, 1.0),
            (4.0, 4.0),
            (1.0, 9.0),
            &KNOTS,
        )
        .expect("one point");
        assert_eq!(grid, [4.0]);
    }

    #[test]
    fn a_fixed_grid_is_used_as_given_whatever_the_ranges() {
        let fixed = comparison(GridPoints::Fixed {
            values: vec![-2.0, 4.0, 40.0],
        });
        let grid = grid_points(&fixed, (6.0, 4.0), (1.0, 9.0), &KNOTS).expect("as given");
        assert_eq!(grid, [-2.0, 4.0, 40.0]);
    }

    #[test]
    fn a_step_too_fine_for_its_span_is_an_error_naming_the_constraint() {
        let error = grid_points(
            &stepped(GridSpan::Union, 1e-4),
            (0.0, 1.0),
            (0.0, 2.0),
            &KNOTS,
        )
        .expect_err("twenty thousand points");
        let message = error.to_string();
        assert!(message.contains("constraint 'order'"), "{message}");
        assert!(message.contains("more than 10000 points"), "{message}");
        // CURVE-FIT-009 §4 counts points. Ten thousand intervals include
        // both endpoints, giving 10,001 points even with all knots merged.
        let error = grid_points(
            &stepped(GridSpan::Union, 2e-4),
            (0.0, 1.0),
            (0.0, 2.0),
            &KNOTS,
        )
        .expect_err("10,001 points");
        let message = error.to_string();
        assert!(message.contains("constraint 'order'"), "{message}");
        assert!(message.contains("more than 10000 points"), "{message}");
    }

    #[test]
    fn inner_range_ends_count_toward_the_stepped_grid_limit() {
        let on_grid = grid_points(
            &stepped(GridSpan::Union, 1.0),
            (4.0, 8.0),
            (0.0, 9999.0),
            &KNOTS,
        )
        .expect("10,000 points with coincident range ends and knots");
        assert_eq!(on_grid.len(), 10_000);

        let error = grid_points(
            &stepped(GridSpan::Union, 1.0),
            (4.5, 8.0),
            (0.0, 9999.0),
            &KNOTS,
        )
        .expect_err("interior range end adds one point");
        assert!(error.to_string().contains("more than 10000 points"));
    }

    #[test]
    fn consecutive_steps_rounded_to_the_same_coordinate_give_one_point() {
        // Binary64 spacing is two units throughout this interval.
        let span = (1e16, 10_000_000_000_000_008.0);
        let grid = grid_points(
            &stepped(GridSpan::Union, 1.0),
            span,
            span,
            &[1e16, 10_000_000_000_000_004.0, 10_000_000_000_000_008.0],
        )
        .expect("a short stepped grid");
        assert_eq!(
            grid,
            [
                1e16,
                10_000_000_000_000_002.0,
                10_000_000_000_000_004.0,
                10_000_000_000_000_006.0,
                10_000_000_000_000_008.0
            ]
        );
    }
}
