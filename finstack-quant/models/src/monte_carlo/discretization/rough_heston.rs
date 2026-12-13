//! Hybrid Euler–Maruyama discretization for the rough Heston model.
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
//! shocks and variance values, a standard one-step Euler scheme cannot be
//! applied.  This discretization computes the Volterra integral at every step
//! by summing over all previous steps — an O(n²) algorithm per path.
//! Construction logs a warning for grids above 200 steps because the
//! quadratic Volterra cost can dominate large production runs.
//!
//! # Kernel Weights
//!
//! The singular kernel `(t − s)^{α−1}` is handled with hybrid-scheme weights
//! (Bennedsen-Lunde-Pakkanen style), with the drift and noise components of
//! each historical step weighted separately:
//!
//! - **Drift** (all intervals, exact): the per-interval kernel integral
//!   `∫_{t_j}^{t_{j+1}} (t_next − s)^{α−1} ds = [(t_next − t_j)^α − (t_next − t_{j+1})^α] / α`
//!   multiplies the drift rate `κ(θ − V_j)`.
//! - **Noise, far field** (`j < step`): the same per-interval average kernel
//!   `[(t_next − t_j)^α − (t_next − t_{j+1})^α] / (α·Δt_j)` multiplies the
//!   stored noise increment — exact in expectation, accurate away from the
//!   singularity.
//! - **Noise, near field** (`j == step`, the singular last interval): sample
//!   the kernel integral jointly with the ordinary Brownian increment. With
//!   `I₁ = ∫K ds` and `I₂ = ∫K² ds`, use
//!   `∫K dW = (I₁/Δt) ΔW + sqrt(I₂ − I₁²/Δt) Z_bridge`, where the bridge
//!   normal is independent. This preserves both the exact variance `I₂` and
//!   covariance `Cov(∫K dW, ΔW) = I₁`. Rescaling ΔW to match `I₂` alone
//!   incorrectly makes the kernel integral perfectly correlated with ΔW.
//!
//! # Work Buffer Layout
//!
//! The `work` buffer stores the combined Volterra integrand per historical step
//! (folding `noise_weight = kernel_int / Δt_j` into the per-step integrand so
//! each convolution step performs a single dot product):
//!
//! | Offset | Content |
//! |--------|---------|
//! | `0 .. num_steps` | `κ(θ − V_j) + σᵥ √(max(V_j, 0)) Z̃_j √Δt / Δt_j` — combined integrand at step j |
//! | `num_steps .. 2·num_steps` | Reserved (unchanged / zero-initialized) |
//! | `2·num_steps` | Step counter (as `f64`) |
//!
//! # Noise Layout
//!
//! The discretization expects `z` with three independent standard normals:
//!
//! - `z[0]` — independent standard normal for the uncorrelated spot component
//! - `z[1]` — normal for the ordinary variance Brownian increment
//! - `z[2]` — independent Brownian bridge normal for the singular kernel integral
//!
//! Spot and variance noises are correlated via the Cholesky decomposition:
//!
//! ```text
//! dW_spot = ρ · z[1] · √dt + √(1 − ρ²) · z[0] · √dt
//! ```
//!
//! # Construction
//!
//! The discretization must be constructed with the time grid so it can
//! precompute time step sizes and determine the work buffer size:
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
//! - El Euch, O. & Rosenbaum, M. (2019). "The characteristic function of rough
//!   Heston models." *Mathematical Finance*, 29(1), 3–38. `docs/REFERENCES.md#el-euch-rosenbaum-2019`
//! - El Euch, O., Fukasawa, M. & Rosenbaum, M. (2019). "The microstructural
//!   foundations of leverage effect and rough volatility." *Finance and
//!   Stochastics*, 22(2), 241–280. `docs/REFERENCES.md#el-euch-rosenbaum-2019`

use super::super::process::rough_heston::RoughHestonProcess;
use super::super::traits::Discretization;

