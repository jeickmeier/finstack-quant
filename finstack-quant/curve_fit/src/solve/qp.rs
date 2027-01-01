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
//! Six rules fix what the library leaves open:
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
//!   length left. An omitted equality must agree with the selected ones
//!   within the tolerance. A disagreement proves a contradiction only for
//!   an impossible zero row or an exact proportional conflict in the
//!   original coefficients. Otherwise it is a numerical stop, not proof
//!   of infeasibility. Choosing the largest share keeps the chosen rows far apart,
//!   so a grid with many more points than the curve has coefficients is
//!   decided by a few well-separated rows and not by its first few
//!   neighbors. The threshold is the distance below which the library
//!   itself stops telling two equalities apart.
//! - **The scale the library works at.** `d` grows with the square root of
//!   the weights and `s0` with the unit of the response, while the library
//!   reads the size of both: a program too large is called infeasible, and
//!   one too small stops short or leaves a binding row slack. So `d` is
//!   divided by a length that puts the step the broken rows ask for near
//!   [`STEP`], and every row by the largest miss at `theta0`. The answer is
//!   scaled back, and neither the scale of the weights nor the unit of the
//!   response changes the program the library is handed.
//! - **How closely the library runs.** Its gap and feasibility tolerances
//!   are [`LIBRARY_FACTOR`] times the feasibility tolerance on the scale of
//!   the rows, and no less than [`LIBRARY_FLOOR`]. An interior point leaves
//!   a binding row a slack of the gap over the row's multiplier, so the
//!   library has to run closer than the tolerance for a binding row to read
//!   as binding. That is close to what its arithmetic resolves, so an answer
//!   it cannot improve is taken within [`ACCEPTED`] times those tolerances.
//!   Every answer is then checked in original units, and a row left outside
//!   the feasibility tolerance is a failed solve.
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
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::summation::{scaled_dot_pairs, scaled_norm};
use finstack_quant_core::{Error, Result};

/// Squared length, relative to a row's own, at or below which what is left
/// of an equality's normal after those already chosen are projected out
/// is too small to pass to the library: a length of `1e-5`. This is a
/// conditioning cutoff, not a test for exact dependence.
const DEPENDENT: f64 = 1e-10;

/// The length, in the library's units, of the step the broken rows ask for.
/// At 30 and below the library stops short of a solution on programs it
/// solves at this value, and at 300 and above it calls infeasible some pairs
/// of equalities that nearly repeat one another.
const STEP: f64 = 100.0;

/// The library's gap and feasibility tolerances as a multiple of the
/// feasibility tolerance.
const LIBRARY_FACTOR: f64 = 1e-4;

/// The smallest gap and feasibility tolerance the library is asked for.
/// Below it the library stops short of a solution on problems it solves at
/// this value.
const LIBRARY_FLOOR: f64 = 1e-13;

/// How far beyond those tolerances, as a multiple of them, an answer may lie
/// that the library cannot improve.
const ACCEPTED: f64 = 10.0;

/// The share of the largest weight in a certificate of infeasibility from
/// which a row counts as one the certificate leans on.
const LEANS_ON: f64 = 0.5;

/// The iterations the library may take, which is its own default.
const ITERATIONS: u32 = 200;

/// Library tolerance in the units of the scaled primal problem.
fn library_target(tolerance: f64, miss: f64) -> f64 {
    ScaledFloat::new(LIBRARY_FACTOR)
        .mul_scaled(ScaledFloat::new(tolerance))
        .div_scaled(ScaledFloat::new(miss))
        .at_exponent(0)
        .max(LIBRARY_FLOOR)
}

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
    /// The rows at those coefficients.
    pub(crate) rows: RowValues,
    /// Iterations the library took; `None` when the unconstrained
    /// minimizer satisfied every row and the library was not called. Zero
    /// when the library's starting point already solved the program, as it
    /// does for a program of equalities alone.
    pub(crate) iterations: Option<usize>,
}

/// The rows of a program at a constrained minimizer.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RowValues {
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
}

/// What [`constrain`] found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Program {
    /// The minimizer under the rows.
    Solved(Constrained),
    /// No point satisfies the rows.
    Refused(Refusal),
    /// No minimizer was shown to satisfy the rows, and no contradiction
    /// was established.
    Failed(SolveFailure),
}

/// Why no point satisfies the rows of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// An impossible zero equality or the later of two exactly proportional
    /// equalities with conflicting bounds.
    Inconsistent {
        /// Position of the row.
        row: usize,
    },
    /// The rows are infeasible. The row is the first inequality with no
    /// coefficients that its bound leaves unsatisfied, or else the row the
    /// library's certificate leans on.
    Infeasible {
        /// Position of the row.
        row: usize,
    },
}

