//! Quadratic-Exponential (QE) scheme for CIR process.
//!
//! The QE scheme (Andersen, 2008) ensures nonnegative variance while maintaining
//! accuracy for the square-root diffusion process.
//!
//! This is extracted from the Heston QE implementation and can be reused
//! for standalone CIR processes (short rates, intensities).
//!
//! Reference: Andersen (2008) - "Simple and efficient simulation of the Heston stochastic volatility model"

use super::super::process::cir::{CirParams, CirPlusPlusProcess, CirProcess};
use super::super::traits::{Discretization, StepInterval};
use super::qe_common::{QeStepConstants, qe_regime_from_constants};
use finstack_quant_core::math::time_grid::TimeGrid;

#[derive(Debug, Clone, Copy)]
struct PreparedCirStep {
    t: f64,
    dt: f64,
    qe: QeStepConstants,
}

/// QE discretization for CIR process.
///
/// Handles the square-root diffusion while preserving nonnegativity.
///
/// # Algorithm
///
/// For variance:
/// - Compute ψ = s²/m² (scaled variance)
/// - If ψ ≤ ψ_c: use a squared shifted normal
/// - If ψ > ψ_c: use exponential/uniform mixture
#[derive(Debug, Clone)]
pub struct QeCir {
    /// CIR parameters for which `prepared_steps` were computed.
    prepared_params: Option<CirParams>,
    /// Per-step precomputed QE constants indexed by `StepInterval::index`.
    prepared_steps: Vec<PreparedCirStep>,
}

impl QeCir {
    pub(in crate::monte_carlo) const STEP_BYTES: usize = size_of::<PreparedCirStep>();

    /// Create a new QE CIR discretization.
    pub fn new() -> Self {
        Self {
            prepared_params: None,
            prepared_steps: Vec::new(),
        }
    }

    fn check_step(t: f64, dt: f64, x: &[f64], z: &[f64]) -> finstack_quant_core::Result<()> {
        if x.len() != 1 || z.len() != 1 {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        }
        if !t.is_finite() || t < 0.0 || !dt.is_finite() || dt <= 0.0 || !(t + dt).is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "invalid CIR QE interval".into(),
            ));
        }
        Ok(())
    }

    fn prepare_params(&mut self, params: &CirParams, grid: &TimeGrid) {
        if grid.get_num_steps() == 0 {
            self.prepared_steps.clear();
            self.prepared_params = None;
            return;
        }
        self.prepared_steps = grid
            .get_times()
            .iter()
            .zip(grid.get_dts())
            .map(|(&t, &dt)| PreparedCirStep {
                t,
                dt,
                qe: QeStepConstants::new(
                    params.get_kappa(),
                    params.get_theta(),
                    params.get_sigma(),
                    dt,
                ),
            })
            .collect();
        self.prepared_params = Some(params.clone());
    }
}

impl Default for QeCir {
    fn default() -> Self {
        Self::new()
    }
}

