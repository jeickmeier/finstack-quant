//! The minimum of a solved problem under linear rows.
//!
//! A [`Solution`] is the minimizer `theta0` of `1/2 theta' G theta - b'
//! theta`, with `G` the penalized matrix its solve factored. [`constrain`]
//! returns the minimizer of the same objective among the points that
//! satisfy every [`Row`], `a' theta >= c` or `a' theta = c`, within a
//! feasibility tolerance. `G` passed the pivot gate, so it is positive
//! definite and the constrained minimizer is unique.
//!
//! The program is solved by `clarabel`'s interior point method (Goulart and
//! Chen 2024), in the whitened coordinates of [`Solution::whiten`]. In them
//! the objective is half the squared distance from `theta0`, so the library
//! is handed `min 1/2 |d|^2` under `n' d >= -s0` or `n' d = -s0`, with `n`
//! a row's whitened normal and `s0` its slack at `theta0`: an identity for
//! a quadratic term, whatever the conditioning of `G`.
//!
//! Five rules fix what the library leaves open:
//!
//! - **The unconstrained minimizer is tried first.** When it satisfies
//!   every row within the tolerance it is returned unchanged, to the bit,
//!   and the library is not called.
//! - **A row with no coefficients is decided by its bound.** An inequality
//!   whose coefficients are all zero asks nothing of the coefficients. It is
//!   not handed to the library: the first one its bound leaves unsatisfied
//!   is reported as infeasible, and the others keep a multiplier of zero.
//! - **Which equalities are held.** The library is handed equalities that
//!   do not repeat one another. They are chosen one at a time: each time
//!   the one with the largest share of its normal left once the normals of
//!   those already chosen are projected out, the first in the order given
//!   on a tie, until no equality has more than `1e-5` of its normal's
//!   length left. An equality that was not chosen repeats those that were.
//!   It is not handed to the library: it must agree with them within the
//!   tolerance, and the first that does not, in the order given, is
//!   reported. Choosing the largest share keeps the chosen rows far apart,
//!   so a grid with many more points than the curve has coefficients is
//!   decided by a few well-separated rows and not by its first few
//!   neighbors. The threshold is the distance below which the library
//!   itself stops telling two equalities apart.
//! - **How closely the library runs.** Its gap and feasibility tolerances
//!   are [`LIBRARY_FACTOR`] times the feasibility tolerance, and no less
//!   than [`LIBRARY_FLOOR`]. An interior point leaves a binding row a slack
//!   of the gap over the row's multiplier, so the library has to run closer
//!   than the tolerance for a binding row to read as binding. Its answer is
//!   then checked in original units, and a row left outside the tolerance is
//!   a failed solve.
//! - **Which row an infeasible program names.** The inequality with the
//!   largest weight in the library's certificate of infeasibility, the first
//!   in the order given on a tie, when that weight is at least half the
//!   largest of any row. The weights depend on how the rows are scaled: of
//!   two rows that ask for opposite things, the one with the shorter normal
//!   is named. When no inequality has half the largest weight the
//!   certificate rests on the equalities, and the row is the equality
//!   chosen last among those with at least half of it: the one closest to
//!   repeating the others.
//!
//! Inequalities that depend on one another need no rule. A grid with more
//! points than the curve has coefficients gives them as a matter of course,
//! and the minimizer and the slacks are unique all the same. The multipliers
//! are not: the library returns one of the sets that satisfy the conditions
//! of optimality.

use super::system::Solution;
use crate::diagnostics::SolveFailure;
use clarabel::algebra::CscMatrix;
use clarabel::solver::{
    DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT,
};
use finstack_quant_core::{Error, Result};

/// Squared length, relative to a row's own, at or below which what is left
/// of an equality's normal after those already chosen are projected out
/// counts as nothing: a length of `1e-5`. The library calls infeasible two
/// equalities that differ by less, when their bounds differ.
const DEPENDENT: f64 = 1e-10;

/// The library's gap and feasibility tolerances as a multiple of the
/// feasibility tolerance.
const LIBRARY_FACTOR: f64 = 1e-3;

/// The smallest gap and feasibility tolerance the library is asked for.
/// Below it the library stops short of a solution on problems it solves at
/// this value.
const LIBRARY_FLOOR: f64 = 1e-13;

/// The share of the largest weight in a certificate of infeasibility from
/// which a row counts as one the certificate leans on.
const LEANS_ON: f64 = 0.5;

/// The iterations the library may take, which is its own default.
const ITERATIONS: u32 = 200;

/// One row of a program: `coefficients' theta >= bound`, or `= bound`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    /// One entry per coefficient of the problem, in original units.
    pub(crate) coefficients: Vec<f64>,
    /// The right-hand side, on the fitting scale.
    pub(crate) bound: f64,
    /// Whether the row holds with equality.
    pub(crate) equality: bool,
}

/// The constrained minimizer of a program.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Constrained {
    /// Coefficients in original units.
    pub(crate) coefficients: Vec<f64>,
    /// `coefficients' theta - bound` of each row, on the fitting scale. No
    /// inequality is below minus the tolerance and no equality is farther
    /// from zero than the tolerance.
    pub(crate) slacks: Vec<f64>,
    /// Lagrange multiplier of each row: `G theta - b` is the sum of each
    /// row's coefficients times its multiplier. Not negative for an
    /// inequality, and zero for an equality that was not chosen because it
    /// repeats those that were. Not unique when rows that bind depend on
    /// one another.
    pub(crate) multipliers: Vec<f64>,
    /// Iterations the library took; `None` when the unconstrained
    /// minimizer satisfied every row and the library was not called. Zero
    /// when the library's starting point already solved the program, as it
    /// does for a program of equalities alone.
    pub(crate) iterations: Option<usize>,
}

