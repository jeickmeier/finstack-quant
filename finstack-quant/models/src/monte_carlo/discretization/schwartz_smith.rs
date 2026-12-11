//! Discretization schemes for Schwartz-Smith two-factor commodity model.
//!
//! Uses the exact joint Gaussian transition for both components.
//!
//! # Exact Solutions
//!
//! - **X (OU with constant drift shift)**:
//!   X_{t+Δt} = X_t e^{-κ_X Δt} − (λ_X/κ_X)(1 − e^{-κ_X Δt})
//!   + σ_X √[(1-e^{-2κ_X Δt})/(2κ_X)] Z_X
//! - **Y (ABM)**: Y_{t+Δt} = Y_t + μ_Y Δt + σ_Y √Δt Z_Y
//!
//! The integrated shocks have covariance
//! `ρ σ_X σ_Y (1 − exp(−κ_X Δt)) / κ_X`. Their correlation differs
//! from the instantaneous Brownian correlation ρ when Δt is positive.

use super::super::process::schwartz_smith::{SchwartzSmithParams, SchwartzSmithProcess};
use super::super::traits::{Discretization, StepInterval};

/// Per-step precomputed Schwartz-Smith constants for one grid interval.
#[derive(Debug, Clone, Copy)]
struct SsPreparedStep {
    dt_bits: u64,
    exp_kappa_dt: f64,
    lambda_shift: f64,
    x_std: f64,
    y_drift: f64,
    y_std: f64,
    transition_rho: f64,
    independent_weight: f64,
}

impl SsPreparedStep {
    #[inline]
    fn compute(params: &SchwartzSmithParams, dt: f64) -> Self {
        let kappa = params.kappa;
        let exp_kappa_dt = (-kappa * dt).exp();
        let one_minus_exp_over_kappa = -(-kappa * dt).exp_m1() / kappa;
        let x_time_std = (-(-2.0 * kappa * dt).exp_m1() / (2.0 * kappa)).sqrt();
        let sqrt_dt = dt.sqrt();
        let transition_rho =
            (params.rho_xy * (one_minus_exp_over_kappa / x_time_std / sqrt_dt)).clamp(-1.0, 1.0);
        Self {
            dt_bits: dt.to_bits(),
            exp_kappa_dt,
            lambda_shift: params.lambda_x * one_minus_exp_over_kappa,
            x_std: params.sigma_x * x_time_std,
            y_drift: params.mu_y * dt,
            y_std: params.sigma_y * sqrt_dt,
            transition_rho,
            independent_weight: ((1.0 - transition_rho) * (1.0 + transition_rho)).sqrt(),
        }
    }

    #[inline]
    fn apply(self, x: &mut [f64], z: &[f64]) {
        let x_mean = x[0] * self.exp_kappa_dt - self.lambda_shift;
        x[0] = x_mean + self.x_std * z[0];

        let y_shock = self.transition_rho * z[0] + self.independent_weight * z[1];
        x[1] = x[1] + self.y_drift + self.y_std * y_shock;
    }
}

#[inline]
fn params_fingerprint(p: &SchwartzSmithParams) -> [u64; 6] {
    [
        p.kappa.to_bits(),
        p.sigma_x.to_bits(),
        p.lambda_x.to_bits(),
        p.mu_y.to_bits(),
        p.sigma_y.to_bits(),
        p.rho_xy.to_bits(),
    ]
}

#[derive(Debug, Clone)]
struct PreparedSchwartzSmith {
    params_bits: [u64; 6],
    steps: Vec<SsPreparedStep>,
}

/// Exact discretization for Schwartz-Smith process.
///
/// Uses analytical solutions for both X (OU) and Y (arithmetic Brownian motion)
/// with the analytical 2×2 Cholesky factor of the integrated covariance.
#[derive(Debug, Clone, Default)]
pub struct ExactSchwartzSmith {
    /// Per-interval cache populated by [`Discretization::prepare`]. `None`
    /// until prepared (e.g. stepped directly without the engine), in which
    /// case constants are computed inline.
    prepared: Option<PreparedSchwartzSmith>,
}

impl ExactSchwartzSmith {
    /// Create a new exact Schwartz-Smith discretization.
    pub fn new() -> Self {
        Self { prepared: None }
    }
}

