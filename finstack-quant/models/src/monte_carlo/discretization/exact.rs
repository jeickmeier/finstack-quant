//! Exact discretization schemes for processes with analytical solutions.
//!
//! These schemes produce numerically exact transitions (up to floating-point precision)
//! without discretization error.

use super::super::process::gbm::{GbmProcess, MultiGbmProcess};
use super::super::traits::{Discretization, StepInterval, StochasticProcess};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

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
        step: impl Fn(f64, f64, f64) -> Result<GbmStep>,
    ) -> Option<Self> {
        let steps: Vec<_> = grid
            .get_times()
            .windows(2)
            .zip(grid.get_dts())
            .map(|(pair, &dt)| step(pair[0], pair[1], dt))
            .collect::<Result<_>>()
            .ok()?;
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
/// S_{t+Δt} = S_t exp(∫(r - q)du - ½σ²Δt + σ√Δt Z)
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
    fn constants(process: &GbmProcess, t: f64, next: f64, dt: f64) -> Result<GbmStep> {
        let params = process.params();
        // Risk-neutral log-drift increment ∫(r−q) over the step: the
        // time-varying schedule when attached (non-flat curve), else the
        // constant (r−q)·Δt.
        let drift = match process.drift_schedule() {
            Some(schedule) => {
                schedule.log_drift_increment(t, next)? - half_variance(params.sigma, dt)
            }
            None => flat_drift(params.r, params.q, params.sigma, dt),
        };
        Ok(GbmStep {
            t,
            dt,
            drift,
            vol_sqrt_dt: params.sigma * dt.sqrt(),
        })
    }
}

impl Discretization<GbmProcess> for ExactGbm {
    fn preparation_bytes(&self, _process: &GbmProcess, steps: usize) -> usize {
        steps.saturating_mul(Self::STEP_BYTES)
    }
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
        super::euler::validate_step(1, interval.t, interval.dt, x, z)?;
        process.validate_initial_domain(x)?;
        if let Some(steps) = &self.prepared
            && let Some(step) = steps.get(process.instance_id(), interval)
        {
            x[0] = if process.drift_schedule().is_none() && !step.drift.is_finite() {
                let p = process.params();
                flat_spot(x[0], p.r, p.q, p.sigma, interval.dt, z[0])?
            } else {
                step.next(x[0], z[0])?
            };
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
        super::euler::validate_step(1, t, dt, x, z)?;
        process.validate_initial_domain(x)?;
        let p = process.params();
        x[0] = if process.drift_schedule().is_none() {
            flat_spot(x[0], p.r, p.q, p.sigma, dt, z[0])?
        } else {
            Self::constants(process, t, t + dt, dt)?.next(x[0], z[0])?
        };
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

pub(crate) fn flat_spot(spot: f64, r: f64, q: f64, sigma: f64, dt: f64, z: f64) -> Result<f64> {
    if !spot.is_finite() || spot <= 0. || !sigma.is_finite() || sigma < 0. {
        return Err(Error::Validation(
            "GBM requires positive spot and nonnegative finite volatility".into(),
        ));
    }
    let growth = flat_drift(r, q, sigma, dt) + sigma * dt.sqrt() * z;
    if growth.is_finite() {
        return gbm_spot(spot, growth);
    }
    use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
    let h = Scale::new(dt);
    let vol = Scale::new(sigma);
    let exponent = scaled_float_sum([
        Scale::new(r).mul_scaled(h),
        Scale::new(-q).mul_scaled(h),
        vol.mul_scaled(vol)
            .mul_scaled(h)
            .mul_scaled(Scale::new(-0.5)),
        vol.mul_scaled(h.sqrt()?).mul_scaled(Scale::new(z)),
    ])?
    .to_f64()?;
    gbm_spot(spot, exponent)
}

impl Discretization<MultiGbmProcess> for ExactMultiGbm {
    fn preparation_bytes(&self, process: &MultiGbmProcess, steps: usize) -> usize {
        steps
            .saturating_mul(process.dim().saturating_add(1))
            .saturating_mul(2 * size_of::<f64>())
    }
    fn scheme_id(&self) -> &'static str {
        "exact_multi_gbm"
    }
    fn prepare(&mut self, process: &MultiGbmProcess, grid: &TimeGrid) {
        let dim = process.dim();
        self.prepared = None;
        let Some(len) = dim.checked_mul(grid.get_num_steps()).filter(|&n| n != 0) else {
            return;
        };
        let mut drift_terms = Vec::with_capacity(len);
        let mut vol_sqrt_dts = Vec::with_capacity(len);
        let mut intervals = Vec::with_capacity(grid.get_num_steps());
        for w in grid.get_times().windows(2) {
            let dt = w[1] - w[0];
            intervals.push((w[0].to_bits(), dt.to_bits()));
            for i in 0..dim {
                let p = process.asset_params(i);
                drift_terms.push(flat_drift(p.r, p.q, p.sigma, dt));
                vol_sqrt_dts.push(p.sigma * dt.sqrt());
            }
        }
        self.prepared = Some(PreparedMultiGbm {
            process_id: process.instance_id(),
            dim,
            intervals,
            drift_terms,
            vol_sqrt_dts,
        });
    }
    fn step_at(
        &self,
        iv: StepInterval,
        p: &MultiGbmProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        let Some(prep) = self.prepared.as_ref().filter(|prep| {
            prep.process_id == p.instance_id()
                && prep.intervals.get(iv.index) == Some(&(iv.t.to_bits(), iv.dt.to_bits()))
        }) else {
            return self.step(p, iv.t, iv.dt, x, z, work);
        };
        super::euler::validate_step(prep.dim, iv.t, iv.dt, x, z)?;
        p.validate_initial_domain(x)?;
        let mut scratch;
        let candidate = if work.len() >= prep.dim {
            &mut work[..prep.dim]
        } else {
            scratch = vec![0.; prep.dim];
            &mut scratch
        };
        for i in 0..prep.dim {
            let k = iv.index * prep.dim + i;
            let growth = prep.drift_terms[k] + prep.vol_sqrt_dts[k] * z[i];
            candidate[i] = if growth.is_finite() {
                gbm_spot(x[i], growth)?
            } else {
                let a = p.asset_params(i);
                flat_spot(x[i], a.r, a.q, a.sigma, iv.dt, z[i])?
            };
        }
        x.copy_from_slice(candidate);
        Ok(())
    }
    fn step(
        &self,
        p: &MultiGbmProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        super::euler::validate_step(p.dim(), t, dt, x, z)?;
        p.validate_initial_domain(x)?;
        let mut scratch;
        let candidate = if work.len() >= p.dim() {
            &mut work[..p.dim()]
        } else {
            scratch = vec![0.; p.dim()];
            &mut scratch
        };
        for i in 0..p.dim() {
            let a = p.asset_params(i);
            candidate[i] = flat_spot(x[i], a.r, a.q, a.sigma, dt, z[i])?;
        }
        x.copy_from_slice(candidate);
        Ok(())
    }
    fn work_size(&self, p: &MultiGbmProcess) -> usize {
        p.dim()
    }
}

#[cfg(test)]
#[path = "tests/exact.rs"]
mod tests;
