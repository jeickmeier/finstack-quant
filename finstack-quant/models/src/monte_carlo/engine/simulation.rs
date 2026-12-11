//! Per-path simulation primitives used by the `McEngine` pricing loops.
//!
//! The three methods exposed here (`simulate_path`, `simulate_path_with_capture`,
//! and `simulate_antithetic_pair`) are pure per-path helpers. The outer loops
//! (serial / parallel, with or without capture) live in
//! [`super::pricing`] and call these primitives.

use super::pricing::{McEngine, PathInputs, PathScratch};
use crate::monte_carlo::paths::{PathPoint, SimulatedPath};
use crate::monte_carlo::traits::{
    Discretization, PathState, Payoff, RandomStream, StepInterval, StochasticProcess,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::linalg::CorrelationFactor;
use finstack_quant_core::math::time_grid::TimeGrid;
use smallvec::SmallVec;

/// Strategy for filling the per-step shock vector `z`.
///
/// - `Correlation` — draw i.i.d. shocks and (optionally) Cholesky-transform
///   them with `factor`. The standard McEngine path loop uses this.
/// - `InjectFbm` — draw i.i.d. shocks then overwrite `z[z_index]` with
///   `increments[step]`, and optionally a second slot `z[aux_index]` with
///   `aux[step]`. The rough-volatility / fractional Monte Carlo path loop uses
///   this to splice pre-generated fractional increments into one factor slot
///   (and, for rBergomi, the unit-variance driving Brownian normal into a
///   second slot). Correlation is always `None` in this mode because rough
///   schemes encode their factor structure inside `disc.step`.
pub(crate) enum NoiseHook<'a> {
    Correlation(Option<&'a CorrelationFactor>),
    InjectFbm {
        z_index: usize,
        increments: &'a [f64],
        /// Optional second injection: `(aux_index, aux_values)`. When present,
        /// `z[aux_index]` is overwritten with `aux_values[step]`. Used by the
        /// rBergomi path to inject the unit-variance driving Brownian normal
        /// alongside the Riemann-Liouville Volterra increment.
        aux: Option<(usize, &'a [f64])>,
    },
}

/// Mutable per-path buffers reused across the paths of one run.
pub(crate) struct PathBuffers<'a> {
    /// Process state, length `process.dim()`.
    pub(crate) state: &'a mut [f64],
    /// Per-step shocks handed to the discretization, length `process.num_factors()`.
    pub(crate) z: &'a mut [f64],
    /// Independent shocks before engine-side correlation; zero-length when
    /// the engine applies no correlation.
    pub(crate) z_raw: &'a mut [f64],
    /// Discretization work buffer, length `disc.work_size(process)`.
    pub(crate) work: &'a mut [f64],
}

/// Path-invariant description of one plain (uncaptured, unpaired) path loop.
pub(crate) struct PathLoop<'a, P, D> {
    /// Simulation grid the path is stepped over.
    pub(crate) time_grid: &'a TimeGrid,
    /// Process driving the simulated state.
    pub(crate) process: &'a P,
    /// Discretization compatible with `process`.
    pub(crate) disc: &'a D,
    /// State at time zero; its length equals `process.dim()`.
    pub(crate) initial_state: &'a [f64],
    /// How each step's shocks are generated.
    pub(crate) hook: NoiseHook<'a>,
    /// Currency of the returned payoff amount.
    pub(crate) currency: Currency,
}

