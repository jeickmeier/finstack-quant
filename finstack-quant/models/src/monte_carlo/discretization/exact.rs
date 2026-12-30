//! Exact discretization schemes for processes with analytical solutions.
//!
//! These schemes produce numerically exact transitions (up to floating-point precision)
//! without discretization error.

use super::super::process::gbm::GbmProcess;
use super::super::traits::{
    Discretization, ProportionalDiffusion, StepInterval, StochasticProcess,
};
use finstack_quant_core::math::time_grid::TimeGrid;

/// Log-drift and volatility of one scalar GBM interval.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GbmStep {
    pub(crate) t: f64,
    pub(crate) dt: f64,
    pub(crate) drift: f64,
    pub(crate) vol_sqrt_dt: f64,
}

impl GbmStep {
    /// Spot at the end of the interval for one standard normal shock.
    #[inline]
    pub(crate) fn next(&self, spot: f64, z: f64) -> finstack_quant_core::Result<f64> {
        gbm_spot(spot, self.drift + self.vol_sqrt_dt * z)
    }
}

/// Scalar GBM steps prepared for one process instance and time grid.
#[derive(Debug, Clone)]
pub(crate) struct GbmSteps {
    process_id: u64,
    steps: Vec<GbmStep>,
}

impl GbmSteps {
    /// Prepare every interval; `step` maps `(t, next grid time, dt)`.
    /// An empty grid prepares nothing.
    pub(crate) fn new(
        process_id: u64,
        grid: &TimeGrid,
        step: impl Fn(f64, f64, f64) -> GbmStep,
    ) -> Option<Self> {
        let steps: Vec<_> = grid
            .get_times()
            .windows(2)
            .zip(grid.get_dts())
            .map(|(pair, &dt)| step(pair[0], pair[1], dt))
            .collect();
        (!steps.is_empty()).then_some(Self { process_id, steps })
    }

    /// The step prepared for exactly this process and interval.
    #[inline]
    pub(crate) fn get(&self, process_id: u64, interval: StepInterval) -> Option<&GbmStep> {
        let step = self.steps.get(interval.index)?;
        (self.process_id == process_id
            && step.t.to_bits() == interval.t.to_bits()
            && step.dt.to_bits() == interval.dt.to_bits())
        .then_some(step)
    }
}

/// Exact GBM discretization using the analytical log-normal solution:
///
/// ```text
/// S_{t+Δt} = S_t exp((∫(r - q) - ½σ²)Δt + σ√Δt Z)
/// ```
///
/// where Z ~ N(0,1) and `∫(r - q)` is the risk-neutral log-drift increment
/// over `[t, t+Δt]`. When the [`GbmProcess`] carries a
/// [`DriftSchedule`](crate::monte_carlo::process::gbm::DriftSchedule) the increment is read
/// from it (a non-flat rate curve); otherwise it is the constant `(r - q)·Δt`.
#[derive(Debug, Clone, Default)]
pub struct ExactGbm {
    /// Steps populated by [`Discretization::prepare`]; `step` computes its own.
    prepared: Option<GbmSteps>,
}

impl ExactGbm {
    pub(in crate::monte_carlo) const STEP_BYTES: usize = size_of::<GbmStep>();

    /// Create a new exact GBM discretization.
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn constants(process: &GbmProcess, t: f64, next: f64, dt: f64) -> GbmStep {
        let params = process.params();
        // Risk-neutral log-drift increment ∫(r−q) over the step: the
        // time-varying schedule when attached (non-flat curve), else the
        // constant (r−q)·Δt.
        let drift_increment = match process.drift_schedule() {
            Some(schedule) => schedule.log_drift_increment(t, next),
            None => carry(params.r, params.q, dt),
        };
        GbmStep {
            t,
            dt,
            drift: drift_increment - half_variance(params.sigma, dt),
            vol_sqrt_dt: params.sigma * dt.sqrt(),
        }
    }
}

