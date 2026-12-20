//! Fractional noise integration for rough volatility Monte Carlo simulation.
//!
//! Runs one Monte Carlo path with pre-generated fractional Brownian motion
//! increments, for rough-volatility schemes such as rBergomi.
//!
//! The standard [`crate::monte_carlo::engine::McEngine`] simulation loop draws i.i.d.
//! normals at each time step. Rough volatility models instead need
//! correlated noise across *all* steps, generated upfront via an
//! implementor of [`crate::monte_carlo::rng::fbm::FractionalNoiseGenerator`]. The
//! function in this module wraps the per-path simulation loop to handle
//! that pre-generation and injection.
//!
//! # Usage
//!
//! Per path, the caller pre-generates the fractional increments and then hands
//! them to [`simulate_path_fractional`], which injects them at `fbm_z_index`:
//!
//! ```text
//! rng.fill_std_normals(&mut fbm_normals)?;
//! fbm_gen.generate(&fbm_normals, &mut fbm_increments);
//!
//! let path = FractionalPath {
//!     time_grid, process, disc, initial_state, currency,
//!     fbm_increments: &fbm_increments, fbm_z_index: 1, aux: Some((2, &driving_normals)),
//! };
//! let pv = simulate_path_fractional(&mut path_rng, &path, &mut payoff, &mut state, &mut z, &mut work, None)?;
//! ```

use crate::capture::{CapturedPath, PathRecorder};
use crate::monte_carlo::engine::simulation::{PathBuffers, PathLoop, Trace};
use crate::monte_carlo::engine::{McEngine, NoiseHook, run_path_loop};
use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::{Discretization, Payoff, RandomStream, StochasticProcess};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};
use std::sync::atomic::AtomicUsize;

/// Model, grid and pre-generated fractional noise of one
/// [`simulate_path_fractional`] path.
pub struct FractionalPath<'a, P, D> {
    /// Simulation time grid.
    pub time_grid: &'a TimeGrid,
    /// Stochastic process driving the state.
    pub process: &'a P,
    /// Discretization scheme compatible with `process`.
    pub disc: &'a D,
    /// Initial state vector; its length must equal `process.dim()`.
    pub initial_state: &'a [f64],
    /// Currency tag assigned to the resulting payoff amount.
    pub currency: Currency,
    /// Pre-generated fractional increments, at least `time_grid.num_steps()`
    /// long; `fbm_increments[step]` is injected at every step.
    pub fbm_increments: &'a [f64],
    /// Index in `z` where the fractional increment is injected.
    pub fbm_z_index: usize,
    /// Second injection `(z_index, values)`. Rough Bergomi and rough Cheyette
    /// require a unit-variance Brownian driver at index 2 alongside the
    /// fractional increment at index 1. Single-driver schemes use `None`.
    pub aux: Option<(usize, &'a [f64])>,
}

/// Optional diagnostics for a single physical path driven by fractional noise.
pub struct FractionalCapture<'a> {
    /// Collector shared by the run, receiving selected legs in simulation order.
    pub recorder: &'a mut PathRecorder,
    /// Zero-based ID in the full run, before sampling.
    pub path_id: usize,
    /// Factor converting terminal settlement into a present value for this path.
    pub discount_factor: f64,
    /// Contractual settlement date, when supplied by the option owner.
    pub settlement_date: Option<time::Date>,
}

