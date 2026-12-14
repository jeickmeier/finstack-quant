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
#[cfg(test)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::rng::fbm::{CholeskyFbm, FractionalNoiseGenerator};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    #[derive(Debug, Clone)]
    struct TwoFactorSpot;

    impl StochasticProcess for TwoFactorSpot {
        fn requires_injected_noise(&self) -> bool {
            true
        }

        fn dim(&self) -> usize {
            1
        }

        fn num_factors(&self) -> usize {
            2 // z[0] = spot noise, z[1] = fBM slot
        }

        fn drift(&self, _t: f64, _x: &[f64], out: &mut [f64]) {
            out[0] = 0.0;
        }

        fn diffusion(
            &self,
            _t: f64,
            _x: &[f64],
            out: &mut [f64],
        ) -> finstack_quant_core::Result<()> {
            out[0] = 1.0;
            if out.len() > 1 {
                out[1] = 0.0;
            }
            Ok(())
        }

        fn populate_path_state(&self, x: &[f64], state: &mut PathState) {
            state.set(crate::monte_carlo::traits::state_keys::SPOT, x[0]);
        }
    }

    #[derive(Debug, Clone)]
    struct RecordFbmDisc;

    impl Discretization<TwoFactorSpot> for RecordFbmDisc {
        fn step(
            &self,
            _process: &TwoFactorSpot,
            _t: f64,
            _dt: f64,
            x: &mut [f64],
            z: &[f64],
            _work: &mut [f64],
        ) -> finstack_quant_core::Result<()> {
            // Accumulate z[1] (the fBM slot) into x[0]
            x[0] += z[1];
            Ok(())
        }

        fn work_size(&self, _process: &TwoFactorSpot) -> usize {
            0
        }
    }

    #[derive(Debug, Clone, Default)]
    struct TerminalSpotPayoff {
        terminal: f64,
        invalid_settlement: bool,
    }

    impl Payoff for TerminalSpotPayoff {
        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            if let Some(s) = state.spot() {
                self.terminal = s;
            }
            Ok(())
        }

        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            Ok(Money::new(self.terminal, currency).expect("valid money fixture"))
        }

        fn value_amount(&self, currency: Currency) -> Result<f64> {
            if self.invalid_settlement {
                return Ok(f64::INFINITY);
            }
            Ok(self.value(currency)?.amount())
        }

        fn reset(&mut self) {
            self.terminal = 0.0;
        }
    }

    #[test]
    fn test_simulate_path_fractional_injects_fbm() {
        let process = TwoFactorSpot;
        let disc = RecordFbmDisc;
        let time_grid = TimeGrid::uniform(1.0, 4).expect("valid grid");
        let mut rng = PhiloxRng::new(42);

        let fbm_increments = vec![0.1, 0.2, 0.3, 0.4];
        let mut payoff = TerminalSpotPayoff::default();
        let mut state = vec![0.0];
        let mut z = vec![0.0, 0.0];
        let mut work = vec![];

        let path = FractionalPath {
            time_grid: &time_grid,
            process: &process,
            disc: &disc,
            initial_state: &[0.0],
            currency: Currency::USD,
            fbm_increments: &fbm_increments,
            fbm_z_index: 1,
            aux: None,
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

        // The disc accumulates z[1] into x[0], so final = sum of fBM increments
        let expected: f64 = fbm_increments.iter().sum();
        assert!(
            (pv - expected).abs() < 1e-12,
            "Expected {expected}, got {pv}"
        );

        payoff.invalid_settlement = true;
        assert!(
            simulate_path_fractional(
                &mut rng,
                &path,
                &mut payoff,
                &mut state,
                &mut z,
                &mut work,
                None
            )
            .is_err()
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
            &mut TerminalSpotPayoff::default(),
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

        let process = TwoFactorSpot;
        let disc = RecordFbmDisc;
        let time_grid = TimeGrid::uniform(1.0, 4).expect("valid grid");
        let mut rng = PhiloxRng::new(99);

        let mut payoff = TerminalSpotPayoff::default();
        let mut state = vec![0.0];
        let mut z = vec![0.0, 0.0];
        let mut work = vec![];
        let mut fbm_normals = vec![0.0; num_steps];
        let mut fbm_increments = vec![0.0; num_steps];

        // Generate fBM increments then simulate — the pattern callers use
        rng.fill_std_normals(&mut fbm_normals)
            .expect("normal draws");
        fbm_gen.generate(&fbm_normals, &mut fbm_increments);

        let path = FractionalPath {
            time_grid: &time_grid,
            process: &process,
            disc: &disc,
            initial_state: &[0.0],
            currency: Currency::USD,
            fbm_increments: &fbm_increments,
            fbm_z_index: 1,
            aux: None,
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

        // pv should be the sum of correlated fBM increments (finite, non-NaN)
        assert!(pv.is_finite(), "payoff must be finite, got {pv}");
    }

    #[test]
    fn rough_paths_require_exact_driver_slots_and_a_complete_payoff_schedule() {
        use crate::monte_carlo::discretization::rough_bergomi::RoughBergomiEuler;
        use crate::monte_carlo::payoff::vanilla::European;
        use crate::monte_carlo::process::rough_bergomi::{RoughBergomiParams, RoughBergomiProcess};
        use crate::types::OptionType;
        use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
        use finstack_quant_core::math::fractional::HurstExponent;
        let process = RoughBergomiProcess::new(
            RoughBergomiParams::new(
                0.0,
                0.0,
                HurstExponent::new(0.1).unwrap(),
                1.0,
                -0.7,
                ForwardVarianceCurve::flat(0.04).unwrap(),
            )
            .unwrap(),
        );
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
        assert!(run(1, Some(2), 2).is_ok());
        assert!(run(1, Some(2), 3).is_err());
        assert!(run(1, None, 2).is_err());
        assert!(run(1, Some(1), 2).is_err());
        assert!(run(2, Some(1), 2).is_err());
    }
}
