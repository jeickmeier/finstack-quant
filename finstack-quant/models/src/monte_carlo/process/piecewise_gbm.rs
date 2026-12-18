//! Piecewise-constant GBM process and forward-vol/rate bootstrap shared by the
//! equity path-dependent Monte Carlo pricers (cliquet, autocallable).
//!
//! A single flat-volatility GBM misprices path-dependent equity payoffs whose
//! value depends on the volatility *term structure* — e.g. an autocallable's
//! knock-in put or a cliquet's per-period returns. This module bootstraps a
//! piecewise-constant forward volatility and forward (short) rate over the
//! product's observation/reset schedule from the discount curve and vol surface,
//! following a calendar-arbitrage-free total-variance bootstrap.
//!
//! Captured process parameters retain every interval under zero-based
//! `interval_end_{i}` (model years), `r_{i}` and `q_{i}` (annual decimal
//! rates), and `sigma_{i}` (annualized decimal volatility) keys.

use crate::monte_carlo::discretization::exact::{flat_drift, gbm_spot};
use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::monte_carlo::traits::{Discretization, StepInterval, StochasticProcess};
use finstack_quant_core::{Error, Result};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PROCESS_ID: AtomicU64 = AtomicU64::new(1);

/// Piecewise-constant GBM process.
///
/// The forward rate, dividend yield, and volatility are constant within each
/// interval `[times[i-1], times[i])` (with `times[-1] = 0`). This captures a
/// term structure of rates and volatility between observation/reset dates that
/// a single-parameter [`GbmProcess`](crate::monte_carlo::process::gbm::GbmProcess) cannot.
#[derive(Debug, Clone)]
pub struct PiecewiseGbmProcess {
    id: u64,
    /// Interval end times (years from valuation), sorted ascending.
    times: Vec<f64>,
    /// Risk-free (forward) rate per interval.
    rs: Vec<f64>,
    /// Dividend yield per interval.
    qs: Vec<f64>,
    /// Volatility per interval.
    sigmas: Vec<f64>,
}

impl PiecewiseGbmProcess {
    /// Index of the interval whose parameters apply at time `t`.
    ///
    /// Intervals are half-open `[times[i-1], times[i])`, so an exact boundary
    /// hit `t == times[k]` belongs to the interval *starting* at `times[k]`
    /// (index `k+1`), not the one ending there. `partition_point(time <= t)`
    /// returns the first index with `times[idx] > t`, which is exactly that
    /// interval; the clamp keeps `t` at/after the final boundary in the last
    /// interval (flat extrapolation).
    #[inline]
    fn interval(&self, t: f64) -> usize {
        let idx = self.times.partition_point(|&time| time <= t);
        idx.min(self.times.len() - 1)
    }
}

impl StochasticProcess for PiecewiseGbmProcess {
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn validate_time_grid(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> Result<()> {
        for &knot in &self.times[..self.times.len() - 1] {
            if knot < grid.t_max()
                && grid
                    .times()
                    .binary_search_by(|t| t.total_cmp(&knot))
                    .is_err()
            {
                return Err(Error::Validation(format!(
                    "piecewise GBM grid is missing coefficient change at {knot}"
                )));
            }
        }
        Ok(())
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) {
        let idx = self.interval(t);
        // μ(S) = (r - q) S
        out[0] = (self.rs[idx] - self.qs[idx]) * x[0];
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let idx = self.interval(t);
        // σ(S) = σ S
        out[0] = self.sigmas[idx] * x[0];
        Ok(())
    }
}

impl ProcessMetadata for PiecewiseGbmProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("PiecewiseGBM");
        for (i, &end) in self.times.iter().enumerate() {
            params.add_param(format!("interval_end_{i}"), end);
            params.add_param(format!("r_{i}"), self.rs[i]);
            params.add_param(format!("q_{i}"), self.qs[i]);
            params.add_param(format!("sigma_{i}"), self.sigmas[i]);
        }
        params.with_factors(vec!["spot".to_string()])
    }
}

/// Precomputed exact-step constants for one piecewise-GBM grid interval.
#[derive(Debug, Clone, Copy)]
struct PreparedPiecewiseGbmStep {
    t: f64,
    dt: f64,
    drift: f64,
    vol_sqrt_dt: f64,
}