/// Simulate a single Monte Carlo path with fractional noise injection.
///
/// Thin wrapper over the shared per-path loop with a noise injection hook
/// that overwrites `z[path.fbm_z_index]` with `path.fbm_increments[step]`
/// after drawing i.i.d. shocks. Processes must declare that they require
/// injected noise. The scheme must handle any factor correlation internally.
///
/// # Arguments
///
/// * `rng` — random stream for standard normals and uniform draws
/// * `path` — grid, process, scheme, initial state, currency and the
///   fractional noise to inject; see [`FractionalPath`]
/// * `payoff` — payoff accumulator (reset before simulation)
/// * `state` — reusable state buffer (length = `process.dim()`)
/// * `z` — reusable noise buffer (length = `process.num_factors()`)
/// * `work` — reusable work buffer (length = `disc.work_size(process)`); the
///   loop zeros it at the start of every path so rough-vol discretizations
///   don't need to detect path boundaries via fragile float comparisons.
/// * `capture` - Optional recorder and payment terms. The returned payoff stays
///   undiscounted regardless of whether this trajectory is selected.
///
/// # Errors
///
/// Returns an error if the scheme pairing, grid step count, buffer dimensions,
/// or payoff value computation fails.
pub fn simulate_path_fractional<R, P, D, F>(
    rng: &mut R,
    path: &FractionalPath<'_, P, D>,
    payoff: &mut F,
    state: &mut [f64],
    z: &mut [f64],
    work: &mut [f64],
    capture: Option<FractionalCapture<'_>>,
) -> Result<f64>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P>,
    F: Payoff,
{
    let &FractionalPath {
        time_grid,
        process,
        disc,
        initial_state,
        currency,
        fbm_increments,
        fbm_z_index,
        aux,
    } = path;
    McEngine::validate_scheme_pairing(process, disc)?;
    if !process.requires_injected_noise()
        || (!disc.applies_correlation_internally() && process.factor_correlation().is_some())
    {
        return Err(Error::Validation(
            "fractional paths require a process using injected noise without engine-side correlation".into(),
        ));
    }
    let num_steps = time_grid.num_steps();
    process.validate_initial_state(initial_state)?;
    process.validate_time_grid(time_grid)?;
    disc.validate_grid(process, time_grid)?;
    payoff.validate_events(time_grid)?;
    if num_steps == 0 || process.num_factors() == 0 {
        return Err(Error::Validation(
            "fractional simulation requires positive steps and factors".into(),
        ));
    }
    if let Some((primary, driver)) = disc.coupled_noise_slots()
        && (fbm_z_index != primary || aux.map(|(index, _)| index) != Some(driver))
    {
        return Err(Error::Validation(format!(
            "fractional scheme requires increment at {primary} and driving normal at {driver}"
        )));
    }
    let dim = process.dim();
    if state.len() != dim {
        return Err(Error::Validation(format!(
            "state buffer length ({}) must equal process.dim() ({dim})",
            state.len()
        )));
    }
    let num_factors = process.num_factors();
    if z.len() != num_factors || fbm_z_index >= num_factors {
        return Err(Error::Validation(format!(
            "z buffer (len={}) must have exactly {num_factors} factors and contain fbm_z_index={fbm_z_index}",
            z.len()
        )));
    }
    if fbm_increments.len() < num_steps {
        return Err(Error::Validation(format!(
            "fbm_increments length ({}) must be at least time_grid.num_steps() ({num_steps})",
            fbm_increments.len()
        )));
    }
    if let Some((aux_index, aux_values)) = aux
        && (aux_index >= num_factors || aux_index == fbm_z_index || aux_values.len() < num_steps)
    {
        return Err(Error::Validation(format!(
            "aux buffer (index={aux_index}, len={}) invalid or overlapping injection for z_len={} or num_steps={num_steps}",
            aux_values.len(),
            z.len()
        )));
    }
    let req_work = disc.work_size(process);
    if work.len() < req_work {
        return Err(Error::Validation(format!(
            "work buffer length ({}) must be at least disc.work_size() ({req_work})",
            work.len()
        )));
    }

    if fbm_increments[..num_steps].iter().any(|v| !v.is_finite())
        || aux.is_some_and(|(_, values)| values[..num_steps].iter().any(|v| !v.is_finite()))
    {
        return Err(Error::Validation("fractional noise must be finite".into()));
    }
    // No engine-side correlation: rough-vol schemes apply factor structure inside `disc.step`.
    // `z_raw` is unused in the InjectFbm path, so a zero-length slice suffices.
    let mut z_raw: [f64; 0] = [];
    let path_loop = PathLoop {
        time_grid,
        process,
        disc,
        initial_state,
        hook: NoiseHook::InjectFbm {
            z_index: fbm_z_index,
            increments: fbm_increments,
            aux,
        },
        currency,
    };
    let buffers = PathBuffers {
        state,
        z,
        z_raw: &mut z_raw,
        work,
    };
    payoff.reset();
    let mut remaining = AtomicUsize::new(0);
    let mut trace = capture
        .as_ref()
        .filter(|target| target.recorder.includes(target.path_id))
        .map(|target| {
            *remaining.get_mut() = target.recorder.remaining_bytes();
            Trace::new(
                CapturedPath::new(target.path_id),
                *target.recorder.request(),
                target.settlement_date,
                target.discount_factor,
                &remaining,
                time_grid.times().len(),
                process.dim(),
            )
        });
    let amount = run_path_loop(rng, &path_loop, payoff, buffers, trace.as_mut())?;
    if !amount.is_finite() {
        return Err(Error::Validation("non-finite fractional payoff".into()));
    }
    if let (Some(target), Some(mut trace)) = (capture, trace) {
        if let Some(error) = trace.error {
            target.recorder.fail(error);
        } else {
            trace.path.pv = amount * target.discount_factor;
            target.recorder.push(trace.path);
        }
    }
    Ok(amount)
}

