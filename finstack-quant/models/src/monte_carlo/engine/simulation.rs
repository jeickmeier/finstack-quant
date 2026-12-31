//! Per-path simulation primitives used by the `McEngine` pricing loops.
//!
//! Plain and captured paths share a single event loop.
//! Paired paths use the same state validation and payoff callbacks on each leg.

use super::pricing::{McEngine, PathInputs, PathScratch};
use crate::capture::{CapturedPath, PathRequest, charge_capacity};
use crate::monte_carlo::traits::settlement_amount;
use crate::monte_carlo::traits::{
    Discretization, PathState, Payoff, PayoffCapture, RandomStream, StepInterval, StochasticProcess,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::linalg::PsdFactor;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use std::sync::atomic::AtomicUsize;

/// Strategy for filling the per-step shock vector `z`.
///
/// - `Correlation` — draw i.i.d. shocks and (optionally) Cholesky-transform
///   them with `factor`. The standard McEngine path loop uses this.
/// - `Replay` — reuse recorded shocks and uniforms, mirrored for a reflected leg.
pub(crate) enum NoiseHook<'a> {
    Correlation(Option<&'a PsdFactor>),
    Replay {
        /// Finite correlated shocks of every step, `z.len()` per step.
        shocks: &'a [f64],
        /// The uniform drawn at each grid node, if one was.
        uniforms: &'a [Option<f64>],
        reflected: bool,
    },
}

impl NoiseHook<'_> {
    /// The uniform of grid node `step`, when the payoff needs one there.
    #[inline]
    fn uniform<R: RandomStream>(
        &self,
        rng: &mut R,
        step: usize,
        needed: bool,
    ) -> Result<Option<f64>> {
        let Self::Replay {
            uniforms,
            reflected,
            ..
        } = self
        else {
            return needed.then(|| rng.next_u01()).transpose();
        };
        let recorded = uniforms.get(step).copied().flatten();
        if needed != recorded.is_some() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "state-dependent uniform demand at node {step}"
            )));
        }
        Ok(recorded.map(|u| if *reflected { 1.0 - u } else { u }))
    }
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
    /// Replay stores the layout within its recorded uniforms.
    pub(crate) uniform_plan: Option<&'a [bool]>,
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

/// Fill `z` with the shocks chosen by `hook` for time step `step`.
#[inline]
pub(crate) fn fill_shocks<R: RandomStream>(
    rng: &mut R,
    z: &mut [f64],
    z_raw: &mut [f64],
    step: usize,
    hook: &NoiseHook<'_>,
) -> Result<()> {
    match hook {
        NoiseHook::Replay {
            shocks, reflected, ..
        } => {
            // Checked when they were recorded.
            let recorded = &shocks[step * z.len()..];
            for (z, &shock) in z.iter_mut().zip(recorded) {
                *z = if *reflected { -shock } else { shock };
            }
            return Ok(());
        }
        NoiseHook::Correlation(Some(cf)) => {
            rng.fill_std_normals(z_raw)?;
            cf.apply(z_raw, z)?;
        }
        NoiseHook::Correlation(None) => rng.fill_std_normals(z)?,
    }
    if z.iter().any(|x| !x.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "non-finite shock at step {step}"
        )));
    }
    Ok(())
}

fn failure(
    leg: &str,
    step: usize,
    stage: &str,
    error: finstack_quant_core::Error,
) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!("{leg} leg node {step} {stage}: {error}"))
}

pub(crate) fn dispatch<P: StochasticProcess, F: Payoff>(
    process: &P,
    raw: &[f64],
    state: &mut PathState,
    payoff: &mut F,
    uniform: Option<f64>,
) -> Result<()> {
    if let Some(index) = raw.iter().position(|x| !x.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "non-finite state coordinate {index} at step {}",
            state.step
        )));
    }
    process.populate_path_state(raw, state)?;
    state.validate_observables()?;
    if let Some(u) = uniform {
        if !(u > 0.0 && u < 1.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "invalid uniform at step {}",
                state.step
            )));
        }
        state.set_uniform_random(u);
    }
    payoff.on_event(state)
}

/// One selected leg. A failed projection is isolated from the payoff and price.
pub(crate) struct Trace<'a> {
    pub(super) request: PathRequest,
    pub(super) settlement_date: Option<time::Date>,
    pub(super) path: CapturedPath,
    pub(super) error: Option<String>,
    discount_factor: f64,
    remaining: &'a AtomicUsize,
}

