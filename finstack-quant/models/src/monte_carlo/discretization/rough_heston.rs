//! Hybrid quadratic-exponential discretization for the rough Heston model.
//!
//! The variance process in the rough Heston model is governed by a Volterra
//! integral with a singular power-law kernel:
//!
//! ```text
//! V_t = V₀ + (1/Γ(α)) ∫₀ᵗ (t − s)^{α−1} [κ(θ − V_s) ds + σᵥ √V_s dW̃(s)]
//! ```
//!
//! where α = H + 0.5 and H is the Hurst exponent.
//!
//! Because the variance at each time step depends on the *entire* history of
//! shocks and variance values, a standard one-step scheme cannot be
//! applied.  This discretization computes the Volterra integral at every step
//! by summing over all previous steps — an O(n²) algorithm per path.
//! Plans admit at most 8,000 intervals and bind every model input.
//!
//! # One Step
//!
//! The step matches the conditional mean and variance of the next variance with
//! non-negative draws, after Gatheral's hybrid quadratic-exponential (HQE)
//! scheme. A Gaussian step floored at zero raises the mean variance instead,
//! by 13% after one year of 50 steps at `H = 0.1`, `σᵥ = 0.3`, `κ = 0.3` and
//! `V₀ = θ = 0.04`.
//!
//! For a cell of width `h` write `D = h^α / Γ(1+α)` for its kernel integral and
//! `R` for the part of the kernel noise that is orthogonal to the Brownian
//! increment, so that `D²/h + R² = h^{2H} / (2H Γ(α)²)`.
//!
//! 1. **Conditional mean.** Older cells enter with their exact kernel integrals
//!    `[(t_next − t_j)^α − (t_next − t_{j+1})^α] / Γ(1+α)`. Mean reversion on the
//!    newest cell is implicit, which divides by `1 + κD` and cannot overshoot:
//!    `ξ = (V₀ + older cells + κθD) / (1 + κD)`. A negative `ξ` is set to zero,
//!    where both draws below are zero.
//! 2. **Two draws.** `V_next = X₁ + X₂`, each an Andersen (2008) draw with mean
//!    `ξ/2`. Their variances are `σᵥ²ξD²/h` and `σᵥ²ξR²`, over `(1 + κD)²`. The
//!    first carries the Brownian increment `∫√V dW̃` that the spot and the later
//!    cells see. The second is the independent remainder of the singular kernel.
//! 3. **Spot.** The log spot uses the trapezoidal variance `h(V + V_next)/2` and
//!    subtracts the exact log moment of both draws, so each step returns the
//!    forward exactly in expectation.
//!
//! A positive correlation needs a finite exponential moment of `X₁`. That holds
//! in every state when `5ρσᵥD < 3(1 + κD)`, which `validate_grid` requires of
//! every cell.
//!
//! # Work Buffer Layout
//!
//! | Offset | Content |
//! |--------|---------|
//! | `0 .. num_steps` | `κ(θ − V_{j+1}) + (X₁ − ξ/2)(1 + κD)/D` — drift and noise rate of cell j |
//!
//! # Noise Layout
//!
//! The discretization expects `z` with three independent standard normals:
//!
//! - `z[0]` — spot component independent of the variance
//! - `z[1]` — variance draw `X₁` correlated with the spot
//! - `z[2]` — variance draw `X₂` for the remainder of the singular kernel
//!
//! # References
//!
//! - Gatheral, J. (2022). "Efficient simulation of affine forward variance
//!   models." *Risk*, February. `docs/REFERENCES.md#gatheral-2022-hqe`
//! - Andersen, L. (2008). "Simple and efficient simulation of the Heston
//!   stochastic volatility model." *Journal of Computational Finance*, 11(3).
//!   `docs/REFERENCES.md#andersen-2008-heston-qe`
//! - El Euch, O. & Rosenbaum, M. (2019). "The characteristic function of rough
//!   Heston models." *Mathematical Finance*, 29(1), 3–38. `docs/REFERENCES.md#el-euch-rosenbaum-2019`

use super::super::process::rough_heston::RoughHestonProcess;
use super::super::traits::{Discretization, StepInterval, StochasticProcess};
use super::qe_common::{QeStepConstants, qe_regime_from_constants};
use crate::monte_carlo::{
    process::rough_heston::RoughHestonParams,
    rng::volterra::{power_average_factor, reserve},
};
use finstack_quant_core::math::{
    scale_mul_exp,
    scaled::ScaledFloat as S,
    summation::{scaled_dot, scaled_sum},
};
use std::sync::Arc;