/// What [`constrain`] found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Program {
    /// The minimizer under the rows.
    Solved(Constrained),
    /// An equality that repeats the equalities chosen and is not met where
    /// they are: the first such row in the order given.
    Inconsistent {
        /// Position of the row.
        row: usize,
    },
    /// No point satisfies the rows. The row is the first inequality with no
    /// coefficients that its bound leaves unsatisfied, or else the row the
    /// library's certificate leans on.
    Infeasible {
        /// Position of the row.
        row: usize,
    },
    /// The library gave no minimizer that the rows can be shown to hold
    /// at, and no certificate that none exists.
    Failed(SolveFailure),
}

/// Minimize the objective of `solution` under `rows`.
///
/// `tolerance` is the feasibility tolerance, positive and on the fitting
/// scale: an inequality is satisfied when its slack is no less than minus
/// the tolerance, an equality when its slack is within the tolerance of
/// zero. When `solution` already satisfies every row it is returned
/// unchanged, to the bit.
///
/// A library that stops without a solution or a certificate of
/// infeasibility, and a solution that leaves a row outside the tolerance,
/// are a [`Program::Failed`], not an error: both happen when the tolerance
/// is below what the arithmetic of the problem resolves. Fails only when
/// the library rejects the program it is handed, which no input is known
/// to cause.
pub(crate) fn constrain(solution: &Solution, rows: &[Row], tolerance: f64) -> Result<Program> {
    constrain_within(solution, rows, tolerance, ITERATIONS)
}

/// [`constrain`] with the library's iteration limit given.
fn constrain_within(
    solution: &Solution,
    rows: &[Row],
    tolerance: f64,
    iterations: u32,
) -> Result<Program> {
    let start: Vec<f64> = rows
        .iter()
        .map(|row| slack(row, &solution.coefficients))
        .collect();
    if (0..rows.len()).all(|row| satisfied(&rows[row], start[row], tolerance)) {
        return Ok(Program::Solved(Constrained {
            coefficients: solution.coefficients.clone(),
            slacks: start,
            multipliers: vec![0.0; rows.len()],
            iterations: None,
        }));
    }
    // An inequality with no coefficients is decided by its bound alone.
    let empty = |row: &Row| !row.equality && row.coefficients.iter().all(|value| *value == 0.0);
    if let Some(row) = (0..rows.len())
        .find(|row| empty(&rows[*row]) && !satisfied(&rows[*row], start[*row], tolerance))
    {
        return Ok(Program::Infeasible { row });
    }
    let width = solution.coefficients.len();
    let normals: Vec<Vec<f64>> = rows
        .iter()
        .map(|row| solution.whiten(&row.coefficients))
        .collect::<Result<_>>()?;

    // The equalities the library is handed. Each one chosen is the one with
    // the largest share of its normal left once the normals of those
    // already chosen are projected out, the first in the order given on a
    // tie, until no share is above [`DEPENDENT`]. `moved` is the shortest
    // whitened step that satisfies the chosen ones.
    let equal: Vec<usize> = (0..rows.len()).filter(|row| rows[*row].equality).collect();
    let own: Vec<f64> = equal
        .iter()
        .map(|row| dot(&normals[*row], &normals[*row]))
        .collect();
    let mut rests: Vec<Vec<f64>> = equal.iter().map(|row| normals[*row].clone()).collect();
    let mut chosen = vec![false; equal.len()];
    let mut order = Vec::new();
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let mut moved = vec![0.0; width];
    loop {
        let mut next = None;
        let mut largest = DEPENDENT;
        for position in (0..equal.len()).filter(|position| !chosen[*position]) {
            let share = dot(&rests[position], &rests[position]) / own[position];
            // A row with no coefficients has no share, and is never chosen.
            if share > largest {
                largest = share;
                next = Some(position);
            }
        }
        let Some(position) = next else {
            break;
        };
        // What is left was taken out once as each row was chosen; taking it
        // out again makes it orthogonal to them to rounding.
        let rest = remainder(&basis, &rests[position]);
        let length = dot(&rest, &rest);
        if length <= DEPENDENT * own[position] {
            rests[position] = rest;
            continue;
        }
        let row = equal[position];
        let current = start[row] + dot(&normals[row], &moved);
        for (value, direction) in moved.iter_mut().zip(&rest) {
            *value -= current / length * direction;
        }
        let norm = length.sqrt();
        let unit: Vec<f64> = rest.iter().map(|value| value / norm).collect();
        chosen[position] = true;
        for other in (0..equal.len()).filter(|other| !chosen[*other]) {
            let part = dot(&unit, &rests[other]);
            for (value, entry) in rests[other].iter_mut().zip(&unit) {
                *value -= part * entry;
            }
        }
        basis.push(unit);
        order.push(row);
    }
    // An equality that was not chosen depends on those that were, and has
    // to agree with them.
    if let Some(position) = (0..equal.len()).find(|position| {
        !chosen[*position]
            && (start[equal[*position]] + dot(&normals[equal[*position]], &moved)).abs() > tolerance
    }) {
        return Ok(Program::Inconsistent {
            row: equal[position],
        });
    }
    let equalities = order.len();
    order.extend((0..rows.len()).filter(|row| !rows[*row].equality && !empty(&rows[*row])));

    // The library's form is `A d + s = b` with `s` zero for an equality and
    // not negative for an inequality: `n' d = -s0`, and `-n' d + s = s0`.
    let sign = |position: usize| if position < equalities { 1.0 } else { -1.0 };
    let entry = |position: usize, column: usize| sign(position) * normals[order[position]][column];
    let mut pointers = vec![0];
    let mut indices = Vec::with_capacity(order.len() * width);
    let mut values = Vec::with_capacity(order.len() * width);
    for column in 0..width {
        for position in 0..order.len() {
            indices.push(position);
            values.push(entry(position, column));
        }
        pointers.push(indices.len());
    }
    let bound: Vec<f64> = order
        .iter()
        .enumerate()
        .map(|(position, row)| -sign(position) * start[*row])
        .collect();
    let mut cones = Vec::new();
    if equalities > 0 {
        cones.push(SupportedConeT::ZeroConeT(equalities));
    }
    if order.len() > equalities {
        cones.push(SupportedConeT::NonnegativeConeT(order.len() - equalities));
    }
    let library = (LIBRARY_FACTOR * tolerance).max(LIBRARY_FLOOR);
    let settings = DefaultSettingsBuilder::default()
        .verbose(false)
        .max_iter(iterations)
        .tol_gap_abs(library)
        .tol_gap_rel(library)
        .tol_feas(library)
        .build()
        .map_err(|error| failure(format!("the constrained solve was not set up: {error}")))?;
    let mut solver = DefaultSolver::new(
        &CscMatrix::identity(width),
        &vec![0.0; width],
        &CscMatrix::new(order.len(), width, pointers, indices, values),
        &bound,
        &cones,
        settings,
    )
    .map_err(|error| failure(format!("the constrained solve was not set up: {error}")))?;
    solver.solve();

    let found = &solver.solution;
    match found.status {
        SolverStatus::Solved => {
            // A step the library reports as solved and that is not finite
            // leaves every row outside the tolerance.
            let Ok(change) = solution.unwhiten(&found.x) else {
                return Ok(Program::Failed(SolveFailure::RowOutsideTolerance));
            };
            let coefficients: Vec<f64> = solution
                .coefficients
                .iter()
                .zip(&change)
                .map(|(start, change)| start + change)
                .collect();
            let slacks: Vec<f64> = rows.iter().map(|row| slack(row, &coefficients)).collect();
            if (0..rows.len()).any(|row| !satisfied(&rows[row], slacks[row], tolerance)) {
                return Ok(Program::Failed(SolveFailure::RowOutsideTolerance));
            }
            // The library's multiplier `z` enters as `d + A' z = 0`.
            let mut multipliers = vec![0.0; rows.len()];
            for (position, row) in order.iter().enumerate() {
                multipliers[*row] = -sign(position) * found.z[position];
            }
            Ok(Program::Solved(Constrained {
                coefficients,
                slacks,
                multipliers,
                iterations: Some(found.iterations as usize),
            }))
        }
        SolverStatus::PrimalInfeasible => Ok(Program::Infeasible {
            row: named(&order, equalities, &found.z),
        }),
        _ => Ok(Program::Failed(SolveFailure::Stopped)),
    }
}