impl Discretization<GbmProcess> for ExactGbm {
    fn scheme_id(&self) -> &'static str {
        "exact_gbm"
    }

    fn prepare(&mut self, process: &GbmProcess, time_grid: &TimeGrid) {
        self.prepared = GbmSteps::new(process.instance_id(), time_grid, |t, next, dt| {
            Self::constants(process, t, next, dt)
        });
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &GbmProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if let Some(steps) = &self.prepared
            && let Some(step) = steps.get(process.instance_id(), interval)
        {
            x[0] = step.next(x[0], z[0])?;
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    fn step(
        &self,
        process: &GbmProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        x[0] = Self::constants(process, t, t + dt, dt).next(x[0], z[0])?;
        Ok(())
    }

    fn work_size(&self, _process: &GbmProcess) -> usize {
        0 // No workspace needed
    }
}

/// Only multiply the two rates separately when their difference overflows.
#[inline]
fn carry(r: f64, q: f64, dt: f64) -> f64 {
    let rate = r - q;
    if rate.is_finite() {
        rate * dt
    } else {
        r * dt - q * dt
    }
}

/// Annual variance need not fit when the integrated variance does.
#[inline]
fn half_variance(sigma: f64, dt: f64) -> f64 {
    let annual = 0.5 * sigma * sigma;
    if annual.is_normal() || sigma == 0.0 {
        annual * dt
    } else {
        let amplitude = sigma * dt.sqrt();
        0.5 * amplitude * amplitude
    }
}

/// Keep the original rate-first operation order on flat multiasset,
/// piecewise and dividend-paying steps whenever the annual terms resolve.
#[inline]
pub(crate) fn flat_drift(r: f64, q: f64, sigma: f64, dt: f64) -> f64 {
    let annual = 0.5 * sigma * sigma;
    let net = r - q - annual;
    if net.is_finite() && (annual.is_normal() || sigma == 0.0) {
        net * dt
    } else {
        carry(r, q, dt) - half_variance(sigma, dt)
    }
}

/// Preserve an absorbing zero, but never turn an unresolved transition into one.
#[inline]
pub(crate) fn gbm_spot(spot: f64, log_growth: f64) -> finstack_quant_core::Result<f64> {
    if !log_growth.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "non-finite GBM log return".into(),
        ));
    }
    if spot == 0.0 {
        return Ok(spot);
    }
    let growth = log_growth.exp();
    let next = if growth.is_normal() {
        spot * growth
    } else {
        // Four factors stay normal wherever the final state can be represented.
        let factor = (0.25 * log_growth).exp();
        spot * factor * factor * factor * factor
    };
    if !next.is_finite() || next == 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "GBM spot is outside the representable range".into(),
        ));
    }
    Ok(next)
}

/// Per-step precomputed multi-GBM coefficients for a prepared time grid.
#[derive(Debug, Clone)]
struct PreparedMultiGbm {
    process_id: u64,
    dim: usize,
    /// `(t.to_bits(), dt.to_bits())` per grid interval.
    intervals: Vec<(u64, u64)>,
    /// Flat row-major `[step * dim + asset]`: `(mu_i - 0.5 * sigma_i^2) * dt`.
    drift_terms: Vec<f64>,
    /// Flat row-major `[step * dim + asset]`: `sigma_i * sqrt(dt)`.
    vol_sqrt_dts: Vec<f64>,
}

/// Exact discretization for multi-factor GBM.
///
/// Each factor evolves independently (or with correlation applied upstream).
#[derive(Debug, Clone, Default)]
pub struct ExactMultiGbm {
    prepared: Option<PreparedMultiGbm>,
}

impl ExactMultiGbm {
    /// Create a new exact multi-GBM discretization.
    pub fn new() -> Self {
        Self { prepared: None }
    }
}

struct RateRecoveryContext<'a, P> {
    process: &'a P,
    t: f64,
    probe_state: &'a mut [f64],
    probe_drift: &'a mut [f64],
    probe_diffusion: &'a mut [f64],
}

fn recover_rate_coefficients<P: StochasticProcess>(
    ctx: &mut RateRecoveryContext<'_, P>,
    x: &[f64],
    drift: f64,
    diffusion: f64,
    index: usize,
) -> finstack_quant_core::Result<(f64, f64)> {
    if !x[index].is_subnormal() {
        return Ok((drift / x[index], diffusion / x[index]));
    }

    ctx.probe_state.copy_from_slice(x);
    ctx.probe_state[index] = if x[index].is_sign_negative() {
        -1.0
    } else {
        1.0
    };
    ctx.process.drift(ctx.t, ctx.probe_state, ctx.probe_drift);
    ctx.process
        .diffusion(ctx.t, ctx.probe_state, ctx.probe_diffusion)?;

    Ok((ctx.probe_drift[index], ctx.probe_diffusion[index]))
}

