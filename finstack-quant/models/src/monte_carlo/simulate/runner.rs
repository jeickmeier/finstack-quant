//! Process/scheme dispatch and path-simulation execution kernels.

use super::spec::*;
use crate::monte_carlo::discretization::cheyette_rough::CheyetteRoughFrozenAmplitude;
use crate::monte_carlo::discretization::euler::{ExactBrownian, LogEuler};
use crate::monte_carlo::discretization::exact::{ExactGbm, ExactMultiGbm};
use crate::monte_carlo::discretization::exact_gbm_dividends::ExactGbmWithDividends;
use crate::monte_carlo::discretization::exact_hw1f::ExactHullWhite1F;
use crate::monte_carlo::discretization::exact_ou::ExactMultiOu;
use crate::monte_carlo::discretization::lmm_predictor_corrector::LmmPredictorCorrector;
use crate::monte_carlo::discretization::qe_cir::QeCir;
use crate::monte_carlo::discretization::qe_heston::QeHeston;
use crate::monte_carlo::discretization::rough_bergomi::RoughBergomiEuler;
use crate::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
use crate::monte_carlo::discretization::schwartz_smith::ExactSchwartzSmith;
use crate::monte_carlo::engine::{
    MAX_CAPTURED_PATHS, McEngine, NoiseHook, build_correlation_factor, fill_shocks,
};
use crate::monte_carlo::process::brownian::{
    BrownianParams, BrownianProcess, MultiBrownianProcess,
};
use crate::monte_carlo::process::cheyette_rough::CheyetteRoughVolProcess;
use crate::monte_carlo::process::cir::{CirPlusPlusProcess, CirProcess};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess, MultiGbmProcess};
use crate::monte_carlo::process::gbm_dividends::GbmWithDividends;
use crate::monte_carlo::process::heston::HestonProcess;
use crate::monte_carlo::process::lmm::LmmProcess;
use crate::monte_carlo::process::local_vol::LocalVolProcess;
use crate::monte_carlo::process::multi_ou::MultiOuProcess;
use crate::monte_carlo::process::ou::HullWhite1FProcess;
use crate::monte_carlo::process::rough_bergomi::RoughBergomiProcess;
use crate::monte_carlo::process::rough_heston::RoughHestonProcess;
use crate::monte_carlo::process::schwartz_smith::SchwartzSmithProcess;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{
    Discretization, ProcessMetadata, StepInterval, StochasticProcess,
};
use finstack_quant_core::{Error, Result};

/// Simulate paths of the process and scheme selected by `spec`.
///
/// # Arguments
///
/// * `spec` - Process, scheme, initial state, time grid, stream count, seed
///   and antithetic flag. Paths are returned in stream order.
///
/// # Returns
///
/// The states at the requested grid times, including time zero. Local-volatility
/// trajectories additionally evolve at each calibrated tenor inside a requested step.
///
/// # Errors
///
/// Returns a validation error when:
///
/// * a process parameter is out of range, or a correlation matrix is not a
///   valid correlation matrix of the process dimension;
/// * the scheme is not available for the process, or WASM parallelism is requested;
/// * `initial_state` has the wrong length, is non-finite, or lies outside the
///   process's state domain (for example a non-positive GBM spot);
/// * the time grid is invalid or crosses an event the scheme cannot integrate;
/// * `num_paths` is outside `1..=100_000`, or the output would exceed
///   64 million stored values;
/// * a simulated state is non-finite.
///
/// # Determinism
///
/// The output is a pure function of `spec`. Serial and parallel execution
/// return identical values because each stream owns its Philox substream.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::monte_carlo::simulate::{
///     simulate_paths, PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec,
/// };
/// use finstack_quant_models::monte_carlo::process::cir::CirParams;
///
/// let spec = PathSimulationSpec {
///     process: ProcessSpec::Cir(CirParams::new(0.5, 0.04, 0.1)?),
///     scheme: SchemeSpec::Qe,
///     initial_state: vec![0.03],
///     time_grid: TimeGridSpec::Uniform { expiry: 2.0, num_steps: 24 },
///     num_paths: 100,
///     seed: 7,
///     antithetic: false,
///     use_parallel: false,
/// };
/// let paths = simulate_paths(&spec)?;
///
/// assert_eq!(paths.times.len(), 25);
/// assert_eq!(paths.factor_names, ["short_rate"]);
/// assert_eq!(paths.values.len(), 100 * 25);
/// assert!(paths.values.iter().all(|rate| *rate >= 0.0));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn simulate_paths(spec: &PathSimulationSpec) -> Result<PathSummary> {
    dispatch(spec, false)
}