impl<'a> Trace<'a> {
    pub(super) fn new(
        mut path: CapturedPath,
        request: PathRequest,
        settlement_date: Option<time::Date>,
        discount_factor: f64,
        remaining: &'a AtomicUsize,
        knots: usize,
        dimension: usize,
    ) -> Self {
        let error = request
            .reserve_points(&mut path, remaining, knots, dimension)
            .err()
            .map(|error| error.to_string());
        Self {
            path,
            request,
            settlement_date,
            discount_factor,
            remaining,
            error,
        }
    }

    fn writer(&mut self) -> PayoffCapture<'_> {
        PayoffCapture::new(
            &mut self.path,
            &self.request,
            self.remaining,
            Some(self.discount_factor),
        )
    }

    fn observe<F: Payoff>(
        &mut self,
        node: &PathState,
        raw: &[f64],
        payoff: &F,
        currency: Currency,
        last: bool,
    ) {
        // Continue stepping the pricing process after a call to preserve all
        // random draws, while ending this leg's observations at its own call.
        if self.error.is_some() || payoff.economic_end().is_some_and(|end| node.step > end) {
            return;
        }
        if self.request.states || self.request.payoffs {
            let snapshot = if self.request.payoffs && !last {
                match payoff.snapshot(currency) {
                    Ok(Some(value)) if !value.is_finite() => {
                        self.error =
                            Some(format!("non-finite payoff snapshot at step {}", node.step));
                        return;
                    }
                    Ok(value) => value,
                    Err(error) => {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            } else {
                None
            };
            let state = if self.request.states { raw } else { &[] };
            self.path.point(node.time, state, snapshot);
        }
        if (self.request.events || self.request.cashflows)
            && let Err(error) = payoff.capture(node, currency, &mut self.writer())
        {
            self.error = Some(error.to_string());
        }
    }

    fn settle<F: Payoff>(&mut self, value: Money, payoff: &F, node: &PathState) {
        let amount = value.amount();
        self.path.termination_step = payoff.economic_end().filter(|&end| end < node.step);
        if (self.request.states || self.request.payoffs) && self.error.is_none() {
            let dates = payoff.observation_dates();
            if !dates.is_empty() {
                let length = self.path.times.len();
                if dates.len() != node.step + 1 || dates.len() < length {
                    self.error =
                        Some("cannot retain the supplied observation calendar on this grid".into());
                    return;
                }
                let dates = &dates[..length];
                if charge_capacity(self.remaining, size_of_val(dates)).is_err()
                    || self.path.dates.try_reserve_exact(length).is_err()
                {
                    self.error = Some(
                        "cannot reserve the observation calendar within the capture budget".into(),
                    );
                    return;
                }
                self.path.dates.extend_from_slice(dates);
            }
        }
        if self.request.cashflows && self.error.is_none() {
            let previous = self.path.cashflows.len();
            if let Err(error) =
                payoff.capture_settlement(node.step, node.time, value, &mut self.writer())
            {
                self.error = Some(error.to_string());
                return;
            }
            for payment in self.path.cashflows.iter_mut().skip(previous) {
                payment.discount_factor.get_or_insert(self.discount_factor);
                if let Some(date) = self.settlement_date {
                    payment.payment_date.get_or_insert(date);
                }
            }
        }
        self.path.settlement = Some(value);
        if self.request.payoffs && self.error.is_none() {
            self.path.payoffs.resize(self.path.times.len(), None);
            if let Some(last) = self.path.payoffs.last_mut() {
                *last = Some(amount);
            }
        }
    }
}

/// Shared per-path simulation loop used by [`McEngine::simulate_discounted`].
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
    mut retained: Option<&mut Trace>,
) -> Result<Money>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P>,
    F: Payoff,
{
    let node = run_path_events(rng, path, payoff, buffers, retained.as_deref_mut())?;
    let amount = payoff
        .value(path.currency)
        .map_err(|err| failure("primary", node.step, "settlement", err))?;
    settlement_amount(amount, path.currency)?;
    if let Some(trace) = retained {
        trace.settle(amount, payoff, &node);
    }
    Ok(amount)
}