#[derive(Debug, Clone)]
enum VolterraKernel {
    /// Uniform grid: 1D reversed lag array `kernel_rev[n - m]` for lag `m = 1..=n`
    /// (L1-resident and constructed in O(n) `powf` calls).
    Uniform {
        dt: f64,
        inv_dt: f64,
        sqrt_dt: f64,
        inv_sqrt_dt: f64,
        bridge_std: f64,
        kernel_rev: Vec<f64>,
    },
    /// General non-uniform grid: lower-triangular `kernel_int` (noise weight
    /// is folded into `work[step]` via `dt_grid[step]`).
    General {
        dt_grid: Vec<f64>,
        kernel_int: Vec<f64>,
        bridge_std: Vec<f64>,
    },
}

/// Hybrid Euler–Maruyama discretization for the rough Heston model.
///
/// At each time step the Volterra integral is evaluated by summing over all
/// previous steps with the singular kernel `(t − s)^{α−1} / Γ(α)`, using
/// exact per-interval kernel integrals for the drift and jointly sampled
/// Brownian/kernel increments for the singular last-interval noise (see the
/// [module-level documentation](self)). This is O(n²) per path.
/// Grids above 200 steps log a construction-time warning to make this cost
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
    /// Precomputed 1 / Γ(α).
    inv_gamma_alpha: f64,
    /// Precomputed Volterra kernel representation (1D Toeplitz for uniform grids,
    /// lower-triangular for arbitrary non-uniform grids).
    kernel: VolterraKernel,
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
        let gamma_alpha = finstack_quant_core::math::special_functions::ln_gamma(alpha)?.exp();
        let inv_gamma_alpha = 1.0 / gamma_alpha;

        let num_steps = times.len() - 1;
        if num_steps > Self::LARGE_GRID_WARNING_STEPS {
            tracing::warn!(
                num_steps,
                estimated_kernel_ops_per_path = num_steps.saturating_mul(num_steps + 1) / 2,
                "RoughHestonHybrid evaluates the Volterra integral with O(n²) work per path; \
                 consider this cost before running large path counts"
            );
        }

        // Var(∫K dW | ΔW) = dt^(2α−1) [1/(2α−1) − 1/α²].
        // The factored form avoids cancellation as H approaches 0.5.
        let bridge_factor = (0.5 - hurst) / (alpha * (2.0 * hurst).sqrt());

        let t_end = times[num_steps];
        let dt_uniform = t_end / num_steps as f64;
        let uniform_tol = 4.0 * f64::EPSILON * t_end;
        let is_uniform =
            (1..=num_steps).all(|i| (times[i] - i as f64 * dt_uniform).abs() <= uniform_tol);

        let kernel = if is_uniform {
            let scale = dt_uniform.powf(alpha) / alpha;
            let mut kernel_rev = vec![0.0; num_steps];
            let mut prev_pow = 0.0_f64;
            for m in 1..=num_steps {
                let curr_pow = (m as f64).powf(alpha);
                kernel_rev[num_steps - m] = (curr_pow - prev_pow) * scale;
                prev_pow = curr_pow;
            }
            let sqrt_dt = dt_uniform.sqrt();
            VolterraKernel::Uniform {
                dt: dt_uniform,
                inv_dt: 1.0 / dt_uniform,
                sqrt_dt,
                inv_sqrt_dt: 1.0 / sqrt_dt,
                bridge_std: dt_uniform.powf(hurst) * bridge_factor,
                kernel_rev,
            }
        } else {
            let dt_grid: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
            let bridge_std = dt_grid
                .iter()
                .map(|dt| dt.powf(hurst) * bridge_factor)
                .collect();
            let tri_len = num_steps * (num_steps + 1) / 2;
            let mut kernel_int = Vec::with_capacity(tri_len);
            for step in 0..num_steps {
                let t_next = times[step + 1];
                for j in 0..=step {
                    let a = t_next - times[j]; // lag to interval start (> 0)
                    let b = (t_next - times[j + 1]).max(0.0); // lag to interval end
                    kernel_int.push((a.powf(alpha) - b.powf(alpha)) / alpha);
                }
            }
            VolterraKernel::General {
                dt_grid,
                kernel_int,
                bridge_std,
            }
        };

        Ok(Self {
            times: times.to_vec(),
            hurst,
            num_steps,
            inv_gamma_alpha,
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

        // The engine zero-initialises `work` before every path
        // (see `run_path_loop` in engine/simulation.rs), so the step
        // counter starts at 0.0 cleanly without resorting to `t < ε`
        // heuristics to detect path boundaries.
        let n = self.num_steps;
        let step = work[2 * n] as usize;
        if step >= n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston step {step} exceeds prepared grid of {n} steps"
            )));
        }

        let v_current = x[1].max(0.0);
        let sqrt_v = v_current.sqrt();
        let z_vol = z[1];
        let drift_rate = p.model.kappa * (p.model.theta - v_current);

        // Fold `noise_weight = kernel_int / dt_grid[j]` into `work[step]` so
        // the Volterra history integral is a single contiguous dot product.
        let (sqrt_dt, bridge_std, volterra_base) = match &self.kernel {
            VolterraKernel::Uniform {
                dt: grid_dt,
                inv_dt,
                sqrt_dt: grid_sqrt_dt,
                inv_sqrt_dt,
                bridge_std,
                kernel_rev,
            } => {
                let (sqrt_dt, noise_scale) = if dt.to_bits() == grid_dt.to_bits() {
                    (*grid_sqrt_dt, *inv_sqrt_dt)
                } else {
                    let sdt = dt.sqrt();
                    (sdt, sdt * *inv_dt)
                };
                work[step] = drift_rate + p.model.vol_of_vol * sqrt_v * z_vol * noise_scale;
                let start = n - 1 - step;
                let sum = crate::monte_carlo::rng::fbm::dot_product(
                    &work[..=step],
                    &kernel_rev[start..n],
                );
                (sqrt_dt, *bridge_std, sum)
            }
            VolterraKernel::General {
                dt_grid,
                kernel_int,
                bridge_std,
            } => {
                let sqrt_dt = dt.sqrt();
                work[step] =
                    drift_rate + (p.model.vol_of_vol * sqrt_v * z_vol * sqrt_dt) / dt_grid[step];
                let base = step * (step + 1) / 2;
                let sum = crate::monte_carlo::rng::fbm::dot_product(
                    &work[..=step],
                    &kernel_int[base..base + step + 1],
                );
                (sqrt_dt, bridge_std[step], sum)
            }
        };

        // The extra near-field innovation is independent of both ordinary
        // Brownian increments. Only ΔW is retained for the far-field history.
        let volterra_sum = volterra_base + p.model.vol_of_vol * sqrt_v * bridge_std * z[2];
        let v_next = (p.model.v0 + self.inv_gamma_alpha * volterra_sum).max(0.0);

        let rho = p.model.rho;
        let z_spot = rho * z_vol + (1.0 - rho * rho).max(0.0).sqrt() * z[0];
        let sqrt_v_dt = sqrt_v * sqrt_dt;
        x[0] *= ((p.r - p.q - 0.5 * v_current) * dt + sqrt_v_dt * z_spot).exp();

        x[1] = v_next;

        work[2 * n] = (step + 1) as f64;
        Ok(())
    }

    fn work_size(&self, _process: &RoughHestonProcess) -> usize {
        2 * self.num_steps + 1 // drift rates + noise increments + step counter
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
        if self.times.as_slice() != grid.times()
            || self.hurst.to_bits() != process.params().hurst.get_value().to_bits()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Heston kernel was precomputed for {} steps and H={} and requires identical grid knots and Hurst exponent",
                self.num_steps, self.hurst
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/rough_heston.rs"]
mod tests;
