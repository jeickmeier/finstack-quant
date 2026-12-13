//! Exact discretization schemes for processes with analytical solutions.
//!
//! These schemes produce numerically exact transitions (up to floating-point precision)
//! without discretization error.

use super::super::process::gbm::GbmProcess;
use super::super::traits::{
    Discretization, ProportionalDiffusion, StepInterval, StochasticProcess,
};

/// Precomputed exact-GBM step constants for one grid interval.
#[derive(Debug, Clone, Copy)]
struct PreparedGbmStep {
    t: f64,
    dt: f64,
    drift: f64,
    vol_sqrt_dt: f64,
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
    /// Process identity for which `prepared` steps were computed.
    prepared_process_id: Option<u64>,
    /// Per-step constants populated by [`Discretization::prepare`]. Empty until
    /// prepared, in which case `step` computes drift and `σ√Δt` inline.
    prepared: Vec<PreparedGbmStep>,
}

impl ExactGbm {
    pub(in crate::monte_carlo) const STEP_BYTES: usize = size_of::<PreparedGbmStep>();

    /// Create a new exact GBM discretization.
    pub fn new() -> Self {
        Self {
            prepared_process_id: None,
            prepared: Vec::new(),
        }
    }
}

impl Discretization<GbmProcess> for ExactGbm {
    fn scheme_id(&self) -> &'static str {
        "exact_gbm"
    }

    fn prepare(
        &mut self,
        process: &GbmProcess,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        if time_grid.num_steps() == 0 {
            self.prepared.clear();
            self.prepared_process_id = None;
            return;
        }
        let params = process.params();
        let drift_schedule = process.drift_schedule();
        self.prepared = (0..time_grid.num_steps())
            .map(|step| {
                let t = time_grid.time(step);
                let dt = time_grid.dt(step);
                let drift_increment = match drift_schedule {
                    Some(schedule) => schedule.log_drift_increment(t, time_grid.time(step + 1)),
                    None => carry(params.r, params.q, dt),
                };
                PreparedGbmStep {
                    t,
                    dt,
                    drift: drift_increment - half_variance(params.sigma, dt),
                    vol_sqrt_dt: params.sigma * dt.sqrt(),
                }
            })
            .collect();
        self.prepared_process_id = Some(process.instance_id());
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
        if self.prepared_process_id == Some(process.instance_id())
            && let Some(c) = self.prepared.get(interval.index)
            && c.t.to_bits() == interval.t.to_bits()
            && c.dt.to_bits() == interval.dt.to_bits()
        {
            x[0] = gbm_spot(x[0], c.drift + c.vol_sqrt_dt * z[0])?;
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
        let params = process.params();

        // Risk-neutral log-drift increment ∫(r−q) over [t, t+dt]: the
        // time-varying schedule when attached (non-flat curve), else the
        // constant (r−q)·Δt.
        let drift_increment = match process.drift_schedule() {
            Some(schedule) => schedule.log_drift_increment(t, t + dt),
            None => carry(params.r, params.q, dt),
        };

        // Drift component: ∫(r−q) − ½σ²Δt
        let drift = drift_increment - half_variance(params.sigma, dt);
        x[0] = gbm_spot(x[0], drift + params.sigma * dt.sqrt() * z[0])?;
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
    fn prepare(&mut self, process: &P, time_grid: &finstack_quant_core::math::time_grid::TimeGrid) {
        self.prepared = None;
        let Some(process_id) = process.cache_instance_id() else {
            return;
        };
        let dim = process.dim();
        let num_steps = time_grid.num_steps();
        if dim == 0 || num_steps == 0 {
            return;
        }
        let ones = vec![1.0; dim];
        let mut mu = vec![0.0; dim];
        let mut sigma = vec![0.0; dim];
        let mut intervals = Vec::with_capacity(num_steps);
        let mut drift_terms = Vec::with_capacity(num_steps * dim);
        let mut vol_sqrt_dts = Vec::with_capacity(num_steps * dim);

        for step in 0..num_steps {
            let t = time_grid.time(step);
            let dt = time_grid.dt(step);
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
mod tests {
    use super::super::super::process::gbm::{GbmParams, GbmProcess, MultiGbmProcess};
    use super::*;

    #[test]
    fn exact_gbm_integrates_variance_before_rounding_extreme_annual_volatility() {
        use finstack_quant_core::math::time_grid::TimeGrid;
        // The integrated variance is one, although the annual variance overflows.
        let dt = 1e-310;
        let grid = TimeGrid::uniform(dt, 1).unwrap();
        let iv = StepInterval {
            index: 0,
            t: 0.,
            dt,
        };
        let params = GbmParams::new(0., 0., 1e155).unwrap();
        let multi = MultiGbmProcess::new(vec![params.clone()], None).unwrap();
        let single = GbmProcess::new(params);
        let mut one = ExactGbm::new();
        let mut many = ExactMultiGbm::new();
        for prepared in [false, true] {
            if prepared {
                one.prepare(&single, &grid);
                many.prepare(&multi, &grid);
            }
            let mut a = [100.];
            let mut b = a;
            one.step_at(iv, &single, &mut a, &[1.], &mut []).unwrap();
            many.step_at(iv, &multi, &mut b, &[1.], &mut []).unwrap();
            let expected = 100.0 * 0.5_f64.exp();
            for actual in [a[0], b[0]] {
                assert!((actual / expected - 1.).abs() < 1e-14);
            }
        }
        let mut state = [100.];
        assert!(
            one.step(&single, 0., 1., &mut state, &[1.], &mut [])
                .is_err()
        );
        assert_eq!(state, [100.]);
    }

    #[test]
    fn test_exact_gbm_step() {
        let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
        let process = GbmProcess::new(params);
        let disc = ExactGbm::new();

        let mut x = vec![100.0];
        let z = vec![0.0]; // No shock
        let mut work = vec![];

        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // With z=0, should get drift-only evolution
        // S(1) = 100 * exp((0.05 - 0.02 - 0.5*0.2²)*1.0 + 0) = 100 * exp(0.01)
        let expected = 100.0 * (0.01_f64).exp();
        assert!((x[0] - expected).abs() < 1e-10);
    }

    #[test]
    fn test_exact_gbm_with_shock() {
        let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
        let process = GbmProcess::new(params);
        let disc = ExactGbm::new();

        let mut x = vec![100.0];
        let z = vec![1.0]; // +1 std dev shock
        let mut work = vec![];

        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // S(1) = 100 * exp((0.05 - 0.02 - 0.5*0.2²)*1.0 + 0.2*1.0*1.0)
        //      = 100 * exp(0.01 + 0.2) = 100 * exp(0.21)
        let expected = 100.0 * 0.21_f64.exp();
        assert!((x[0] - expected).abs() < 1e-10);
    }

    #[test]
    fn test_exact_gbm_remains_finite_and_positive_for_extreme_shocks() {
        let cases = [
            ("five_sigma_down", 0.20, 0.0, 1.0, 1.0, 1.0, -5.0),
            ("five_sigma_up", -0.05, 0.10, 1.0, 1_000.0, 1.0, 5.0),
            ("tiny_spot_low_vol", -0.02, 0.01, 0.01, 1.0e-12, 0.001, -5.0),
        ];
        let disc = ExactGbm::new();

        for (name, rate, dividend_yield, volatility, spot, dt, shock) in cases {
            let process = GbmProcess::new(
                GbmParams::new(rate, dividend_yield, volatility).expect("valid GBM parameters"),
            );
            let mut state = vec![spot];
            let mut work = vec![];

            disc.step(&process, 0.0, dt, &mut state, &[shock], &mut work)
                .expect("valid simulation step");

            assert!(
                state[0].is_finite() && state[0] > 0.0,
                "{name}: exact GBM produced invalid state {}",
                state[0]
            );
        }
    }

    #[test]
    fn test_exact_gbm_multiple_steps() {
        let params = GbmParams::new(0.05, 0.0, 0.2).unwrap();
        let process = GbmProcess::new(params);
        let disc = ExactGbm::new();

        let mut x = vec![100.0];
        let z_zero = vec![0.0];
        let mut work = vec![];

        // Take 10 steps of 0.1 each
        for _ in 0..10 {
            disc.step(&process, 0.0, 0.1, &mut x, &z_zero, &mut work)
                .expect("valid simulation step");
        }

        // Should equal single step of 1.0
        let mut x_single = vec![100.0];
        disc.step(&process, 0.0, 1.0, &mut x_single, &z_zero, &mut work)
            .expect("valid simulation step");

        assert!((x[0] - x_single[0]).abs() < 1e-10);
    }

    #[test]
    fn exact_gbm_flat_schedule_matches_constant_drift() {
        // A schedule with M(t) = (r-q)*t reproduces the constant-drift step
        // exactly, so flat-curve pricing is unchanged by the schedule path.
        use super::super::super::process::gbm::DriftSchedule;
        use std::sync::Arc;

        let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
        let rq = 0.05 - 0.02;
        let times = vec![0.0, 0.5, 1.0];
        let cum: Vec<f64> = times.iter().map(|t| rq * t).collect();
        let sched = Arc::new(DriftSchedule::new(times, cum).unwrap());

        let constant = GbmProcess::new(params.clone());
        let scheduled = GbmProcess::new(params).with_drift_schedule(sched);
        let disc = ExactGbm::new();

        let z = vec![0.7];
        let mut work = vec![];
        for &(t, dt) in &[(0.0, 0.5), (0.5, 0.5)] {
            let mut xc = vec![100.0];
            let mut xs = vec![100.0];
            disc.step(&constant, t, dt, &mut xc, &z, &mut work)
                .expect("valid simulation step");
            disc.step(&scheduled, t, dt, &mut xs, &z, &mut work)
                .expect("valid simulation step");
            assert!(
                (xc[0] - xs[0]).abs() < 1e-12,
                "flat M(t)=(r-q)t schedule must match constant drift at t={t}"
            );
        }
    }

    #[test]
    fn exact_gbm_front_loaded_schedule_shifts_intermediate_step() {
        // A front-loaded drift schedule (same terminal M, more drift early)
        // lifts the first-step spot above the constant-drift level, while the
        // matched terminal M leaves S(T) unchanged.
        use super::super::super::process::gbm::DriftSchedule;
        use std::sync::Arc;

        let params = GbmParams::new(0.04, 0.0, 0.2).unwrap();
        // Constant: M(1) = 0.04. Front-loaded: same M(1) but 0.03 by t = 0.5.
        let sched =
            Arc::new(DriftSchedule::new(vec![0.0, 0.5, 1.0], vec![0.0, 0.03, 0.04]).unwrap());
        let constant = GbmProcess::new(params.clone());
        let scheduled = GbmProcess::new(params).with_drift_schedule(sched);
        let disc = ExactGbm::new();

        let z = vec![0.0]; // drift-only
        let mut work = vec![];

        let mut xc = vec![100.0];
        let mut xs = vec![100.0];
        disc.step(&constant, 0.0, 0.5, &mut xc, &z, &mut work)
            .expect("valid simulation step");
        disc.step(&scheduled, 0.0, 0.5, &mut xs, &z, &mut work)
            .expect("valid simulation step");
        assert!(
            xs[0] > xc[0],
            "front-loaded schedule must lift the first-step spot: {} vs {}",
            xs[0],
            xc[0]
        );

        disc.step(&constant, 0.5, 0.5, &mut xc, &z, &mut work)
            .expect("valid simulation step");
        disc.step(&scheduled, 0.5, 0.5, &mut xs, &z, &mut work)
            .expect("valid simulation step");
        assert!(
            (xc[0] - xs[0]).abs() < 1e-12,
            "equal terminal M(1) must give equal S(1): {} vs {}",
            xc[0],
            xs[0]
        );
    }

    #[test]
    fn exact_gbm_preserves_representable_spots_for_extreme_growth_factors() {
        use finstack_quant_core::math::time_grid::TimeGrid;
        let grid = TimeGrid::uniform(1.0, 1).unwrap();
        for (spot, rate) in [(1e307_f64, -744.0_f64), (1e-307, 744.0)] {
            let half = (rate * 0.5).exp();
            let expected = spot * half * half;
            let process = GbmProcess::new(GbmParams::new(0.0, -rate, 0.0).unwrap());
            let mut disc = ExactGbm::new();
            let mut direct = [spot];
            disc.step(&process, 0.0, 1.0, &mut direct, &[0.0], &mut [])
                .unwrap();
            let mut prepared = [spot];
            disc.prepare(&process, &grid);
            disc.step_at(
                StepInterval {
                    index: 0,
                    t: 0.0,
                    dt: 1.0,
                },
                &process,
                &mut prepared,
                &[0.0],
                &mut [],
            )
            .unwrap();
            assert!((direct[0] / expected - 1.0).abs() < 1e-13);
            assert_eq!(prepared, direct);
        }
    }

    #[test]
    fn prepared_carry_stops_at_the_stored_endpoint() {
        use super::super::super::process::gbm::DriftSchedule;
        use finstack_quant_core::math::time_grid::TimeGrid;
        let end = 0.29_f64;
        let schedule =
            DriftSchedule::new(vec![0.0, end, end.next_up()], vec![0.0, 0.0, 0.25]).unwrap();
        let process = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.0).unwrap())
            .with_drift_schedule(std::sync::Arc::new(schedule));
        let grid = TimeGrid::from_times(vec![0.0, 0.03, end]).unwrap();
        let mut disc = ExactGbm::new();
        disc.prepare(&process, &grid);
        let mut spot = [100.0];
        disc.step_at(
            StepInterval {
                index: 1,
                t: grid.time(1),
                dt: grid.dt(1),
            },
            &process,
            &mut spot,
            &[0.0],
            &mut [],
        )
        .unwrap();
        assert_eq!(spot[0], 100.0);
    }

    #[test]
    fn exact_gbm_prepared_step_at_matches_inline_bit_for_bit() {
        use super::super::super::process::gbm::DriftSchedule;
        use finstack_quant_core::math::time_grid::TimeGrid;
        use std::sync::Arc;

        let params = GbmParams::new(0.04, 0.01, 0.25).unwrap();
        let sched = Arc::new(
            DriftSchedule::new(vec![0.0, 0.25, 0.7, 1.0], vec![0.0, 0.01, 0.025, 0.03]).unwrap(),
        );
        let process = GbmProcess::new(params).with_drift_schedule(sched);
        let grid = TimeGrid::from_times(vec![0.0, 0.15, 0.25, 0.6, 1.0]).unwrap();

        let inline = ExactGbm::new();
        let mut prepared = ExactGbm::new();
        prepared.prepare(&process, &grid);

        let shocks = [-1.2, 0.4, 2.1, -0.3];
        let mut x_inline = vec![100.0];
        let mut x_prepared = vec![100.0];
        let mut work = vec![];
        for (index, &shock) in shocks.iter().enumerate() {
            let t = grid.time(index);
            let dt = grid.dt(index);
            inline
                .step(&process, t, dt, &mut x_inline, &[shock], &mut work)
                .expect("inline step");
            prepared
                .step_at(
                    StepInterval { index, t, dt },
                    &process,
                    &mut x_prepared,
                    &[shock],
                    &mut work,
                )
                .expect("prepared step");
            assert_eq!(x_prepared[0].to_bits(), x_inline[0].to_bits());
        }

        // Mismatched (t, dt) must fall back to inline computation bit-for-bit.
        let mut x_fallback = vec![100.0];
        let mut x_ref = vec![100.0];
        inline
            .step(&process, 0.2, 0.33, &mut x_ref, &[0.5], &mut work)
            .expect("inline fallback ref");
        prepared
            .step_at(
                StepInterval {
                    index: 0,
                    t: 0.2,
                    dt: 0.33,
                },
                &process,
                &mut x_fallback,
                &[0.5],
                &mut work,
            )
            .expect("prepared fallback");
        assert_eq!(x_fallback[0].to_bits(), x_ref[0].to_bits());
    }

    #[test]
    fn exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache() {
        use super::super::super::process::gbm::DriftSchedule;
        use finstack_quant_core::math::time_grid::TimeGrid;
        use std::sync::Arc;

        let params = GbmParams::new(0.04, 0.01, 0.25).unwrap();
        let sched = Arc::new(
            DriftSchedule::new(vec![0.0, 0.25, 0.7, 1.0], vec![0.0, 0.01, 0.025, 0.03]).unwrap(),
        );
        let process = GbmProcess::new(params).with_drift_schedule(sched);
        let grid = TimeGrid::from_times(vec![0.0, 0.15, 0.25, 0.6, 1.0]).unwrap();

        let inline = ExactGbm::new();
        let mut prepared = ExactGbm::new();
        prepared.prepare(&process, &grid);

        let other = GbmProcess::new(GbmParams::new(0.12, 0.0, 0.65).unwrap());
        let rescheduled = process.clone().with_drift_schedule(Arc::new(
            DriftSchedule::new(vec![0.0, 0.5, 1.0], vec![0.0, 0.09, 0.14]).unwrap(),
        ));
        let iv0 = StepInterval {
            index: 0,
            t: grid.time(0),
            dt: grid.dt(0),
        };
        let mut work = vec![];
        for swapped in [&other, &rescheduled] {
            let mut x_swapped = vec![100.0];
            let mut x_expected = vec![100.0];
            prepared
                .step_at(iv0, swapped, &mut x_swapped, &[0.9], &mut work)
                .expect("swapped process fallback");
            inline
                .step(swapped, iv0.t, iv0.dt, &mut x_expected, &[0.9], &mut work)
                .expect("direct swapped ref");
            assert_eq!(x_swapped[0].to_bits(), x_expected[0].to_bits());
        }

        // Empty-grid prepare clears cached steps and process identity.
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        prepared.prepare(&process, &empty);
        assert!(prepared.prepared.is_empty());
        assert_eq!(prepared.prepared_process_id, None);
    }

    #[test]
    fn test_exact_multi_gbm_preserves_zero_and_evolves_small_positive_state() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.3).unwrap(),
        ];
        let process = MultiGbmProcess::new(params, None).unwrap();
        let disc = ExactMultiGbm::new();

        let small_positive = 1e-300;
        let mut x = vec![0.0, small_positive];
        let z = vec![0.0, 0.0];
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        let expected = small_positive * (-0.025_f64).exp();
        assert_eq!(x[0], 0.0);
        assert!(x[0].is_finite());
        assert!(x[1].is_finite());
        assert!((x[1] - expected).abs() < 1e-312);
    }

    #[test]
    fn exact_multi_gbm_rejects_underflow_of_positive_spot() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.3).unwrap(),
        ];
        let process = MultiGbmProcess::new(params, None).unwrap();
        let disc = ExactMultiGbm::new();

        let smallest_subnormal = f64::from_bits(1);
        let mut x = vec![0.0, smallest_subnormal];
        let z = vec![0.0, -3.0];
        let mut work = vec![0.0; disc.work_size(&process)];

        assert!(
            disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
                .is_err()
        );
        assert_eq!(x, [0.0, smallest_subnormal]);
    }

    #[test]
    fn test_exact_multi_gbm_recovers_mixed_underflow_coefficients() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 1.5).unwrap(),
        ];
        let process = MultiGbmProcess::new(params, None).unwrap();
        let disc = ExactMultiGbm::new();

        let smallest_subnormal = f64::from_bits(1);
        let mut x = vec![0.0, smallest_subnormal];
        let z = vec![0.0, 2.0];
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        let expected = smallest_subnormal * 1.925_f64.exp();
        assert_eq!(x[0], 0.0);
        assert_eq!(x[1], expected);
        assert!(x[1] > smallest_subnormal);
    }

    #[test]
    fn test_exact_multi_gbm_prepared_step_at_and_fallback() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.35).unwrap(),
            GbmParams::new(0.04, 0.01, 0.15).unwrap(),
        ];
        let process = MultiGbmProcess::new(params, None).unwrap();
        let grid =
            finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 12).expect("uniform grid");

        let mut prepared = ExactMultiGbm::new();
        assert_eq!(prepared.work_size(&process), 15);
        prepared.prepare(&process, &grid);
        assert_eq!(prepared.work_size(&process), 0);

        let direct = ExactMultiGbm::new();
        let mut x_prep = [100.0, 50.0, 0.0];
        let mut x_dir = x_prep;
        let mut work_dir = vec![0.0; direct.work_size(&process)];
        for i in 0..grid.num_steps() {
            let z = [0.3, -0.7, 1.1];
            let iv = StepInterval {
                index: i,
                t: grid.time(i),
                dt: grid.dt(i),
            };
            prepared
                .step_at(iv, &process, &mut x_prep, &z, &mut [])
                .expect("prepared multi-gbm step_at");
            direct
                .step(&process, iv.t, iv.dt, &mut x_dir, &z, &mut work_dir)
                .expect("direct multi-gbm step");
            for k in 0..3 {
                assert!((x_prep[k] - x_dir[k]).abs() <= 1e-12 * x_dir[k].abs().max(1.0));
            }
        }

        // Off-grid interval with empty work slice must fall back safely without panicking.
        let mut x_fb = [100.0, 50.0, 75.0];
        let mut x_ref = x_fb;
        prepared
            .step_at(
                StepInterval {
                    index: 0,
                    t: 0.25,
                    dt: 0.33,
                },
                &process,
                &mut x_fb,
                &[0.5, -0.2, 0.8],
                &mut [],
            )
            .expect("fallback with empty work");
        direct
            .step(
                &process,
                0.25,
                0.33,
                &mut x_ref,
                &[0.5, -0.2, 0.8],
                &mut work_dir,
            )
            .expect("direct ref");
        for k in 0..3 {
            assert_eq!(x_fb[k].to_bits(), x_ref[k].to_bits());
        }
    }

    #[test]
    fn test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache() {
        let params = vec![
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            GbmParams::new(0.05, 0.03, 0.35).unwrap(),
            GbmParams::new(0.04, 0.01, 0.15).unwrap(),
        ];
        let process = MultiGbmProcess::new(params, None).unwrap();
        let grid =
            finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 12).expect("uniform grid");
        let direct = ExactMultiGbm::new();
        let mut prepared = ExactMultiGbm::new();
        prepared.prepare(&process, &grid);
        assert_eq!(prepared.work_size(&process), 0);

        // Same-dim, same-grid MultiGbmProcess swap must invalidate cache and match direct step.
        let other_params = vec![
            GbmParams::new(0.15, 0.0, 0.80).unwrap(),
            GbmParams::new(0.01, 0.04, 0.05).unwrap(),
            GbmParams::new(0.09, 0.02, 0.55).unwrap(),
        ];
        let other_process = MultiGbmProcess::new(other_params, None).unwrap();
        assert_eq!(prepared.work_size(&other_process), 15);
        let iv0 = StepInterval {
            index: 0,
            t: grid.time(0),
            dt: grid.dt(0),
        };
        let mut x_swap = [100.0, 50.0, 75.0];
        let mut x_swap_ref = x_swap;
        let mut work_other = vec![0.0; direct.work_size(&other_process)];
        prepared
            .step_at(iv0, &other_process, &mut x_swap, &[1.5, -1.2, 0.6], &mut [])
            .expect("swapped multi-gbm step_at");
        direct
            .step(
                &other_process,
                iv0.t,
                iv0.dt,
                &mut x_swap_ref,
                &[1.5, -1.2, 0.6],
                &mut work_other,
            )
            .expect("direct other ref");
        for k in 0..3 {
            assert_eq!(x_swap[k].to_bits(), x_swap_ref[k].to_bits());
        }

        // Cross-type 1D MultiGbmProcess -> GbmProcess swap must invalidate cache cleanly.
        let one_d_multi =
            MultiGbmProcess::new(vec![GbmParams::new(0.02, 0.0, 0.05).unwrap()], None).unwrap();
        let one_d_gbm = GbmProcess::new(GbmParams::new(0.12, 0.01, 0.60).unwrap());
        let mut cross = ExactMultiGbm::new();
        cross.prepare(&one_d_multi, &grid);
        assert_eq!(cross.work_size(&one_d_multi), 0);
        assert_eq!(cross.work_size(&one_d_gbm), 5);
        let mut x_cross = [100.0];
        let mut x_cross_ref = [100.0];
        let mut work_1d = vec![0.0; 5];
        cross
            .step_at(iv0, &one_d_gbm, &mut x_cross, &[1.3], &mut [])
            .expect("cross-type step_at");
        direct
            .step(
                &one_d_gbm,
                iv0.t,
                iv0.dt,
                &mut x_cross_ref,
                &[1.3],
                &mut work_1d,
            )
            .expect("cross-type direct");
        assert_eq!(x_cross[0].to_bits(), x_cross_ref[0].to_bits());

        // Custom ProportionalDiffusion with default cache_instance_id() == None never caches.
        struct CustomProportional {
            mu: f64,
            sigma: f64,
        }
        impl StochasticProcess for CustomProportional {
            fn dim(&self) -> usize {
                1
            }
            fn drift(&self, _t: f64, x: &[f64], out: &mut [f64]) {
                out[0] = self.mu * x[0];
            }
            fn diffusion(
                &self,
                _t: f64,
                x: &[f64],
                out: &mut [f64],
            ) -> finstack_quant_core::Result<()> {
                out[0] = self.sigma * x[0];
                Ok(())
            }
        }
        impl ProportionalDiffusion for CustomProportional {}

        let custom_a = CustomProportional {
            mu: 0.02,
            sigma: 0.10,
        };
        let custom_b = CustomProportional {
            mu: 0.15,
            sigma: 0.70,
        };
        let mut custom_disc = ExactMultiGbm::new();
        custom_disc.prepare(&custom_a, &grid);
        assert!(custom_disc.prepared.is_none());
        assert_eq!(custom_disc.work_size(&custom_a), 5);
        let mut x_cb = [100.0];
        let mut x_cb_ref = [100.0];
        custom_disc
            .step_at(iv0, &custom_b, &mut x_cb, &[0.9], &mut [])
            .expect("custom fallback");
        direct
            .step(
                &custom_b,
                iv0.t,
                iv0.dt,
                &mut x_cb_ref,
                &[0.9],
                &mut work_1d,
            )
            .expect("custom direct");
        assert_eq!(x_cb[0].to_bits(), x_cb_ref[0].to_bits());

        // Empty-grid prepare must clear ExactMultiGbm's prepared cache.
        let empty = finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![0.0])
            .expect("empty grid");
        prepared.prepare(&process, &empty);
        assert!(prepared.prepared.is_none());
        assert_eq!(prepared.work_size(&process), 15);
    }
}