/// Step one path through every grid node and pass each node to `payoff`.
/// Returns the terminal node; the caller reads the payoff's value.
pub(crate) fn run_path_events<R, P, D, F>(
    rng: &mut R,
    path: &PathLoop<'_, P, D>,
    payoff: &mut F,
    buffers: PathBuffers<'_>,
    mut retained: Option<&mut Trace>,
) -> Result<PathState>
where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P>,
    F: Payoff,
{
    let PathLoop {
        uniform_plan,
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

    let mut node = PathState::new(0, 0.0);
    let (times, dts) = (time_grid.get_times(), time_grid.get_dts());
    for (step, &time) in times.iter().enumerate() {
        node.reset(step, time);
        if step > 0 {
            let index = step - 1;
            let interval = StepInterval {
                index,
                t: times[index],
                dt: dts[index],
            };
            fill_shocks(rng, z, z_raw, index, hook)
                .map_err(|err| failure("primary", step, "shocks", err))?;
            disc.step_at_with_state(interval, *process, state, z, work, &mut node)
                .map_err(|err| failure("primary", step, "transition", err))?;
        }
        let needed = payoff.needs_uniform_at(step);
        if uniform_plan.is_some_and(|plan| plan[step] != needed) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "primary leg node {step}: state-dependent uniform demand"
            )));
        }
        let u = hook
            .uniform(rng, step, needed)
            .map_err(|err| failure("primary", step, "payoff draw", err))?;
        dispatch(*process, state, &mut node, payoff, u)
            .map_err(|err| failure("primary", step, "event", err))?;
        if let Some(path) = retained.as_deref_mut() {
            path.observe(&node, state, payoff, *currency, step == dts.len());
        }
    }
    Ok(node)
}

/// The physical paths of one estimator share the same immutable layout.
fn paired_uniforms<R: RandomStream, F: Payoff>(
    rng: &mut R,
    primary: &F,
    reflected: &F,
    step: usize,
) -> Result<(Option<f64>, Option<f64>)> {
    let first = primary.needs_uniform_at(step);
    let second = reflected.needs_uniform_at(step);
    if first != second {
        return Err(finstack_quant_core::Error::Validation(format!(
            "paired uniform layout differs at node {step}"
        )));
    }
    if !first {
        return Ok((None, None));
    }
    let u = rng.next_u01()?;
    if !(u > 0. && u < 1. && 1. - u > 0. && 1. - u < 1.) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "invalid paired uniform at node {step}"
        )));
    }
    Ok((first.then_some(u), second.then_some(1.0 - u)))
}

impl McEngine {
    /// Simulate both legs of one group and return their undiscounted payoff amounts.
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
        mut primary: Option<&mut Trace>,
        mut reflected: Option<&mut Trace>,
    ) -> Result<(Money, Result<Money>)>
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

        let dts = self.config.time_grid.get_dts();
        let times = self.config.time_grid.get_times();
        state_p.copy_from_slice(initial_state);
        state_a.copy_from_slice(initial_state);
        let mut path_state_p = PathState::new(0, 0.0);
        let mut path_state_a = PathState::new(0, 0.0);
        // Both legs consume one fixed innovation layout. If the reflected
        // path fails, finish the primary path (including its settlement and
        // discount) first so the reported error is ordered by leg then node.
        let mut reflected_error = None;
        let hook = NoiseHook::Correlation(correlation);
        for (step, &time) in times.iter().enumerate() {
            path_state_p.reset(step, time);
            path_state_a.reset(step, time);
            if step > 0 {
                let index = step - 1;
                let interval = StepInterval {
                    index,
                    t: times[index],
                    dt: dts[index],
                };
                fill_shocks(rng, z, z_raw, index, &hook)
                    .map_err(|err| failure("primary", step, "shocks", err))?;
                disc.step_at_with_state(interval, process, state_p, z, work, &mut path_state_p)
                    .map_err(|err| failure("primary", step, "transition", err))?;
                if reflected_error.is_none() {
                    for (za, &zp) in z_anti.iter_mut().zip(z.iter()) {
                        *za = -zp;
                    }
                    reflected_error = disc
                        .step_at_with_state(
                            interval,
                            process,
                            state_a,
                            z_anti,
                            work_anti,
                            &mut path_state_a,
                        )
                        .err()
                        .map(|err| failure("reflected", step, "transition", err));
                }
            }
            let planned = inputs.uniform_plan[step];
            if payoff_p.needs_uniform_at(step) != planned {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "primary leg node {step}: state-dependent uniform demand"
                )));
            }
            if reflected_error.is_none() && payoff_a.needs_uniform_at(step) != planned {
                reflected_error = Some(finstack_quant_core::Error::Validation(format!(
                    "reflected leg node {step}: state-dependent uniform demand"
                )));
            }
            let (u, u_anti) = if reflected_error.is_none() {
                paired_uniforms(rng, payoff_p, payoff_a, step)
            } else {
                hook.uniform(rng, step, planned).map(|u| (u, None))
            }
            .map_err(|err| failure("primary", step, "payoff draw", err))?;
            dispatch(process, state_p, &mut path_state_p, payoff_p, u)
                .map_err(|err| failure("primary", step, "event", err))?;
            let last = step == dts.len();
            if let Some(trace) = primary.as_deref_mut() {
                trace.observe(&path_state_p, state_p, payoff_p, currency, last);
            }
            if reflected_error.is_none() {
                reflected_error = dispatch(process, state_a, &mut path_state_a, payoff_a, u_anti)
                    .err()
                    .map(|err| failure("reflected", step, "event", err));
                if reflected_error.is_none()
                    && let Some(trace) = reflected.as_deref_mut()
                {
                    trace.observe(&path_state_a, state_a, payoff_a, currency, last);
                }
            }
        }
        let v_p = payoff_p
            .value(currency)
            .map_err(|err| failure("primary", dts.len(), "settlement", err))?;
        settlement_amount(v_p, currency)?;
        if let Some(trace) = primary {
            trace.settle(v_p, payoff_p, &path_state_p);
        }
        let v_a = if let Some(error) = reflected_error {
            Err(error)
        } else {
            payoff_a
                .value(currency)
                .and_then(|amount| {
                    settlement_amount(amount, currency)?;
                    if let Some(trace) = reflected {
                        trace.settle(amount, payoff_a, &path_state_a);
                    }
                    Ok(amount)
                })
                .map_err(|err| failure("reflected", dts.len(), "settlement", err))
        };
        Ok((v_p, v_a))
    }
}