/// Andersen's (2008) switch between the quadratic and exponential branches.
const PSI_C: f64 = 1.5;

/// Kernel integrals over the cells before each receiving node, divided by Γ(α),
/// and the newest cell's residual noise load per unit integrand.
#[derive(Debug, Clone)]
enum VolterraKernel {
    /// Uniform grid: weights by lag, longest lag first, shared by every step
    /// (L1-resident and constructed in O(n) `powf` calls).
    Uniform { residual: f64, weights: Vec<f64> },
    /// General non-uniform grid: lower-triangular weights by receiving node.
    General {
        residual: Vec<f64>,
        weights: Vec<f64>,
    },
}

impl VolterraKernel {
    /// Weights of cells `0..=step` seen from node `step + 1`, and the residual
    /// load of cell `step`.
    #[inline]
    fn cells(&self, step: usize) -> (&[f64], f64) {
        match self {
            Self::Uniform { residual, weights } => {
                (&weights[weights.len() - 1 - step..], *residual)
            }
            Self::General { residual, weights } => {
                let base = step * (step + 1) / 2;
                (&weights[base..=base + step], residual[step])
            }
        }
    }
}

/// Hybrid quadratic-exponential discretization for the rough Heston model.
///
/// Each step evaluates the conditional mean of the next variance over all
/// previous cells with the kernel `(t − s)^{α−1} / Γ(α)` and samples the
/// variance from two non-negative draws that match its conditional mean and
/// variance (see the [module-level documentation](self)). This is O(n²) per
/// path. The inclusive resource ceiling is 8,000 cells.
///
/// The discretization must be constructed with the full time grid because the
/// work buffer size depends on the number of steps, and the kernel evaluation
/// at each step requires access to historical time coordinates.
#[derive(Debug, Clone)]
pub struct RoughHestonHybrid {
    times: Vec<f64>,
    params: RoughHestonParams,
    /// Number of time steps in the grid.
    num_steps: usize,
    /// Precomputed Volterra kernel representation (1D Toeplitz for uniform grids,
    /// lower-triangular for arbitrary non-uniform grids).
    kernel: Arc<VolterraKernel>,
}

/// Draw one half of the next variance.
///
/// The half has mean `mean / 2` and variance `vol_of_vol² · mean · load²`, the
/// moments of a square-root step without mean reversion over `2 · load²` years.
/// Returns the draw and its normalized leverage `A·X − log E[exp(A·X)]`, with
/// `A` given as `a_times_sigma = A · vol_of_vol`.
#[inline]
fn half_draw(
    mean: f64,
    vol_of_vol: f64,
    load: f64,
    a_times_sigma: S,
    z: f64,
) -> finstack_quant_core::Result<(f64, f64)> {
    if mean > 0. && 0.5 * mean == 0. {
        return Err(finstack_quant_core::Error::Computation(
            "rough Heston half-mean underflow".into(),
        ));
    }
    let dt = 2.0 * load * load;
    let constants = QeStepConstants::new(0.0, 0.0, vol_of_vol, dt);
    qe_regime_from_constants(0.5 * mean, vol_of_vol, dt, PSI_C, constants)?.sample_and_leverage(
        z,
        a_times_sigma,
        vol_of_vol,
    )
}