/// Inputs for batch-parallel fractional simulation driven by [`PhiloxRng`](crate::monte_carlo::rng::philox::PhiloxRng).
pub struct FractionalBatch<'a, P, D> {
    /// Simulation time grid shared across all paths.
    pub time_grid: &'a TimeGrid,
    /// Fractional stochastic process (must use injected noise without engine correlation).
    pub process: &'a P,
    /// Prepared discretization compatible with `process`.
    pub disc: &'a D,
    /// Fractional noise generator producing `(fbm_increments, driving_normals)`.
    pub fbm_gen: &'a crate::monte_carlo::rng::volterra::RiemannLiouvilleVolterra,
    /// Initial state vector matching `process.dim()`.
    pub initial_state: &'a [f64],
    /// Payoff currency.
    pub currency: Currency,
    /// Seed for the single logical Philox stream consumed sequentially across paths.
    pub seed: u64,
    /// Number of independent paths to simulate.
    pub num_paths: usize,
}

/// Run `num_paths` rough-Bergomi-style fractional paths in deterministic even-sized
/// parallel chunks using exact O(1) Philox counter-jumping and skipping dead
/// `B_{3k+2}` Box–Muller blocks.
///
/// # Arguments
///
/// * `batch` - Shared grid, process, prepared discretization, noise generator,
///   initial state, currency, Philox seed, and path count.
/// * `payoff_template` - Cloned once per chunk and reset before each path.
///
/// # Errors
///
/// Propagates validation or simulation errors from the lowest-index failing path.
pub fn simulate_fractional_batch_philox<P, D, F>(
    batch: &FractionalBatch<'_, P, D>,
    payoff_template: &F,
) -> Result<Vec<f64>>
where
    P: StochasticProcess + Sync,
    D: Discretization<P> + Sync,
    F: Payoff + Sync,
{
    use crate::monte_carlo::rng::fbm::FractionalNoiseGenerator;
    use crate::monte_carlo::rng::philox::PhiloxRng;
    let num_steps = batch.time_grid.num_steps();
    let num_factors = batch.process.num_factors();
    let fbm_normals_per_path = num_steps * batch.fbm_gen.normals_per_step();
    let normals_per_path = (fbm_normals_per_path + num_steps * num_factors) as u64;
    McEngine::validate_scheme_pairing(batch.process, batch.disc)?;
    if !batch.process.requires_injected_noise()
        || (!batch.disc.applies_correlation_internally()
            && batch.process.factor_correlation().is_some())
    {
        return Err(Error::Validation(
            "fractional paths require a process using injected noise without engine-side correlation"
                .into(),
        ));
    }
    batch.process.validate_initial_state(batch.initial_state)?;
    batch.process.validate_time_grid(batch.time_grid)?;
    batch.disc.validate_grid(batch.process, batch.time_grid)?;
    payoff_template.validate_events(batch.time_grid)?;
    if batch.disc.coupled_noise_slots() != Some((1, 2)) {
        return Err(Error::Validation(
            "batch Philox fractional runner requires coupled noise slots (1, 2)".into(),
        ));
    }
    if num_steps == 0 || num_factors != 3 || batch.fbm_gen.normals_per_step() != 2 {
        return Err(Error::Validation(
            "batch Philox fractional runner requires positive steps, 3 factors, and 2 normals/step"
                .into(),
        ));
    }
    if batch.fbm_gen.num_steps() != num_steps {
        return Err(Error::Validation(format!(
            "Volterra generator step count ({}) must match time grid steps ({num_steps})",
            batch.fbm_gen.num_steps()
        )));
    }
    if let Some(process_h) = batch.process.hurst_exponent() {
        let gen_h = batch.fbm_gen.hurst();
        if !gen_h.is_finite() || (gen_h - process_h).abs() > 1e-12 {
            return Err(Error::Validation(format!(
                "Volterra generator Hurst exponent ({gen_h}) must match process Hurst exponent ({process_h})"
            )));
        }
    }
    let gen_dt = batch.fbm_gen.dt();
    let t_end = batch.time_grid.time(num_steps);
    let dt_tol = (1e-12 * gen_dt.abs()).max(16.0 * f64::EPSILON * t_end.abs());
    for step in 0..num_steps {
        let grid_dt = batch.time_grid.dt(step);
        if !grid_dt.is_finite() || (grid_dt - gen_dt).abs() > dt_tol {
            return Err(Error::Validation(format!(
                "time grid step {step} dt ({grid_dt}) does not match uniform Volterra generator dt ({gen_dt})"
            )));
        }
    }
    // Check whether any step requests a uniform; if so fall back to serial.
    let uses_uniforms = (0..=num_steps).any(|s| payoff_template.needs_uniform_at(s));
    if uses_uniforms {
        return Err(Error::Validation(
            "batch Philox fractional runner does not support uniform-consuming payoffs".into(),
        ));
    }
    if batch.num_paths == 0 {
        return Ok(Vec::new());
    }
    if batch.num_paths > super::MAX_NUM_PATHS {
        return Err(Error::Validation(format!(
            "fractional batch path count ({}) exceeds maximum {}",
            batch.num_paths,
            super::MAX_NUM_PATHS
        )));
    }
    // Even chunk sizes guarantee `start * normals_per_path` is always even
    // regardless of whether `num_steps` is odd or even.
    let chunk_size = (batch.num_paths / 64).clamp(128, 4096) & !1;
    let chunk_count = batch.num_paths.div_ceil(chunk_size);
    const MAX_FRACTIONAL_BATCH_WORKSPACE_BYTES: u64 = 512 * 1024 * 1024;
    #[cfg(not(target_arch = "wasm32"))]
    let workers = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .min(chunk_count) as u64;
    #[cfg(target_arch = "wasm32")]
    let workers = 1_u64;
    let result_bytes = if chunk_count == 1 {
        (batch.num_paths as u64).saturating_mul(8)
    } else {
        (batch.num_paths as u64).saturating_mul(16).saturating_add(
            (chunk_count as u64).saturating_mul(std::mem::size_of::<Vec<f64>>() as u64),
        )
    };
    let scratch_elems = (batch.process.dim() as u64)
        .saturating_add(batch.disc.work_size(batch.process) as u64)
        .saturating_add(fbm_normals_per_path as u64)
        .saturating_add((num_steps as u64).saturating_mul(3));
    let worker_bytes = workers.saturating_mul(scratch_elems.saturating_mul(8));
    if result_bytes.saturating_add(worker_bytes) > MAX_FRACTIONAL_BATCH_WORKSPACE_BYTES {
        return Err(Error::Validation(format!(
            "fractional batch workspace exceeds {MAX_FRACTIONAL_BATCH_WORKSPACE_BYTES} bytes"
        )));
    }
    let chunk_results = finstack_quant_core::parallel::try_map_ordered(
        0..chunk_count,
        |chunk_idx| {
            let start = chunk_idx * chunk_size;
            let end = (start + chunk_size).min(batch.num_paths);
            let offset = (start as u64)
                .checked_mul(normals_per_path)
                .ok_or_else(|| {
                    Error::Validation("Philox normal offset overflow in fractional batch".into())
                })?;
            let mut rng = PhiloxRng::at_normal_offset(batch.seed, 0, offset).ok_or_else(|| {
                Error::Validation("Philox batch chunk offset must be even".into())
            })?;
            let mut state = vec![0.0; batch.process.dim()];
            let mut z = [0.0; 3];
            let mut work = vec![0.0; batch.disc.work_size(batch.process)];
            let mut fbm_normals = vec![0.0; fbm_normals_per_path];
            let mut fbm_increments = vec![0.0; num_steps];
            let mut driving_normals = vec![0.0; num_steps];
            let mut spot_normals = vec![0.0; num_steps];
            let mut payoff = payoff_template.clone();
            let mut node = PathState::new(0, 0.0);
            let mut values = Vec::with_capacity(end - start);

            for _ in start..end {
                rng.fill_std_normals(&mut fbm_normals)?;
                batch.fbm_gen.generate(&fbm_normals, &mut fbm_increments);
                batch
                    .fbm_gen
                    .driving_normals_into(&fbm_normals, &mut driving_normals);
                rng.fill_strided_normals_slot0(3, &mut spot_normals)?;

                if fbm_increments.iter().any(|v| !v.is_finite())
                    || driving_normals.iter().any(|v| !v.is_finite())
                {
                    return Err(Error::Validation("fractional noise must be finite".into()));
                }
                payoff.reset();
                state.copy_from_slice(batch.initial_state);
                if !work.is_empty() {
                    work.fill(0.0);
                }
                node.reset(0, batch.time_grid.time(0));
                if payoff.needs_uniform_at(node.step) {
                    return Err(Error::Validation(
                        "batch Philox fractional runner does not support uniform-consuming payoffs"
                            .into(),
                    ));
                }
                super::simulation::dispatch(batch.process, &state, &mut node, &mut payoff, None)?;
                for step in 1..=num_steps {
                    let index = step - 1;
                    node.reset(step, batch.time_grid.time(step));
                    z[0] = spot_normals[index];
                    z[1] = fbm_increments[index];
                    z[2] = driving_normals[index];
                    let interval = crate::monte_carlo::traits::StepInterval {
                        index,
                        t: batch.time_grid.time(index),
                        dt: batch.time_grid.dt(index),
                    };
                    batch.disc.step_at_with_state(
                        interval,
                        batch.process,
                        &mut state,
                        &z,
                        &mut work,
                        &mut node,
                    )?;
                    if payoff.needs_uniform_at(node.step) {
                        return Err(Error::Validation(
                            "batch Philox fractional runner does not support uniform-consuming payoffs"
                                .into(),
                        ));
                    }
                    super::simulation::dispatch(
                        batch.process,
                        &state,
                        &mut node,
                        &mut payoff,
                        None,
                    )?;
                }
                let amount = payoff.value_amount(batch.currency)?;
                if !amount.is_finite() {
                    return Err(Error::Validation("non-finite fractional payoff".into()));
                }
                values.push(amount);
            }
            Ok(values)
        },
    )?;

    let mut chunks = chunk_results;
    if chunks.len() == 1 {
        return Ok(chunks.pop().unwrap_or_default());
    }
    let mut out = Vec::with_capacity(batch.num_paths);
    for chunk in chunks {
        out.extend(chunk);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::discretization::rough_bergomi::RoughBergomiEuler;
    use crate::monte_carlo::payoff::vanilla::{European, Forward};
    use crate::monte_carlo::process::rough_bergomi::{RoughBergomiParams, RoughBergomiProcess};
    use crate::monte_carlo::rng::fbm::{CholeskyFbm, FractionalNoiseGenerator};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::types::OptionType;
    use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
    use finstack_quant_core::math::fractional::HurstExponent;

    fn rough_bergomi() -> RoughBergomiProcess {
        RoughBergomiProcess::new(
            RoughBergomiParams::new(
                0.,
                0.,
                HurstExponent::new(0.1).unwrap(),
                1.,
                -0.7,
                ForwardVarianceCurve::flat(0.04).unwrap(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn test_simulate_path_fractional_injects_fbm() {
        let process = rough_bergomi();
        let path = FractionalPath {
            time_grid: &TimeGrid::uniform(1., 4).unwrap(),
            process: &process,
            disc: &RoughBergomiEuler::new(),
            initial_state: &[100.],
            currency: Currency::USD,
            fbm_increments: &[0.1, 0.2, 0.3, 0.4],
            fbm_z_index: 1,
            aux: Some((2, &[0.25, -0.25, 0.75, -0.75])),
        };
        let mut state = [0.];
        let mut history = [0.];
        let pv = simulate_path_fractional(
            &mut PhiloxRng::new(42),
            &path,
            &mut Forward::long(0., 1., 4),
            &mut state,
            &mut [0.; 3],
            &mut history,
            None,
        )
        .unwrap();
        // NumPy lognormal transitions conditional on the four supplied levels
        // and coupled Brownian draws. Independent Random123 Philox seed 42.
        assert!((state[0] - 103.13231596122559).abs() < 1e-12);
        assert!((pv - 103.13231596122559).abs() < 1e-12);
        assert!((history[0] - 1.).abs() < 1e-12);
    }

    #[test]
    fn non_finite_external_settlement_is_rejected() {
        // This invalid client exercises the engine's error boundary only.
        // The built-in payoffs reject non-finite amounts before returning.
        #[derive(Clone)]
        struct NonFiniteSettlement;
        impl Payoff for NonFiniteSettlement {
            fn on_event(&mut self, _state: &mut PathState) -> Result<()> {
                Ok(())
            }
            fn value(&self, _currency: Currency) -> Result<finstack_quant_core::money::Money> {
                Err(Error::Validation("invalid settlement".into()))
            }
            fn value_amount(&self, _currency: Currency) -> Result<f64> {
                Ok(f64::INFINITY)
            }
            fn reset(&mut self) {}
        }
        let path = FractionalPath {
            time_grid: &TimeGrid::uniform(1., 1).unwrap(),
            process: &rough_bergomi(),
            disc: &RoughBergomiEuler::new(),
            initial_state: &[100.],
            currency: Currency::USD,
            fbm_increments: &[0.1],
            fbm_z_index: 1,
            aux: Some((2, &[0.25])),
        };
        let error = simulate_path_fractional(
            &mut PhiloxRng::new(42),
            &path,
            &mut NonFiniteSettlement,
            &mut [0.],
            &mut [0.; 3],
            &mut [0.],
            None,
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("non-finite fractional payoff"),
            "{error}"
        );
    }

    #[test]
    fn fractional_injection_cannot_bypass_ordinary_process_correlation() {
        use crate::monte_carlo::discretization::exact::ExactMultiGbm;
        use crate::monte_carlo::process::gbm::{GbmParams, MultiGbmProcess};
        let process = MultiGbmProcess::new(
            vec![GbmParams::new(0.0, 0.0, 0.2).unwrap(); 2],
            Some(vec![1.0, 0.9, 0.9, 1.0]),
        )
        .unwrap();
        let path = FractionalPath {
            time_grid: &TimeGrid::uniform(1.0, 1).unwrap(),
            process: &process,
            disc: &ExactMultiGbm::new(),
            initial_state: &[100.0, 100.0],
            currency: Currency::USD,
            fbm_increments: &[0.25],
            fbm_z_index: 1,
            aux: None,
        };
        let error = simulate_path_fractional(
            &mut PhiloxRng::new(1),
            &path,
            &mut Forward::long(0., 1., 1),
            &mut [0.0; 2],
            &mut [0.0; 2],
            &mut [],
            None,
        )
        .expect_err("ordinary process requires the engine's normal draws");
        assert!(error.to_string().contains("injected noise"));
    }

    #[test]
    fn test_simulate_with_fbm_generator_round_trip() {
        let times = vec![0.0, 0.25, 0.5, 0.75, 1.0];
        let hurst = 0.1;
        let fbm_gen = CholeskyFbm::new(&times, hurst).expect("valid fBM generator");
        let num_steps = fbm_gen.num_steps();

        let process = rough_bergomi();
        let disc = RoughBergomiEuler::new();
        let time_grid = TimeGrid::uniform(1.0, 4).expect("valid grid");
        let mut rng = PhiloxRng::new(99);

        let mut payoff = Forward::long(0., 1., 4);
        let mut state = [0.];
        let mut z = [0.; 3];
        let mut work = [0.];
        let mut fbm_normals = vec![0.0; num_steps];
        let mut fbm_increments = vec![0.0; num_steps];

        // Generate fBM increments then simulate — the pattern callers use
        rng.fill_std_normals(&mut fbm_normals)
            .expect("normal draws");
        fbm_gen.generate(&fbm_normals, &mut fbm_increments);

        // NumPy Cholesky of fractional Gaussian increments, H=.1,
        // using the Random123 Philox4x32-10 stream with seed 99.
        for (actual, expected) in fbm_increments.iter().zip([
            1.5224519844598245,
            -1.011817321837311,
            0.9042762841900682,
            -1.1256553266723508,
        ]) {
            assert!((actual - expected).abs() < 1e-12);
        }
        let path = FractionalPath {
            time_grid: &time_grid,
            process: &process,
            disc: &disc,
            initial_state: &[100.],
            currency: Currency::USD,
            fbm_increments: &fbm_increments,
            fbm_z_index: 1,
            aux: Some((2, &fbm_normals)),
        };
        let pv = simulate_path_fractional(
            &mut rng,
            &path,
            &mut payoff,
            &mut state,
            &mut z,
            &mut work,
            None,
        )
        .expect("simulation should succeed");

        assert!((work[0] - 0.2892556201402314).abs() < 1e-12);
        assert!((state[0] - 67.91018729012384).abs() < 1e-12);
        assert!((pv - 67.91018729012384).abs() < 1e-12);
    }

    #[test]
    fn rough_paths_require_exact_driver_slots_and_a_complete_payoff_schedule() {
        let process = rough_bergomi();
        let disc = RoughBergomiEuler::new();
        let grid = TimeGrid::uniform(1.0, 2).unwrap();
        let run = |fbm_z_index, driver: Option<usize>, step| {
            let draws = [0.0; 2];
            let path = FractionalPath {
                time_grid: &grid,
                process: &process,
                disc: &disc,
                initial_state: &[100.0],
                currency: Currency::USD,
                fbm_increments: &draws,
                fbm_z_index,
                aux: driver.map(|i| (i, draws.as_slice())),
            };
            simulate_path_fractional(
                &mut PhiloxRng::new(1),
                &path,
                &mut European::new(OptionType::Put, 100.0, 1.0, step),
                &mut [0.0],
                &mut [0.0; 3],
                &mut [0.0],
                None,
            )
        };
        assert!((run(1, Some(2), 2).unwrap() - 18.57950829669093).abs() < 1e-12);
        assert!(run(1, Some(2), 3).is_err());
        assert!(run(1, None, 2).is_err());
        assert!(run(1, Some(1), 2).is_err());
        assert!(run(2, Some(1), 2).is_err());
    }

    #[test]
    fn batch_philox_matches_serial_across_chunks_and_odd_even_steps() {
        use crate::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;

        let process = rough_bergomi();
        let mut disc = RoughBergomiEuler::new();
        let num_paths = 135; // > 128 so chunk 1 has a nonzero offset and partial tail.
        let seed = 314_159_u64;
        for num_steps in [5_usize, 6] {
            let grid = TimeGrid::uniform(1.0, num_steps).unwrap();
            disc.prepare(&process, &grid);
            let fbm_gen = RiemannLiouvilleVolterra::new(1.0, num_steps, 0.1).unwrap();
            let batch = FractionalBatch {
                time_grid: &grid,
                process: &process,
                disc: &disc,
                fbm_gen: &fbm_gen,
                initial_state: &[100.0],
                currency: Currency::USD,
                seed,
                num_paths,
            };
            let payoff_template = Forward::long(0.0, 1.0, num_steps);
            let batch_values = simulate_fractional_batch_philox(&batch, &payoff_template).unwrap();
            assert_eq!(batch_values.len(), num_paths);

            let mut rng = PhiloxRng::with_stream(seed, 0);
            let mut fbm_normals = vec![0.0; num_steps * fbm_gen.normals_per_step()];
            let mut fbm_increments = vec![0.0; num_steps];
            let mut driving_normals = vec![0.0; num_steps];
            let mut state = [0.0];
            let mut z = [0.0; 3];
            let mut work = [0.0];
            let mut serial_payoff = Forward::long(0.0, 1.0, num_steps);
            for (path_idx, &got) in batch_values.iter().enumerate() {
                rng.fill_std_normals(&mut fbm_normals).unwrap();
                fbm_gen.generate(&fbm_normals, &mut fbm_increments);
                fbm_gen.driving_normals_into(&fbm_normals, &mut driving_normals);
                let path = FractionalPath {
                    time_grid: &grid,
                    process: &process,
                    disc: &disc,
                    initial_state: &[100.0],
                    currency: Currency::USD,
                    fbm_increments: &fbm_increments,
                    fbm_z_index: 1,
                    aux: Some((2, &driving_normals)),
                };
                let expected = simulate_path_fractional(
                    &mut rng,
                    &path,
                    &mut serial_payoff,
                    &mut state,
                    &mut z,
                    &mut work,
                    None,
                )
                .unwrap();
                assert_eq!(
                    got.to_bits(),
                    expected.to_bits(),
                    "steps={num_steps}, path={path_idx}: batch={got} != serial={expected}"
                );
            }
        }
    }

    #[test]
    fn batch_philox_rejects_mismatched_hurst_dt_paths_and_runtime_uniform_requests() {
        use crate::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;

        #[derive(Clone, Default)]
        struct ResetUniformPayoff {
            armed: bool,
        }

        impl Payoff for ResetUniformPayoff {
            fn reset(&mut self) {
                self.armed = true;
            }
            fn needs_uniform_at(&self, step: usize) -> bool {
                self.armed && step == 1
            }
            fn on_event(&mut self, _state: &mut PathState) -> Result<()> {
                Ok(())
            }
            fn value(&self, currency: Currency) -> Result<finstack_quant_core::money::Money> {
                finstack_quant_core::money::Money::new(0.0, currency)
            }
        }

        let process = rough_bergomi();
        let disc = RoughBergomiEuler::new();
        let grid = TimeGrid::uniform(1.0, 4).unwrap();
        let payoff = Forward::long(0.0, 1.0, 4);

        // Mismatched Hurst exponent (H=0.4 generator vs H=0.1 process).
        let wrong_h = RiemannLiouvilleVolterra::new(1.0, 4, 0.4).unwrap();
        assert!(
            simulate_fractional_batch_philox(
                &FractionalBatch {
                    time_grid: &grid,
                    process: &process,
                    disc: &disc,
                    fbm_gen: &wrong_h,
                    initial_state: &[100.0],
                    currency: Currency::USD,
                    seed: 1,
                    num_paths: 4,
                },
                &payoff,
            )
            .is_err()
        );

        // Short-step dt mismatch (1e-14 vs 5e-13).
        let tiny_grid = TimeGrid::uniform(2e-12, 4).unwrap();
        let tiny_gen = RiemannLiouvilleVolterra::new(4e-14, 4, 0.1).unwrap();
        assert!(
            simulate_fractional_batch_philox(
                &FractionalBatch {
                    time_grid: &tiny_grid,
                    process: &process,
                    disc: &disc,
                    fbm_gen: &tiny_gen,
                    initial_state: &[100.0],
                    currency: Currency::USD,
                    seed: 1,
                    num_paths: 4,
                },
                &payoff,
            )
            .is_err()
        );

        // Path count exceeding MAX_NUM_PATHS.
        let ok_gen = RiemannLiouvilleVolterra::new(1.0, 4, 0.1).unwrap();
        assert!(
            simulate_fractional_batch_philox(
                &FractionalBatch {
                    time_grid: &grid,
                    process: &process,
                    disc: &disc,
                    fbm_gen: &ok_gen,
                    initial_state: &[100.0],
                    currency: Currency::USD,
                    seed: 1,
                    num_paths: super::super::MAX_NUM_PATHS + 1,
                },
                &payoff,
            )
            .is_err()
        );

        // Uniform request enabled only after `reset()`.
        let dynamic_payoff = ResetUniformPayoff::default();
        assert!(
            simulate_fractional_batch_philox(
                &FractionalBatch {
                    time_grid: &grid,
                    process: &process,
                    disc: &disc,
                    fbm_gen: &ok_gen,
                    initial_state: &[100.0],
                    currency: Currency::USD,
                    seed: 1,
                    num_paths: 4,
                },
                &dynamic_payoff,
            )
            .is_err()
        );
    }
}
