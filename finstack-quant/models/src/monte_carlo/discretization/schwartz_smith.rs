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

use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
use finstack_quant_core::{Error, Result};

/// Exact Gaussian transition. X owns the first shock even for zero volatility.
/// Keep large or tiny loadings in binary scale until their final use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Transition {
    decay: Scale,
    x_shift: Scale,
    y_shift: Scale,
    x_noise: Scale,
    y_common: Scale,
    y_orthogonal: Scale,
    log_common: Scale,
}

impl Transition {
    pub(crate) fn new(p: &SchwartzSmithParams, dt: f64) -> Result<Self> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(
                "Schwartz-Smith requires a positive finite interval".into(),
            ));
        }
        let h = Scale::new(dt);
        let k = Scale::new(p.kappa);
        let u = k.mul_scaled(h);
        let v = p.kappa * dt;
        // exp(-u) may be subnormal even though X*exp(-u) is ordinary.
        let decay = if v < 700.0 {
            Scale::new((-v).exp())
        } else if v < 1500.0 {
            let half = Scale::new((-v * 0.5).exp());
            half.mul_scaled(half)
        } else {
            Scale::new(0.0)
        };
        let g = if v < f64::MIN_POSITIVE {
            u
        } else {
            Scale::new(-(-v).exp_m1())
        };
        let duration = if k.is_zero() { h } else { g.div_scaled(k) };
        // q*sqrt(h)=sqrt(2*tanh(u/2)/k). For very small u use the
        // continuous limit for q and evaluate sqrt(1-q^2) separately.
        let (common_time, residual) = if v < 0.01 {
            let v2 = v * v;
            let q2 = if v < 1e-8 {
                1.0
            } else {
                (0.5 * v).tanh() / (0.5 * v)
            };
            let residual = u.mul_scaled(Scale::new(
                (1.0 / 12.0 - v2 / 120.0 + 17.0 * v2 * v2 / 20160.0).sqrt(),
            ));
            (h.mul_scaled(Scale::new(q2)).sqrt()?, residual)
        } else {
            let twice_tanh = 2.0 * (0.5 * v).tanh();
            (
                Scale::new(twice_tanh).div_scaled(k).sqrt()?,
                Scale::new((1.0 - twice_tanh / v).sqrt()),
            )
        };
        let rho = Scale::new(p.rho_xy);
        let sx = Scale::new(p.sigma_x);
        let sy = Scale::new(p.sigma_y);
        let [cross, cross_err] = rho.mul_exact(sy);
        let [correction, correction_err] = sx.mul_exact(g.mul_scaled(Scale::new(-0.5)));
        let log_common = scaled_float_sum([sx, cross, cross_err, correction, correction_err])?
            .mul_scaled(common_time);
        let residual_corr = residual.mul_scaled(rho);
        let w = Scale::new((1.0 - p.rho_xy.abs()) * (1.0 + p.rho_xy.abs()))
            .add_scaled(residual_corr.mul_scaled(residual_corr))
            .sqrt()?;
        Ok(Self {
            decay,
            x_shift: duration.mul_scaled(Scale::new(-p.lambda_x)),
            y_shift: h.mul_scaled(Scale::new(p.mu_y)),
            x_noise: sx
                .mul_scaled(common_time)
                .mul_scaled(Scale::new(1.0 - 0.5 * g.at_exponent(0))),
            y_common: cross.mul_scaled(common_time),
            y_orthogonal: sy.mul_scaled(h.sqrt()?).mul_scaled(w),
            log_common,
        })
    }

    pub(crate) fn log_expected_spot(&self, [x, y]: [f64; 2]) -> Result<f64> {
        let half = Scale::new(0.5);
        scaled_float_sum([
            self.decay.mul_scaled(Scale::new(x)),
            self.x_shift,
            Scale::new(y),
            self.y_shift,
            self.log_common.mul_scaled(self.log_common).mul_scaled(half),
            self.y_orthogonal
                .mul_scaled(self.y_orthogonal)
                .mul_scaled(half),
        ])?
        .to_f64()
    }

    fn apply(self, x: &mut [f64], z: &[f64]) -> Result<()> {
        let ([a, b], [zx, zy]) = (x, z) else {
            return Err(Error::Validation(
                "Schwartz-Smith requires two factors and two independent normals".into(),
            ));
        };
        if !a.is_finite() || !b.is_finite() || !zx.is_finite() || !zy.is_finite() {
            return Err(Error::Validation(
                "nonfinite Schwartz-Smith state or draw".into(),
            ));
        }
        let next_x = scaled_float_sum([
            self.decay.mul_scaled(Scale::new(*a)),
            self.x_shift,
            self.x_noise.mul_scaled(Scale::new(*zx)),
        ])?
        .to_f64()?;
        let next_y = scaled_float_sum([
            Scale::new(*b),
            self.y_shift,
            self.y_common.mul_scaled(Scale::new(*zx)),
            self.y_orthogonal.mul_scaled(Scale::new(*zy)),
        ])?
        .to_f64()?;
        *a = next_x;
        *b = next_y;
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct PreparedSchwartzSmith {
    params: SchwartzSmithParams,
    initial: [f64; 2],
    steps: Vec<(StepInterval, Option<Transition>)>,
}

/// Exact joint Gaussian transition with integrated covariance and fixed X-first orientation.
#[derive(Debug, Clone, Default)]
pub struct ExactSchwartzSmith {
    prepared: Option<PreparedSchwartzSmith>,
}

impl ExactSchwartzSmith {
    /// Create an unprepared exact scheme.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Discretization<SchwartzSmithProcess> for ExactSchwartzSmith {
    fn preparation_bytes(&self, _process: &SchwartzSmithProcess, steps: usize) -> usize {
        steps.saturating_mul(size_of::<(StepInterval, Option<Transition>)>())
    }
    fn scheme_id(&self) -> &'static str {
        "exact_schwartz_smith"
    }

    fn step(
        &self,
        process: &SchwartzSmithProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> Result<()> {
        if !t.is_finite() || t < 0.0 {
            return Err(Error::Validation(
                "invalid Schwartz-Smith start time".into(),
            ));
        }
        Transition::new(process.params(), dt)?.apply(x, z)
    }

    fn step_at(
        &self,
        interval: StepInterval,
        process: &SchwartzSmithProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        let Some(prep) = &self.prepared else {
            return self.step(process, interval.t, interval.dt, x, z, work);
        };
        let step = prep
            .steps
            .get(interval.index)
            .filter(|(iv, _)| {
                *iv == interval
                    && &prep.params == process.params()
                    && prep.initial.eq(&process.initial_state())
            })
            .and_then(|(_, step)| *step)
            .ok_or_else(|| {
                Error::Validation(format!(
                    "Schwartz-Smith model or grid mismatch at interval {}",
                    interval.index
                ))
            })?;
        step.apply(x, z)
    }

    fn prepare(
        &mut self,
        process: &SchwartzSmithProcess,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        let steps = grid
            .get_times()
            .windows(2)
            .enumerate()
            .map(|(index, t)| {
                let dt = t[1] - t[0];
                (
                    StepInterval { index, t: t[0], dt },
                    Transition::new(process.params(), dt).ok(),
                )
            })
            .collect();
        self.prepared = Some(PreparedSchwartzSmith {
            params: process.params().clone(),
            initial: process.initial_state(),
            steps,
        });
    }

    fn work_size(&self, _process: &SchwartzSmithProcess) -> usize {
        0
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
        let params = SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.0).unwrap();
        let process = SchwartzSmithProcess::new(params, 0.0, 4.5).unwrap();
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

        let spot = process.spot_from_state(&x).unwrap();
        // S = exp(X + Y) = exp(0 + 4.52) ≈ 91.8
        assert!(spot > 90.0 && spot < 92.0);
    }

    #[test]
    fn prepared_step_at_matches_direct_bits_on_uniform_52_and_invalidates_on_change() {
        let p_a = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(2.0, 0.30, 0.02, 0.15, -0.5, 0.08).unwrap(),
            0.1,
            4.5,
        )
        .unwrap();
        let p_b = SchwartzSmithProcess::new(
            SchwartzSmithParams::new(1.2, 0.25, 0.01, 0.10, -0.2, 0.0).unwrap(),
            0.1,
            4.5,
        )
        .unwrap();
        let grid = TimeGrid::uniform(1.0, 52).expect("uniform 52-step grid");
        let mut prepared = ExactSchwartzSmith::new();
        prepared.prepare(&p_a, &grid);
        let direct = ExactSchwartzSmith::new();

        let mut x_prep = [0.1, 4.5];
        let mut x_dir = [0.1, 4.5];
        for i in 0..grid.get_num_steps() {
            let z = [
                ((i as f64 + 1.0) * 0.31).sin(),
                ((i as f64 + 2.0) * 0.47).cos(),
            ];
            let iv = StepInterval {
                index: i,
                t: grid.get_time(i).unwrap(),
                dt: grid.get_dt(i).unwrap(),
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

        // A prepared grid cannot be reused with a different process.
        let iv = StepInterval {
            index: 10,
            t: grid.get_time(10).unwrap(),
            dt: grid.get_dt(10).unwrap(),
        };
        let mut xb_prep = [0.1, 4.5];
        assert!(
            prepared
                .step_at(iv, &p_b, &mut xb_prep, &[0.5, -0.3], &mut [])
                .is_err()
        );
        assert_eq!(xb_prep, [0.1, 4.5]);
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        prepared.prepare(&p_a, &empty);
        assert!(
            prepared
                .step_at(iv, &p_a, &mut xb_prep, &[0.5, -0.3], &mut [])
                .is_err()
        );
    }

    #[test]
    fn opposing_loadings_and_overflowing_speed_time_product() {
        // Independent asymptotes and exact binary powers in MC record 12.
        let p = SchwartzSmithParams::new(
            5.551115123125783e-17,
            18014398509481984.0,
            0.0,
            18014398509481984.0,
            -1.0,
            0.0,
        )
        .unwrap();
        let process = SchwartzSmithProcess::new(p, 0.0, 0.0).unwrap();
        assert!((process.expected_spot(1.0).unwrap() - 1.1813604129).abs() < 1e-10);
        let mut state = [0.0; 2];
        let scheme = ExactSchwartzSmith::new();
        scheme
            .step(&process, 0.0, 1.0, &mut state, &[0.0, 1.0], &mut [])
            .unwrap();
        assert!((state[1] - 0.2886751346).abs() < 1e-10);
        let p = SchwartzSmithParams::new(
            8.98846567431158e307,
            1.3407807929942597e154,
            0.0,
            6.703903964971299e153,
            1.0,
            0.0,
        )
        .unwrap();
        let process = SchwartzSmithProcess::new(p, 0.0, 0.0).unwrap();
        let mut state = [0.0; 2];
        scheme
            .step(
                &process,
                0.0,
                8.98846567431158e307,
                &mut state,
                &[1.0, 0.0],
                &mut [],
            )
            .unwrap();
        assert_eq!(state, [1.0, 1.0]);
    }
}