/// Build the concrete process and scheme named by `spec` and run them.
pub(super) fn dispatch(spec: &PathSimulationSpec, layout_only: bool) -> Result<PathSummary> {
    let x0 = spec.initial_state.as_slice();
    if cfg!(target_arch = "wasm32") && spec.use_parallel && !layout_only {
        return Err(Error::Validation(
            "parallel path simulation is unavailable on WASM".into(),
        ));
    }
    if spec.scheme != spec.process.scheme() {
        return Err(Error::Validation(format!(
            "scheme '{}' is not available for process '{}'",
            scheme_tag(spec.scheme),
            spec.process.tag()
        )));
    }
    match &spec.process {
        ProcessSpec::Gbm(p) => {
            let process = GbmProcess::new(GbmParams::new(p.r, p.q, p.sigma)?);
            simulate(&process, |_| Ok(ExactGbm::new()), spec, x0, layout_only)
        }
        ProcessSpec::GbmWithDividends { params, dividends } => {
            let process = GbmWithDividends::new(
                GbmParams::new(params.r, params.q, params.sigma)?,
                dividends.clone(),
            )?;
            simulate(
                &process,
                |_| Ok(ExactGbmWithDividends::new()),
                spec,
                x0,
                layout_only,
            )
        }
        ProcessSpec::MultiGbm {
            assets,
            correlation,
            pivot_tolerance,
        } => {
            let assets = assets
                .iter()
                .map(|p| GbmParams::new(p.r, p.q, p.sigma))
                .collect::<Result<Vec<_>>>()?;
            let process = MultiGbmProcess::new(assets, correlation.clone(), *pivot_tolerance)?;
            simulate(
                &process,
                |_| Ok(ExactMultiGbm::new()),
                spec,
                x0,
                layout_only,
            )
        }
        ProcessSpec::Brownian(p) => {
            let process = BrownianProcess::new(BrownianParams::new(p.mu, p.sigma)?);
            simulate(&process, |_| Ok(ExactBrownian), spec, x0, layout_only)
        }
        ProcessSpec::MultiBrownian {
            mus,
            sigmas,
            correlation,
            pivot_tolerance,
        } => {
            let process = MultiBrownianProcess::new(
                mus.clone(),
                sigmas.clone(),
                correlation.clone(),
                *pivot_tolerance,
            )?;
            simulate(&process, |_| Ok(ExactBrownian), spec, x0, layout_only)
        }
        ProcessSpec::MultiOu(p) => {
            p.validate()?;
            let process = MultiOuProcess::new(p.clone());
            simulate(&process, |_| Ok(ExactMultiOu::new()), spec, x0, layout_only)
        }
        ProcessSpec::HullWhite1F(p) => {
            let process = HullWhite1FProcess::new(p.clone());
            simulate(
                &process,
                |_| Ok(ExactHullWhite1F::new()),
                spec,
                x0,
                layout_only,
            )
        }
        ProcessSpec::Cir(p) => {
            let process = CirProcess::new(p.clone());
            simulate(&process, |_| Ok(QeCir::new()), spec, x0, layout_only)
        }
        ProcessSpec::CirPlusPlus {
            params,
            shift_curve,
            shift_times,
        } => {
            let process = CirPlusPlusProcess::new(
                CirProcess::new(params.clone()),
                shift_curve.clone(),
                shift_times.clone(),
            )?;
            let mut summary = simulate(&process, |_| Ok(QeCir::new()), spec, x0, layout_only)?;
            for path in summary.values.chunks_mut(summary.times.len()) {
                for (rate, time) in path.iter_mut().zip(&summary.times) {
                    *rate = process.actual_rate(*rate, *time)?;
                }
            }
            summary.factor_names = vec!["short_rate".to_string()];
            Ok(summary)
        }
        ProcessSpec::Heston(p) => {
            let process = crate::monte_carlo::process::heston::HestonProcessParams::new(
                p.r,
                p.q,
                p.model.get_kappa(),
                p.model.get_theta(),
                p.model.get_vol_of_vol(),
                p.model.get_rho(),
                p.model.get_v0(),
            )
            .map(HestonProcess::new)?;
            let initial = heston_initial_state(spec, p.model.get_v0())?;
            simulate(
                &process,
                |_| Ok(QeHeston::new()),
                spec,
                &initial,
                layout_only,
            )
        }
        ProcessSpec::SchwartzSmith(p) => {
            let [x, y] = *x0 else {
                return Err(Error::Validation(
                    "Schwartz-Smith initial_state needs two coordinates".into(),
                ));
            };
            let process = SchwartzSmithProcess::new(p.clone(), x, y)?;
            simulate(
                &process,
                |_| Ok(ExactSchwartzSmith::new()),
                spec,
                x0,
                layout_only,
            )
        }
        ProcessSpec::LocalVol(p) => {
            let process = LocalVolProcess::new(p.clone())?;
            simulate(&process, |_| Ok(LogEuler), spec, x0, layout_only)
        }
        ProcessSpec::Lmm(p) => {
            p.validate()?;
            let process = LmmProcess::new(p.clone())?;
            if !x0.is_empty() {
                return Err(Error::Validation(
                    "LMM initial_state must be empty, supply initial_forwards once".into(),
                ));
            }
            simulate(
                &process,
                |_| Ok(LmmPredictorCorrector::new()),
                spec,
                &p.initial_forwards,
                layout_only,
            )
        }
        ProcessSpec::RoughBergomi(p) => {
            let process = RoughBergomiProcess::new(p.clone());
            simulate(
                &process,
                |grid| RoughBergomiEuler::new(&process, grid),
                spec,
                x0,
                layout_only,
            )
        }
        ProcessSpec::RoughHeston(p) => {
            p.validate()?;
            let process = RoughHestonProcess::new(p.clone());
            let initial = heston_initial_state(spec, p.model.get_v0())?;
            simulate(
                &process,
                |grid| RoughHestonHybrid::new(grid.get_times(), &process),
                spec,
                &initial,
                layout_only,
            )
        }
        ProcessSpec::CheyetteRough(p) => {
            p.validate()?;
            let process = CheyetteRoughVolProcess::new(p.clone());
            simulate(
                &process,
                |grid| CheyetteRoughFrozenAmplitude::new(&process, grid),
                spec,
                x0,
                layout_only,
            )
        }
    }
}

