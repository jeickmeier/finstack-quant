//! Left-frozen log-Euler with the actual-grid RL variance compensator.
use super::rough::{Driver, breaks, interval};
use crate::monte_carlo::{
    process::rough_bergomi::RoughBergomiProcess,
    traits::{Discretization, StepInterval, StochasticProcess},
};
use finstack_quant_core::{
    Result,
    math::{
        scale_mul_exp,
        scaled::{ScaledFloat as S, scaled_float_sum},
        summation::scaled_dot,
        time_grid::TimeGrid,
    },
};

/// Grid-bound spot scheme with three chronological standard normals per cell.
#[derive(Debug, Clone)]
pub struct RoughBergomiEuler(Driver);

impl RoughBergomiEuler {
    /// Prepare the sampled RL law, requiring exact ending-interval changes.
    ///
    /// # Arguments
    ///
    /// * `process` - Immutable spot dynamics and current-origin forward variance.
    /// * `grid` - Exact zero-origin knots in model years, including variance breaks.
    pub fn new(process: &RoughBergomiProcess, grid: &TimeGrid) -> Result<Self> {
        let p = process.params();
        if p.xi.is_piecewise_constant() {
            breaks(grid, p.xi.knots())?;
        }
        Ok(Self(Driver::new(process.id(), p.hurst, grid)?))
    }

    /// Advance the spot and its history, returning the signed log-spot
    /// variance compensator for the completed cell in scaled units.
    fn advance(
        &self,
        step: StepInterval,
        process: &RoughBergomiProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<S> {
        process.validate_initial_state(x)?;
        let cell = self.0.cell(process.id(), step, z, work)?;
        let p = process.params();
        let xi = p.xi.get_value(step.t)?;
        let mut integrated = S::new(xi).mul_scaled(S::new(step.dt));
        if xi > 0. && p.eta > 0. && cell.index > 0 {
            let log = self.0.exponent(cell.index, p.eta, work[1])?;
            // Scale by powers of two before exponentiation. The isolated
            // multiplier need not be representable as a binary64.
            let k = (log / std::f64::consts::LN_2).round();
            if k.abs() > 4096. {
                return Err(finstack_quant_core::Error::Computation(
                    "unresolved rough integrated variance".into(),
                ));
            }
            integrated = integrated.mul_scaled(S::normalize(
                (-k).mul_add(std::f64::consts::LN_2, log).exp(),
                k as i32,
            ));
        }
        let shock = scaled_dot(
            &[p.rho, ((1. - p.rho) * (1. + p.rho)).sqrt()],
            &[z[0], z[2]],
        )?;
        let h = S::new(step.dt);
        let compensator = integrated.mul_scaled(S::new(-0.5));
        let increment = scaled_float_sum([
            S::new(p.r).mul_scaled(h),
            S::new(-p.q).mul_scaled(h),
            compensator,
            integrated.sqrt()?.mul_scaled(S::new(shock)),
        ])?
        .to_f64()?;
        x[0] = scale_mul_exp(x[0], increment)?;
        cell.commit(work);
        Ok(compensator)
    }
}

impl Discretization<RoughBergomiProcess> for RoughBergomiEuler {
    fn validate_grid(&self, process: &RoughBergomiProcess, grid: &TimeGrid) -> Result<()> {
        self.0.validate(process.id(), grid)
    }
    fn preparation_bytes(&self, _process: &RoughBergomiProcess, _steps: usize) -> usize {
        self.0.preparation_bytes()
    }
    fn work_size(&self, _process: &RoughBergomiProcess) -> usize {
        self.0.size()
    }
    fn scheme_id(&self) -> &'static str {
        "rough_bergomi_euler"
    }
    fn applies_correlation_internally(&self) -> bool {
        true
    }
    fn step(
        &self,
        process: &RoughBergomiProcess,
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
        process: &RoughBergomiProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        self.advance(step, process, x, z, work).map(|_| ())
    }
}

#[cfg(test)]
#[path = "tests/rough_bergomi.rs"]
mod tests;
