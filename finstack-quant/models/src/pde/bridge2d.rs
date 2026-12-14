//! Feynman-Kac bridge for the Heston stochastic volatility model.
//!
//! Converts Heston model parameters into a [`PdeProblem2D`] for pricing via
//! ADI finite differences. Works in log-spot (`x = ln S`) and variance
//! (`y = v`) coordinates:
//!
//! ```text
//! du/dt = 0.5 v d²u/dx² + 0.5 σ_v² v d²u/dy² + ρ σ_v v d²u/(dx dy)
//!       + (r - q - 0.5 v) du/dx + κ(θ - v) du/dy - r u
//! ```
//!
//! # Boundary Conditions
//!
//! - **x-lower** (deep OTM): Dirichlet(0) for calls, LinearInExp for puts
//! - **x-upper** (deep ITM): LinearInExp for calls, Dirichlet(0) for puts
//! - **v-lower** (v = 0): the equation itself, which degenerates there to
//!   `du/dt = (r-q)·du/dx + κθ·du/dv - r·u` and needs no boundary data. The
//!   edge is solved with the interior, `du/dv` by the second-order one-sided
//!   difference (In 't Hout & Foulon 2010). The variance grid must therefore
//!   start at exactly `v = 0`; [`Solver2D`](super::Solver2D) rejects any other
//!   lower edge. A linear extrapolation here loses accuracy when the Feller
//!   condition `2κθ ≥ σ_v²` fails and the solution curves in `v` near zero.
//! - **v-upper** (v → ∞): Linear extrapolation (option value becomes insensitive)
//!
//! The payoff is averaged over each log-spot cell, so the strike need not
//! sit on a grid node.
//!
//! # References
//!
//! - Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic
//!   Volatility." *Review of Financial Studies*, 6(2), 327-343. `docs/REFERENCES.md#heston-1993`
//! - In 't Hout, K. J. & Foulon, S. (2010). "ADI finite difference schemes for
//!   option pricing in the Heston model with correlation." *Int. J. of Numerical
//!   Analysis and Modeling*, 7(2). `docs/REFERENCES.md#in-t-hout-welfert-2009`

use super::boundary::BoundaryCondition;
use super::problem2d::PdeProblem2D;

/// Heston PDE in log-spot / variance coordinates.
///
/// # Fields
///
/// All parameters follow the conventions in
/// [`crate::monte_carlo::process::heston::HestonProcessParams`].
pub struct HestonPde {
    /// Risk-free interest rate (continuous, decimal).
    pub r: f64,
    /// Continuous dividend yield (decimal).
    pub q: f64,
    /// Mean reversion speed of variance.
    pub kappa: f64,
    /// Long-run variance level (θ).
    pub theta_v: f64,
    /// Volatility of variance (σ_v).
    pub vol_of_vol: f64,
    /// Correlation between spot and variance (-1 < ρ < 1).
    pub rho: f64,
    /// Strike price.
    pub strike: f64,
    /// True for call, false for put.
    pub is_call: bool,
}

impl PdeProblem2D for HestonPde {
    fn diffusion_xx(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // 0.5 * v
        0.5 * y.max(0.0)
    }

    fn diffusion_yy(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // 0.5 * σ_v² * v
        0.5 * self.vol_of_vol * self.vol_of_vol * y.max(0.0)
    }

    fn mixed_diffusion(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // ρ * σ_v * v
        self.rho * self.vol_of_vol * y.max(0.0)
    }

    fn convection_x(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // r - q - 0.5 * v
        self.r - self.q - 0.5 * y.max(0.0)
    }

    fn convection_y(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // κ(θ - v)
        self.kappa * (self.theta_v - y)
    }

    fn reaction(&self, _x: f64, _y: f64, _t: f64) -> f64 {
        -self.r
    }

    fn terminal_condition(&self, x: f64, _y: f64) -> f64 {
        super::bridge::vanilla_payoff(x, self.strike, self.is_call)
    }

    fn terminal_cell_average(&self, _x: f64, _y: f64, x_lo: f64, x_hi: f64) -> f64 {
        super::bridge::vanilla_payoff_cell_average(x_lo, x_hi, self.strike, self.is_call)
    }

    fn boundary_x_lower(&self, _y: f64, _t: f64) -> BoundaryCondition {
        super::bridge::vanilla_boundary(self.is_call, false)
    }

    fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
        super::bridge::vanilla_boundary(self.is_call, true)
    }

    fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
        // At v = 0 every term carrying a factor v drops out and the equation
        // itself is the boundary condition.
        BoundaryCondition::Degenerate
    }

    fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
        // At very high variance, option value is insensitive → linear extrapolation.
        BoundaryCondition::Linear
    }

    fn is_time_homogeneous(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "tests/bridge2d.rs"]
mod tests;
