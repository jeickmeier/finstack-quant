//! Finite differences with Common Random Numbers (CRN).
//!
//! Computes Greeks by bump-and-revalue using the same random numbers for base
//! and bumped scenarios. This reduces variance significantly compared with an
//! independent re-run.
//!
//! # CRN invariant
//!
//! CRN here relies on a **splittable, counter-based RNG** whose `split(i)`
//! output depends only on the seed, never on how much of the stream has been
//! consumed. Philox (the default [`crate::monte_carlo::rng::philox::PhiloxRng`]) satisfies
//! this; Sobol explicitly does not. These helpers therefore guard at runtime
//! via [`RandomStream::supports_splitting`] to prevent silent CRN breakage.
//!
//! # Reported standard errors are paired
//!
//! [`finite_diff_delta_from_inputs`] and [`finite_diff_gamma_from_inputs`] simulate every stencil
//! point on the same per-path substream and form the finite difference **per
//! path**:
//!
//! ```text
//! Δ̂ᵢ = (V_up,ᵢ − V_down,ᵢ) / (2h)
//! Γ̂ᵢ = (V_up,ᵢ − 2·V_base,ᵢ + V_down,ᵢ) / h²
//! ```
//!
//! The estimate is the mean of those per-path differences and the reported
//! `stderr` is their sample standard error, so it reflects the strong positive
//! correlation that common random numbers induce between the stencil points.
//! It is typically one to two orders of magnitude below the bound obtained by
//! combining the per-valuation standard errors as if the runs were
//! independent. The paired loop runs serially with a fixed path count;
//! adaptive stopping and path capture are rejected.

use super::super::engine::{McEngine, NoiseHook, fill_shocks};
use crate::monte_carlo::traits::{
    Discretization, PathState, Payoff, RandomStream, StepInterval, StochasticProcess,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::stats::OnlineStats;

const MIN_SPOT_FOR_BUMP: f64 = 1.0e-12;
const MIN_BUMP_AMOUNT: f64 = 1.0e-8;

/// Shared Monte Carlo inputs for finite-difference Greek calculations.
pub struct FiniteDiffInputs<'a, R, P, D, F> {
    /// Monte Carlo engine that controls paths and time steps.
    pub engine: &'a McEngine,
    /// Splittable random stream used for common random numbers.
    pub rng: &'a R,
    /// Stochastic process whose initial state is bumped.
    pub process: &'a P,
    /// Discretization scheme compatible with `process`.
    pub disc: &'a D,
    /// Payoff evaluated on each simulated path.
    pub payoff: &'a F,
    /// Currency tag assigned to simulated payoff amounts.
    pub currency: Currency,
    /// Discount factor from the payoff horizon to valuation.
    pub discount_factor: f64,
}

/// Guard that the supplied RNG supports deterministic splitting, which is a
/// prerequisite for CRN across bump-and-revalue calls.
fn require_splittable_rng<R: RandomStream>(rng: &R, routine: &str) -> Result<()> {
    if !rng.supports_splitting() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{routine} requires an RNG that supports deterministic splitting (e.g. PhiloxRng); \
             the supplied generator reports supports_splitting() = false. Without stream \
             splitting the bumped and base valuations consume different random numbers and CRN \
             variance reduction is lost."
        )));
    }
    Ok(())
}

/// Validate and construct a symmetric central-difference stencil.
///
/// `bump_size` is a positive relative spot bump. The absolute bump retains the
/// historical `1e-8` numerical floor, but the lower state is never clamped:
/// callers receive a validation error when a symmetric stencil would cross the
/// supported positive-spot boundary.
fn validate_central_bump(initial_spot: f64, bump_size: f64) -> Result<(f64, f64, f64, f64)> {
    if !initial_spot.is_finite() || initial_spot <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite-difference initial_spot must be finite and positive, got {initial_spot}"
        )));
    }
    if !bump_size.is_finite() || bump_size <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite-difference bump_size must be finite and positive, got {bump_size}"
        )));
    }

    let h = (initial_spot.abs() * bump_size).max(MIN_BUMP_AMOUNT);
    if !h.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite-difference bump produced a non-finite stencil: initial_spot={initial_spot}, bump_size={bump_size}, h={h}"
        )));
    }
    let down = initial_spot - h;
    let up = initial_spot + h;
    if !up.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite-difference bump produced a non-finite upper state: initial_spot={initial_spot}, bump_size={bump_size}, h={h}"
        )));
    }
    if down < MIN_SPOT_FOR_BUMP {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite-difference central stencil crosses the minimum supported spot {MIN_SPOT_FOR_BUMP:e}: initial_spot={initial_spot}, bump_size={bump_size}, down={down}"
        )));
    }

    Ok((down, initial_spot, up, h))
}