#[inline(never)]
fn fill_shocks_hook<R: RandomStream>(
    rng: &mut R,
    z: &mut [f64],
    z_raw: &mut [f64],
    step: usize,
    hook: &NoiseHook<'_>,
) -> Result<()> {
    match hook {
        NoiseHook::Correlation(Some(cf)) => {
            rng.fill_std_normals(z_raw)?;
            cf.apply(z_raw, z).map_err(|err| {
                finstack_quant_core::Error::Validation(format!(
                    "correlating Monte Carlo shocks: {err}"
                ))
            })?;
        }
        NoiseHook::Correlation(None) => rng.fill_std_normals(z)?,
        NoiseHook::InjectFbm {
            z_index,
            increments,
            aux,
        } => {
            rng.fill_std_normals(z)?;
            debug_assert!(
                step < increments.len(),
                "fBM increments shorter than time grid: step {step} >= len {}",
                increments.len()
            );
            debug_assert!(
                *z_index < z.len(),
                "fbm_z_index {z_index} out of bounds for z len {}",
                z.len()
            );
            z[*z_index] = increments[step];
            if let Some((aux_index, aux_values)) = aux {
                debug_assert!(
                    step < aux_values.len(),
                    "fBM aux values shorter than time grid: step {step} >= len {}",
                    aux_values.len()
                );
                debug_assert!(
                    *aux_index < z.len(),
                    "fbm aux_index {aux_index} out of bounds for z len {}",
                    z.len()
                );
                z[*aux_index] = aux_values[step];
            }
        }
    }
    Ok(())
}

/// Fill `z` with the shocks chosen by `hook` for time step `step`.
#[inline]
pub(crate) fn fill_shocks<R: RandomStream>(
    rng: &mut R,
    z: &mut [f64],
    z_raw: &mut [f64],
    step: usize,
    hook: &NoiseHook<'_>,
) -> Result<()> {
    if matches!(hook, NoiseHook::Correlation(None)) {
        return rng.fill_std_normals(z);
    }
    fill_shocks_hook(rng, z, z_raw, step, hook)
}

/// Shared per-path simulation loop used by [`McEngine::simulate_path`] and the
/// fractional-noise wrapper [`super::simulate_path_fractional`].
///
/// Drives a single path through `time_grid`, generating shocks via `hook`,
/// stepping the discretization, and dispatching payoff events. Returns the
/// undiscounted payoff amount in `currency`.
///
/// The work buffer is zero-initialised before every path. This makes
/// path-history-dependent discretizations (e.g. [`crate::monte_carlo::discretization::rough_heston::RoughHestonHybrid`])
/// work without fragile float comparisons such as `t < ε` to detect path
/// boundaries — the cost is one memset of `work_size()` doubles per path,
/// which is negligible relative to the path simulation itself.
pub(crate) fn run_path_loop<R, P, D, F>(
    rng: &mut R,
    path: &PathLoop<'_, P, D>,
    payoff: &mut F,
    buffers: PathBuffers<'_>,
) -> Result<f64>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P>,
    F: Payoff,
{
    let PathLoop {
        time_grid,
        process,
        disc,
        initial_state,
        hook,
        currency,
    } = path;
    let PathBuffers {
        state,
        z,
        z_raw,
        work,
    } = buffers;
    state.copy_from_slice(initial_state);

    // Always zero the work buffer at path start so discretizations that
    // accumulate path-history state (rough Heston Volterra integrand,
    // step counters, etc.) start every path from a known clean state without
    // resorting to fragile float-based path-boundary detection.
    if !work.is_empty() {
        work.fill(0.0);
    }

    let needs_uniform = payoff.needs_uniform_random();
    let dts = time_grid.dts();
    let num_steps = dts.len();
    let times = &time_grid.times()[..=num_steps];

    let mut path_state = PathState::new(0, 0.0);
    process.populate_path_state(state, &mut path_state);
    if needs_uniform {
        path_state.set_uniform_random(rng.next_u01());
    }
    payoff.on_event(&mut path_state)?;

    for (step, &dt) in dts.iter().enumerate() {
        let t = times[step];
        let next_t = times[step + 1];

        fill_shocks(rng, z, z_raw, step, hook)?;
        disc.step_at(
            StepInterval { index: step, t, dt },
            *process,
            state,
            z,
            work,
        )?;

        path_state.set_step_time(step + 1, next_t);
        process.populate_path_state(state, &mut path_state);
        if needs_uniform {
            path_state.set_uniform_random(rng.next_u01());
        }
        payoff.on_event(&mut path_state)?;
    }

    payoff.value_amount(*currency)
}