/// Minimize the objective of `solution` under `rows`.
///
/// `tolerance` is the feasibility tolerance, positive and on the fitting
/// scale: an inequality is satisfied when its slack is no less than minus
/// the tolerance, an equality when its slack is within the tolerance of
/// zero. When `solution` already satisfies every row it is returned
/// unchanged, to the bit.
///
/// An unresolved equality, a library stop without an infeasibility
/// certificate, or an answer outside the tolerance is a [`Program::Failed`],
/// not an error. Setup fails if the library rejects the program or its
/// required JavaScript clock is unavailable on wasm32.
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
        .collect::<Result<_>>()?;
    if (0..rows.len()).all(|row| satisfied(&rows[row], start[row], tolerance)) {
        return Ok(Program::Solved(Constrained {
            coefficients: solution.coefficients.clone(),
            rows: RowValues {
                slacks: start,
                multipliers: vec![0.0; rows.len()],
            },
            iterations: None,
        }));
    }
    // An inequality with no coefficients is decided by its bound alone.
    let empty = |row: &Row| !row.equality && row.coefficients.iter().all(|value| *value == 0.0);
    if let Some(row) = (0..rows.len())
        .find(|row| empty(&rows[*row]) && !satisfied(&rows[*row], start[*row], tolerance))
    {
        return Ok(Program::Refused(Refusal::Infeasible { row }));
    }
    let width = solution.coefficients.len();
    let normals: Vec<Vec<f64>> = rows
        .iter()
        .map(|row| solution.whiten(&row.coefficients))
        .collect::<Result<_>>()?;

    // The equalities the library is handed come first.
    let (mut order, moved) = match choose_equalities(rows, &normals, &start, width, tolerance) {
        EqualitySelection::Selected { order, moved } => (order, moved),
        EqualitySelection::Inconsistent { row } => {
            return Ok(Program::Refused(Refusal::Inconsistent { row }));
        }
        EqualitySelection::Unresolved => return Ok(Program::Failed(SolveFailure::Stopped)),
    };
    let equalities = order.len();
    order.extend((0..rows.len()).filter(|row| !rows[*row].equality && !empty(&rows[*row])));

    // The scale of the program: `miss` is the largest slack to make up, and
    // `reach` the step that asks for, the longer of the step to the chosen
    // equalities and of those to each broken inequality alone. Both are
    // positive: a row is broken, and if it is an equality the chosen ones
    // are not all met, or it would not have agreed with them above.
    let broken = |row: &usize| !satisfied(&rows[*row], start[*row], tolerance);
    let miss = (0..rows.len())
        .filter(broken)
        .fold(0.0_f64, |most, row| most.max(start[row].abs()));
    let Ok(mut reach) = norm(&moved) else {
        return Ok(Program::Failed(SolveFailure::Stopped));
    };
    for &row in order[equalities..].iter().filter(|row| broken(row)) {
        let Ok(distance) = norm(&normals[row]) else {
            return Ok(Program::Failed(SolveFailure::Stopped));
        };
        reach = reach.max(start[row].abs() / distance);
    }
    if !reach.is_finite() || reach == 0.0 {
        return Ok(Program::Failed(SolveFailure::Stopped));
    }
    // Keep the exponent until each scaled row, step or multiplier is in
    // its destination units. In particular, length² alone may round to zero.
    let length = ScaledFloat::new(reach).div_scaled(ScaledFloat::new(STEP));
    let row_scale = length.div_scaled(ScaledFloat::new(miss));

    // The library's form is `A x + s = b` with `s` zero for an equality and
    // not negative for an inequality. With `d = length x` and each row over
    // `miss` it is `n' d = -s0`, and `-n' d + s = s0`.
    let sign = |position: usize| if position < equalities { 1.0 } else { -1.0 };
    let scale = row_scale.at_exponent(0);
    let entry = |position: usize, column: usize| {
        let normal = sign(position) * normals[order[position]][column];
        let value = if scale.is_normal() {
            scale * normal
        } else {
            row_scale
                .mul_scaled(ScaledFloat::new(normal))
                .at_exponent(0)
        };
        (value.is_finite() && (value != 0.0 || normal == 0.0)).then_some(value)
    };
    let mut pointers = vec![0];
    let mut indices = Vec::with_capacity(order.len() * width);
    let mut values = Vec::with_capacity(order.len() * width);
    for column in 0..width {
        for position in 0..order.len() {
            indices.push(position);
            let Some(value) = entry(position, column) else {
                return Ok(Program::Failed(SolveFailure::Stopped));
            };
            values.push(value);
        }
        pointers.push(indices.len());
    }
    let bound: Vec<f64> = order
        .iter()
        .enumerate()
        .map(|(position, row)| -sign(position) * start[*row] / miss)
        .collect();
    if bound.iter().any(|value| !value.is_finite()) {
        return Ok(Program::Failed(SolveFailure::Stopped));
    }
    let mut cones = Vec::new();
    if equalities > 0 {
        cones.push(SupportedConeT::ZeroConeT(equalities));
    }
    if order.len() > equalities {
        cones.push(SupportedConeT::NonnegativeConeT(order.len() - equalities));
    }
    let library = library_target(tolerance, miss);
    let settings = DefaultSettingsBuilder::default()
        .verbose(false)
        .max_iter(iterations)
        .tol_gap_abs(library)
        .tol_gap_rel(library)
        .tol_feas(library)
        .reduced_tol_gap_abs(ACCEPTED * library)
        .reduced_tol_gap_rel(ACCEPTED * library)
        .reduced_tol_feas(ACCEPTED * library)
        .build()
        .map_err(|error| failure(format!("the constrained solve was not set up: {error}")))?;
    #[cfg(target_arch = "wasm32")]
    require_solver_clock()?;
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
        SolverStatus::Solved | SolverStatus::AlmostSolved => {
            // The library's multiplier `z` enters as `x + A' z = 0`.
            // An unrepresentable dual is a numerical stop. Require a
            // finite primal-dual answer before testing its original slacks.
            let mut multipliers = vec![0.0; rows.len()];
            let dual_scale = length.mul_scaled(length).div_scaled(ScaledFloat::new(miss));
            for (position, row) in order.iter().enumerate() {
                let dual = ScaledFloat::new(-sign(position) * found.z[position]);
                let Ok(multiplier) = dual_scale.mul_scaled(dual).to_f64() else {
                    return Ok(Program::Failed(SolveFailure::Stopped));
                };
                multipliers[*row] = multiplier;
            }
            // A step the library reports as solved and that is not finite
            // leaves every row outside the tolerance.
            let step: Vec<f64> = found
                .x
                .iter()
                .map(|&value| length.mul_scaled(ScaledFloat::new(value)).at_exponent(0))
                .collect();
            let Ok(change) = solution.unwhiten(&step) else {
                return Ok(Program::Failed(SolveFailure::RowOutsideTolerance));
            };
            let coefficients: Vec<f64> = solution
                .coefficients
                .iter()
                .zip(&change)
                .map(|(start, change)| start + change)
                .collect();
            let Ok(slacks) = rows
                .iter()
                .map(|row| slack(row, &coefficients))
                .collect::<Result<Vec<_>>>()
            else {
                return Ok(Program::Failed(SolveFailure::RowOutsideTolerance));
            };
            if (0..rows.len()).any(|row| !satisfied(&rows[row], slacks[row], tolerance)) {
                return Ok(Program::Failed(SolveFailure::RowOutsideTolerance));
            }
            Ok(Program::Solved(Constrained {
                coefficients,
                rows: RowValues {
                    slacks,
                    multipliers,
                },
                iterations: Some(found.iterations as usize),
            }))
        }
        SolverStatus::PrimalInfeasible => Ok(Program::Refused(Refusal::Infeasible {
            row: named(&order, equalities, &found.z),
        })),
        _ => Ok(Program::Failed(SolveFailure::Stopped)),
    }
}