impl RoughHestonHybrid {
    /// Create a new rough Heston discretization for the given time grid.
    ///
    /// # Arguments
    ///
    /// * `times` - Finite, strictly increasing times in years starting at 0.
    ///   A singleton zero admits an origin-only path.
    /// * `process` - Validated rough law, including its flat carry and fractional clock.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the time grid is too
    /// short, non-finite, does not start at zero, or is not strictly increasing,
    /// or if the Hurst exponent is non-finite or out of range.
    pub fn new(times: &[f64], process: &RoughHestonProcess) -> finstack_quant_core::Result<Self> {
        process.params().validate()?;
        let hurst = process.params().hurst.get_value();
        if times.is_empty() || times.len() > 8001 {
            return Err(finstack_quant_core::Error::Validation(
                "rough Heston needs at least one knot and at most 8000 steps".into(),
            ));
        }
        if times[0] != 0.0
            || times.iter().any(|time| !time.is_finite())
            || times.windows(2).any(|pair| pair[1] <= pair[0])
        {
            return Err(finstack_quant_core::Error::Validation(
                "RoughHestonHybrid time grid must be finite, start at zero, and increase strictly"
                    .into(),
            ));
        }
        let alpha = hurst + 0.5;
        // Γ(1 + α), the normalization of the integrated kernel.
        let gamma = finstack_quant_core::math::special_functions::ln_gamma(1.0 + alpha)?.exp();

        let num_steps = times.len() - 1;

        // Var(∫K dW | ΔW) = dt^(2H) [1/(2H) − 1/α²] / Γ(α)².
        // The factored form avoids cancellation as H approaches 0.5.
        let residual_factor = (0.5 - hurst) / (gamma * (2.0 * hurst).sqrt());

        // A common kernel by lag is valid only for equal represented widths.
        // Canonical uniform knots can have unequal adjacent differences.
        let dt_uniform = times.get(1).copied().unwrap_or(0.);
        let is_uniform = times
            .windows(2)
            .all(|pair| (pair[1] - pair[0]).to_bits() == dt_uniform.to_bits());

        let weight = |a: f64, b: f64, width: f64| {
            let factor = if b == 0. {
                1.
            } else {
                alpha * power_average_factor(hurst, a, b, width)
            };
            // Use H directly for the exponent, even if alpha rounds to one.
            S::new(width)
                .mul_scaled(S::new(a.powf(hurst - 0.5)))
                .mul_scaled(S::new(factor / gamma))
                .checked_value()
        };
        let kernel = if is_uniform {
            let mut weights = reserve(num_steps)?;
            for w in times.windows(2).rev() {
                weights.push(weight(w[1], w[0], dt_uniform)?);
            }
            VolterraKernel::Uniform {
                residual: dt_uniform.powf(hurst) * residual_factor,
                weights,
            }
        } else {
            let mut residual = reserve(num_steps)?;
            residual.extend(
                times
                    .windows(2)
                    .map(|w| (w[1] - w[0]).powf(hurst) * residual_factor),
            );
            let cells = num_steps.checked_mul(times.len()).ok_or_else(|| {
                finstack_quant_core::Error::Validation("rough Heston kernel size overflow".into())
            })? / 2;
            let mut weights = Vec::new();
            weights.try_reserve_exact(cells).map_err(|error| {
                finstack_quant_core::Error::Internal(format!(
                    "cannot allocate rough Heston kernel: {error}"
                ))
            })?;
            for step in 0..num_steps {
                let t_next = times[step + 1];
                for j in 0..=step {
                    let a = t_next - times[j]; // lag to interval start (> 0)
                    let b = t_next - times[j + 1]; // exactly zero on the newest cell
                    let width = times[j + 1] - times[j];
                    weights.push(weight(a, b, width).map_err(|error| {
                        finstack_quant_core::Error::Computation(format!(
                            "unresolved rough Heston weight in cell {j} at step {step}: {error}"
                        ))
                    })?);
                }
            }
            VolterraKernel::General { residual, weights }
        };

        let mut knots = reserve(times.len())?;
        knots.extend_from_slice(times);
        let m = process.params().model;
        for step in 0..num_steps {
            let (row, residual) = kernel.cells(step);
            let newest = row[step];
            if !newest.is_finite()
                || newest <= 0.
                || !residual.is_finite()
                || residual <= 0.
                || (m.get_kappa() * newest).is_infinite()
                || 5. * m.get_rho() * m.get_vol_of_vol() * newest
                    >= 3. * (1. + m.get_kappa() * newest)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "rough Heston spot may have no finite mean or unresolved kernel on grid step {step}"
                )));
            }
        }
        Ok(Self {
            times: knots,
            params: process.params().clone(),
            num_steps,
            kernel: Arc::new(kernel),
        })
    }
}

impl Discretization<RoughHestonProcess> for RoughHestonHybrid {
    fn step(
        &self,
        process: &RoughHestonProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let index = self
            .times
            .binary_search_by(|v| v.total_cmp(&t))
            .map_err(|_| {
                finstack_quant_core::Error::Validation(
                    "rough Heston step requires an exact knot".into(),
                )
            })?;
        self.step_at(StepInterval { index, t, dt }, process, x, z, work)
    }