impl Discretization<SchwartzSmithProcess> for ExactSchwartzSmith {
    #[inline]
    fn step(
        &self,
        process: &SchwartzSmithProcess,
        _t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if dt == 0.0 {
            return Ok(());
        }
        SsPreparedStep::compute(process.params(), dt).apply(x, z);
        Ok(())
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &SchwartzSmithProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if interval.dt == 0.0 {
            return Ok(());
        }
        if let Some(prep) = &self.prepared
            && prep.params_bits == params_fingerprint(process.params())
            && let Some(&c) = prep.steps.get(interval.index)
            && c.dt_bits == interval.dt.to_bits()
        {
            c.apply(x, z);
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    fn prepare(
        &mut self,
        process: &SchwartzSmithProcess,
        time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        self.prepared = None;
        let num_steps = time_grid.num_steps();
        if num_steps == 0 {
            return;
        }
        let params = process.params();
        let steps = (0..num_steps)
            .map(|step| SsPreparedStep::compute(params, time_grid.dt(step)))
            .collect();
        self.prepared = Some(PreparedSchwartzSmith {
            params_bits: params_fingerprint(params),
            steps,
        });
    }

    fn work_size(&self, _process: &SchwartzSmithProcess) -> usize {
        0 // No workspace needed (correlation applied inline)
    }

    fn applies_correlation_internally(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::process::schwartz_smith::{SchwartzSmithParams, SchwartzSmithProcess};
    use super::*;
    use finstack_quant_core::math::time_grid::TimeGrid;

    #[test]
    fn test_exact_schwartz_smith_step() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5);
        let disc = ExactSchwartzSmith::new();

        let mut x = [0.0, 4.5];
        let z = [0.0, 0.0]; // No shock
        let mut work = vec![];

        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // With z=0, X should decay: X(1) = 0 * exp(-2) = 0
        assert!((x[0] - 0.0).abs() < 1e-10);
        // Y should drift: Y(1) = 4.5 + 0.02 * 1 = 4.52
        assert!((x[1] - 4.52).abs() < 1e-10);
    }

    #[test]
    fn test_exact_schwartz_smith_spot_computation() {
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5);
        let disc = ExactSchwartzSmith::new();

        let mut x = [0.0, 4.5];
        let z = [0.0, 0.0];
        let mut work = vec![];

        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        let spot = process.spot_from_state(&x);
        // S = exp(X + Y) = exp(0 + 4.52) ≈ 91.8
        assert!(spot > 90.0 && spot < 92.0);
    }

    #[test]
    fn prepared_step_at_matches_direct_bits_on_uniform_52_and_invalidates_on_change() {
        let p_a = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5)
                .unwrap()
                .with_lambda_x(0.08)
                .unwrap(),
            0.1,
            4.5,
        );
        let p_b = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(1.2, 0.25, 0.01, 0.10, -0.2).unwrap(),
            0.1,
            4.5,
        );
        let grid = TimeGrid::uniform(1.0, 52).expect("uniform 52-step grid");
        let mut prepared = ExactSchwartzSmith::new();
        prepared.prepare(&p_a, &grid);
        let direct = ExactSchwartzSmith::new();

        let mut x_prep = [0.1, 4.5];
        let mut x_dir = [0.1, 4.5];
        for i in 0..grid.num_steps() {
            let z = [
                ((i as f64 + 1.0) * 0.31).sin(),
                ((i as f64 + 2.0) * 0.47).cos(),
            ];
            let iv = StepInterval {
                index: i,
                t: grid.time(i),
                dt: grid.dt(i),
            };
            prepared
                .step_at(iv, &p_a, &mut x_prep, &z, &mut [])
                .expect("prepared step_at");
            direct
                .step(&p_a, iv.t, iv.dt, &mut x_dir, &z, &mut [])
                .expect("direct step");
            assert_eq!(x_prep[0].to_bits(), x_dir[0].to_bits());
            assert_eq!(x_prep[1].to_bits(), x_dir[1].to_bits());
        }

        // Different process falls back cleanly.
        let iv = StepInterval {
            index: 10,
            t: grid.time(10),
            dt: grid.dt(10),
        };
        let mut xb_prep = [0.1, 4.5];
        let mut xb_dir = [0.1, 4.5];
        prepared
            .step_at(iv, &p_b, &mut xb_prep, &[0.5, -0.3], &mut [])
            .expect("fallback proc_b");
        direct
            .step(&p_b, iv.t, iv.dt, &mut xb_dir, &[0.5, -0.3], &mut [])
            .expect("direct proc_b");
        assert_eq!(xb_prep[0].to_bits(), xb_dir[0].to_bits());
        assert_eq!(xb_prep[1].to_bits(), xb_dir[1].to_bits());

        // Empty grid clears cache.
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        prepared.prepare(&p_a, &empty);
        assert!(prepared.prepared.is_none());
    }
}