/// Exact (log-Euler) discretization for [`PiecewiseGbmProcess`].
///
/// Within an interval the GBM step is exact:
/// `S(t+dt) = S(t)·exp((r − q − ½σ²)·dt + σ·√dt·Z)`.
#[derive(Debug, Clone, Default)]
pub struct PiecewiseExactGbm {
    process_id: Option<u64>,
    prepared: Vec<PreparedPiecewiseGbmStep>,
}

impl PiecewiseExactGbm {
    /// Create the exact per-interval log-Euler stepper.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Discretization<PiecewiseGbmProcess> for PiecewiseExactGbm {
    fn prepare(
        &mut self,
        process: &PiecewiseGbmProcess,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        self.prepared.clear();
        self.process_id = None;
        if process.validate_time_grid(time_grid).is_err() {
            return;
        }
        self.process_id = Some(process.id);
        self.prepared = (0..time_grid.num_steps())
            .map(|step| {
                let t = time_grid.time(step);
                let dt = time_grid.dt(step);
                let idx = process.interval(t);
                let r = process.rs[idx];
                let q = process.qs[idx];
                let sigma = process.sigmas[idx];
                PreparedPiecewiseGbmStep {
                    t,
                    dt,
                    drift: flat_drift(r, q, sigma, dt),
                    vol_sqrt_dt: sigma * dt.sqrt(),
                }
            })
            .collect();
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &PiecewiseGbmProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if self.process_id == Some(process.id)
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
        process: &PiecewiseGbmProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let idx = process.interval(t);
        if idx + 1 < process.times.len() && dt > process.times[idx] - t {
            return Err(Error::Validation(
                "piecewise GBM step crosses a coefficient change".into(),
            ));
        }
        let r = process.rs[idx];
        let q = process.qs[idx];
        let sigma = process.sigmas[idx];

        let drift = flat_drift(r, q, sigma, dt);
        x[0] = gbm_spot(x[0], drift + sigma * dt.sqrt() * z[0])?;
        Ok(())
    }

    fn work_size(&self, _process: &PiecewiseGbmProcess) -> usize {
        0
    }
}

/// One checkpoint of the forward bootstrap: a model time and the discount
/// factor from the valuation date to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GbmCheckpoint {
    /// Model time in years from the valuation date; strictly increasing across checkpoints.
    pub t: f64,
    /// Discount factor from the valuation date to `t`, positive and finite.
    pub df: f64,
}