/// Preserve the ordinary sum order when its square is representable.
fn norm(values: &[f64]) -> Result<f64> {
    let square = dot(values, values);
    if square.is_normal() {
        Ok(square.sqrt())
    } else {
        scaled_norm(values)
    }
}

enum EqualitySelection {
    Selected { order: Vec<usize>, moved: Vec<f64> },
    Inconsistent { row: usize },
    Unresolved,
}

/// The equalities of a program the library is handed, in the order they are
/// chosen, and the shortest whitened step that satisfies them.
///
/// Each one chosen is the one with the largest share of its normal left once
/// the normals of those already chosen are projected out, the first in the
/// order given on a tie, until no share is above [`DEPENDENT`]. An equality
/// that is not chosen must agree with the selected rows within `tolerance`.
/// A nonfinite step or an omission that cannot be resolved is not a proof
/// of contradiction. `normals` holds the whitened normal of every row,
/// each `width` long, and `start` every row's slack at the unconstrained
/// minimizer.
fn choose_equalities(
    rows: &[Row],
    normals: &[Vec<f64>],
    start: &[f64],
    width: usize,
    tolerance: f64,
) -> EqualitySelection {
    let equal: Vec<usize> = (0..rows.len()).filter(|row| rows[*row].equality).collect();
    // Projection and relative rank are unchanged by a positive scaling
    // of a normal. Scale only the working copies whose squares lose range,
    // and undo that factor in the displacement. Keep the original rows
    // for feasibility, certificates and the library's common scale.
    let mut rests: Vec<Vec<f64>> = equal.iter().map(|row| normals[*row].clone()).collect();
    let mut own = Vec::with_capacity(equal.len());
    let mut scales = vec![1.0; equal.len()];
    for (rest, scale) in rests.iter_mut().zip(&mut scales) {
        let mut square = dot(rest, rest);
        if !square.is_normal() && rest.iter().any(|&value| value != 0.0) {
            *scale = rest.iter().map(|value| value.abs()).fold(0.0, f64::max);
            for value in rest.iter_mut() {
                *value /= *scale;
            }
            square = dot(rest, rest);
        }
        own.push(square);
    }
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
        let step = ScaledFloat::new(current)
            .div_scaled(ScaledFloat::new(length))
            .div_scaled(ScaledFloat::new(scales[position]));
        for (value, &direction) in moved.iter_mut().zip(&rest) {
            *value -= step.mul_scaled(ScaledFloat::new(direction)).at_exponent(0);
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
    let mut unresolved = moved.iter().any(|value| !value.is_finite());
    for (position, row) in equal.into_iter().enumerate() {
        if chosen[position] {
            continue;
        }
        let projected = start[row] + dot(&normals[row], &moved);
        if projected.abs() <= tolerance {
            continue;
        }
        let candidate = &rows[row];
        let Some(pivot) = candidate
            .coefficients
            .iter()
            .position(|value| *value != 0.0)
        else {
            if candidate.bound.abs() > tolerance {
                return EqualitySelection::Inconsistent { row };
            }
            continue;
        };
        if projected.is_finite()
            && let Some(&other) = order
                .iter()
                .find(|&&other| conflicting_repeat(candidate, &rows[other], pivot))
        {
            return EqualitySelection::Inconsistent {
                row: row.max(other),
            };
        }
        unresolved = true;
    }
    if unresolved {
        EqualitySelection::Unresolved
    } else {
        EqualitySelection::Selected { order, moved }
    }
}

fn conflicting_repeat(candidate: &Row, selected: &Row, pivot: usize) -> bool {
    let scale = ScaledFloat::new(candidate.coefficients[pivot]);
    let other_scale = ScaledFloat::new(selected.coefficients[pivot]);
    // The cutoff and whitening can both lose distinctions between rows.
    // Compare exact cross-products in the original coordinates instead.
    let same_ratio = |left, right| {
        ScaledFloat::new(left).mul_exact(other_scale) == ScaledFloat::new(right).mul_exact(scale)
    };
    !other_scale.is_zero()
        && !same_ratio(candidate.bound, selected.bound)
        && candidate
            .coefficients
            .iter()
            .zip(&selected.coefficients)
            .all(|(&left, &right)| same_ratio(left, right))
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
fn slack(row: &Row, coefficients: &[f64]) -> Result<f64> {
    // Strongly correlated columns can have large opposing coefficients.
    // Include the bound in the compensated sum to resolve the row in its units.
    scaled_dot_pairs(
        row.coefficients
            .iter()
            .copied()
            .zip(coefficients.iter().copied())
            .chain(std::iter::once((-row.bound, 1.0))),
    )
}

/// The dot product, summed from the first entry on.
pub(crate) fn dot(left: &[f64], right: &[f64]) -> f64 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

/// Clarabel starts timing during construction, even with logging off.
/// Check only when we need the solver, before web-time can panic.
#[cfg(target_arch = "wasm32")]
fn require_solver_clock() -> Result<()> {
    use js_sys::{Function, Reflect, wasm_bindgen::JsCast};

    let unavailable = || failure("the constrained solver requires performance.now()".into());
    let clock =
        Reflect::get(&js_sys::global(), &"performance".into()).map_err(|_| unavailable())?;
    let now = Reflect::get(&clock, &"now".into())
        .and_then(|method| method.dyn_into::<Function>())
        .and_then(|method| method.call0(&clock))
        .map_err(|_| unavailable())?;
    if !now
        .as_f64()
        .is_some_and(|value| value.is_finite() && value >= 0.0)
    {
        return Err(unavailable());
    }
    Ok(())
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

    /// The feasibility tolerance every case is solved at.
    const TOLERANCE: f64 = 1e-9;

    #[test]
    fn ten_quantum_miss_keeps_the_relative_solver_target() {
        // One binary64 quantum of tolerance for a ten-quantum miss
        // gives one tenth of the 1e-4 factor in CURVE-FIT-008 §4.
        // Allow one binary64 ulp at 1e-5.
        let target = library_target(f64::from_bits(1), f64::from_bits(10));
        assert!((target - 1e-5).abs() <= 1.7e-21);
    }

    /// One problem: a solved system and the rows to hold it to.
    #[derive(Debug)]
    struct Case {
        name: String,
        solution: Solution,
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
        Case {
            name: name.to_owned(),
            solution,
            rows,
        }
    }

    /// Twenty-four small problems with one to eight rows, some of them
    /// equalities, small enough to enumerate every active set.
    fn small_cases() -> Vec<Case> {
        small_cases_at(1.0, 1.0)
    }

    /// [`small_cases`] with the weights and the penalty times the square of
    /// `root` and every number on the response's scale times `unit`.
    fn small_cases_at(root: f64, unit: f64) -> Vec<Case> {
        (0..24_usize)
            .map(|seed| {
                let mut sequence = Sequence(seed as u64 + 1);
                let width = 2 + seed % 5;
                let observations = width + 4;
                let design: Vec<f64> = (0..observations * width)
                    .map(|_| root * sequence.next())
                    .collect();
                let response: Vec<f64> = (0..observations)
                    .map(|_| root * unit * 2.0 * sequence.next())
                    .collect();
                let mut penalty = vec![0.0; width * width];
                for index in 0..width {
                    penalty[index * width + index] = root * root * 0.05;
                }
                let equalities = match seed % 8 {
                    3 => 1,
                    7 => 2,
                    _ => 0,
                };
                let rows = (0..1 + seed % 8)
                    .map(|row| Row {
                        coefficients: (0..width).map(|_| sequence.next()).collect(),
                        bound: unit * 0.5 * sequence.next(),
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

    // Frozen natural spline rows and integrated curvature matrix from
    // SciPy CubicSpline and two-node Gauss integration on every knot span.
    // Independent constrained solutions via nonnegative least squares
    // (monotone) or an exhaustive KKT solve (cap). The monotone grid has
    // dependent binding rows, so only the signs of its duals are unique.
    #[derive(serde::Deserialize)]
    struct Grid {
        kind: String,
        rows: Vec<Vec<f64>>,
        bound: f64,
        point: Vec<f64>,
        slacks: Vec<f64>,
        dual: Option<Vec<f64>>,
    }
    #[derive(serde::Deserialize)]
    struct SplineInputs {
        design: Vec<f64>,
        response: Vec<f64>,
        penalty: Vec<f64>,
        grids: Vec<Grid>,
    }
    fn panels() -> SplineInputs {
        serde_json::from_str(include_str!("../../tests/data/checks/spline_qp.json")).unwrap()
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
        let inputs = panels();
        let mut cases = Vec::new();
        for grid in &inputs.grids {
            for (label, order) in ORDERS {
                let count = grid.rows.len();
                let rows = (0..count)
                    .map(|i| at_least(&grid.rows[order(i, count)], grid.bound))
                    .collect();
                cases.push(case(
                    &format!("spline/{}/{label}", grid.kind),
                    &inputs.design,
                    &inputs.response,
                    &inputs.penalty,
                    rows,
                ));
            }
        }
        cases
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
        assert!(values.iter().all(|v| v.is_finite()));
        values.iter().fold(0.0, |most, value| most.max(value.abs()))
    }

    /// Largest absolute difference of two vectors over the larger of one and
    /// the largest entry.
    fn distance(left: &[f64], right: &[f64]) -> f64 {
        assert_eq!(left.len(), right.len());
        let difference: Vec<f64> = left.iter().zip(right).map(|(a, b)| a - b).collect();
        largest(&difference) / largest(left).max(1.0)
    }

    fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
        assert_eq!(actual.len(), expected.len());
        for (value, reference) in actual.iter().zip(expected) {
            assert!(
                (value - reference).abs() <= tolerance,
                "{value} vs {reference}, tolerance {tolerance}"
            );
        }
    }
    // Independent offline enumeration with NumPy linear solves on the
    // original designs. A null solution denotes an infeasible polyhedron.
    // Each solution records primal coefficients, signed slacks and duals.
    #[derive(serde::Deserialize)]
    struct Reference {
        name: String,
        solution: Option<(Vec<f64>, Vec<f64>, Vec<f64>)>,
        free: Vec<f64>,
        bounds: Vec<f64>,
    }
    fn references() -> Vec<Reference> {
        let fixtures: Vec<Reference> =
            serde_json::from_str(include_str!("../../tests/data/checks/small_qp.json")).unwrap();
        assert_eq!(fixtures.len(), 24);
        fixtures
    }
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
    fn constrained_splines_match_independent_solutions() {
        let panels = panels();
        let cases = spline_cases();
        assert_eq!(cases.len(), 6);
        for (grid, group) in panels.grids.iter().zip(cases.chunks(3)) {
            for (problem, (_, order)) in group.iter().zip(ORDERS) {
                let fit = solved(constrain(&problem.solution, &problem.rows, TOLERANCE).unwrap());
                close(&fit.coefficients, &grid.point, 1e-9);
                assert_eq!(fit.rows.slacks.len(), grid.slacks.len());
                assert_eq!(fit.rows.multipliers.len(), grid.slacks.len());
                let mut dual_gradient = vec![0.0; fit.coefficients.len()];
                for (j, slack) in fit.rows.slacks.iter().enumerate() {
                    let i = order(j, grid.slacks.len());
                    assert!((slack - grid.slacks[i]).abs() <= TOLERANCE);
                    if grid.kind == "capped" {
                        let dual = grid.dual.as_ref().expect("full rank cap");
                        assert!((fit.rows.multipliers[j] - dual[i]).abs() < 1e-9);
                    } else {
                        assert!(
                            fit.rows.multipliers[j].is_finite() && fit.rows.multipliers[j] >= 0.
                        );
                        if grid.slacks[i] > TOLERANCE {
                            assert!(
                                fit.rows.multipliers[j].abs() <= TOLERANCE,
                                "positive slack {} must have zero multiplier, got {}",
                                grid.slacks[i],
                                fit.rows.multipliers[j]
                            );
                        }
                    }
                    for (acc, &coeff) in dual_gradient.iter_mut().zip(&problem.rows[j].coefficients)
                    {
                        *acc += fit.rows.multipliers[j] * coeff;
                    }
                }
                let expected_dual_gradient = match grid.kind.as_str() {
                    "monotone" => [
                        0.2230513019447926,
                        -1.3383078116684146,
                        -74.67870980561281,
                        -32.72190511957979,
                        108.51587143491588,
                    ],
                    "capped" => [
                        0.31995950951790064,
                        -5.091891307278388,
                        -80.07472053998288,
                        -85.83154465070265,
                        4.728113411138452,
                    ],
                    other => panic!("unexpected spline QP grid kind: {other}"),
                };
                close(&dual_gradient, &expected_dual_gradient, 1e-6);
            }
        }
    }

    #[test]
    fn a_problem_near_the_pivot_threshold_is_solved_to_what_its_arithmetic_resolves() {
        let case = hard_case();
        assert!(case.solution.min_pivot > 1e-10 && case.solution.min_pivot < 1e-9);
        let constrained = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
        // Offline KKT solve using the difference of the nearly collinear
        // columns scaled to unit order. The original normal equations lose
        // about six digits at a pivot near 1e-10. Use 1e-5 relative for the
        // ill-conditioned coordinates, retaining primal feasibility and
        // the active slacks' 2.59e-9 bp rounding scale at 11.67 million.
        let expected = [
            -11671510.105654124,
            11671319.874471597,
            -609.0372325545488,
            322.6223657351815,
        ];
        assert!(distance(&expected, &constrained.coefficients) <= 1e-5);
        close(
            &constrained.rows.slacks,
            &[
                349.8487493139479,
                237.940298155589,
                0.0,
                400.91522751417546,
                0.0,
            ],
            0.005,
        );
        close(
            &constrained.rows.multipliers,
            &[0.0, 0.0, 1552.5249107511431, 0.0, 3295.768154589646],
            0.04,
        );
        assert!(
            constrained
                .rows
                .slacks
                .iter()
                .all(|value| *value >= -TOLERANCE)
        );
        for i in [2, 4] {
            assert!(constrained.rows.slacks[i].abs() <= 2.5915958502884804e-09);
        }
        // Three orders of magnitude below what the arithmetic resolves, the
        // verdict hangs on the sign of a rounding error: a held row is left
        // outside the tolerance, which is a failed solve, or inside it. No
        // solved program holds a row outside its tolerance. Measured: solved,
        // with slacks of 8.4e-11 and 2.5e-10 on the two rows; the elimination
        // the crate had before core's left one of them outside.
        match constrain(&case.solution, &case.rows, 1e-12).expect("a verdict") {
            Program::Failed(failure) => assert_eq!(failure, SolveFailure::RowOutsideTolerance),
            Program::Solved(constrained) => {
                assert!(constrained.rows.slacks.iter().all(|slack| *slack >= -1e-12));
            }
            other @ Program::Refused(_) => panic!("{other:?}"),
        }
    }

    #[test]
    fn rows_the_unconstrained_minimizer_satisfies_return_it_to_the_bit() {
        for (mut case, reference) in small_cases().into_iter().zip(references()) {
            assert_eq!(case.name, reference.name);
            assert_eq!(case.rows.len(), reference.bounds.len());
            for (row, bound) in case.rows.iter_mut().zip(reference.bounds) {
                row.bound = bound;
            }
            close(&case.solution.coefficients, &reference.free, 1e-12);
            let start = case.solution.coefficients.clone();
            let constrained = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
            assert_eq!(constrained.coefficients, start, "{}", case.name);
            assert_eq!(constrained.iterations, None);
            assert!(
                constrained
                    .rows
                    .multipliers
                    .iter()
                    .all(|value| *value == 0.0)
            );
        }
    }

    #[test]
    fn the_scale_of_the_weights_and_the_unit_of_the_response_change_no_digit() {
        // Powers of two, so scaling a number rounds nothing: the program
        // handed to the library is the same one, and so is its answer.
        for (root, unit) in [
            (2f64.powi(-20), 1.0),
            (2f64.powi(20), 1.0),
            (1.0, 2f64.powi(-13)),
            (1.0, 2f64.powi(13)),
            (2f64.powi(15), 2f64.powi(-13)),
        ] {
            let (weight, mut called) = (root * root, 0);
            for (plain, scaled) in small_cases().iter().zip(small_cases_at(root, unit)) {
                let name = format!("{} at {root} and {unit}", plain.name);
                let times = |values: &[f64], by: f64| -> Vec<f64> {
                    values.iter().map(|value| value * by).collect()
                };
                let plain = constrain(&plain.solution, &plain.rows, TOLERANCE).expect("a verdict");
                let expected = match plain {
                    Program::Solved(plain) => {
                        called += usize::from(plain.iterations.is_some());
                        Program::Solved(Constrained {
                            coefficients: times(&plain.coefficients, unit),
                            rows: RowValues {
                                slacks: times(&plain.rows.slacks, unit),
                                multipliers: times(&plain.rows.multipliers, weight * unit),
                            },
                            iterations: plain.iterations,
                        })
                    }
                    other => other,
                };
                let scaled =
                    constrain(&scaled.solution, &scaled.rows, unit * TOLERANCE).expect("a verdict");
                assert_eq!(scaled, expected, "{name}");
            }
            assert!(called >= 10, "{called} programs reach the library");
        }
    }

    #[test]
    fn small_programs_match_independent_primal_and_dual_solutions() {
        let cases = small_cases();
        assert_eq!(cases.len(), 24);
        for (problem, reference) in cases.into_iter().zip(references()) {
            assert_eq!(problem.name, reference.name);
            let program = constrain(&problem.solution, &problem.rows, TOLERANCE).expect("solver");
            match (reference.solution, program) {
                (Some((x, s, u)), Program::Solved(fit)) => {
                    close(&fit.coefficients, &x, 1e-9);
                    close(&fit.rows.slacks, &s, TOLERANCE);
                    close(&fit.rows.multipliers, &u, 1e-9);
                }
                (None, Program::Refused(Refusal::Infeasible { .. })) => {}
                (_, actual) => panic!("{}: {actual:?}", problem.name),
            }
        }
    }

    #[test]
    fn a_grid_denser_than_the_spline_gives_one_solution_in_any_row_order() {
        let cases = spline_cases();
        for kind in cases.chunks(ORDERS.len()) {
            let forward = solved(constrain(&kind[0].solution, &kind[0].rows, TOLERANCE).unwrap());
            let count = forward.rows.slacks.len();
            for (case, (_, order)) in kind.iter().zip(ORDERS).skip(1) {
                let other = solved(constrain(&case.solution, &case.rows, TOLERANCE).unwrap());
                let mut restored = vec![0.0; count];
                for (position, slack) in other.rows.slacks.iter().enumerate() {
                    restored[order(position, count)] = *slack;
                }
                // Measured: 1.1e-15 at most.
                let gap = distance(&forward.coefficients, &other.coefficients)
                    .max(distance(&forward.rows.slacks, &restored));
                assert!(gap <= 1e-12, "{}: {gap:e}", case.name);
            }
        }
    }

    #[test]
    fn the_rows_that_bind_are_the_same_at_every_tolerance() {
        let cases = spline_cases();
        // Independent KKT active sets, including 17 dependent monotone
        // rows. The cap has three independent active constraints.
        let active: [&[usize]; 2] = [
            &[
                12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
            ],
            &[9, 14, 15],
        ];
        let inputs = panels();
        assert_eq!(inputs.grids.len(), active.len());
        for ((grid, indices), case) in inputs
            .grids
            .iter()
            .zip(active)
            .zip([&cases[0], &cases[ORDERS.len()]])
        {
            for tolerance in [1e-6, 1e-8, 1e-9, 1e-10, 1e-11] {
                let fit = solved(constrain(&case.solution, &case.rows, tolerance).unwrap());
                assert_eq!(fit.rows.slacks.len(), grid.slacks.len());
                for (i, slack) in fit.rows.slacks.iter().enumerate() {
                    assert_eq!(
                        slack.abs() <= tolerance,
                        indices.contains(&i),
                        "{} {tolerance:e}, row {i}",
                        case.name
                    );
                }
                assert!(distance(&grid.point, &fit.coefficients) <= 1e-7);
            }
        }
    }

    #[test]
    fn equalities_that_repeat_one_another_are_accepted() {
        let first = [1.0, 2.0, 0.0, -1.0];
        let second = [0.5, -1.0, 1.0, 0.0];
        let sum = [1.5, 1., 1., -1.];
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
            with.rows.slacks[..4]
                .iter()
                .all(|slack| slack.abs() <= TOLERANCE)
        );
        assert_eq!(
            (with.rows.multipliers[1], with.rows.multipliers[3]),
            (0.0, 0.0)
        );
        close(
            &with.coefficients,
            &[
                0.04286559457860349,
                1.1595224009035647,
                0.6380896036142628,
                1.3619103963857369,
            ],
            1e-11,
        );
        close(
            &without.rows.multipliers,
            &[-12.466885386973606, -26.161189695046573, 36.13897165599958],
            1e-10,
        );
        close(
            &with.rows.multipliers,
            &[
                -12.466885386973606,
                0.0,
                -26.161189695046573,
                0.0,
                36.13897165599958,
            ],
            1e-10,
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
        assert_eq!(program, Program::Refused(Refusal::Inconsistent { row: 3 }));
        let program = constrain(&plane(rows.clone()).solution, &rows[4..], TOLERANCE).unwrap();
        assert_eq!(program, Program::Refused(Refusal::Inconsistent { row: 1 }));
    }

    #[test]
    fn an_overflowing_equality_step_does_not_make_a_zero_row_contradictory() {
        // The equality admits x = 1e162, but the multiplier 1e312
        // is outside binary64 range even with a scaled projection.
        let problem = plane(vec![
            equal_to(&[1e-150, 0.0], 1e12),
            equal_to(&[0.0, 0.0], 0.0),
            equal_to(&[0.0, 0.0], 1.0),
        ]);
        let program =
            constrain(&problem.solution, &problem.rows[..2], TOLERANCE).expect("no contradiction");
        assert_eq!(program, Program::Failed(SolveFailure::Stopped));
        let program =
            constrain(&problem.solution, &problem.rows, TOLERANCE).expect("zero row verdict");
        assert_eq!(program, Program::Refused(Refusal::Inconsistent { row: 2 }));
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
            assert_eq!(program, Program::Refused(Refusal::Infeasible { row }));
        }
    }

    #[test]
    fn a_row_with_no_coefficients_is_decided_by_its_bound() {
        let held = [at_least(&[0.0, 1.0], 1.0), at_least(&[0.1, 0.3], 0.4)];
        let without = solved(constrain(&plane(held.to_vec()).solution, &held, TOLERANCE).unwrap());
        // Satisfied, at its bound, and inside the tolerance on the wrong
        // side of it: the library solves the program without the row.
        for (bound, expected_slack) in [(-0.5, 0.5), (0., 0.), (5e-10, -5e-10)] {
            let rows = vec![
                held[0].clone(),
                at_least(&[0.0, 0.0], bound),
                held[1].clone(),
            ];
            let with = solved(constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).unwrap());
            assert_eq!(with.coefficients, without.coefficients, "bound {bound:e}");
            assert_eq!(with.rows.slacks[1], expected_slack);
            close(&with.coefficients, &[0.4, 1.2], 1e-11);
            assert_eq!(with.rows.multipliers[1], 0.0);
            assert_eq!(with.rows.multipliers[2], without.rows.multipliers[1]);
        }
        // Outside the tolerance by any margin, it is the row reported, ahead
        // of an equality that contradicts another.
        for bound in [2e-9, 0.25] {
            let rows = vec![
                equal_to(&[1.0, 2.0], 1.0),
                equal_to(&[1.0, 2.0], 3.0),
                held[0].clone(),
                at_least(&[0.0, 0.0], bound),
                at_least(&[0.0, 0.0], 1.0),
            ];
            let program = constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).unwrap();
            assert_eq!(
                program,
                Program::Refused(Refusal::Infeasible { row: 3 }),
                "bound {bound:e}"
            );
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
        // A point satisfies both, with a coefficient of ten million.
        let rows = vec![equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-7], 1.0)];
        let program =
            constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("a verdict");
        assert_eq!(program, Program::Failed(SolveFailure::Stopped));
        // An inequality beside them changes nothing.
        let mut rows = vec![at_least(&[0.0, 1.0], -5.0)];
        rows.extend([equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-7], 1.0)]);
        let program =
            constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("a verdict");
        assert_eq!(program, Program::Failed(SolveFailure::Stopped));
        // When it agrees it is held with the first, and is not handed to
        // the library.
        let rows = vec![equal_to(&[1.0, 0.0], 0.0), equal_to(&[1.0, 1e-7], 1e-10)];
        let constrained =
            solved(constrain(&plane(rows.clone()).solution, &rows, TOLERANCE).expect("solved"));
        assert_eq!(constrained.rows.multipliers[1], 0.0);
        assert!(largest(&constrained.rows.slacks) <= TOLERANCE);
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
        assert!(constrained.rows.multipliers[0].abs() < 1e-10);
        assert!((constrained.rows.multipliers[1] - 4.0).abs() < 1e-9);
        assert!((constrained.rows.slacks[0] - 0.2).abs() < 1e-11);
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
