//! Top-level 2D PDE solver.
//!
//! Combines a [`Grid2D`] and a [`McsStepper`] to solve a backward 2D
//! PDE from terminal condition to `t = 0`.
//! Returns a [`PdeSolution2D`] with bilinear interpolation.

use super::adi::{AdiWorkBuffers, McsStepper, StepCache2D, StepContext2D, with_boundaries};
use super::boundary::BoundaryCondition;
use super::grid2d::Grid2D;
use super::operator2d::SolvedRows;
use super::problem2d::PdeProblem2D;
use finstack_quant_core::{Error, Result};

/// Reject a [`BoundaryCondition::Degenerate`] edge the ADI scheme cannot
/// impose.
///
/// It is accepted on the lower y-edge alone, for every interior x at once,
/// where the y-diffusion and the mixed coefficient vanish and the y-convection
/// does not point out of the domain. The coefficients are checked at both
/// ends of the time interval.
pub(super) fn validate_edges<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    t: f64,
) -> Result<()> {
    let degenerate = |bc| matches!(bc, BoundaryCondition::Degenerate);
    let reject = |edge, reason| {
        Err(Error::Validation(format!(
            "degenerate boundary condition rejected on the {edge} edge: {reason}"
        )))
    };
    let x_interior = &grid.x().points()[1..grid.nx() - 1];
    let y_lower = grid.y().x_min();
    let solved_edge = SolvedRows::of(problem, grid).first == 0;

    if solved_edge && grid.ny() < 4 {
        return reject("lower y", "the one-sided difference needs four y-nodes");
    }
    for &y in grid.y().points() {
        let lower = problem.boundary_x_lower(y, t);
        lower.validate(grid.nx_interior())?;
        let upper = problem.boundary_x_upper(y, t);
        upper.validate(grid.nx_interior())?;
        if degenerate(lower) {
            return reject("lower x", "only the lower y-edge can be solved");
        }
        if degenerate(upper) {
            return reject("upper x", "only the lower y-edge can be solved");
        }
    }
    for &x in x_interior {
        let lower = problem.boundary_y_lower(x, t);
        lower.validate(grid.y().n_interior())?;
        let upper = problem.boundary_y_upper(x, t);
        upper.validate(grid.y().n_interior())?;
        if degenerate(upper) {
            return reject("upper y", "only the lower y-edge can be solved");
        }
        if degenerate(lower) != solved_edge {
            return reject("lower y", "the condition must hold for every x and time");
        }
        if !solved_edge {
            continue;
        }
        if problem.diffusion_yy(x, y_lower, t) != 0.0
            || problem.mixed_diffusion(x, y_lower, t) != 0.0
        {
            return reject(
                "lower y",
                "the y-diffusion and mixed coefficients must vanish on the edge",
            );
        }
        let convection = problem.convection_y(x, y_lower, t);
        if !convection.is_finite() || convection < 0.0 {
            return reject(
                "lower y",
                "the y-convection must not point out of the domain",
            );
        }
    }
    Ok(())
}

/// Terminal values at the solved nodes: cell averages of the terminal
/// condition (see [`PdeProblem2D::terminal_cell_average`]).
fn terminal_state<P: PdeProblem2D + ?Sized>(problem: &P, grid: &Grid2D) -> Vec<f64> {
    let rows = SolvedRows::of(problem, grid);
    let y_solved = &grid.y().points()[rows.first..rows.first + rows.count];
    let mut u = Vec::with_capacity(grid.nx_interior() * rows.count);
    for x in grid.x().points().windows(3) {
        let (lower, upper) = (x[0].midpoint(x[1]), x[1].midpoint(x[2]));
        u.extend(
            y_solved
                .iter()
                .map(|&y| problem.terminal_cell_average(x[1], y, lower, upper)),
        );
    }
    u
}

/// Two-dimensional PDE solver using Modified Craig-Sneyd (MCS) ADI splitting.
pub struct Solver2D {
    /// Tensor-product grid.
    grid: Grid2D,
    /// ADI time-stepper.
    stepper: McsStepper,
}