impl Discretization<CirProcess> for QeCir {
    fn preparation_bytes(&self, _process: &CirProcess, steps: usize) -> usize {
        steps.saturating_mul(Self::STEP_BYTES)
    }
    fn scheme_id(&self) -> &'static str {
        "qe_cir"
    }
    fn prepare(&mut self, process: &CirProcess, time_grid: &TimeGrid) {
        self.prepare_params(process.params(), time_grid);
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &CirProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let params = process.params();
        if self.prepared_params.as_ref() == Some(params)
            && let Some(&c) = self.prepared_steps.get(interval.index)
            && c.t.to_bits() == interval.t.to_bits()
            && c.dt.to_bits() == interval.dt.to_bits()
        {
            Self::check_step(interval.t, interval.dt, x, z)?;
            x[0] = qe_regime_from_constants(x[0], params.get_sigma(), interval.dt, 1.5, c.qe)?
                .sample(z[0])?;
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    #[inline]
    fn step(
        &self,
        process: &CirProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        Self::check_step(t, dt, x, z)?;
        let params = process.params();
        let c = QeStepConstants::new(
            params.get_kappa(),
            params.get_theta(),
            params.get_sigma(),
            dt,
        );
        x[0] = qe_regime_from_constants(x[0], params.get_sigma(), dt, 1.5, c)?.sample(z[0])?;
        Ok(())
    }

    fn work_size(&self, _process: &CirProcess) -> usize {
        0
    }
}

// The CIR++ state is the unshifted CIR factor, so its transition is the base
// CIR transition; the deterministic shift φ(t) never enters the step.
impl Discretization<CirPlusPlusProcess> for QeCir {
    fn preparation_bytes(&self, _process: &CirPlusPlusProcess, steps: usize) -> usize {
        steps.saturating_mul(Self::STEP_BYTES)
    }
    fn scheme_id(&self) -> &'static str {
        "qe_cir"
    }
    fn prepare(&mut self, process: &CirPlusPlusProcess, time_grid: &TimeGrid) {
        self.prepare_params(process.cir().params(), time_grid);
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &CirPlusPlusProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        Discretization::<CirProcess>::step_at(self, interval, process.cir(), x, z, work)
    }

    #[inline]
    fn step(
        &self,
        process: &CirPlusPlusProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        Discretization::<CirProcess>::step(self, process.cir(), t, dt, x, z, work)
    }

    fn work_size(&self, _process: &CirPlusPlusProcess) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::process::cir::{CirParams, CirPlusPlusProcess, CirProcess};
    use super::*;

    #[test]
    fn test_qe_cir_positivity() {
        let params = CirParams::new(0.5, 0.04, 0.1).unwrap();
        let process = CirProcess::new(params);
        let disc = QeCir::new();

        let t: f64 = 0.0;
        let dt: f64 = 0.01;
        let mut x = vec![0.04];
        let mut work = vec![0.0; disc.work_size(&process)];

        // Test many shocks - variance should stay non-negative
        for shock in [-3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0] {
            let z = vec![shock];
            disc.step(&process, t, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");

            assert!(x[0] >= 0.0, "Variance should be non-negative");
        }
    }

    #[test]
    fn test_qe_cir_mean_reversion() {
        let params = CirParams::new(0.5, 0.04, 0.1).unwrap();
        let process = CirProcess::new(params);
        let disc = QeCir::new();

        let t: f64 = 0.0;
        let dt: f64 = 0.1;
        let mut work = vec![0.0; disc.work_size(&process)];

        // Start above mean with no shock
        let mut x = vec![0.06];
        let z = vec![0.0];
        disc.step(&process, t, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Should move toward mean
        assert!(x[0] < 0.06);
        assert!(x[0] > 0.04);
    }

    #[test]
    fn test_qe_cir_feller_violation() {
        // Test case where Feller condition is violated
        let params = CirParams::new(0.1, 0.01, 0.2).unwrap();
        assert!(!params.satisfies_feller());

        let process = CirProcess::new(params);
        let disc = QeCir::new();

        let t: f64 = 0.0;
        let dt: f64 = 0.05;
        let mut x = vec![0.005];
        let z = vec![-2.0]; // Large negative shock
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, t, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // QE should handle this gracefully and maintain non-negativity
        assert!(x[0] >= 0.0);
    }

    #[test]
    fn prepared_qe_cir_matches_direct_bits_and_invalidates_on_change() {
        let proc_a = CirProcess::new(CirParams::new(0.5, 0.04, 0.15).unwrap());
        let proc_b = CirProcess::new(CirParams::new(0.8, 0.05, 0.25).unwrap());
        let proc_pp = CirPlusPlusProcess::new(
            CirProcess::new(CirParams::new(0.5, 0.04, 0.15).unwrap()),
            vec![0.01, 0.02],
            vec![0.0, 1.0],
        )
        .expect("valid cir++");
        let grid = TimeGrid::uniform(1.0, 52).expect("uniform 52-step grid");

        let mut prepared = QeCir::new();
        Discretization::<CirProcess>::prepare(&mut prepared, &proc_a, &grid);
        assert_eq!(prepared.prepared_steps.len(), 52);
        let direct = QeCir::new();

        let mut x_prep = [0.03];
        let mut x_dir = [0.03];
        for i in 0..grid.get_num_steps() {
            let z = [((i as f64 + 1.0) * 0.43).sin() * 2.0];
            let interval = StepInterval {
                index: i,
                t: grid.get_time(i).unwrap(),
                dt: grid.get_dt(i).unwrap(),
            };
            prepared
                .step_at(interval, &proc_a, &mut x_prep, &z, &mut [])
                .expect("prepared cir step");
            direct
                .step(&proc_a, interval.t, interval.dt, &mut x_dir, &z, &mut [])
                .expect("direct cir step");
            assert_eq!(x_prep[0].to_bits(), x_dir[0].to_bits());
        }

        // Different CirProcess bypasses stale cache.
        let mut x_b_prep = [0.03];
        let mut x_b_dir = [0.03];
        let interval = StepInterval {
            index: 0,
            t: grid.get_time(0).unwrap(),
            dt: grid.get_dt(0).unwrap(),
        };
        prepared
            .step_at(interval, &proc_b, &mut x_b_prep, &[0.7], &mut [])
            .expect("fallback cir step");
        direct
            .step(
                &proc_b,
                interval.t,
                interval.dt,
                &mut x_b_dir,
                &[0.7],
                &mut [],
            )
            .expect("direct proc_b");
        assert_eq!(x_b_prep[0].to_bits(), x_b_dir[0].to_bits());

        // CirPlusPlusProcess preparation and step_at bit-identity.
        let mut prepared_pp = QeCir::new();
        Discretization::<CirPlusPlusProcess>::prepare(&mut prepared_pp, &proc_pp, &grid);
        let mut xp = [0.03];
        let mut xd = [0.03];
        prepared_pp
            .step_at(interval, &proc_pp, &mut xp, &[-1.1], &mut [])
            .expect("prepared cir++");
        direct
            .step(&proc_pp, interval.t, interval.dt, &mut xd, &[-1.1], &mut [])
            .expect("direct cir++");
        assert_eq!(xp[0].to_bits(), xd[0].to_bits());

        // Empty grid clears cache.
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        Discretization::<CirProcess>::prepare(&mut prepared, &proc_a, &empty);
        assert!(prepared.prepared_params.is_none());
        assert!(prepared.prepared_steps.is_empty());
    }
}