struct ReplayContext<'a, P, D> {
    times: &'a [f64],
    dts: &'a [f64],
    process: &'a P,
    disc: &'a D,
    shocks: &'a [f64],
    uniforms: &'a [f64],
    currency: Currency,
}

struct ReplayScratch<F> {
    payoff: F,
    state: Vec<f64>,
    z_step: Vec<f64>,
    work: Vec<f64>,
    path_state: PathState,
}

/// Replay one pre-recorded shock/uniform sequence on a single leg.
#[inline]
fn replay_single_leg<P, D, F>(
    ctx: &ReplayContext<'_, P, D>,
    initial_state: &[f64],
    negate_shocks: bool,
    scratch: &mut ReplayScratch<F>,
) -> Result<f64>
where
    P: StochasticProcess,
    D: Discretization<P>,
    F: Payoff,
{
    let nf = ctx.process.num_factors();
    let needs_uniform = !ctx.uniforms.is_empty();
    scratch.payoff.reset();
    scratch.state.copy_from_slice(initial_state);
    if !scratch.work.is_empty() {
        scratch.work.fill(0.0);
    }
    scratch.path_state.reset(0, 0.0);
    ctx.process
        .populate_path_state(&scratch.state, &mut scratch.path_state);
    if needs_uniform {
        let u = if negate_shocks {
            1.0 - ctx.uniforms[0]
        } else {
            ctx.uniforms[0]
        };
        scratch.path_state.set_uniform_random(u);
    }
    scratch.payoff.on_event(&mut scratch.path_state)?;

    for (step, (&dt, window)) in ctx.dts.iter().zip(ctx.times.windows(2)).enumerate() {
        let shock_slice = &ctx.shocks[step * nf..(step + 1) * nf];
        let z_for_step: &[f64] = if negate_shocks {
            for (dst, &src) in scratch.z_step.iter_mut().zip(shock_slice.iter()) {
                *dst = -src;
            }
            &scratch.z_step
        } else {
            shock_slice
        };
        ctx.disc.step_at(
            StepInterval {
                index: step,
                t: window[0],
                dt,
            },
            ctx.process,
            &mut scratch.state,
            z_for_step,
            &mut scratch.work,
        )?;
        scratch.path_state.set_step_time(step + 1, window[1]);
        ctx.process
            .populate_path_state(&scratch.state, &mut scratch.path_state);
        if needs_uniform {
            let u = if negate_shocks {
                1.0 - ctx.uniforms[step + 1]
            } else {
                ctx.uniforms[step + 1]
            };
            scratch.path_state.set_uniform_random(u);
        }
        scratch.payoff.on_event(&mut scratch.path_state)?;
    }

    scratch.payoff.value_amount(ctx.currency)
}

