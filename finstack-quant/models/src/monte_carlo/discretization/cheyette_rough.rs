//! Exact frozen-amplitude state transition with a Brownian projection.
//! The OU residual is independent of the newest RL residual, so within-cell
//! covariance with that residual remains a grid approximation (record 16).
use super::rough::{Driver, breaks, interval};
use crate::monte_carlo::{
    process::cheyette_rough::CheyetteRoughVolProcess,
    traits::{Discretization, StepInterval, StochasticProcess},
};
use finstack_quant_core::{
    Result,
    math::{
        scale_mul_exp,
        scaled::{ScaledFloat as S, scaled_float_sum},
        time_grid::TimeGrid,
    },
};

/// Frozen Cheyette state and variance on a bound grid and volatility schedule.
#[derive(Debug, Clone)]
pub struct CheyetteRoughFrozenAmplitude(Driver);

impl CheyetteRoughFrozenAmplitude {
    /// Prepare exact stored cells and the full RL history.
    ///
    /// # Arguments
    ///
    /// * `process` - Immutable rate dynamics, signed shift and base amplitude.
    /// * `grid` - Zero-origin model years including every interior amplitude change.
    pub fn new(process: &CheyetteRoughVolProcess, grid: &TimeGrid) -> Result<Self> {
        let p = process.params();
        breaks(grid, p.sigma_base.intervals().iter().copied())?;
        Ok(Self(Driver::new(process.id(), p.hurst, grid)?))
    }
}

fn independent_loading(z: f64, rho: f64) -> f64 {
    let residual = if z < 0.01 {
        z * ((1. - z * z / 10. + 17. * z.powi(4) / 1680.) / 12.).sqrt()
    } else {
        (1. - (0.5 * z).tanh() / (0.5 * z)).sqrt()
    };
    ((1. - rho) * (1. + rho)).sqrt().hypot(rho * residual)
}

fn loading(h: f64, kappa: f64, z: f64) -> S {
    if z < f64::MIN_POSITIVE {
        S::new(h)
    } else {
        S::new(-(-z).exp_m1()).div_scaled(S::new(kappa))
    }
}

impl Discretization<CheyetteRoughVolProcess> for CheyetteRoughFrozenAmplitude {
    fn validate_grid(&self, process: &CheyetteRoughVolProcess, grid: &TimeGrid) -> Result<()> {
        self.0.validate(process.id(), grid)
    }
    fn preparation_bytes(&self, _process: &CheyetteRoughVolProcess, _steps: usize) -> usize {
        self.0.preparation_bytes()
    }
    fn work_size(&self, _process: &CheyetteRoughVolProcess) -> usize {
        self.0.size()
    }
    fn scheme_id(&self) -> &'static str {
        "cheyette_rough_frozen_amplitude"
    }
    fn applies_correlation_internally(&self) -> bool {
        true
    }
    fn step(
        &self,
        process: &CheyetteRoughVolProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        self.step_at(interval(t, dt, work), process, x, z, work)
    }
    fn step_at(
        &self,
        step: StepInterval,
        process: &CheyetteRoughVolProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        process.validate_initial_state(x)?;
        let cell = self.0.cell(process.id(), step, z, work)?;
        let p = process.params();
        let base = p.sigma_base.get_value(step.t)?;
        let sigma = if base == 0. {
            0.
        } else {
            scale_mul_exp(base, 0.5 * self.0.exponent(cell.index, p.eta, work[1])?)?
        };
        let u = p.kappa * step.dt;
        let b = loading(step.dt, p.kappa, u);
        let b2 = if u < f64::MIN_POSITIVE {
            b
        } else {
            loading(step.dt, p.kappa, 2. * u).mul_scaled(S::new(0.5))
        };
        let decay = if u > 2048. {
            S::new(0.)
        } else {
            let half = S::new((-u / 4.).exp());
            let e = half.mul_scaled(half);
            e.mul_scaled(e)
        };
        let vol = S::new(sigma);
        let variance = vol.mul_scaled(vol).mul_scaled(b2);
        let prior = S::new(x[1]).mul_scaled(decay);
        let next_y = prior
            .mul_scaled(decay)
            .add_scaled(variance)
            .checked_value()?;
        if next_y == 0. && (x[1] > 0. || sigma > 0.) {
            return Err(finstack_quant_core::Error::Computation(
                "positive Cheyette variance lost".into(),
            ));
        }
        // B/sqrt(h) is the exact loading of the drive before multiplying
        // by rho and sigma. Keeping it in scale avoids losing the entire
        // covariance when kappa*h exceeds the binary64 exponent range.
        let sd = variance.sqrt()?;
        let sb = vol.mul_scaled(b);
        let drive = sb
            .div_scaled(S::new(step.dt).sqrt()?)
            .mul_scaled(S::new(p.rho));
        let independent = if u < f64::MIN_POSITIVE && p.rho.abs().to_bits() == 1_f64.to_bits() {
            S::new(p.kappa)
                .mul_scaled(S::new(step.dt))
                .div_scaled(S::new(12.).sqrt()?)
        } else {
            S::new(independent_loading(u, p.rho))
        };
        let next_x = scaled_float_sum([
            decay.mul_scaled(S::new(x[0])),
            prior.mul_scaled(b),
            sb.mul_scaled(sb).mul_scaled(S::new(0.5)),
            drive.mul_scaled(S::new(z[0])),
            sd.mul_scaled(independent).mul_scaled(S::new(z[2])),
        ])?
        .checked_value()?;
        x.copy_from_slice(&[next_x, next_y]);
        cell.commit(work);
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/cheyette_rough.rs"]
mod tests;