/// Bootstrap a piecewise-constant GBM from discount factors and a volatility
/// term structure.
///
/// For each checkpoint the forward rate over the interval is implied from
/// consecutive discount factors, the ATM forward
/// `S₀ · exp(−q·t) / DF(t)` is handed to `sigma_at`, and the interval
/// volatility is the forward variance `σ(t)²·t − σ(t_prev)²·t_prev` over the
/// interval length, so a path-dependent payoff sees the term structure the
/// surface implies instead of one flat volatility.
///
/// # Arguments
///
/// * `check_points` - Strictly increasing model times with their discount
///   factors. Supply at least one positive finite time.
/// * `initial_spot` - Spot at the valuation date.
/// * `div_yield` - Continuous dividend yield as a decimal, applied on every interval.
/// * `sigma_at` - Total implied volatility (decimal, annualised) at a model
///   time and ATM forward price; typically a surface lookup.
/// * `context_label` - Caller name used in error messages.
///
/// # Errors
///
/// Rejects an empty schedule, nonpositive or unordered times, invalid spot,
/// yield, discount factors, forward levels or volatilities, and decreasing
/// total variance. Errors from `sigma_at` propagate to the caller.
pub fn bootstrap_forward_gbm(
    check_points: &[GbmCheckpoint],
    initial_spot: f64,
    div_yield: f64,
    mut sigma_at: impl FnMut(f64, f64) -> Result<f64>,
    context_label: &str,
) -> Result<PiecewiseGbmProcess> {
    if check_points.is_empty()
        || !initial_spot.is_finite()
        || initial_spot <= 0.0
        || !div_yield.is_finite()
    {
        return Err(Error::Validation(format!(
            "{context_label}: expected checkpoints, positive finite spot and finite yield"
        )));
    }
    let mut times = Vec::new();
    let mut rs = Vec::new();
    let mut qs = Vec::new();
    let mut sigmas = Vec::new();

    let mut prev_t = 0.0;
    let mut prev_var = 0.0;
    let mut df_prev = 1.0;

    for &GbmCheckpoint {
        t: curr_t,
        df: df_curr,
    } in check_points
    {
        if !curr_t.is_finite() || curr_t <= prev_t {
            return Err(Error::Validation(format!(
                "{context_label}: checkpoint times must be finite, positive and strictly increasing"
            )));
        }
        let dt = curr_t - prev_t;

        if df_curr <= 0.0 || !df_curr.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context_label}: discount factor at t={curr_t} is non-positive \
                 ({df_curr}); the curve is degenerate or extrapolated past its valid range"
            )));
        }
        // Forward rate over [prev_t, curr_t] on the model clock.
        let fwd_r = (df_prev / df_curr).ln() / dt;

        // ATM forward for the surface lookup: F(0, t) = S_0 · exp(-q·t) / DF(t).
        let forward_price = initial_spot * (-div_yield * curr_t).exp() / df_curr;
        if !fwd_r.is_finite() || !forward_price.is_finite() || forward_price <= 0.0 {
            return Err(Error::Validation(format!(
                "{context_label}: invalid forward at {curr_t}"
            )));
        }
        let vol_curr = sigma_at(curr_t, forward_price)?;
        if !vol_curr.is_finite() || vol_curr < 0.0 {
            return Err(Error::Validation(format!(
                "{context_label}: invalid volatility at {curr_t}"
            )));
        }
        let annual_variance = vol_curr * vol_curr;
        let var_curr = if annual_variance.is_normal() || vol_curr == 0.0 {
            annual_variance * curr_t
        } else {
            (vol_curr * curr_t.sqrt()).powi(2)
        };

        let fwd_var = var_curr - prev_var;
        if fwd_var < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context_label}: total variance is non-monotone over \
                 [{prev_t}, {curr_t}]: previous={prev_var}, current={var_curr}, increment={fwd_var}"
            )));
        }
        let annual = fwd_var / dt;
        let fwd_sigma = if annual.is_normal() || fwd_var == 0.0 {
            annual.sqrt()
        } else {
            fwd_var.sqrt() / dt.sqrt()
        };
        if !fwd_sigma.is_finite() {
            return Err(Error::Validation(format!(
                "{context_label}: invalid forward volatility at {curr_t}"
            )));
        }

        times.push(curr_t);
        rs.push(fwd_r);
        qs.push(div_yield);
        sigmas.push(fwd_sigma);

        prev_t = curr_t;
        prev_var = var_curr;
        df_prev = df_curr;
    }

    Ok(PiecewiseGbmProcess {
        id: NEXT_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
        times,
        rs,
        qs,
        sigmas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piecewise_exact_preserves_finite_variance_at_a_short_checkpoint() {
        let dt = 1e-310;
        let p = bootstrap_forward_gbm(
            &[GbmCheckpoint { t: dt, df: 1.0 }],
            100.0,
            0.0,
            |_, _| Ok(1e155),
            "short",
        )
        .unwrap();
        let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(dt, 1).unwrap();
        let mut scheme = PiecewiseExactGbm::new();
        for prepared in [false, true] {
            if prepared {
                scheme.prepare(&p, &grid);
            }
            let mut state = [100.0];
            scheme
                .step_at(
                    StepInterval {
                        index: 0,
                        t: 0.0,
                        dt,
                    },
                    &p,
                    &mut state,
                    &[1.0],
                    &mut [],
                )
                .unwrap();
            // Unit shock, log return 0.5. Compare in unscaled spot units.
            assert!((state[0] - 164.87212707001282).abs() < 1e-12);
        }
    }

    fn three_interval_process() -> PiecewiseGbmProcess {
        PiecewiseGbmProcess {
            id: NEXT_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
            times: vec![1.0, 2.0, 3.0],
            rs: vec![0.01, 0.02, 0.03],
            qs: vec![0.0, 0.0, 0.0],
            sigmas: vec![0.10, 0.20, 0.30],
        }
    }

    #[test]
    fn capture_metadata_describes_every_forward_interval() {
        let mut process = three_interval_process();
        process.qs = vec![-0.01, 0.015, 0.0];
        let params = process.metadata();
        assert_eq!(params.parameters.len(), 4 * process.times.len());
        for (i, end) in process.times.iter().enumerate() {
            assert_eq!(params.parameters[&format!("interval_end_{i}")], *end);
            assert_eq!(params.parameters[&format!("r_{i}")], process.rs[i]);
            assert_eq!(params.parameters[&format!("q_{i}")], process.qs[i]);
            assert_eq!(params.parameters[&format!("sigma_{i}")], process.sigmas[i]);
        }
    }

    /// Interval convention is half-open `[times[i-1], times[i])`: an exact
    /// boundary hit must select the interval STARTING at that boundary.
    #[test]
    fn interval_boundary_belongs_to_next_interval() {
        let p = three_interval_process();

        // Interior points.
        assert_eq!(p.interval(0.0), 0);
        assert_eq!(p.interval(0.5), 0);
        assert_eq!(p.interval(1.5), 1);
        assert_eq!(p.interval(2.5), 2);

        // Exact boundaries: t == times[k] starts interval k+1.
        assert_eq!(p.interval(1.0), 1, "t=1.0 is the start of [1,2)");
        assert_eq!(p.interval(2.0), 2, "t=2.0 is the start of [2,3)");

        // Final boundary and beyond clamp to the last interval.
        assert_eq!(p.interval(3.0), 2);
        assert_eq!(p.interval(10.0), 2);
    }

    /// The discretization step at an exact boundary must use the parameters of
    /// the interval starting there (e.g. σ of [1,2), not σ of [0,1)).
    #[test]
    fn step_at_boundary_uses_next_interval_params() {
        let p = three_interval_process();
        let disc = PiecewiseExactGbm::new();

        let dt = 0.25;
        let z = [0.0_f64];
        let mut work: [f64; 0] = [];

        // Drift-only step (z = 0) starting exactly at t = 1.0 must use
        // r = 0.02, sigma = 0.20 (interval [1, 2)).
        let mut x = [100.0_f64];
        disc.step(&p, 1.0, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");
        let expected = 100.0; // Zero log drift and no shock.
        assert!(
            (x[0] - expected).abs() < 1e-12,
            "boundary step must use interval-[1,2) params: got {}, expected {expected}",
            x[0]
        );
    }

    #[test]
    fn bootstrap_rejects_empty_invalid_or_skipped_knots_and_steps_cannot_cross_breaks() {
        use finstack_quant_core::math::time_grid::TimeGrid;
        let bootstrap = |times: &[f64]| {
            bootstrap_forward_gbm(
                &times
                    .iter()
                    .map(|&t| GbmCheckpoint { t, df: 1.0 })
                    .collect::<Vec<_>>(),
                100.0,
                0.0,
                |_, _| Ok(0.0),
                "test",
            )
        };
        for times in [&[][..], &[0.0], &[0.5, 0.5], &[f64::NAN]] {
            assert!(bootstrap(times).is_err());
        }
        let close = bootstrap(&[0.5, 0.5_f64.next_up(), 1.0]).unwrap();
        assert!(
            close
                .validate_time_grid(&TimeGrid::uniform(1.0, 2).unwrap())
                .is_err()
        );
        let exact = TimeGrid::from_times(vec![0.0, 0.5, 0.5_f64.next_up(), 1.0]).unwrap();
        assert!(close.validate_time_grid(&exact).is_ok());
        let process = bootstrap(&[0.5, 1.0]).unwrap();
        assert!(
            process
                .validate_time_grid(&TimeGrid::uniform(1.0, 1).unwrap())
                .is_err()
        );
        assert!(
            process
                .validate_time_grid(&TimeGrid::uniform(1.0, 2).unwrap())
                .is_ok()
        );
        assert!(
            PiecewiseExactGbm::new()
                .step(&process, 0.0, 1.0, &mut [100.0], &[0.0], &mut [])
                .is_err()
        );
    }
}