impl McEngine {
    /// Simulate a single Monte Carlo path with full capture.
    ///
    /// Returns the payoff value and the captured path data. Visibility is
    /// `pub(crate)` so specialised
    /// pricer loops (e.g. Sobol path-dependent pricing) drive per-path RNGs
    /// themselves while reusing the engine's capture bookkeeping.
    pub(crate) fn simulate_path_with_capture<R, P, D, F>(
        &self,
        rng: &mut R,
        inputs: PathInputs<'_, P, D>,
        payoff: &mut F,
        buffers: PathBuffers<'_>,
        path_id: usize,
    ) -> Result<(f64, SimulatedPath)>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P>,
        F: Payoff,
    {
        let PathInputs {
            process,
            disc,
            initial_state,
            correlation,
            currency,
            discount_factor,
        } = inputs;
        let PathBuffers {
            state,
            z,
            z_raw,
            work,
        } = buffers;
        state.copy_from_slice(initial_state);
        // Captured paths reuse the same scratch buffers as streaming paths.
        // Clear history and step counters before each path, including when
        // captured and uncaptured paths alternate within one chunk.
        if !work.is_empty() {
            work.fill(0.0);
        }

        let needs_uniform = payoff.needs_uniform_random();
        let dts = self.config.time_grid.dts();
        let n_steps = dts.len();
        let times = &self.config.time_grid.times()[..=n_steps];

        let mut path_state = PathState::new(0, 0.0);
        process.populate_path_state(state, &mut path_state);
        if needs_uniform {
            path_state.set_uniform_random(rng.next_u01());
        }
        payoff.on_event(&mut path_state)?;

        // Initialize simulated path after the initial event so step-0 payoff and
        // cashflow state are captured consistently.
        let num_steps = n_steps + 1; // +1 for initial point
        let mut simulated_path = SimulatedPath::with_capacity(path_id, num_steps);
        let initial_state_vec = SmallVec::from_slice(state);
        let mut initial_point = PathPoint::with_state(0, 0.0, initial_state_vec);
        path_state.drain_cashflows(|time, amount, cf_type| {
            initial_point.add_typed_cashflow(time, amount, cf_type);
        });
        if self.config.path_capture.capture_payoffs {
            initial_point.set_payoff(payoff.value_amount(currency)?);
        }
        simulated_path.add_point(initial_point);

        let hook = NoiseHook::Correlation(correlation);
        for (step, &dt) in dts.iter().enumerate() {
            let t = times[step];
            let next_t = times[step + 1];

            fill_shocks(rng, z, z_raw, step, &hook)?;
            disc.step_at(StepInterval { index: step, t, dt }, process, state, z, work)?;

            path_state.set_step_time(step + 1, next_t);
            process.populate_path_state(state, &mut path_state);
            if needs_uniform {
                path_state.set_uniform_random(rng.next_u01());
            }

            payoff.on_event(&mut path_state)?;

            let state_vec = SmallVec::from_slice(state);
            let mut point = PathPoint::with_state(step + 1, next_t, state_vec);

            path_state.drain_cashflows(|time, amount, cf_type| {
                point.add_typed_cashflow(time, amount, cf_type);
            });

            if self.config.path_capture.capture_payoffs {
                // Undiscounted intermediate payoff.
                point.set_payoff(payoff.value_amount(currency)?);
            }
            simulated_path.add_point(point);
        }

        let payoff_value = payoff.value_amount(currency)?;

        simulated_path.set_final_value(payoff_value * discount_factor);

        Ok((payoff_value, simulated_path))
    }

