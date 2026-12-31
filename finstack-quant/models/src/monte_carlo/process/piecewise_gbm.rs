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
//! `interval_end_{i}` (model years), `carry_{i}` (integrated net log carry)
//! and `variance_{i}` (integrated log variance) keys.

use crate::monte_carlo::discretization::exact::{GbmStep, GbmSteps};
use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::monte_carlo::traits::{Discretization, StepInterval, StochasticProcess};
use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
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
    carry: Vec<f64>,
    variance: Vec<f64>,
}

impl PiecewiseGbmProcess {
    /// The interval departing an interior boundary uses the next coefficients.
    fn interval(&self, t: f64) -> usize {
        self.times.partition_point(|&time| time <= t)
    }

    fn width(&self, i: usize) -> f64 {
        self.times[i] - if i == 0 { 0. } else { self.times[i - 1] }
    }

    fn step(&self, t: f64, dt: f64) -> Result<GbmStep> {
        let i = self.interval(t);
        if i == self.times.len() || dt > self.times[i] - t {
            return Err(Error::Validation(
                "piecewise GBM step crosses a coefficient change or exceeds coverage".into(),
            ));
        }
        let fraction = Scale::new(dt).div_scaled(Scale::new(self.width(i)));
        let variance = Scale::new(self.variance[i]).mul_scaled(fraction);
        let drift = Scale::new(self.carry[i])
            .mul_scaled(fraction)
            .add_scaled(variance.mul_scaled(Scale::new(-0.5)));
        Ok(GbmStep {
            t,
            dt,
            drift: drift.to_f64()?,
            vol_sqrt_dt: variance.sqrt()?.checked_value()?,
        })
    }
}

