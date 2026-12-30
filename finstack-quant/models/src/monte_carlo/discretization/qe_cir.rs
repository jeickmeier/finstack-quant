//! Quadratic-Exponential (QE) scheme for CIR process.
//!
//! The QE scheme (Andersen, 2008) ensures positive variance while maintaining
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
struct PreparedCirParams {
    kappa: f64,
    theta: f64,
    sigma: f64,
}

impl PreparedCirParams {
    #[inline]
    fn from_params(params: &CirParams) -> Self {
        Self {
            kappa: params.kappa,
            theta: params.theta,
            sigma: params.sigma,
        }
    }

    #[inline]
    fn matches(self, params: &CirParams) -> bool {
        self.kappa.to_bits() == params.kappa.to_bits()
            && self.theta.to_bits() == params.theta.to_bits()
            && self.sigma.to_bits() == params.sigma.to_bits()
    }
}

#[derive(Debug, Clone, Copy)]
struct PreparedCirStep {
    t: f64,
    dt: f64,
    qe: QeStepConstants,
}

/// QE discretization for CIR process.
///
/// Handles the square-root diffusion while ensuring positivity.
///
/// # Algorithm
///
/// For variance:
/// - Compute ψ = s²/m² (scaled variance)
/// - If ψ ≤ ψ_c: use power/gamma approximation
/// - If ψ > ψ_c: use exponential/uniform mixture
#[derive(Debug, Clone)]
pub struct QeCir {
    /// Critical value for ψ (default 1.5)
    psi_c: f64,
    /// CIR parameters for which `prepared_steps` were computed.
    prepared_params: Option<PreparedCirParams>,
    /// Per-step precomputed QE constants indexed by `StepInterval::index`.
    prepared_steps: Vec<PreparedCirStep>,
}

impl QeCir {
    /// Create a new QE CIR discretization.
    pub fn new() -> Self {
        Self {
            psi_c: 1.5,
            prepared_params: None,
            prepared_steps: Vec::new(),
        }
    }

    /// Create with custom ψ_c threshold.
    ///
    /// Andersen (2008, §3.2.4) requires ψ_c ∈ \[1, 2\]; see
    /// [`super::qe_heston::QeHeston::with_psi_c`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `psi_c` is not in
    /// \[1, 2\].
    pub fn with_psi_c(psi_c: f64) -> finstack_quant_core::Result<Self> {
        super::qe_common::validate_psi_c(psi_c)?;
        Ok(Self {
            psi_c,
            prepared_params: None,
            prepared_steps: Vec::new(),
        })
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
                qe: QeStepConstants::new(params.kappa, params.theta, params.sigma, dt),
            })
            .collect();
        self.prepared_params = Some(PreparedCirParams::from_params(params));
    }
}

impl Default for QeCir {
    fn default() -> Self {
        Self::new()
    }
}

impl Discretization<CirProcess> for QeCir {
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
        if self.prepared_params.is_some_and(|p| p.matches(params))
            && let Some(&c) = self.prepared_steps.get(interval.index)
            && c.t.to_bits() == interval.t.to_bits()
            && c.dt.to_bits() == interval.dt.to_bits()
        {
            x[0] = qe_regime_from_constants(x[0], params.sigma, interval.dt, self.psi_c, c.qe)
                .sample(z[0])?;
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    #[inline]
    fn step(
        &self,
        process: &CirProcess,
        _t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let params = process.params();
        let c = QeStepConstants::new(params.kappa, params.theta, params.sigma, dt);
        x[0] = qe_regime_from_constants(x[0], params.sigma, dt, self.psi_c, c).sample(z[0])?;
        Ok(())
    }

    fn work_size(&self, _process: &CirProcess) -> usize {
        0
    }
}

// The CIR++ state is the unshifted CIR factor, so its transition is the base
// CIR transition; the deterministic shift φ(t) never enters the step.
impl Discretization<CirPlusPlusProcess> for QeCir {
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
            vec![0.0, 1.0],
            vec![0.01, 0.02],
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
