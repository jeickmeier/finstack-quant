//! Top-level 2D PDE solver.
//!
//! Combines a [`Grid2D`] and a [`McsStepper`] to solve a backward 2D
//! PDE from terminal condition to `t = 0`.
//! Returns a [`PdeSolution2D`] with bilinear interpolation.

use super::adi::{
    AdiWorkBuffers, McsStepper, StepCache2D, StepContext2D, fill_boundaries_with_ratios,
};
use super::boundary::BoundaryCondition;
use super::grid2d::Grid2D;
use super::operator2d::{GridRatios2D, SolvedRows};
use super::problem2d::PdeProblem2D;
use finstack_quant_core::{Error, Result};

/// Reject a [`BoundaryCondition::Degenerate`] edge the ADI scheme cannot
/// impose.
///
/// It is accepted on the lower y-edge alone, for every interior x at once,
/// where the y-diffusion and the mixed coefficient vanish and the y-convection
/// does not point out of the domain. The coefficients are checked at both
/// ends of the time interval.
fn validate_degenerate_edges<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    maturity: f64,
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

    for t in [maturity, 0.0] {
        for &y in grid.y().points() {
            if degenerate(problem.boundary_x_lower(y, t)) {
                return reject("lower x", "only the lower y-edge can be solved");
            }
            if degenerate(problem.boundary_x_upper(y, t)) {
                return reject("upper x", "only the lower y-edge can be solved");
            }
        }
        for &x in x_interior {
            if degenerate(problem.boundary_y_upper(x, t)) {
                return reject("upper y", "only the lower y-edge can be solved");
            }
            if degenerate(problem.boundary_y_lower(x, t)) != solved_edge {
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
            if convection.is_nan() || convection < 0.0 {
                return reject(
                    "lower y",
                    "the y-convection must not point out of the domain",
                );
            }
        }
    }
    if solved_edge && grid.ny() < 4 {
        return reject("lower y", "the one-sided difference needs four y-nodes");
    }
    Ok(())
}

/// Terminal state on `grid`: the full solution and its solved part.
///
/// Interior x-nodes start from the cell average of the terminal condition
/// (see [`PdeProblem2D::terminal_cell_average`]); the x-edges are sampled and
/// then overwritten by the boundary conditions.
#[cfg(test)]
pub(super) fn terminal_state<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    maturity: f64,
) -> (Vec<f64>, Vec<f64>) {
    let ratios = GridRatios2D::new(grid);
    terminal_state_with_ratios(problem, grid, &ratios, maturity)
}

fn terminal_state_with_ratios<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    ratios: &GridRatios2D,
    maturity: f64,
) -> (Vec<f64>, Vec<f64>) {
    let nx = grid.nx();
    let ny = grid.ny();
    let x_pts = grid.x().points();
    let y_pts = grid.y().points();

    let mut u_full = vec![0.0; nx * ny];
    for i in 0..nx {
        for j in 0..ny {
            u_full[i * ny + j] = if i == 0 || i == nx - 1 {
                problem.terminal_condition(x_pts[i], y_pts[j])
            } else {
                problem.terminal_cell_average(
                    x_pts[i],
                    y_pts[j],
                    0.5 * (x_pts[i - 1] + x_pts[i]),
                    0.5 * (x_pts[i] + x_pts[i + 1]),
                )
            };
        }
    }

    let rows = SolvedRows::of(problem, grid);
    let nx_int = grid.nx_interior();
    let mut u_int = vec![0.0; nx_int * rows.count];
    for ii in 0..nx_int {
        let src_start = (ii + 1) * ny + rows.first;
        u_int[ii * rows.count..(ii + 1) * rows.count]
            .copy_from_slice(&u_full[src_start..src_start + rows.count]);
    }
    fill_boundaries_with_ratios(problem, grid, ratios, &mut u_full, &u_int, maturity);
    (u_full, u_int)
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
        validate_degenerate_edges(problem, &self.grid, maturity)?;

        let ratios = GridRatios2D::new(&self.grid);
        let (mut u_full, mut u_int) =
            terminal_state_with_ratios(problem, &self.grid, &ratios, maturity);

        let mut buffers = AdiWorkBuffers::for_problem(problem, &self.grid);
        let mut cache = StepCache2D::for_solve(problem, &self.grid, &ratios, levels[0]);
        let mut ctx = StepContext2D {
            buffers: &mut buffers,
            ratios: &ratios,
            cache: Some(&mut cache),
        };

        for (step, times) in levels.windows(2).enumerate() {
            self.stepper.step_with_context(
                problem,
                &self.grid,
                (&mut u_full, &mut u_int),
                (times[0], times[1]),
                step,
                &mut ctx,
            )?;
        }

        Ok(PdeSolution2D {
            grid: self.grid.clone(),
            values: u_full,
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
    pub grid: Grid2D,
    /// Solution values at `t = 0` in row-major layout (`nx * ny`).
    pub values: Vec<f64>,
}

impl PdeSolution2D {
    /// Bilinear interpolation of the solution at `(x, y)`.
    pub fn interpolate(&self, x: f64, y: f64) -> f64 {
        self.grid.interpolate(&self.values, x, y)
    }
}

#[cfg(test)]
#[path = "tests/solver2d.rs"]
mod tests;