/// Run a paired CRN finite-difference loop, drawing each path's shocks and
/// uniforms once and replaying them across all `N` initial-state stencil points,
/// accumulating `combine(&discounted_stencil_values)` directly into `OnlineStats`.
fn paired_stencil_stats<const N: usize, R, P, D, F>(
    inputs: &FiniteDiffInputs<'_, R, P, D, F>,
    initial_states: &[[f64; 1]; N],
    combine: impl Fn(&[f64; N]) -> f64,
) -> Result<(f64, f64)>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    let engine = inputs.engine;
    let rng = inputs.rng;
    let process = inputs.process;
    let disc = inputs.disc;
    let payoff = inputs.payoff;
    let currency = inputs.currency;
    let discount_factor = inputs.discount_factor;

    let cfg = engine.config();
    engine.validate_rng(rng)?;
    McEngine::validate_scheme_pairing(process, disc)?;
    engine.validate_payoff_schedule(payoff)?;
    for state in initial_states {
        engine.validate_runtime(process, state, discount_factor, None)?;
    }
    if cfg.target_ci_half_width.is_some() || cfg.path_capture.enabled {
        return Err(finstack_quant_core::Error::Validation(
            "paired finite-difference Greeks require a fixed path count and disabled path capture"
                .to_string(),
        ));
    }
    let (disc, correlation) = engine.prepare_run(process, disc)?;
    let dim = process.dim();
    let nf = process.num_factors();
    let times = cfg.time_grid.times();
    let dts = cfg.time_grid.dts();
    let num_steps = dts.len();
    let work_size = disc.work_size(process);
    let needs_uniform = payoff.needs_uniform_random();
    let antithetic = cfg.antithetic;

    let mut shock_buf = vec![0.0; num_steps * nf];
    let mut uniform_buf = vec![0.0; if needs_uniform { num_steps + 1 } else { 0 }];
    let mut z_raw = vec![0.0; if correlation.is_some() { nf } else { 0 }];
    let mut scratch = ReplayScratch {
        payoff: payoff.clone(),
        state: vec![0.0; dim],
        z_step: vec![0.0; if antithetic { nf } else { 0 }],
        work: vec![0.0; work_size],
        path_state: PathState::new(0, 0.0),
    };
    let hook = NoiseHook::Correlation(correlation.as_ref());

    let mut stats = OnlineStats::new();
    let mut stencil_values = [0.0_f64; N];

    for path_id in 0..cfg.num_paths {
        let mut path_rng = rng.split(path_id as u64).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "RandomStream reports splitting support but split() returned None for paired \
                 finite-diff Greek"
                    .to_string(),
            )
        })?;

        // Record the full path's correlated shocks and optional uniforms once,
        // in the exact RNG consumption order of `McEngine`.
        if needs_uniform {
            uniform_buf[0] = path_rng.next_u01();
        }
        for step in 0..num_steps {
            fill_shocks(
                &mut path_rng,
                &mut shock_buf[step * nf..(step + 1) * nf],
                &mut z_raw,
                step,
                &hook,
            )?;
            if needs_uniform {
                uniform_buf[step + 1] = path_rng.next_u01();
            }
        }

        let ctx = ReplayContext {
            times,
            dts,
            process,
            disc: &disc,
            shocks: &shock_buf,
            uniforms: &uniform_buf,
            currency,
        };
        for (slot, s0) in stencil_values.iter_mut().zip(initial_states.iter()) {
            let v_p = replay_single_leg(&ctx, s0, false, &mut scratch)?;
            let payoff_value = if antithetic {
                let v_a = replay_single_leg(&ctx, s0, true, &mut scratch)?;
                0.5 * (v_p + v_a)
            } else {
                v_p
            };
            let discounted = payoff_value * discount_factor;
            if !discounted.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "non-finite discounted payoff on path {path_id}: payoff={payoff_value}, discount_factor={discount_factor}"
                )));
            }
            *slot = discounted;
        }
        stats.update(combine(&stencil_values))?;
    }

    Ok((
        stats.get_mean()?.unwrap_or(f64::NAN),
        stats.get_stderr()?.unwrap_or(f64::NAN),
    ))
}