#[cfg(test)]
mod tests {
    use super::paired_uniforms;
    use crate::monte_carlo::payoff::barrier::{
        BarrierBridge, BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
    };
    use crate::monte_carlo::payoff::lookback::Lookback;
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::types::OptionType;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use finstack_quant_core::types::BarrierType;

    #[test]
    fn antithetic_legs_require_identical_conditional_uniforms() {
        let grid = TimeGrid::uniform(1., 2).unwrap();
        let barrier = |start_step| {
            BarrierOptionPayoff::new(BarrierOptionParams {
                barrier: 120.,
                strike: 100.,
                notional: 1.,
                rebate: None,
                option_type: OptionType::Call,
                barrier_type: BarrierType::UpAndOut,
                bridge: BarrierBridge::Gbm { sigma: 0.2 },
                time_grid: &grid,
                maturity_step: 2,
                monitoring: BarrierMonitoring::Continuous { start_step },
            })
        };
        let early = barrier(0);
        let late = barrier(1);
        let mut rng = PhiloxRng::with_stream(7, 0);
        // Independent Random123 Philox4x32-10 open uniforms from stream zero.
        // An inactive cell consumes no draws. A shared cell consumes only one.
        assert_eq!(
            paired_uniforms(&mut rng, &late, &early, 0).unwrap(),
            (None, None)
        );
        assert!(paired_uniforms(&mut rng, &late, &early, 1).is_err());
        assert!(paired_uniforms(&mut rng, &early, &late, 1).is_err());
        let first = paired_uniforms(&mut rng, &early, &early, 1).unwrap();
        assert_eq!(first, (Some(0.7501522221031126), Some(0.2498477778968874)));
        assert_eq!(
            paired_uniforms(&mut rng, &early, &late, 2).unwrap().0,
            Some(0.0856578653012815)
        );
        assert_eq!(
            paired_uniforms(&mut rng, &early, &late, 2).unwrap(),
            (Some(0.7952840373401903), Some(0.20471596265980974))
        );
    }

    #[test]
    fn lookback_first_uniform_is_reserved_for_first_bridge() {
        let contract = Lookback::new(OptionType::Call, 100., 1., 4)
            .with_continuous_monitoring(0.2)
            .unwrap();
        let mut rng = PhiloxRng::with_stream(7, 0);
        // First pair on the same independently evaluated Philox stream.
        assert_eq!(
            paired_uniforms(&mut rng, &contract, &contract, 0).unwrap(),
            (None, None)
        );
        assert_eq!(
            paired_uniforms(&mut rng, &contract, &contract, 1).unwrap(),
            (Some(0.7501522221031126), Some(0.2498477778968874))
        );
    }
}