/// The row an infeasible program names, from the weights the library's
/// certificate gives the rows it was handed. `order` holds those rows, the
/// first `equalities` of them the equalities in the order they were chosen,
/// and `weights` runs in step with it.
///
/// The row is the inequality with the largest absolute weight, the first on
/// a tie, when that weight is at least [`LEANS_ON`] times the largest of
/// any row. Otherwise the certificate rests on the equalities, and the row
/// is the one chosen last among the equalities with at least that share:
/// the one closest to repeating the others.
fn named(order: &[usize], equalities: usize, weights: &[f64]) -> usize {
    // The first position of the largest absolute weight among `positions`.
    let heaviest = |positions: std::ops::Range<usize>| {
        positions.fold(None, |held: Option<usize>, position| match held {
            Some(held) if weights[held].abs() >= weights[position].abs() => Some(held),
            _ => Some(position),
        })
    };
    let share = LEANS_ON * heaviest(0..order.len()).map_or(0.0, |position| weights[position].abs());
    let position = heaviest(equalities..order.len())
        .filter(|position| weights[*position].abs() >= share)
        .or_else(|| (0..equalities).rfind(|position| weights[*position].abs() >= share));
    // A certificate has a weight that is not zero, so a row is found; the
    // last row stands in for one that is not.
    order[position.unwrap_or(order.len() - 1)]
}

/// Whether a row with `slack` is satisfied within `tolerance`.
fn satisfied(row: &Row, slack: f64, tolerance: f64) -> bool {
    if row.equality {
        slack.abs() <= tolerance
    } else {
        slack >= -tolerance
    }
}

/// `coefficients' theta - bound`.
fn slack(row: &Row, coefficients: &[f64]) -> f64 {
    dot(&row.coefficients, coefficients) - row.bound
}

fn dot(left: &[f64], right: &[f64]) -> f64 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

/// A computation error of the constrained solve.
fn failure(message: String) -> Error {
    Error::Calibration {
        message,
        category: "curve_fit_constrained_solve".to_string(),
    }
}