/// Compute delta by central finite differences with common random numbers.
///
/// ```text
/// Δ ≈ (V(S₀+h) − V(S₀−h)) / (2h)
/// ```
///
/// Both stencil points are simulated on the same per-path substream, which
/// requires a splittable RNG (e.g. [`crate::monte_carlo::rng::philox::PhiloxRng`]).
/// The estimate is the mean of the per-path differences
/// `(V_up_i − V_down_i) / 2h` and the reported standard error is their paired
/// sample standard error, which exploits the strong positive correlation
/// introduced by common random numbers.
///
/// Always runs serially (the paired standard error needs a deterministic
/// per-path order); the engine's `use_parallel` flag is not consulted. When
/// antithetic sampling is configured, each paired estimator averages the same
/// two physical paths used by [`McEngine::price`]. Adaptive stopping and path
/// capture are rejected because this helper needs a fixed set of paired
/// observations and returns only the Greek summary.
///
/// # Arguments
///
/// * `inputs` - Shared engine, splittable RNG, process, discretization, payoff,
///   currency, and discount factor used for every paired path valuation.
/// * `initial_spot` - Finite positive base underlying spot level in the
///   payoff's price units. The down-bumped state must remain at least `1e-12`.
/// * `bump_size` - Finite positive relative spot bump, such as `0.01` for one
///   percent. The absolute bump is `max(|S₀| * bump_size, 1e-8)`.
///
/// # Returns
///
/// `(delta, stderr)` in the pricing currency per unit of spot, where `stderr`
/// is the **paired** standard error.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when `initial_spot` or
/// `bump_size` is non-finite or non-positive, the symmetric down-bump is below
/// `1e-12`, the RNG is not splittable, configuration is invalid, or any path
/// simulation fails (e.g., non-finite payoff).
pub fn finite_diff_delta_from_inputs<R, P, D, F>(
    inputs: &FiniteDiffInputs<'_, R, P, D, F>,
    initial_spot: f64,
    bump_size: f64,
) -> Result<(f64, f64)>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    if inputs.process.dim() != 1 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite_diff_delta_from_inputs requires a 1D spot process (process.dim() == 1, got {})",
            inputs.process.dim()
        )));
    }
    require_splittable_rng(inputs.rng, "finite_diff_delta_from_inputs")?;
    let (initial_down, _initial_base, initial_up, h) =
        validate_central_bump(initial_spot, bump_size)?;

    let initial_states = [[initial_up], [initial_down]];
    paired_stencil_stats(inputs, &initial_states, |v| (v[0] - v[1]) / (2.0 * h))
}