impl Solver2D {
    /// Create a solver over `grid` using the given ADI `stepper`.
    ///
    /// # Arguments
    ///
    /// * `grid` - Tensor-product spatial grid for the solve
    /// * `stepper` - Modified Craig-Sneyd ADI time-stepper (see
    ///   [`McsStepper::new`] and
    ///   [`McsStepper::with_damping`])
    #[must_use]
    pub fn new(grid: Grid2D, stepper: McsStepper) -> Self {
        Self { grid, stepper }
    }

    /// Solve the 2D PDE problem and return the solution at `t = 0`.
    ///
    /// # Arguments
    ///
    /// * `problem` - Backward 2D PDE definition (diffusion, convection,
    ///   reaction, mixed term, terminal condition, and the four edge
    ///   boundaries) evaluated on this solver's grid.
    /// * `maturity` - Time horizon `T > 0` (in years) from which the
    ///   terminal condition is marched back to `t = 0`.
    ///
    /// # Errors
    ///
    /// - [`Error::Validation`] for an invalid or oversized time grid (see
    ///   [`McsStepper::time_levels`]) or an unsupported [`BoundaryCondition::Degenerate`] edge.
    /// - [`Error::Internal`] on time-grid allocation failure or a degenerate pivot.
    pub fn solve<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        maturity: f64,
    ) -> Result<PdeSolution2D> {
        let levels = self.stepper.time_levels(maturity)?;
        validate_edges(problem, &self.grid, maturity)?;

        let mut u_int = terminal_state(problem, &self.grid);
        if with_boundaries(problem, &self.grid, &u_int, maturity)
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(Error::Validation("non-finite terminal PDE field".into()));
        }
        let mut buffers = AdiWorkBuffers::for_problem(problem, &self.grid);
        let mut cache = StepCache2D::for_solve(problem, &self.grid, levels[0])?;
        let mut ctx = StepContext2D {
            buffers: &mut buffers,
            cache: &mut cache,
        };

        for (step, times) in levels.windows(2).enumerate() {
            self.stepper.step_with_context(
                problem,
                &self.grid,
                &mut u_int,
                (times[0], times[1]),
                step,
                &mut ctx,
            )?;
        }
        let values = with_boundaries(problem, &self.grid, &u_int, 0.);
        if values.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("non-finite ADI solution".into()));
        }
        Ok(PdeSolution2D {
            grid: self.grid.clone(),
            values,
        })
    }
}

/// Solution of a 2D PDE at `t = 0`.
///
/// Contains the full solution on the tensor-product grid (including boundaries)
/// and bilinear interpolation.
#[derive(Debug, Clone)]
pub struct PdeSolution2D {
    /// Tensor-product grid.
    grid: Grid2D,
    /// Solution values at `t = 0` in row-major layout (`nx * ny`).
    values: Vec<f64>,
}

impl PdeSolution2D {
    /// Borrow the spatial grid matched to this solution.
    pub fn get_grid(&self) -> &Grid2D {
        &self.grid
    }
    /// Borrow the complete field in grid order including edges.
    pub fn get_values(&self) -> &[f64] {
        &self.values
    }

    /// Bilinear interpolation of the solution at `(x, y)`.
    ///
    /// # Arguments
    ///
    /// * `x` - Query coordinate inside the closed x axis.
    /// * `y` - Query coordinate inside the closed y axis.
    pub fn interpolate(&self, x: f64, y: f64) -> Result<f64> {
        self.grid.interpolate_checked(&self.values, x, y)
    }

    /// First and second x derivatives of the solved field at fixed y.
    ///
    /// # Arguments
    ///
    /// * `x` - Query within the closed x axis, typically log spot.
    /// * `y` - Query within the closed y axis, typically variance.
    pub fn derivatives(&self, x: f64, y: f64) -> Result<(f64, f64)> {
        self.grid.derivatives_checked(&self.values, x, y)
    }
}

#[cfg(test)]
#[path = "tests/solver2d.rs"]
mod tests;