/// What is left of `target` once its part along each vector of the
/// orthonormal `basis` is taken out.
///
/// The part is taken out twice, so that what is left is orthogonal to the
/// basis to rounding even when it is far shorter than `target`.
fn remainder(basis: &[Vec<f64>], target: &[f64]) -> Vec<f64> {
    let mut rest = target.to_vec();
    for _ in 0..2 {
        for vector in basis {
            let part = dot(vector, &rest);
            for (value, entry) in rest.iter_mut().zip(vector) {
                *value -= part * entry;
            }
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::fixtures::Sequence;
    use crate::solve::system::{Block, Solve, System};
    use crate::terms::NaturalCubic;
    use nalgebra::{DMatrix, DVector};

    /// The feasibility tolerance every case is solved at.
    const TOLERANCE: f64 = 1e-9;

    /// One problem: a solved system and the rows to hold it to.
    #[derive(Debug)]
    struct Case {
        name: String,
        solution: Solution,
        /// The penalized matrix `G`, row-major, in original units.
        gram: Vec<f64>,
        /// The right-hand side `b`.
        rhs: Vec<f64>,
        rows: Vec<Row>,
    }

    /// Solve `min |design theta - response|^2 + theta' penalty theta` and keep
    /// what the tests need to check a constrained solution of it.
    fn case(name: &str, design: &[f64], response: &[f64], penalty: &[f64], rows: Vec<Row>) -> Case {
        let width = design.len() / response.len();
        let weights = vec![1.0; response.len()];
        let blocks = vec![Block {
            design,
            response,
            weights: &weights,
            columns: (0..width).collect(),
        }];
        let system = System::new(blocks, penalty, 1e-10)
            .expect("a finite diagonal")
            .expect("no empty column");
        let Solve::Solved(solution) = system.solve(None).expect("a finite matrix") else {
            panic!("{name} is not identified")
        };
        let mut gram = penalty.to_vec();
        let mut rhs = vec![0.0; width];
        for (row, target) in design.chunks(width).zip(response) {
            for (left, value) in row.iter().enumerate() {
                rhs[left] += value * target;
                for (right, other) in row.iter().enumerate() {
                    gram[left * width + right] += value * other;
                }
            }
        }
        Case {
            name: name.to_string(),
            solution,
            gram,
            rhs,
            rows,
        }
    }

    /// Twenty-four small problems with one to eight rows, some of them
    /// equalities, small enough to enumerate every active set.
    fn small_cases() -> Vec<Case> {
        (0..24_usize)
            .map(|seed| {
                let mut sequence = Sequence(seed as u64 + 1);
                let width = 2 + seed % 5;
                let observations = width + 4;
                let design: Vec<f64> = (0..observations * width).map(|_| sequence.next()).collect();
                let response: Vec<f64> = (0..observations).map(|_| 2.0 * sequence.next()).collect();
                let mut penalty = vec![0.0; width * width];
                for index in 0..width {
                    penalty[index * width + index] = 0.05;
                }
                let equalities = match seed % 8 {
                    3 => 1,
                    7 => 2,
                    _ => 0,
                };
                let rows = (0..1 + seed % 8)
                    .map(|row| Row {
                        coefficients: (0..width).map(|_| sequence.next()).collect(),
                        bound: 0.5 * sequence.next(),
                        equality: row < equalities,
                    })
                    .collect();
                case(&format!("small/{seed}"), &design, &response, &penalty, rows)
            })
            .collect()
    }

    /// The position in the built order of the row at a position, given the
    /// number of rows.
    type Order = fn(usize, usize) -> usize;

    /// The rows of a grid on a spline.
    type RowsOf = fn(&NaturalCubic, &[f64]) -> Vec<Row>;

    /// A natural cubic spline on five knots fitted to a hump, with the rows of
    /// `rows_of` on a grid of thirty points, in the order `order` gives.
    fn spline_case(name: &str, rows_of: RowsOf, order: Order) -> Case {
        let knots = [1.0, 3.0, 5.0, 7.0, 10.0];
        let basis = NaturalCubic::new(&knots).expect("five increasing knots");
        let width = basis.width();
        let mut sequence = Sequence(99);
        let mut design = Vec::new();
        let mut response = Vec::new();
        let mut row = vec![0.0; width];
        for index in 0..25 {
            let x = 0.75 + 0.4 * index as f64;
            basis.row(x, &mut row);
            design.extend_from_slice(&row);
            response.push(100.0 + 30.0 * x - 2.6 * x * x + 3.0 * sequence.next());
        }
        let penalty: Vec<f64> = basis.penalty().iter().map(|value| 0.5 * value).collect();
        let grid: Vec<f64> = (0..30).map(|index| 0.5 + 0.4 * index as f64).collect();
        let natural = rows_of(&basis, &grid);
        let count = natural.len();
        let rows = (0..count)
            .map(|position| natural[order(position, count)].clone())
            .collect();
        case(name, &design, &response, &penalty, rows)
    }

    /// The spline does not decrease between neighbouring grid points.
    fn monotone(basis: &NaturalCubic, grid: &[f64]) -> Vec<Row> {
        let width = basis.width();
        let (mut left, mut right) = (vec![0.0; width], vec![0.0; width]);
        grid.windows(2)
            .map(|pair| {
                basis.row(pair[0], &mut left);
                basis.row(pair[1], &mut right);
                Row {
                    coefficients: right.iter().zip(&left).map(|(a, b)| a - b).collect(),
                    bound: 0.0,
                    equality: false,
                }
            })
            .collect()
    }

    /// The spline stays at or below 170 at every grid point.
    fn capped(basis: &NaturalCubic, grid: &[f64]) -> Vec<Row> {
        let mut row = vec![0.0; basis.width()];
        grid.iter()
            .map(|x| {
                basis.row(*x, &mut row);
                Row {
                    coefficients: row.iter().map(|value| -value).collect(),
                    bound: -170.0,
                    equality: false,
                }
            })
            .collect()
    }

    /// The orders a grid's rows are given in: as built, reversed, and a fixed
    /// shuffle. The name of each, and the position in the built order of the row
    /// at each position.
    const ORDERS: [(&str, Order); 3] = [
        ("forward", |position, _| position),
        ("reversed", |position, count| count - 1 - position),
        ("shuffled", |position, count| (position * 7 + 3) % count),
    ];

    /// The two grids, each in the three orders.
    fn spline_cases() -> Vec<Case> {
        let kinds: [(&str, RowsOf); 2] = [("monotone", monotone), ("capped", capped)];
        kinds
            .iter()
            .flat_map(|(kind, rows_of)| {
                ORDERS.iter().map(move |(order_name, order)| {
                    spline_case(&format!("spline/{kind}/{order_name}"), *rows_of, *order)
                })
            })
            .collect()
    }

    /// A problem close to the pivot threshold, with responses the size of a
    /// spread in basis points: two of its four columns differ by three parts in
    /// a hundred thousand, and five fitted values are held within sixty of what
    /// was observed.
    fn hard_case() -> Case {
        let mut sequence = Sequence(4242);
        let (width, observations) = (4, 12);
        let mut design = Vec::new();
        for _ in 0..observations {
            let shared = sequence.next();
            design.extend([
                shared,
                shared + 3e-5 * sequence.next(),
                sequence.next(),
                sequence.next(),
            ]);
        }
        let response: Vec<f64> = (0..observations)
            .map(|_| 250.0 + 150.0 * sequence.next())
            .collect();
        let rows = (0..5)
            .map(|row| Row {
                coefficients: design[row * width..(row + 1) * width].to_vec(),
                bound: response[row] - 60.0,
                equality: false,
            })
            .collect();
        case(
            "hard/collinear",
            &design,
            &response,
            &vec![0.0; width * width],
            rows,
        )
    }

    fn solved(program: Program) -> Constrained {
        match program {
            Program::Solved(constrained) => constrained,
            other => panic!("not solved: {other:?}"),
        }
    }

    fn largest(values: &[f64]) -> f64 {
        values.iter().fold(0.0, |most, value| most.max(value.abs()))
    }

    /// Largest absolute difference of two vectors over the larger of one and
    /// the largest entry.
    fn distance(left: &[f64], right: &[f64]) -> f64 {
        assert_eq!(left.len(), right.len());
        let difference: Vec<f64> = left.iter().zip(right).map(|(a, b)| a - b).collect();
        largest(&difference) / largest(left).max(1.0)
    }

    /// The rows within `tolerance` of zero.
    fn binding(constrained: &Constrained, tolerance: f64) -> Vec<usize> {
        (0..constrained.slacks.len())
            .filter(|row| constrained.slacks[*row].abs() <= tolerance)
            .collect()
    }

    /// What the conditions of Karush, Kuhn and Tucker leave over at a
    /// solution: stationarity, the worst multiplier sign and the worst
    /// product of a multiplier and its slack, each over the size of the
    /// right-hand side; and the worst violation of a row, in fitting units.
    fn residuals(case: &Case, constrained: &Constrained) -> [f64; 4] {
        let width = case.rhs.len();
        let mut gradient: Vec<f64> = case.rhs.iter().map(|value| -value).collect();
        for (row, out) in gradient.iter_mut().enumerate() {
            *out += dot(
                &case.gram[row * width..(row + 1) * width],
                &constrained.coefficients,
            );
        }
        for (row, multiplier) in case.rows.iter().zip(&constrained.multipliers) {
            for (out, value) in gradient.iter_mut().zip(&row.coefficients) {
                *out -= multiplier * value;
            }
        }
        let scale = largest(&case.rhs).max(1.0);
        let mut sign: f64 = 0.0;
        let mut product: f64 = 0.0;
        let mut violation: f64 = 0.0;
        for ((row, multiplier), slack_of) in case
            .rows
            .iter()
            .zip(&constrained.multipliers)
            .zip(&constrained.slacks)
        {
            assert_eq!(*slack_of, slack(row, &constrained.coefficients));
            if row.equality {
                violation = violation.max(slack_of.abs());
            } else {
                violation = violation.max(-slack_of);
                sign = sign.max(-multiplier);
                product = product.max((multiplier * slack_of).abs());
            }
        }
        [
            largest(&gradient) / scale,
            sign / scale,
            product / scale,
            violation,
        ]
    }

    /// The minimizer by enumeration: every set of inequalities is held at
    /// equality in turn, with the equalities that do not depend on those
    /// before them, and the one point that satisfies every row with no
    /// negative multiplier is the answer. `None` when no set gives one.
    fn enumerated(case: &Case) -> Option<Vec<f64>> {
        let width = case.rhs.len();
        let gram = DMatrix::from_row_slice(width, width, &case.gram);
        let stack = |members: &[usize]| {
            DMatrix::from_fn(members.len(), width, |row, column| {
                case.rows[members[row]].coefficients[column]
            })
        };
        let mut equalities: Vec<usize> = Vec::new();
        for (row, _) in case.rows.iter().enumerate().filter(|(_, row)| row.equality) {
            equalities.push(row);
            if stack(&equalities).rank(1e-9) < equalities.len() {
                equalities.pop();
            }
        }
        let inequalities: Vec<usize> = (0..case.rows.len())
            .filter(|row| !case.rows[*row].equality)
            .collect();
        let mut found: Vec<Vec<f64>> = Vec::new();
        for mask in 0..1_u32 << inequalities.len() {
            let mut members = equalities.clone();
            members.extend(
                inequalities
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| mask >> bit & 1 == 1)
                    .map(|(_, row)| *row),
            );
            let held = stack(&members);
            if members.len() > width || (!members.is_empty() && held.rank(1e-9) < members.len()) {
                continue;
            }
            let size = width + members.len();
            let mut system = DMatrix::zeros(size, size);
            system.view_mut((0, 0), (width, width)).copy_from(&gram);
            system
                .view_mut((0, width), (width, members.len()))
                .copy_from(&held.transpose());
            system
                .view_mut((width, 0), (members.len(), width))
                .copy_from(&held);
            let mut right = DVector::zeros(size);
            right.rows_mut(0, width).copy_from_slice(&case.rhs);
            for (position, row) in members.iter().enumerate() {
                right[width + position] = case.rows[*row].bound;
            }
            let Some(answer) = system.lu().solve(&right) else {
                continue;
            };
            let point: Vec<f64> = answer.iter().take(width).copied().collect();
            let feasible = case.rows.iter().all(|row| {
                let slack_of = slack(row, &point);
                if row.equality {
                    slack_of.abs() <= 1e-8
                } else {
                    slack_of >= -1e-8
                }
            });
            // `G theta + A' mu = b`, so a row's multiplier is `-mu`.
            let signed = members.iter().enumerate().all(|(position, row)| {
                case.rows[*row].equality || answer[width + position] <= 1e-8
            });
            if feasible && signed {
                found.push(point);
            }
        }
        for other in &found {
            assert!(
                distance(&found[0], other) < 1e-7,
                "{}: two minimizers",
                case.name
            );
        }
        found.into_iter().next()
    }

    /// The identity problem in two coefficients whose minimizer is the
    /// origin: the constrained minimizer is the point of the rows nearest
    /// the origin.
    fn plane(rows: Vec<Row>) -> Case {
        case("plane", &[1.0, 0.0, 0.0, 1.0], &[0.0, 0.0], &[0.0; 4], rows)
    }

    fn at_least(coefficients: &[f64], bound: f64) -> Row {
        Row {
            coefficients: coefficients.to_vec(),
            bound,
            equality: false,
        }
    }

    fn equal_to(coefficients: &[f64], bound: f64) -> Row {
        Row {
            coefficients: coefficients.to_vec(),
            bound,
            equality: true,
        }
    }

    #[test]
    fn the_conditions_of_optimality_hold_at_every_solution() {
        let mut worst = [0.0_f64; 4];
        let mut solved_cases = 0;
        for case in small_cases().iter().chain(&spline_cases()) {
            let program = constrain(&case.solution, &case.rows, TOLERANCE)
                .unwrap_or_else(|error| panic!("{}: {error}", case.name));
            if let Program::Solved(constrained) = program {
                solved_cases += 1;
                let left = residuals(case, &constrained);
                for (most, value) in worst.iter_mut().zip(left) {
                    *most = most.max(value);
                }
            }
        }
        // Measured: 2.2e-14, 0, 9.4e-13 and 7.2e-16.
        assert_eq!(solved_cases, 26);
        assert!(worst[0] <= 1e-11, "stationarity {:e}", worst[0]);
        assert!(worst[1] <= 1e-11, "multiplier sign {:e}", worst[1]);
        assert!(worst[2] <= 1e-10, "complementarity {:e}", worst[2]);
        assert!(worst[3] <= TOLERANCE, "violation {:e}", worst[3]);
    }

    #[test]
    fn a_problem_near_the_pivot_threshold_is_solved_to_what_its_arithmetic_resolves() {
        let case = hard_case();
        assert!(case.solution.min_pivot > 1e-10 && case.solution.min_pivot < 1e-9);
        let constrained = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
        // Two columns that nearly repeat one another give coefficients of
        // ten million behind fitted values of a few hundred, so a slack is
        // known to about `1e7 * f64::EPSILON`, which is the size of the
        // tolerance. A row that holds a multiplier has a slack of that size
        // and of either sign: no row is violated beyond the tolerance, and
        // whether such a slack falls inside it is not resolved.
        let size = largest(&constrained.coefficients);
        assert!(size > 1e6);
        let left = residuals(&case, &constrained);
        assert!(left[0] <= 1e-9, "stationarity {:e}", left[0]);
        assert!(left[3] <= TOLERANCE, "violation {:e}", left[3]);
        let held: Vec<usize> = (0..case.rows.len())
            .filter(|row| constrained.multipliers[*row] > 1.0)
            .collect();
        assert_eq!(held, [2, 4]);
        // Measured: slacks of -3.6e-10 and 1.2e-9 on the rows that hold a
        // multiplier, against 2.6e-9 for the size of a coefficient times
        // the rounding unit, and above 200 on the others.
        assert_eq!(binding(&constrained, size * f64::EPSILON), held);

        // Three orders of magnitude below what the arithmetic resolves, the
        // verdict hangs on the sign of a rounding error: a held row is left
        // outside the tolerance, which is a failed solve, or inside it. No
        // solved program holds a row outside its tolerance. Measured: solved,
        // with slacks of 8.4e-11 and 2.5e-10 on the two rows; the elimination
        // the crate had before core's left one of them outside.
        match constrain(&case.solution, &case.rows, 1e-12).expect("a verdict") {
            Program::Failed(failure) => assert_eq!(failure, SolveFailure::RowOutsideTolerance),
            Program::Solved(constrained) => {
                assert!(constrained.slacks.iter().all(|slack| *slack >= -1e-12));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rows_the_unconstrained_minimizer_satisfies_return_it_to_the_bit() {
        for mut case in small_cases() {
            let start = case.solution.coefficients.clone();
            for (position, row) in case.rows.iter_mut().enumerate() {
                // Clear of the bound, on it, and inside the tolerance on the
                // wrong side of it.
                let margin = [1.0, 0.0, -0.5 * TOLERANCE][position % 3];
                row.bound = dot(&row.coefficients, &start) - margin;
                if row.equality {
                    row.bound = dot(&row.coefficients, &start) + 0.5 * TOLERANCE;
                }
            }
            let constrained = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
            assert_eq!(constrained.coefficients, start, "{}", case.name);
            assert_eq!(constrained.iterations, None);
            assert!(constrained.multipliers.iter().all(|value| *value == 0.0));
        }
    }

    #[test]
    fn small_problems_equal_the_enumeration_of_active_sets() {
        let (mut solved_cases, mut refused) = (0, 0);
        let mut worst: f64 = 0.0;
        for case in small_cases() {
            let program = constrain(&case.solution, &case.rows, TOLERANCE)
                .unwrap_or_else(|error| panic!("{}: {error}", case.name));
            match (enumerated(&case), program) {
                (Some(reference), Program::Solved(constrained)) => {
                    solved_cases += 1;
                    worst = worst.max(distance(&reference, &constrained.coefficients));
                }
                (None, Program::Infeasible { .. }) => refused += 1,
                (reference, program) => {
                    panic!("{}: {reference:?} against {program:?}", case.name)
                }
            }
        }
        // Measured: 4.6e-12.
        assert_eq!((solved_cases, refused), (20, 4));
        assert!(worst <= 1e-9, "{worst:e}");
    }

    #[test]
    fn a_grid_denser_than_the_spline_gives_one_solution_in_any_row_order() {
        let cases = spline_cases();
        for kind in cases.chunks(ORDERS.len()) {
            let forward = solved(constrain(&kind[0].solution, &kind[0].rows, TOLERANCE).unwrap());
            let count = forward.slacks.len();
            for (case, (_, order)) in kind.iter().zip(ORDERS).skip(1) {
                let other = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
                let mut restored = vec![0.0; count];
                for (position, slack) in other.slacks.iter().enumerate() {
                    restored[order(position, count)] = *slack;
                }
                // Measured: 1.1e-15 at most.
                let gap = distance(&forward.coefficients, &other.coefficients)
                    .max(distance(&forward.slacks, &restored));
                assert!(gap <= 1e-12, "{}: {gap:e}", case.name);
            }
        }
    }

    #[test]
    fn the_rows_that_bind_are_the_same_at_every_tolerance() {
        let cases = spline_cases();
        for (case, rows) in [(&cases[0], 17), (&cases[ORDERS.len()], 3)] {
            let reference = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
            let bound = binding(&reference, TOLERANCE);
            // The first grid holds the spline level over a stretch, where
            // more rows bind than the spline has coefficients.
            assert_eq!(bound.len(), rows, "{}", case.name);
            for tolerance in [1e-6, 1e-8, 1e-10, 1e-11] {
                let constrained = solved(constrain(&case.solution, &case.rows, tolerance).unwrap());
                assert_eq!(
                    binding(&constrained, tolerance),
                    bound,
                    "{} {tolerance:e}",
                    case.name
                );
                assert!(distance(&reference.coefficients, &constrained.coefficients) <= 1e-7);
            }
        }
    }

    #[test]
    fn equalities_that_repeat_one_another_are_accepted() {
        let first = [1.0, 2.0, 0.0, -1.0];
        let second = [0.5, -1.0, 1.0, 0.0];
        let sum: Vec<f64> = first.iter().zip(&second).map(|(a, b)| a + b).collect();
        let free = at_least(&[0.0, 0.0, 1.0, 1.0], 2.0);
        let design: Vec<f64> = (0..24)
            .map(|index| ((index * 7) % 11) as f64 - 5.0)
            .collect();
        let response = [1.0, -2.0, 0.5, 3.0, -1.0, 2.0];
        let penalty: Vec<f64> = (0..16)
            .map(|index| if index % 5 == 0 { 0.1 } else { 0.0 })
            .collect();
        let repeated = case(
            "repeated",
            &design,
            &response,
            &penalty,
            vec![
                equal_to(&first, 1.0),
                equal_to(&first, 1.0),
                equal_to(&second, -0.5),
                equal_to(&sum, 0.5),
                free.clone(),
            ],
        );
        let plain = case(
            "plain",
            &design,
            &response,
            &penalty,
            vec![equal_to(&first, 1.0), equal_to(&second, -0.5), free],
        );
        let with = solved(constrain(&repeated.solution, &repeated.rows, TOLERANCE).unwrap());
        let without = solved(constrain(&plain.solution, &plain.rows, TOLERANCE).unwrap());
        assert_eq!(with.coefficients, without.coefficients);
        assert!(
            with.slacks[..4]
                .iter()
                .all(|slack| slack.abs() <= TOLERANCE)
        );
        assert_eq!((with.multipliers[1], with.multipliers[3]), (0.0, 0.0));
        let left = residuals(&repeated, &with);
        assert!(left[0] <= 1e-11, "stationarity {:e}", left[0]);
        assert_eq!(
            enumerated(&repeated).map(|point| distance(&point, &with.coefficients) < 1e-9),
            Some(true)
        );
    }

    #[test]
    fn an_equality_that_contradicts_those_before_it_is_named() {
        let first = [1.0, 2.0];
        let rows = vec![
            at_least(&[1.0, 0.0], -5.0),
            equal_to(&first, 1.0),
            equal_to(&first, 1.0),
            equal_to(&[2.0, 4.0], 2.0 + 4.0 * TOLERANCE),
            equal_to(&[0.0, 0.0], 0.0),
            equal_to(&[0.0, 0.0], 1.0),
        ];
        let program = constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).unwrap();
        assert_eq!(program, Program::Inconsistent { row: 3 });
        let program = constrain(&plane(rows.clone()).solution, &rows[4..], TOLERANCE).unwrap();
        assert_eq!(program, Program::Inconsistent { row: 1 });
    }

    #[test]
    fn inequalities_no_point_satisfies_name_the_row_with_the_largest_certificate() {
        // Two rows that ask for opposite things. A certificate weighs them
        // so that their normals cancel, which gives the shorter normal the
        // larger weight: the first row.
        let opposite = vec![at_least(&[1.0, 0.0], 1.0), at_least(&[-2.0, 0.0], 0.5)];
        // An equality and an inequality on the far side of it.
        let behind = vec![at_least(&[1.0, 1.0], 3.0), equal_to(&[1.0, 1.0], 1.0)];
        for (rows, row) in [(&opposite, 0), (&behind, 0)] {
            let program = constrain(&plane(rows.clone()).solution, rows, TOLERANCE).unwrap();
            assert_eq!(program, Program::Infeasible { row });
        }
    }

    #[test]
    fn a_row_with_no_coefficients_is_decided_by_its_bound() {
        let held = [at_least(&[0.0, 1.0], 1.0), at_least(&[0.1, 0.3], 0.4)];
        let without = solved(constrain(&plane(held.to_vec()).solution, &held, TOLERANCE).unwrap());
        // Satisfied, at its bound, and inside the tolerance on the wrong
        // side of it: the library solves the program without the row.
        for bound in [-0.5, 0.0, 0.5 * TOLERANCE] {
            let rows = vec![
                held[0].clone(),
                at_least(&[0.0, 0.0], bound),
                held[1].clone(),
            ];
            let with = solved(constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).unwrap());
            assert_eq!(with.coefficients, without.coefficients, "bound {bound:e}");
            assert_eq!(with.slacks[1], -bound);
            assert_eq!(with.multipliers[1], 0.0);
            assert_eq!(with.multipliers[2], without.multipliers[1]);
        }
        // Outside the tolerance by any margin, it is the row reported, ahead
        // of an equality that contradicts another.
        for bound in [2.0 * TOLERANCE, 0.25] {
            let rows = vec![
                equal_to(&[1.0, 2.0], 1.0),
                equal_to(&[1.0, 2.0], 3.0),
                held[0].clone(),
                at_least(&[0.0, 0.0], bound),
                at_least(&[0.0, 0.0], 1.0),
            ];
            let program = constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).unwrap();
            assert_eq!(program, Program::Infeasible { row: 3 }, "bound {bound:e}");
        }
    }

    #[test]
    fn an_infeasible_program_names_the_row_its_certificate_leans_on() {
        // Rows 4 and 7 are equalities, in the order they were chosen; rows
        // 9 and 2 are inequalities.
        let order = [4, 7, 9, 2];
        // The heaviest inequality, the first of the largest weights.
        assert_eq!(named(&order, 2, &[0.5, -1.0, -2.0, 2.0]), 9);
        // An inequality with half the largest weight still counts.
        assert_eq!(named(&order, 2, &[2.0, -2.0, 0.1, 1.0]), 2);
        // With less, the certificate rests on the equalities: the one
        // chosen last among those with half the largest weight.
        assert_eq!(named(&order, 2, &[2.0, -1.9, 0.1, 0.9]), 7);
        assert_eq!(named(&order, 2, &[2.0, -0.9, 0.1, 0.9]), 4);
        // Equalities alone, and inequalities alone.
        assert_eq!(named(&[4, 7], 2, &[1.0, -1.0]), 7);
        assert_eq!(named(&[9, 2], 0, &[0.0, 3.0]), 2);
    }

    #[test]
    fn equalities_that_all_but_repeat_one_another_have_to_agree() {
        // Two equalities that are independent by one part in ten million.
        // A point satisfies both, with a coefficient of ten million. The
        // second is read as the first again, and does not agree with it.
        let rows = vec![equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-7], 1.0)];
        let program =
            constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("a verdict");
        assert_eq!(program, Program::Inconsistent { row: 1 });
        // An inequality beside them changes nothing.
        let mut rows = vec![at_least(&[0.0, 1.0], -5.0)];
        rows.extend([equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-7], 1.0)]);
        let program =
            constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("a verdict");
        assert_eq!(program, Program::Inconsistent { row: 2 });
        // When it agrees it is held with the first, and is not handed to
        // the library.
        let rows = vec![equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-7], 1e-10)];
        let constrained =
            solved(constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("solved"));
        assert_eq!(constrained.multipliers[1], 0.0);
        assert!(largest(&constrained.slacks) <= TOLERANCE);
        // Independent by one part in ten thousand, they are solved.
        let rows = vec![equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-4], 1.0)];
        let constrained =
            solved(constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).unwrap());
        assert!((constrained.coefficients[1] - 1e4).abs() < 1e-6);
    }

    #[test]
    fn the_nearest_point_of_two_rows_is_the_one_worked_by_hand() {
        // The nearest point to the origin with `y >= 1` and `x + 3 y >= 4`
        // lies on the second row alone, at `(0.4, 1.2)`. The second row is
        // written at a tenth of that scale, so its multiplier is 4.
        let rows = vec![at_least(&[0.0, 1.0], 1.0), at_least(&[0.1, 0.3], 0.4)];
        let plane = plane(rows);
        let constrained = solved(constrain(&plane.solution, &plane.rows, TOLERANCE).unwrap());
        assert!(distance(&constrained.coefficients, &[0.4, 1.2]) < 1e-11);
        assert!(constrained.multipliers[0].abs() < 1e-10);
        assert!((constrained.multipliers[1] - 4.0).abs() < 1e-9);
        assert!((constrained.slacks[0] - 0.2).abs() < 1e-11);
        assert!(constrained.iterations > Some(0));
    }

    #[test]
    fn a_solve_the_library_does_not_finish_is_a_failed_solve() {
        let rows = vec![at_least(&[0.0, 1.0], 1.0), at_least(&[0.1, 0.3], 0.4)];
        let plane = plane(rows);
        let program = constrain_within(&plane.solution, &plane.rows, TOLERANCE, 1)
            .expect("one iteration is too few, and that is a verdict");
        assert_eq!(program, Program::Failed(SolveFailure::Stopped));
    }

    #[test]
    fn a_minimizer_the_arithmetic_cannot_place_inside_the_tolerance_is_a_failed_solve() {
        // Two equalities a ten-thousandth apart whose bounds differ by a
        // million put a coefficient at ten billion, where a slack is known
        // to about one part in a million.
        let rows = vec![equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-4], 1e6)];
        let program =
            constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("a verdict");
        assert_eq!(program, Program::Failed(SolveFailure::RowOutsideTolerance));
    }
}