fn step_multi_gbm_with_work<P: StochasticProcess>(
    process: &P,
    t: f64,
    dt: f64,
    x: &mut [f64],
    z: &[f64],
    work: &mut [f64],
) -> finstack_quant_core::Result<()> {
    let dim = process.dim();

    // Work buffer layout: drift, diffusion, probe state, probe drift, probe diffusion.
    let (drift_vec, rest) = work.split_at_mut(dim);
    let (diff_vec, rest) = rest.split_at_mut(dim);
    let (probe_state, rest) = rest.split_at_mut(dim);
    let (probe_drift, probe_diffusion) = rest.split_at_mut(dim);

    process.drift(t, x, drift_vec);
    process.diffusion(t, x, diff_vec)?;
    let mut recovery_ctx = RateRecoveryContext {
        process,
        t,
        probe_state,
        probe_drift,
        probe_diffusion,
    };

    // For diagonal diffusion: S_i(t+dt) = S_i(t) exp((μ_i - ½σ_i²)dt + σ_i√dt Z_i)
    let sqrt_dt = dt.sqrt();
    for i in 0..dim {
        // Zero is an absorbing boundary for multiplicative GBM dynamics, so
        // skip the rate reconstruction that would otherwise evaluate 0 / 0.
        if x[i] == 0.0 {
            continue;
        }

        let (mu, sigma) =
            recover_rate_coefficients(&mut recovery_ctx, x, drift_vec[i], diff_vec[i], i)?;

        let drift_term = flat_drift(mu, 0.0, sigma, dt);
        let diffusion_term = sigma * sqrt_dt * z[i];

        x[i] = gbm_spot(x[i], drift_term + diffusion_term)?;
    }
    Ok(())
}

// The `ProportionalDiffusion` bound is load-bearing: this scheme recovers
// per-asset rate coefficients as `μ/x` and `σ/x` and exponentiates, which is
// exact only when drift and diffusion are proportional to the state. Without
// the bound, any process would compile and silently become a
// frozen-coefficient log scheme.
impl<P> Discretization<P> for ExactMultiGbm
where
    P: StochasticProcess + ProportionalDiffusion,
{
    fn prepare(&mut self, process: &P, time_grid: &TimeGrid) {
        self.prepared = None;
        let Some(process_id) = process.cache_instance_id() else {
            return;
        };
        let dim = process.dim();
        let num_steps = time_grid.get_num_steps();
        if dim == 0 || num_steps == 0 {
            return;
        }
        let ones = vec![1.0; dim];
        let mut mu = vec![0.0; dim];
        let mut sigma = vec![0.0; dim];
        let mut intervals = Vec::with_capacity(num_steps);
        let mut drift_terms = Vec::with_capacity(num_steps * dim);
        let mut vol_sqrt_dts = Vec::with_capacity(num_steps * dim);

        for (&t, &dt) in time_grid.get_times().iter().zip(time_grid.get_dts()) {
            let sqrt_dt = dt.sqrt();
            process.drift(t, &ones, &mut mu);
            if process.diffusion(t, &ones, &mut sigma).is_err() {
                return;
            }
            if !mu.iter().all(|v| v.is_finite()) || !sigma.iter().all(|v| v.is_finite()) {
                return;
            }
            intervals.push((t.to_bits(), dt.to_bits()));
            for i in 0..dim {
                drift_terms.push(flat_drift(mu[i], 0.0, sigma[i], dt));
                vol_sqrt_dts.push(sigma[i] * sqrt_dt);
            }
        }
        self.prepared = Some(PreparedMultiGbm {
            process_id,
            dim,
            intervals,
            drift_terms,
            vol_sqrt_dts,
        });
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &P,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if let Some(prep) = &self.prepared
            && process.cache_instance_id() == Some(prep.process_id)
            && prep.dim == process.dim()
            && x.len() >= prep.dim
            && z.len() >= prep.dim
            && let Some(&(t_bits, dt_bits)) = prep.intervals.get(interval.index)
            && t_bits == interval.t.to_bits()
            && dt_bits == interval.dt.to_bits()
        {
            let dim = prep.dim;
            let offset = interval.index * dim;
            let drifts = &prep.drift_terms[offset..offset + dim];
            let vols = &prep.vol_sqrt_dts[offset..offset + dim];
            for i in 0..dim {
                if x[i] == 0.0 {
                    continue;
                }
                x[i] = gbm_spot(x[i], drifts[i] + vols[i] * z[i])?;
            }
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    fn step(
        &self,
        process: &P,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let req = 5 * process.dim();
        if work.len() < req {
            let mut fallback = vec![0.0; req];
            return step_multi_gbm_with_work(process, t, dt, x, z, &mut fallback);
        }
        step_multi_gbm_with_work(process, t, dt, x, z, work)
    }

    fn work_size(&self, process: &P) -> usize {
        if self.prepared.as_ref().is_some_and(|p| {
            process.cache_instance_id() == Some(p.process_id) && p.dim == process.dim()
        }) {
            0
        } else {
            5 * process.dim() // drift + diffusion + subnormal probe buffers
        }
    }
}

#[cfg(test)]
#[path = "tests/exact.rs"]
mod tests;