/// Compute gamma by a second central difference with common random numbers.
///
/// ```text
/// Γ ≈ (V(S₀+h) − 2·V(S₀) + V(S₀−h)) / h²
/// ```
///
/// The estimate is the mean of the per-path second differences
/// `(V_up_i − 2 V_base_i + V_down_i) / h²` and the reported standard error is
/// their paired sample standard error. Runs serially under the same
/// restrictions as [`finite_diff_delta_from_inputs`].
///
/// # Arguments
///
/// * `inputs` - Shared engine, splittable RNG, process, discretization, payoff,
///   currency, and discount factor used for every paired path valuation.
/// * `initial_spot` - Finite positive base underlying spot level in the
///   payoff's price units. The down-bumped state must remain at least `1e-12`.
/// * `bump_size` - Finite positive relative spot bump, such as `0.01` for one
///   percent. The absolute bump is `max(|S₀| * bump_size, 1e-8)`.
///
/// # Returns
///
/// `(gamma, stderr)` in the pricing currency per squared unit of spot, where
/// `stderr` is the **paired** standard error.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] for the invalid central
/// stencils documented by [`finite_diff_delta_from_inputs`], or when path simulation
/// fails.
pub fn finite_diff_gamma_from_inputs<R, P, D, F>(
    inputs: &FiniteDiffInputs<'_, R, P, D, F>,
    initial_spot: f64,
    bump_size: f64,
) -> Result<(f64, f64)>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    if inputs.process.dim() != 1 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "finite_diff_gamma_from_inputs requires a 1D spot process (process.dim() == 1, got {})",
            inputs.process.dim()
        )));
    }
    require_splittable_rng(inputs.rng, "finite_diff_gamma_from_inputs")?;
    let (initial_down, initial_base, initial_up, h) =
        validate_central_bump(initial_spot, bump_size)?;

    let initial_states = [[initial_up], [initial_base], [initial_down]];
    paired_stencil_stats(inputs, &initial_states, |v| {
        (v[0] - 2.0 * v[1] + v[2]) / (h * h)
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::engine::McEngineConfig;
    use super::*;
    use crate::monte_carlo::discretization::exact::ExactGbm;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::types::OptionType;
    use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
    use finstack_quant_core::math::time_grid::TimeGrid;

    const SPOT: f64 = 100.0;
    const STRIKE: f64 = 100.0;
    const RATE: f64 = 0.05;
    const DIVIDEND_YIELD: f64 = 0.0;
    const VOLATILITY: f64 = 0.2;
    const EXPIRY: f64 = 1.0;

    fn test_engine(num_paths: usize) -> McEngine {
        let time_grid = TimeGrid::uniform(EXPIRY, 1).expect("valid time grid");
        McEngine::new(McEngineConfig {
            num_paths,
            time_grid,
            target_ci_half_width: None,
            use_parallel: false,
            chunk_size: None,
            path_capture: crate::monte_carlo::engine::PathCaptureConfig::default(),
            antithetic: false,
        })
    }

    fn bs_call(spot: f64) -> f64 {
        crate::closed_form::bs_price(&crate::types::OptionMarketParams {
            spot,
            strike: STRIKE,
            rate: RATE,
            dividend_yield: DIVIDEND_YIELD,
            volatility: VOLATILITY,
            time_to_expiry: EXPIRY,
            option_type: crate::types::OptionType::Call,
        })
        .expect("valid Black-Scholes inputs")
    }

    fn deterministic_stencil(bump_size: f64) -> (f64, f64) {
        let (down, base, up, h) =
            validate_central_bump(SPOT, bump_size).expect("valid central stencil");
        let up_value = bs_call(up);
        let base_value = bs_call(base);
        let down_value = bs_call(down);
        (
            (up_value - down_value) / (2.0 * h),
            (up_value - 2.0 * base_value + down_value) / (h * h),
        )
    }

    fn analytic_bs_greeks() -> (f64, f64) {
        let root_t = EXPIRY.sqrt();
        let d1 = ((SPOT / STRIKE).ln()
            + (RATE - DIVIDEND_YIELD + 0.5 * VOLATILITY * VOLATILITY) * EXPIRY)
            / (VOLATILITY * root_t);
        let carry_discount = (-DIVIDEND_YIELD * EXPIRY).exp();
        (
            carry_discount * norm_cdf(d1).expect("valid Gaussian variate"),
            carry_discount * norm_pdf(d1).expect("valid Gaussian variate")
                / (SPOT * VOLATILITY * root_t),
        )
    }

    fn assert_within_reported_error(label: &str, estimate: f64, reference: f64, stderr: f64) {
        assert!(
            stderr.is_finite() && stderr >= 0.0,
            "{label} reported invalid stderr {stderr}"
        );
        let tolerance = 5.0 * stderr + 1e-10 * reference.abs().max(1.0);
        assert!(
            (estimate - reference).abs() <= tolerance,
            "{label} estimate {estimate} differs from reference {reference} by {}, tolerance {tolerance}, stderr {stderr}",
            (estimate - reference).abs()
        );
    }

    fn assert_validation_contains(result: Result<(f64, f64)>, expected: &str) {
        match result {
            Err(finstack_quant_core::Error::Validation(message)) => assert!(
                message.contains(expected),
                "validation message {message:?} did not contain {expected:?}"
            ),
            other => panic!("expected validation error containing {expected:?}, got {other:?}"),
        }
    }

    #[test]
    fn deterministic_central_stencil_converges_to_analytic_greeks() {
        let (analytic_delta, analytic_gamma) = analytic_bs_greeks();
        let mut previous_delta_error = f64::INFINITY;
        let mut previous_gamma_error = f64::INFINITY;

        for bump_size in [0.02, 0.01, 0.005] {
            let (delta, gamma) = deterministic_stencil(bump_size);
            let delta_error = (delta - analytic_delta).abs();
            let gamma_error = (gamma - analytic_gamma).abs();
            assert!(
                delta_error < previous_delta_error,
                "delta error did not decrease at bump {bump_size}: {delta_error} >= {previous_delta_error}"
            );
            assert!(
                gamma_error < previous_gamma_error,
                "gamma error did not decrease at bump {bump_size}: {gamma_error} >= {previous_gamma_error}"
            );
            previous_delta_error = delta_error;
            previous_gamma_error = gamma_error;
        }

        assert!(
            previous_delta_error < 2.5e-5,
            "delta error {previous_delta_error}"
        );
        assert!(
            previous_gamma_error < 7e-7,
            "gamma error {previous_gamma_error}"
        );
    }

    #[test]
    fn monte_carlo_estimators_match_the_black_scholes_stencil() {
        let engine = test_engine(20_000);
        let rng = PhiloxRng::new(42);
        let gbm = GbmProcess::new(
            GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
        );
        let disc = ExactGbm::new();
        let call = European::new(OptionType::Call, STRIKE, EXPIRY, 1);
        let discount_factor = (-RATE * EXPIRY).exp();
        let bump_size = 0.01;
        let (reference_delta, reference_gamma) = deterministic_stencil(bump_size);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            rng: &rng,
            process: &gbm,
            disc: &disc,
            payoff: &call,
            currency: Currency::USD,
            discount_factor,
        };

        let (delta, delta_stderr) =
            finite_diff_delta_from_inputs(&inputs, SPOT, bump_size).expect("paired delta");
        let (gamma, gamma_stderr) =
            finite_diff_gamma_from_inputs(&inputs, SPOT, bump_size).expect("paired gamma");

        assert_within_reported_error("paired delta", delta, reference_delta, delta_stderr);
        assert_within_reported_error("paired gamma", gamma, reference_gamma, gamma_stderr);

        // The paired standard errors must sit below the bound obtained by
        // combining the three valuations' standard errors as if independent.
        let stencil_stderr = |spot: f64| {
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &rng,
                    process: &gbm,
                    disc: &disc,
                    initial_state: &[spot],
                    payoff: &call,
                    currency: Currency::USD,
                    discount_factor,
                })
                .expect("stencil valuation")
                .stderr
        };
        let (down, base, up, h) = validate_central_bump(SPOT, bump_size).expect("stencil");
        let (se_down, se_base, se_up) = (
            stencil_stderr(down),
            stencil_stderr(base),
            stencil_stderr(up),
        );
        let delta_bound = (se_up * se_up + se_down * se_down).sqrt() / (2.0 * h);
        let gamma_bound =
            (se_up * se_up + 4.0 * se_base * se_base + se_down * se_down).sqrt() / (h * h);
        assert!(
            delta_stderr < delta_bound,
            "paired delta stderr {delta_stderr} should be below independence bound {delta_bound}"
        );
        assert!(
            gamma_stderr < gamma_bound,
            "paired gamma stderr {gamma_stderr} should be below independence bound {gamma_bound}"
        );
        assert!(delta > 0.0);
        assert!(gamma > 0.0);
    }

    #[test]
    fn estimators_reject_invalid_or_asymmetric_stencils() {
        let engine = test_engine(8);
        let rng = PhiloxRng::new(42);
        let gbm = GbmProcess::new(
            GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
        );
        let disc = ExactGbm::new();
        let call = European::new(OptionType::Call, STRIKE, EXPIRY, 1);
        let discount_factor = (-RATE * EXPIRY).exp();
        let inputs = FiniteDiffInputs {
            engine: &engine,
            rng: &rng,
            process: &gbm,
            disc: &disc,
            payoff: &call,
            currency: Currency::USD,
            discount_factor,
        };
        let cases = [
            (0.0, 0.01, "initial_spot"),
            (-1.0, 0.01, "initial_spot"),
            (f64::NAN, 0.01, "initial_spot"),
            (f64::INFINITY, 0.01, "initial_spot"),
            (SPOT, 0.0, "bump_size"),
            (SPOT, -0.01, "bump_size"),
            (SPOT, f64::NAN, "bump_size"),
            (SPOT, f64::INFINITY, "bump_size"),
            (f64::MAX, 2.0, "non-finite stencil"),
            (1e-8, 2.0, "central stencil"),
        ];

        for (spot, bump_size, expected) in cases {
            assert_validation_contains(
                finite_diff_delta_from_inputs(&inputs, spot, bump_size),
                expected,
            );
            assert_validation_contains(
                finite_diff_gamma_from_inputs(&inputs, spot, bump_size),
                expected,
            );
        }
    }

    #[test]
    fn paired_greeks_preserve_engine_validation() {
        let rng = PhiloxRng::new(42);
        let gbm =
            crate::monte_carlo::process::gbm::GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY)
                .map(GbmProcess::new)
                .unwrap();
        let disc = ExactGbm::new();
        for (paths, maturity_step, discount_factor, message) in [
            (0, 1, 1.0, "num_paths"),
            (1, 1, 1.0, "num_paths"),
            (8, 2, 1.0, "event at step 2"),
            (8, 1, -1.0, "discount_factor"),
        ] {
            let engine = test_engine(paths);
            let payoff = European::new(OptionType::Call, STRIKE, 1.0, maturity_step);
            let inputs = FiniteDiffInputs {
                engine: &engine,
                rng: &rng,
                process: &gbm,
                disc: &disc,
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor,
            };
            for result in [
                finite_diff_delta_from_inputs(&inputs, SPOT, 0.01),
                finite_diff_gamma_from_inputs(&inputs, SPOT, 0.01),
            ] {
                assert_validation_contains(result, message);
            }
        }
    }

    #[test]
    fn paired_greeks_reject_missing_dedicated_dividend_scheme() {
        use crate::monte_carlo::discretization::euler::EulerMaruyama;
        use crate::monte_carlo::process::gbm_dividends::GbmWithDividends;

        let engine = test_engine(8);
        let rng = PhiloxRng::new(42);
        let process = crate::monte_carlo::process::gbm::GbmParams::new(RATE, 0.0, VOLATILITY)
            .and_then(|params| GbmWithDividends::new(params, vec![]))
            .unwrap();
        let disc = EulerMaruyama::new();
        let payoff = European::new(OptionType::Call, STRIKE, 1.0, 1);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            rng: &rng,
            process: &process,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        assert_validation_contains(
            finite_diff_delta_from_inputs(&inputs, SPOT, 0.01),
            "dedicated discretization",
        );
    }

    #[test]
    fn paired_greeks_honor_the_same_antithetic_estimator_as_engine_prices() {
        let engine = McEngine::new(
            McEngineConfig::uniform(64, EXPIRY, 1)
                .unwrap()
                .parallel(false)
                .antithetic(true),
        );
        let rng = PhiloxRng::new(42);
        let process =
            crate::monte_carlo::process::gbm::GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY)
                .map(GbmProcess::new)
                .unwrap();
        let disc = ExactGbm::new();
        let payoff = European::new(OptionType::Call, STRIKE, 1.0, 1);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            rng: &rng,
            process: &process,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: (-RATE * EXPIRY).exp(),
        };
        // The paired estimates must equal the finite difference of the
        // engine's own antithetic prices at the stencil points.
        let (down, base, up, h) = validate_central_bump(SPOT, 0.01).unwrap();
        let price = |spot: f64| {
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[spot],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: inputs.discount_factor,
                })
                .unwrap()
                .mean
                .amount()
        };
        let (v_down, v_base, v_up) = (price(down), price(base), price(up));
        let delta = (v_up - v_down) / (2.0 * h);
        let gamma = (v_up - 2.0 * v_base + v_down) / (h * h);
        let delta_paired = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01)
            .unwrap()
            .0;
        let gamma_paired = finite_diff_gamma_from_inputs(&inputs, SPOT, 0.01)
            .unwrap()
            .0;
        assert!((delta - delta_paired).abs() < 1e-12);
        assert!((gamma - gamma_paired).abs() < 1e-12);
    }

    #[test]
    fn crn_replay_matches_independent_per_path_engine_bits_across_plain_antithetic_and_barrier() {
        use crate::monte_carlo::engine::{PathInputs, PathScratch};
        use crate::monte_carlo::payoff::barrier::{
            BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
        };
        use finstack_quant_core::types::BarrierType;

        let grid = TimeGrid::uniform(EXPIRY, 12).expect("12-step grid");
        let process = GbmProcess::new(
            GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
        );
        let disc = ExactGbm::new();
        let discount_factor = (-RATE * EXPIRY).exp();
        let bump_size = 0.01;
        let (down, base, up, h) = validate_central_bump(SPOT, bump_size).expect("stencil");
        let rng = PhiloxRng::new(0xC0DE_51DE);

        let barrier_payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: STRIKE,
            barrier: 85.0,
            barrier_type: BarrierType::DownAndOut,
            option_type: OptionType::Call,
            rebate: Some(2.0),
            notional: 1.0,
            maturity_step: 12,
            sigma: VOLATILITY,
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        assert!(barrier_payoff.needs_uniform_random());
        let european_payoff = European::new(OptionType::Call, STRIKE, EXPIRY, 12);

        for antithetic in [false, true] {
            let engine = McEngine::new(McEngineConfig {
                num_paths: 64,
                time_grid: grid.clone(),
                target_ci_half_width: None,
                use_parallel: false,
                chunk_size: None,
                path_capture: crate::monte_carlo::engine::PathCaptureConfig::default(),
                antithetic,
            });
            let (prepared_disc, correlation) = engine
                .prepare_run(&process, &disc)
                .expect("prepare discretization");

            // Check both European (no uniforms) and Continuous Barrier (uniforms + 1 - u antithetic).
            // European check
            let mut ref_delta_eu = OnlineStats::new();
            let mut ref_gamma_eu = OnlineStats::new();
            let base_inputs = PathInputs {
                process: &process,
                disc: &prepared_disc,
                initial_state: &[base],
                correlation: correlation.as_ref(),
                currency: Currency::USD,
                discount_factor,
            };
            let mut scratch = PathScratch::new(base_inputs, &european_payoff, antithetic);
            for path_id in 0..64 {
                let split = rng.split(path_id as u64).expect("split");
                let mut eval = |s0: f64| {
                    let mut r = split.clone();
                    let inp = PathInputs {
                        initial_state: &[s0],
                        ..base_inputs
                    };
                    engine
                        .simulate_discounted(&mut r, inp, &mut scratch, path_id, None)
                        .expect("ref eval")
                };
                let vu = eval(up);
                let vb = eval(base);
                let vd = eval(down);
                ref_delta_eu.update((vu - vd) / (2.0 * h)).unwrap();
                ref_gamma_eu.update((vu - 2.0 * vb + vd) / (h * h)).unwrap();
            }
            let fd_eu = FiniteDiffInputs {
                engine: &engine,
                rng: &rng,
                process: &process,
                disc: &disc,
                payoff: &european_payoff,
                currency: Currency::USD,
                discount_factor,
            };
            let (d_eu, d_eu_se) =
                finite_diff_delta_from_inputs(&fd_eu, SPOT, bump_size).expect("eu delta");
            let (g_eu, g_eu_se) =
                finite_diff_gamma_from_inputs(&fd_eu, SPOT, bump_size).expect("eu gamma");
            assert_eq!(
                d_eu.to_bits(),
                ref_delta_eu.get_mean().unwrap().unwrap().to_bits()
            );
            assert_eq!(
                d_eu_se.to_bits(),
                ref_delta_eu.get_stderr().unwrap().unwrap().to_bits()
            );
            assert_eq!(
                g_eu.to_bits(),
                ref_gamma_eu.get_mean().unwrap().unwrap().to_bits()
            );
            assert_eq!(
                g_eu_se.to_bits(),
                ref_gamma_eu.get_stderr().unwrap().unwrap().to_bits()
            );

            // Continuous Barrier check (exercises uniform recording & antithetic 1 - u replay)
            let mut ref_delta_bar = OnlineStats::new();
            let mut ref_gamma_bar = OnlineStats::new();
            let mut scratch_bar = PathScratch::new(base_inputs, &barrier_payoff, antithetic);
            for path_id in 0..64 {
                let split = rng.split(path_id as u64).expect("split");
                let mut eval = |s0: f64| {
                    let mut r = split.clone();
                    let inp = PathInputs {
                        initial_state: &[s0],
                        ..base_inputs
                    };
                    engine
                        .simulate_discounted(&mut r, inp, &mut scratch_bar, path_id, None)
                        .expect("ref barrier eval")
                };
                let vu = eval(up);
                let vb = eval(base);
                let vd = eval(down);
                ref_delta_bar.update((vu - vd) / (2.0 * h)).unwrap();
                ref_gamma_bar
                    .update((vu - 2.0 * vb + vd) / (h * h))
                    .unwrap();
            }
            let fd_bar = FiniteDiffInputs {
                engine: &engine,
                rng: &rng,
                process: &process,
                disc: &disc,
                payoff: &barrier_payoff,
                currency: Currency::USD,
                discount_factor,
            };
            let (d_bar, d_bar_se) =
                finite_diff_delta_from_inputs(&fd_bar, SPOT, bump_size).expect("bar delta");
            let (g_bar, g_bar_se) =
                finite_diff_gamma_from_inputs(&fd_bar, SPOT, bump_size).expect("bar gamma");
            assert_eq!(
                d_bar.to_bits(),
                ref_delta_bar.get_mean().unwrap().unwrap().to_bits()
            );
            assert_eq!(
                d_bar_se.to_bits(),
                ref_delta_bar.get_stderr().unwrap().unwrap().to_bits()
            );
            assert_eq!(
                g_bar.to_bits(),
                ref_gamma_bar.get_mean().unwrap().unwrap().to_bits()
            );
            assert_eq!(
                g_bar_se.to_bits(),
                ref_gamma_bar.get_stderr().unwrap().unwrap().to_bits()
            );
        }
    }
}
