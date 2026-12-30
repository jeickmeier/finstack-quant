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
//! Construction logs a warning for grids above 200 steps because the
//! quadratic Volterra cost can dominate large production runs.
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
//! | `num_steps` | Step counter (as `f64`) |
//!
//! # Noise Layout
//!
//! The discretization expects `z` with three independent standard normals:
//!
//! - `z[0]` — spot component independent of the variance
//! - `z[1]` — variance draw `X₁` correlated with the spot
//! - `z[2]` — variance draw `X₂` for the remainder of the singular kernel
//!
//! # Construction
//!
//! The discretization must be constructed with the time grid so it can
//! precompute the kernel weights and determine the work buffer size:
//!
//! ```
//! use finstack_quant_models::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
//!
//! let times = vec![0.0, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0];
//! let hurst = 0.1;
//! let disc = RoughHestonHybrid::new(&times, hurst).unwrap();
//! ```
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
use super::super::traits::Discretization;
use super::qe_common::{QeStepConstants, qe_regime_from_constants};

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
/// path. Grids above 200 steps log a construction-time warning to make this cost
/// visible before the simulation starts.
///
/// The discretization must be constructed with the full time grid because the
/// work buffer size depends on the number of steps, and the kernel evaluation
/// at each step requires access to historical time coordinates.
#[derive(Debug, Clone)]
pub struct RoughHestonHybrid {
    times: Vec<f64>,
    hurst: f64,
    /// Number of time steps in the grid.
    num_steps: usize,
    /// Precomputed Volterra kernel representation (1D Toeplitz for uniform grids,
    /// lower-triangular for arbitrary non-uniform grids).
    kernel: VolterraKernel,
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
    a_times_sigma: f64,
    z: f64,
) -> finstack_quant_core::Result<(f64, f64)> {
    let dt = 2.0 * load * load;
    let constants = QeStepConstants::new(0.0, 0.0, vol_of_vol, dt);
    qe_regime_from_constants(0.5 * mean, vol_of_vol, dt, PSI_C, constants).sample_and_leverage(
        z,
        a_times_sigma,
        vol_of_vol,
    )
}

impl RoughHestonHybrid {
    const LARGE_GRID_WARNING_STEPS: usize = 200;

    /// Create a new rough Heston discretization for the given time grid.
    ///
    /// # Arguments
    ///
    /// * `times` - Finite, strictly increasing times in years starting at 0.
    ///   Must have at least two points.
    /// * `hurst` - Finite Hurst exponent H ∈ (0, 0.5).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the time grid is too
    /// short, non-finite, does not start at zero, or is not strictly increasing,
    /// or if the Hurst exponent is non-finite or out of range.
    pub fn new(times: &[f64], hurst: f64) -> finstack_quant_core::Result<Self> {
        if times.len() < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "RoughHestonHybrid requires at least 2 time points".to_string(),
            ));
        }
        if !hurst.is_finite() || hurst <= 0.0 || hurst >= 0.5 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RoughHestonHybrid Hurst exponent must be in (0, 0.5), got {hurst}"
            )));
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
        if num_steps > Self::LARGE_GRID_WARNING_STEPS {
            tracing::warn!(
                num_steps,
                estimated_kernel_ops_per_path = num_steps.saturating_mul(num_steps + 1) / 2,
                "RoughHestonHybrid evaluates the Volterra integral with O(n²) work per path; \
                 consider this cost before running large path counts"
            );
        }

        // Var(∫K dW | ΔW) = dt^(2H) [1/(2H) − 1/α²] / Γ(α)².
        // The factored form avoids cancellation as H approaches 0.5.
        let residual_factor = (0.5 - hurst) / (gamma * (2.0 * hurst).sqrt());

        // A common kernel by lag is valid only for equal represented widths.
        // Canonical uniform knots can have unequal adjacent differences.
        let dt_uniform = times[1];
        let is_uniform = times
            .windows(2)
            .all(|pair| (pair[1] - pair[0]).to_bits() == dt_uniform.to_bits());

        let kernel = if is_uniform {
            let scale = dt_uniform.powf(alpha) / gamma;
            let mut weights = vec![0.0; num_steps];
            let mut prev_pow = 0.0_f64;
            for lag in 1..=num_steps {
                let curr_pow = (lag as f64).powf(alpha);
                weights[num_steps - lag] = (curr_pow - prev_pow) * scale;
                prev_pow = curr_pow;
            }
            VolterraKernel::Uniform {
                residual: dt_uniform.powf(hurst) * residual_factor,
                weights,
            }
        } else {
            let residual = times
                .windows(2)
                .map(|w| (w[1] - w[0]).powf(hurst) * residual_factor)
                .collect();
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
                    let b = (t_next - times[j + 1]).max(0.0); // lag to interval end
                    weights.push((a.powf(alpha) - b.powf(alpha)) / gamma);
                }
            }
            VolterraKernel::General { residual, weights }
        };

        Ok(Self {
            times: times.to_vec(),
            hurst,
            num_steps,
            kernel,
        })
    }
}