// Heston process parameters own the opening variance. Only spot is authored here.
pub(super) fn heston_initial_state(spec: &PathSimulationSpec, v0: f64) -> Result<[f64; 2]> {
    let tag = spec.process.tag();
    let [spot] = *spec.initial_state.as_slice() else {
        return Err(Error::Validation(format!(
            "process '{tag}' needs one initial_state value (spot); variance comes from v0"
        )));
    };
    Ok([spot, v0])
}

/// Serialized tag of a scheme, used in error messages.
pub(super) fn scheme_tag(scheme: SchemeSpec) -> &'static str {
    match scheme {
        SchemeSpec::Exact => "exact",
        SchemeSpec::LogEuler => "log_euler",
        SchemeSpec::Qe => "qe",
        SchemeSpec::QeM => "qe_m",
        SchemeSpec::ExactSchwartzSmith => "exact_schwartz_smith",
        SchemeSpec::LmmPredictorCorrector => "lmm_predictor_corrector",
        SchemeSpec::RoughBergomiEuler => "rough_bergomi_euler",
        SchemeSpec::RoughHestonHybrid => "rough_heston_hybrid",
        SchemeSpec::CheyetteRoughFrozenAmplitude => "cheyette_rough_frozen_amplitude",
    }
}

/// Per-worker scratch buffers for one stream (and its antithetic partner).
pub(super) struct Scratch {
    state: Vec<f64>,
    work: Vec<f64>,
    state_anti: Vec<f64>,
    work_anti: Vec<f64>,
    z: Vec<f64>,
    z_raw: Vec<f64>,
}

