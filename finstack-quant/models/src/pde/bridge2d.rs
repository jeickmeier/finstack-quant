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
/// Uses the same validated variance dynamics as the affine pricing engine.
pub struct HestonPde {
    params: crate::volatility::heston::HestonParams,
    r: f64,
    q: f64,
    strike: f64,
    is_call: bool,
}

impl HestonPde {
    /// Bind checked risk-neutral dynamics to a vanilla terminal claim.
    ///
    /// # Arguments
    ///
    /// * `params` - Risk-neutral variance process on the PDE model clock.
    /// * `r` - Signed continuous annual decimal discount rate.
    /// * `q` - Signed continuous annual decimal dividend yield.
    /// * `strike` - Positive strike in the same units as spot.
    /// * `is_call` - True selects the call payoff, false the put.
    pub fn new(
        params: crate::volatility::heston::HestonParams,
        r: f64,
        q: f64,
        strike: f64,
        is_call: bool,
    ) -> finstack_quant_core::Result<Self> {
        params.validate()?;
        super::BlackScholesPde::new(0., r, q, strike, is_call)?;
        Ok(Self {
            params,
            r,
            q,
            strike,
            is_call,
        })
    }

    /// Mean integrated variance used for the spatial domain.
    ///
    /// # Arguments
    ///
    /// * `params` - Risk-neutral dynamics, including initial variance.
    /// * `t` - Positive horizon in model years.
    pub fn integrated_variance(
        params: &crate::volatility::heston::HestonParams,
        t: f64,
    ) -> finstack_quant_core::Result<f64> {
        let variance = params.mean_integral(t)?.checked_value()?;
        if !t.is_finite() || t <= 0. || !variance.is_finite() || variance <= 0. {
            return Err(finstack_quant_core::Error::Validation(
                "unresolved PDE integrated variance".into(),
            ));
        }
        Ok(variance)
    }
}

// Multiply three binary64 significands as a 159-bit integer. Keep the
// leading 53 bits and a sticky bit, so the directed rounding takes place
// once even for nearly singular correlation and subnormal coefficients.
fn coefficient(y: f64, a: f64, b: f64, diagonal: bool) -> f64 {
    if y < 0. || !y.is_finite() {
        return f64::NAN;
    }
    if y == 0. || a == 0. || b == 0. {
        return 0.;
    }
    let unpack = |x: f64| {
        let (m, e) = libm::frexp(x.abs());
        ((m * 9_007_199_254_740_992.) as u128, e - 53)
    };
    let (u, eu) = unpack(y);
    let (v, ev) = unpack(a);
    let (w, ew) = unpack(b);
    let product = u * v;
    let lo = (product & u64::MAX as u128) * w;
    let hi = (product >> 64) * w + (lo >> 64);
    let scale = eu + ev + ew + 64 - i32::from(diagonal);
    let leading = 127 - hi.leading_zeros() as i32;
    let exponent = leading + scale;
    if !(-1074..=1023).contains(&exponent) {
        return f64::NAN;
    }
    let shift = (leading - 52).max(-1074 - scale);
    let sticky = (lo as u64) != 0 || hi & ((1u128 << shift) - 1) != 0;
    let mantissa = (hi >> shift) + u128::from(diagonal && sticky);
    let value = libm::scalbn(mantissa as f64, scale + shift);
    if !value.is_finite() || (value.to_bits() == f64::MAX.to_bits() && !diagonal && sticky) {
        return f64::NAN;
    }
    value.copysign(a)
}

impl PdeProblem2D for HestonPde {
    fn diffusion_xx(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // 0.5 * v
        coefficient(y, 1., 1., true)
    }

    fn diffusion_yy(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // 0.5 * σ_v² * v
        coefficient(
            y,
            self.params.get_vol_of_vol(),
            self.params.get_vol_of_vol(),
            true,
        )
    }

    fn mixed_diffusion(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // ρ * σ_v * v
        coefficient(
            y,
            self.params.get_rho(),
            self.params.get_vol_of_vol(),
            false,
        )
    }

    fn convection_x(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // r - q - 0.5 * v
        self.r - self.q - 0.5 * y
    }

    fn convection_y(&self, _x: f64, y: f64, _t: f64) -> f64 {
        // κ(θ - v)
        self.params.get_kappa() * (self.params.get_theta() - y)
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