impl StochasticProcess for PiecewiseGbmProcess {
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut crate::monte_carlo::traits::PathState,
    ) -> finstack_quant_core::Result<()> {
        use crate::monte_carlo::traits::StateKey;
        state.set(StateKey::Spot, x[0]);
        Ok(())
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn validate_time_grid(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> Result<()> {
        if grid.get_t_max() > self.times[self.times.len() - 1] {
            return Err(Error::Validation(
                "piecewise GBM horizon exceeds coefficient coverage".into(),
            ));
        }
        for &knot in &self.times[..self.times.len() - 1] {
            if knot < grid.get_t_max()
                && grid
                    .get_times()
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

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("piecewise_exact_gbm")
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        super::validate_initial_spots(x)?;
        let i = self.interval(t);
        if i == self.times.len() {
            return Err(Error::Validation(
                "piecewise GBM has no outgoing interval".into(),
            ));
        }
        out[0] = Scale::new(self.carry[i])
            .mul_scaled(Scale::new(x[0]))
            .div_scaled(Scale::new(self.width(i)))
            .checked_value()?;
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> Result<()> {
        let i = self.interval(t);
        super::validate_query(self.dim(), t, x, out)?;
        if i == self.times.len() {
            return Err(Error::Validation(
                "piecewise GBM has no outgoing interval".into(),
            ));
        }
        self.validate_initial_domain(x)?;
        out[0] = Scale::new(self.variance[i])
            .div_scaled(Scale::new(self.width(i)))
            .sqrt()?
            .mul_scaled(Scale::new(x[0]))
            .checked_value()?;
        Ok(())
    }
}

impl ProcessMetadata for PiecewiseGbmProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("PiecewiseGBM");
        for (i, &end) in self.times.iter().enumerate() {
            params.add_param(format!("interval_end_{i}"), end);
            params.add_param(format!("carry_{i}"), self.carry[i]);
            params.add_param(format!("variance_{i}"), self.variance[i]);
        }
        params.with_factors(vec!["spot".to_string()])
    }
}

/// Exact (log-Euler) discretization for [`PiecewiseGbmProcess`].
///
/// Within an interval the GBM step is exact:
/// `S(t+dt) = S(t)·exp((r − q − ½σ²)·dt + σ·√dt·Z)`.
#[derive(Debug, Clone, Default)]
pub struct PiecewiseExactGbm {
    prepared: Option<GbmSteps>,
}

impl PiecewiseExactGbm {
    /// Create the exact per-interval log-Euler stepper.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Discretization<PiecewiseGbmProcess> for PiecewiseExactGbm {
    fn scheme_id(&self) -> &'static str {
        "piecewise_exact_gbm"
    }

    fn preparation_bytes(&self, _process: &PiecewiseGbmProcess, steps: usize) -> usize {
        steps.saturating_mul(std::mem::size_of::<GbmStep>())
    }

    fn prepare(
        &mut self,
        process: &PiecewiseGbmProcess,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        self.prepared = process
            .validate_time_grid(time_grid)
            .ok()
            .and_then(|()| GbmSteps::new(process.id, time_grid, |t, _, dt| process.step(t, dt)));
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
        crate::monte_carlo::discretization::euler::validate_step(1, interval.t, interval.dt, x, z)?;
        process.validate_initial_domain(x)?;
        if let Some(steps) = &self.prepared
            && let Some(step) = steps.get(process.id, interval)
        {
            x[0] = step.next(x[0], z[0])?;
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
        crate::monte_carlo::discretization::euler::validate_step(1, t, dt, x, z)?;
        process.validate_initial_domain(x)?;
        x[0] = process.step(t, dt)?.next(x[0], z[0])?;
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
    /// Source-clock years from valuation for the annual volatility quote.
    /// A model-unit scalar uses the model time.
    pub source_time: f64,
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
/// * `sigma_at` - Total implied volatility (decimal, annualised) at a source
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
    let mut carry = Vec::new();
    let mut variance = Vec::new();
    let mut prev_t = 0.;
    let mut prev_source = 0.;
    let mut prev_var = [Scale::new(0.); 4];
    let mut df_prev: f64 = 1.;
    for &GbmCheckpoint {
        t: curr_t,
        source_time,
        df: df_curr,
    } in check_points
    {
        if !curr_t.is_finite()
            || curr_t <= prev_t
            || !source_time.is_finite()
            || source_time <= prev_source
        {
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
        let relative = (df_prev - df_curr) / df_curr;
        let change = if relative.abs() < 0.5 {
            relative.ln_1p()
        } else {
            df_prev.ln() - df_curr.ln()
        };
        let net_carry = (-div_yield).mul_add(dt, change);

        // ATM forward for the surface lookup: F(0, t) = S_0 · exp(-q·t) / DF(t).
        let forward_price = (initial_spot.ln() - div_yield * curr_t - df_curr.ln()).exp();
        if !net_carry.is_finite() || !forward_price.is_finite() || forward_price <= 0.0 {
            return Err(Error::Validation(format!(
                "{context_label}: invalid forward at {curr_t}"
            )));
        }
        let vol_curr = sigma_at(source_time, forward_price)?;
        if !vol_curr.is_finite() || vol_curr < 0.0 {
            return Err(Error::Validation(format!(
                "{context_label}: invalid volatility at {curr_t}"
            )));
        }
        // Keep each exact product expansion through the subtraction. A
        // decrease smaller than either rounded total remains detectable.
        let sigma = Scale::new(vol_curr);
        let [hi, lo] = sigma.mul_exact(sigma);
        let time = Scale::new(source_time);
        let [a, b] = hi.mul_exact(time);
        let [c, d] = lo.mul_exact(time);
        let current = [a, b, c, d];
        let forward = scaled_float_sum(current.into_iter().chain(prev_var.map(Scale::neg_scaled)))?;
        if forward.significand() < 0. {
            return Err(Error::Validation(format!(
                "{context_label}: total variance is non-monotone over [{prev_t}, {curr_t}]"
            )));
        }
        times.push(curr_t);
        carry.push(net_carry);
        variance.push(forward.checked_value()?);
        prev_t = curr_t;
        prev_source = source_time;
        prev_var = current;
        df_prev = df_curr;
    }

    Ok(PiecewiseGbmProcess {
        id: NEXT_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
        times,
        carry,
        variance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piecewise_exact_preserves_finite_variance_at_a_short_checkpoint() {
        let dt = 1e-310;
        let p = bootstrap_forward_gbm(
            &[GbmCheckpoint {
                t: dt,
                source_time: dt,
                df: 1.0,
            }],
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
        bootstrap_forward_gbm(
            &[
                GbmCheckpoint {
                    t: 1.,
                    source_time: 1.,
                    df: 0.9900498337491681,
                },
                GbmCheckpoint {
                    t: 2.,
                    source_time: 2.,
                    df: 0.9704455335485082,
                },
                GbmCheckpoint {
                    t: 3.,
                    source_time: 3.,
                    df: 0.9417645335842487,
                },
            ],
            100.,
            0.,
            |time, _| match time {
                1. => Ok(0.10),
                2. => Ok(0.15811388300841897),
                3. => Ok(0.21602468994692867),
                _ => Err(Error::Validation("unexpected maturity".into())),
            },
            "three checkpoints",
        )
        .unwrap()
    }

    #[test]
    fn capture_metadata_describes_every_forward_interval() {
        // Independently integrated forwards 1%,2%,3% and sigmas 10%,20%,30%.
        let params = three_interval_process().metadata();
        assert_eq!(params.parameters.len(), 9);
        for (i, end, carry, variance) in [
            (0, 1., 0.01, 0.01),
            (1, 2., 0.02, 0.04),
            (2, 3., 0.03, 0.09),
        ] {
            assert_eq!(params.parameters[&format!("interval_end_{i}")], end);
            assert!((params.parameters[&format!("carry_{i}")] - carry).abs() < 1e-15);
            assert!((params.parameters[&format!("variance_{i}")] - variance).abs() < 1e-15);
        }
    }

    #[test]
    fn bootstrap_uses_the_source_clock_and_preserves_zero_forward_variance() {
        // MC-04, 30 days on ACT/360 versus a 20% ACT/365F quote.
        let process = bootstrap_forward_gbm(
            &[GbmCheckpoint {
                t: 0.08333333333333333,
                source_time: 0.0821917808219178,
                df: 1.,
            }],
            100.,
            0.,
            |_, _| Ok(0.20),
            "clock",
        )
        .unwrap();
        assert!((process.metadata().parameters["variance_0"] - 0.003287671232876712).abs() < 1e-17);
        let process = bootstrap_forward_gbm(
            &[
                GbmCheckpoint {
                    t: 1.,
                    source_time: 1.,
                    df: 1.,
                },
                GbmCheckpoint {
                    t: 4.,
                    source_time: 4.,
                    df: 1.,
                },
            ],
            100.,
            0.,
            |t, _| if t == 1. { Ok(0.25) } else { Ok(0.125) },
            "flat variance",
        )
        .unwrap();
        assert_eq!(process.metadata().parameters["variance_1"], 0.);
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

        for t in [3., 10.] {
            assert!(
                PiecewiseExactGbm::new()
                    .step(&p, t, 0.25, &mut [100.], &[0.], &mut [])
                    .is_err()
            );
        }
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
                    .map(|&t| GbmCheckpoint {
                        t,
                        source_time: t,
                        df: 1.0,
                    })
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