fn simulate<P, D>(
    process: &P,
    build_scheme: impl FnOnce(&finstack_quant_core::math::time_grid::TimeGrid) -> Result<D>,
    spec: &PathSimulationSpec,
    initial_state: &[f64],
    layout_only: bool,
) -> Result<PathSummary>
where
    P: StochasticProcess + ProcessMetadata,
    D: Discretization<P>,
{
    let dim = process.dim();
    let factor_names = process.metadata().factor_names;
    if dim == 0 || factor_names.len() != dim {
        return Err(Error::Validation(format!(
            "process '{}' reports dimension {dim} but {} factor names",
            spec.process.tag(),
            factor_names.len()
        )));
    }
    process.validate_initial_state(initial_state)?;

    if spec.num_paths == 0 || spec.num_paths > MAX_CAPTURED_PATHS {
        return Err(Error::Validation(format!(
            "num_paths must be in 1..={MAX_CAPTURED_PATHS}, got {}",
            spec.num_paths
        )));
    }
    let legs = if spec.antithetic { 2 } else { 1 };
    let num_simulated_paths = spec.num_paths * legs;
    let num_steps = spec.time_grid.get_num_steps();
    let too_large = || {
        Error::Validation(format!(
            "simulated paths exceed {MAX_STORED_VALUES} stored values"
        ))
    };
    let stride = num_steps.checked_add(1).ok_or_else(too_large)?;
    // Paths plus the shared time-grid storage, bounded before either is
    // allocated.
    num_simulated_paths
        .checked_mul(dim)
        .and_then(|rows| rows.checked_add(3))
        .and_then(|rows| rows.checked_mul(stride))
        .filter(|&values| values <= MAX_STORED_VALUES)
        .ok_or_else(too_large)?;

    let mut capture_grid = spec.time_grid.build()?;
    let mut stride = stride;
    if let ProcessSpec::GbmWithDividends { dividends, .. } = &spec.process
        && matches!(spec.time_grid, TimeGridSpec::Uniform { .. })
    {
        let missing = dividends.iter().map(|(time, _)| *time).filter(|date| {
            capture_grid
                .get_times()
                .binary_search_by(|t| t.total_cmp(date))
                .is_err()
        });
        let count = missing.clone().count();
        if count > 0 {
            stride = stride.checked_add(count).ok_or_else(too_large)?;
            num_simulated_paths
                .checked_mul(dim)
                .and_then(|rows| rows.checked_add(3))
                .and_then(|rows| rows.checked_mul(stride))
                .filter(|&values| values <= MAX_STORED_VALUES)
                .ok_or_else(too_large)?;
            if dividends
                .last()
                .is_some_and(|(time, _)| *time > capture_grid.get_t_max())
            {
                return Err(Error::Validation(
                    "dividend beyond the terminal knot".into(),
                ));
            }
            let mut times = Vec::with_capacity(stride);
            times.extend_from_slice(capture_grid.get_times());
            times.extend(missing);
            times.sort_unstable_by(f64::total_cmp);
            capture_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(times)?;
        }
    }
    let mut integration_grid = None;
    if let ProcessSpec::LocalVol(p) = &spec.process {
        let knots = p.surface.tenor_knots();
        let interior = &knots[..knots.partition_point(|t| *t < capture_grid.get_t_max())];
        let missing = interior.iter().copied().filter(|time| {
            capture_grid
                .get_times()
                .binary_search_by(|knot| knot.total_cmp(time))
                .is_err()
        });
        let count = missing.clone().count();
        if count > 0 {
            let size = stride
                .checked_add(count)
                .filter(|n| *n <= MAX_STORED_VALUES)
                .ok_or_else(too_large)?;
            let mut times = Vec::with_capacity(size);
            times.extend_from_slice(capture_grid.get_times());
            times.extend(missing);
            times.sort_unstable_by(f64::total_cmp);
            integration_grid = Some(finstack_quant_core::math::time_grid::TimeGrid::from_times(
                times,
            )?);
        }
    }
    let time_grid = integration_grid.as_ref().unwrap_or(&capture_grid);
    process.validate_time_grid(time_grid)?;
    let mut scheme = build_scheme(time_grid)?;
    McEngine::validate_scheme_pairing(process, &scheme)?;
    McEngine::check_stepper_budget(
        process,
        &scheme,
        time_grid.get_num_steps(),
        spec.num_paths,
        spec.antithetic,
        spec.use_parallel && !layout_only,
        0,
    )?;
    scheme.validate_grid(process, time_grid)?;
    scheme.prepare(process, time_grid);
    let scheme = &scheme;
    let correlation = build_correlation_factor(process, scheme)?;
    let rng = PhiloxRng::with_stream(spec.seed, 0);

    let path_len = stride * dim;
    let num_factors = process.num_factors();
    let work_size = scheme.work_size(process);
    // Restoration uses the same model admission, event grid, checked
    // opening projection and labels, without consuming any random draws.
    if layout_only {
        return Ok(PathSummary {
            replay: spec.clone(),
            num_paths: spec.num_paths,
            num_simulated_paths,
            dim,
            times: capture_grid.get_times().to_vec(),
            factor_names,
            values: initial_state.to_vec(),
        });
    }
    let new_scratch = || Scratch {
        state: vec![0.0; dim],
        work: vec![0.0; work_size],
        state_anti: vec![0.0; dim * (legs - 1)],
        work_anti: vec![0.0; work_size * (legs - 1)],
        z: vec![0.0; num_factors],
        z_raw: vec![
            0.0;
            if correlation.is_some() {
                num_factors
            } else {
                0
            }
        ],
    };
    let record = |path: &mut [f64],
                  capture: Option<usize>,
                  step: usize,
                  state: &[f64],
                  stream: usize|
     -> Result<()> {
        if let Some(factor) = state.iter().position(|x| !x.is_finite()) {
            return Err(Error::Validation(format!(
                "non-finite {} on stream {stream} at step {step}",
                factor_names[factor]
            )));
        }
        if let Some(idx) = capture {
            path[idx * dim..(idx + 1) * dim].copy_from_slice(state);
        }
        Ok(())
    };
    let dts = time_grid.get_dts();
    let times = time_grid.get_times();
    let capture_times = capture_grid.get_times();
    let direct_capture = integration_grid.is_none();
    // `block` holds the stream's path followed by its antithetic partner.
    let fill = |s: &mut Scratch, (stream, block): (usize, &mut [f64])| -> Result<()> {
        let mut path_rng = rng.substream(stream as u64);
        let (primary, mirrored) = block.split_at_mut(path_len);
        s.state.copy_from_slice(initial_state);
        if !s.work.is_empty() {
            s.work.fill(0.0);
        }
        primary[..dim].copy_from_slice(initial_state);
        if spec.antithetic {
            s.state_anti.copy_from_slice(initial_state);
            if !s.work_anti.is_empty() {
                s.work_anti.fill(0.0);
            }
            mirrored[..dim].copy_from_slice(initial_state);
        }

        let hook = NoiseHook::Correlation(correlation.as_ref());
        let mut next_capture = 1;
        let mut reflected_error = None;
        for (step, &dt) in dts.iter().enumerate() {
            let t = times[step];
            let next_t = times[step + 1];
            let failure = |leg: &str, stage: &str, error: Error| {
                Error::Validation(format!(
                    "group {stream} {leg} leg node {} {stage}: {error}",
                    step + 1
                ))
            };
            fill_shocks(&mut path_rng, &mut s.z, &mut s.z_raw, step, &hook)
                .map_err(|err| failure("primary", "shocks", err))?;

            let interval = StepInterval { index: step, t, dt };
            scheme
                .step_at(interval, process, &mut s.state, &s.z, &mut s.work)
                .map_err(|err| failure("primary", "transition", err))?;
            let capture = if direct_capture {
                Some(step + 1)
            } else {
                (next_t.to_bits() == capture_times[next_capture].to_bits()).then_some(next_capture)
            };
            record(primary, capture, step + 1, &s.state, stream)
                .map_err(|err| failure("primary", "observation", err))?;
            if spec.antithetic && reflected_error.is_none() {
                for z in &mut s.z {
                    *z = -*z;
                }
                reflected_error = scheme
                    .step_at(interval, process, &mut s.state_anti, &s.z, &mut s.work_anti)
                    .map_err(|err| failure("reflected", "transition", err))
                    .and_then(|()| {
                        record(mirrored, capture, step + 1, &s.state_anti, stream)
                            .map_err(|err| failure("reflected", "observation", err))
                    })
                    .err();
            }
            if capture.is_some() {
                next_capture += 1;
            }
        }
        reflected_error.map_or(Ok(()), Err)
    };

    let mut values = Vec::new();
    values
        .try_reserve_exact(num_simulated_paths * path_len)
        .map_err(|_| too_large())?;
    values.resize(num_simulated_paths * path_len, 0.0);
    let block_len = legs * path_len;
    #[cfg(not(target_arch = "wasm32"))]
    if spec.use_parallel {
        use rayon::prelude::*;
        if let Some(error) = values
            .par_chunks_mut(block_len)
            .enumerate()
            .map_init(new_scratch, fill)
            .find_map_first(Result::err)
        {
            return Err(error);
        }
    } else {
        let mut scratch = new_scratch();
        values
            .chunks_mut(block_len)
            .enumerate()
            .try_for_each(|block| fill(&mut scratch, block))?;
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut scratch = new_scratch();
        values
            .chunks_mut(block_len)
            .enumerate()
            .try_for_each(|block| fill(&mut scratch, block))?;
    }

    let times = capture_grid.get_times().to_vec();
    Ok(PathSummary {
        replay: spec.clone(),
        num_paths: spec.num_paths,
        num_simulated_paths,
        dim,
        times,
        factor_names,
        values,
    })
}