    fn step_at(
        &self,
        interval: StepInterval,
        process: &RoughHestonProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let p = process.params();
        let m = &p.model;
        let StepInterval { index: step, t, dt } = interval;
        if p != &self.params
            || step >= self.num_steps
            || !t.eq(&self.times[step])
            || !dt.eq(&(self.times[step + 1] - t))
            || work.len() != self.num_steps
            || x.len() != 2
            || !x[0].is_finite()
            || x[0] <= 0.
            || z.len() != 3
            || z.iter().any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "incompatible rough Heston plan, state or draws at cell {step}"
            )));
        }
        if step == 0 {
            process.validate_initial_state(x)?;
        }
        let v = x[1];
        if !v.is_finite() || v < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston variance must be finite and non-negative, got {v}"
            )));
        }

        let (weights, residual) = self.kernel.cells(step);
        let newest = weights[step];
        let history = scaled_dot(&work[..step], &weights[..step])?;
        let damping = 1.0 / (1.0 + m.get_kappa() * newest);
        // Zero is the limit law of both draws as the mean falls to zero.
        let mean = (damping
            * scaled_sum(&[m.get_v0(), history, m.get_kappa() * newest * m.get_theta()])?)
        .max(0.0);

        // The draws carry `ρ ∫√V dW̃ − ρ²/2 ∫V ds` into the log spot. Subtracting
        // their exact log moments leaves the forward unbiased.
        let sqrt_dt = dt.sqrt();
        let load = damping * newest / sqrt_dt;
        let rho = S::new(m.get_rho());
        let convexity = rho
            .mul_scaled(rho)
            .mul_scaled(S::new(dt))
            .mul_scaled(S::new(m.get_vol_of_vol()))
            .mul_scaled(S::new(-0.25));
        let (driven, driven_leverage) = half_draw(
            mean,
            m.get_vol_of_vol(),
            load,
            rho.mul_scaled(S::new(sqrt_dt))
                .div_scaled(S::new(load))
                .add_scaled(convexity),
            z[1],
        )?;
        let (remainder, remainder_leverage) = half_draw(
            mean,
            m.get_vol_of_vol(),
            damping * residual,
            convexity,
            z[2],
        )?;
        let v_next = driven + remainder;

        let h = S::new(dt);
        let independent_variance = S::new(v)
            .add_scaled(S::new(v_next))
            .mul_scaled(h)
            .mul_scaled(S::new(0.5 * (1. - m.get_rho()) * (1. + m.get_rho())));
        let log_return = finstack_quant_core::math::scaled::scaled_float_sum([
            S::new(p.r).mul_scaled(h),
            S::new(-p.q).mul_scaled(h),
            S::new(driven_leverage),
            S::new(remainder_leverage),
            independent_variance.mul_scaled(S::new(-0.5)),
            independent_variance.sqrt()?.mul_scaled(S::new(z[0])),
        ])?
        .to_f64()?;
        let spot = scale_mul_exp(x[0], log_return)?;
        let rate = scaled_sum(&[
            m.get_kappa() * (m.get_theta() - v_next),
            (driven - 0.5 * mean) / (damping * newest),
        ])?;
        work[step] = rate;
        x[0] = spot;
        x[1] = v_next;
        Ok(())
    }

    fn preparation_bytes(&self, _process: &RoughHestonProcess, _steps: usize) -> usize {
        // Counts have already passed the 8000-interval admission.
        let coefficients = match self.kernel.as_ref() {
            VolterraKernel::Uniform { weights, .. } => weights.capacity() + 1,
            VolterraKernel::General { weights, residual } => {
                weights.capacity() + residual.capacity()
            }
        };
        (coefficients + self.times.capacity()) * size_of::<f64>()
    }

    fn work_size(&self, _process: &RoughHestonProcess) -> usize {
        self.num_steps
    }

    fn applies_correlation_internally(&self) -> bool {
        true
    }

    fn scheme_id(&self) -> &'static str {
        "rough_heston_hybrid"
    }

    fn validate_grid(
        &self,
        process: &RoughHestonProcess,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        if self.times.as_slice() != grid.get_times() || &self.params != process.params() {
            return Err(finstack_quant_core::Error::Validation(
                "rough Heston kernel requires identical grid knots and model parameters".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/rough_heston.rs"]
mod tests;