impl Discretization<RoughHestonProcess> for RoughHestonHybrid {
    fn step(
        &self,
        process: &RoughHestonProcess,
        _t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let p = process.params();
        let m = &p.model;

        // The engine zero-initialises `work` before every path
        // (see `run_path_loop` in engine/simulation.rs), so the step
        // counter starts at 0.0 cleanly without resorting to `t < ε`
        // heuristics to detect path boundaries.
        let n = self.num_steps;
        let step = work[n] as usize;
        if step >= n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston step {step} exceeds prepared grid of {n} steps"
            )));
        }
        let v = x[1];
        if !v.is_finite() || v < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston variance must be finite and non-negative, got {v}"
            )));
        }

        let (weights, residual) = self.kernel.cells(step);
        let newest = weights[step];
        let history = crate::monte_carlo::rng::fbm::dot_product(&work[..step], &weights[..step]);
        let damping = 1.0 / (1.0 + m.kappa * newest);
        // Zero is the limit law of both draws as the mean falls to zero.
        let mean = (damping * (m.v0 + history + m.kappa * m.theta * newest)).max(0.0);

        // The draws carry `ρ ∫√V dW̃ − ρ²/2 ∫V ds` into the log spot. Subtracting
        // their exact log moments leaves the forward unbiased.
        let sqrt_dt = dt.sqrt();
        let load = damping * newest / sqrt_dt;
        let convexity = -0.25 * m.rho * m.rho * dt * m.vol_of_vol;
        let (driven, driven_leverage) = half_draw(
            mean,
            m.vol_of_vol,
            load,
            m.rho * sqrt_dt / load + convexity,
            z[1],
        )?;
        let (remainder, remainder_leverage) =
            half_draw(mean, m.vol_of_vol, damping * residual, convexity, z[2])?;
        let v_next = driven + remainder;

        let independent_variance = (1.0 - m.rho) * (1.0 + m.rho) * 0.5 * dt * (v + v_next);
        let spot = x[0]
            * ((p.r - p.q) * dt + driven_leverage + remainder_leverage
                - 0.5 * independent_variance
                + independent_variance.sqrt() * z[0])
                .exp();
        if !spot.is_finite() || spot <= 0.0 {
            return Err(finstack_quant_core::Error::Internal(
                "rough Heston spot is not representable".into(),
            ));
        }

        work[step] = m.kappa * (m.theta - v_next) + (driven - 0.5 * mean) / (damping * newest);
        work[n] = (step + 1) as f64;
        x[0] = spot;
        x[1] = v_next;
        Ok(())
    }

    fn work_size(&self, _process: &RoughHestonProcess) -> usize {
        self.num_steps + 1 // cell rates + step counter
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
        if self.times.as_slice() != grid.get_times()
            || self.hurst.to_bits() != process.params().hurst.get_value().to_bits()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston kernel was precomputed for {} steps and H={} and requires identical grid knots and Hurst exponent",
                self.num_steps, self.hurst
            )));
        }
        // Largest `A·σᵥ` times the exponential branch's scale over all states:
        // that branch starts at a conditional mean of 8/3 · σᵥ²·load².
        let m = process.params().model;
        for step in 0..self.num_steps {
            let newest = self.kernel.cells(step).0[step];
            if 5.0 * m.rho * m.vol_of_vol * newest >= 3.0 * (1.0 + m.kappa * newest) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "rough Heston spot may have no finite mean on grid step {step} \
                     with correlation {}; use more time steps",
                    m.rho
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/rough_heston.rs"]
mod tests;