    /// Simulate one antithetic pair and return the average payoff (in amount).
    ///
    /// Uses separate work buffers for primary and antithetic paths to prevent
    /// state corruption in discretizations with stateful work buffers (e.g.,
    /// rough Heston, rBergomi, Cheyette rough-vol).
    ///
    /// The two payoffs are the caller-owned per-pair scratch payoffs of
    /// `scratch` (hoisted outside the per-path loop so a fresh payoff is not
    /// allocated and discarded on every pair). The caller resets the primary
    /// payoff; this method resets the antithetic one.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `scratch` holds no antithetic payoff,
    /// and propagates payoff event and valuation errors.
    pub(crate) fn simulate_antithetic_pair<R, P, D, F>(
        &self,
        rng: &mut R,
        inputs: PathInputs<'_, P, D>,
        scratch: &mut PathScratch<F>,
    ) -> Result<f64>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P>,
        F: Payoff,
    {
        let PathInputs {
            process,
            disc,
            initial_state,
            correlation,
            currency,
            ..
        } = inputs;
        let PathScratch {
            state: state_p,
            z,
            z_raw,
            work,
            state_anti: state_a,
            z_anti,
            work_anti,
            payoff: payoff_p,
            payoff_anti,
        } = scratch;
        let payoff_a = payoff_anti.as_mut().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "antithetic pair requested without an antithetic payoff".to_string(),
            )
        })?;
        payoff_a.reset();
        if !work.is_empty() {
            work.fill(0.0);
        }
        if !work_anti.is_empty() {
            work_anti.fill(0.0);
        }

        let needs_uniform = payoff_p.needs_uniform_random();
        let dts = self.config.time_grid.dts();
        let num_steps = dts.len();
        let times = &self.config.time_grid.times()[..=num_steps];

        // Primary path
        state_p.copy_from_slice(initial_state);
        let mut path_state_p = PathState::new(0, 0.0);
        process.populate_path_state(state_p, &mut path_state_p);
        // Draw the shared per-path uniform only when the payoff consumes it
        // (the antithetic partner mirrors it as `1 - u`).
        let u_init = needs_uniform.then(|| rng.next_u01());
        if let Some(u) = u_init {
            path_state_p.set_uniform_random(u);
        }
        payoff_p.on_event(&mut path_state_p)?;

        // Antithetic path
        state_a.copy_from_slice(initial_state);
        let mut path_state_a = PathState::new(0, 0.0);
        process.populate_path_state(state_a, &mut path_state_a);
        if let Some(u) = u_init {
            path_state_a.set_uniform_random(1.0 - u);
        }
        payoff_a.on_event(&mut path_state_a)?;

        let hook = NoiseHook::Correlation(correlation);
        for (step, &dt) in dts.iter().enumerate() {
            let t = times[step];
            let next_t = times[step + 1];

            fill_shocks(rng, z, z_raw, step, &hook)?;
            for (za, &zp) in z_anti.iter_mut().zip(z.iter()) {
                *za = -zp;
            }

            let interval = StepInterval { index: step, t, dt };
            disc.step_at(interval, process, state_p, z, work)?;
            disc.step_at(interval, process, state_a, z_anti, work_anti)?;

            let u_step = needs_uniform.then(|| rng.next_u01());

            path_state_p.set_step_time(step + 1, next_t);
            process.populate_path_state(state_p, &mut path_state_p);
            if let Some(u) = u_step {
                path_state_p.set_uniform_random(u);
            }
            payoff_p.on_event(&mut path_state_p)?;

            path_state_a.set_step_time(step + 1, next_t);
            process.populate_path_state(state_a, &mut path_state_a);
            if let Some(u) = u_step {
                path_state_a.set_uniform_random(1.0 - u);
            }
            payoff_a.on_event(&mut path_state_a)?;
        }

        let v_p = payoff_p.value_amount(currency)?;
        let v_a = payoff_a.value_amount(currency)?;
        Ok(0.5 * (v_p + v_a))
    }
}
