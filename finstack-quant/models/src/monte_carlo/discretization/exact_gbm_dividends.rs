//! Exact discretization for GBM with discrete dividends.
//!
//! Handles the jump discontinuity at ex-dividend dates while maintaining
//! exact GBM evolution between dividends.
//!
//! The effective grid contains every ex boundary. Each adjacent interval
//! consumes one draw even after depletion and publishes only the post-ex spot.

use super::super::process::gbm_dividends::GbmWithDividends;
use super::super::traits::{Discretization, StepInterval};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

/// Exact discretization for GBM with discrete dividends.
///
/// Combines exact GBM evolution with discrete dividend jumps.
#[derive(Debug, Clone, Default)]
pub struct ExactGbmWithDividends {
    times: Vec<f64>,
}

impl ExactGbmWithDividends {
    /// Create a new exact GBM with dividends discretization.
    pub fn new() -> Self {
        Self::default()
    }

    fn advance(
        process: &GbmWithDividends,
        t: f64,
        dt: f64,
        end: Option<f64>,
        x: &mut [f64],
        z: &[f64],
    ) -> Result<()> {
        super::euler::validate_step(1, t, dt, x, z)?;
        if x[0] < 0. || (t == 0. && x[0] == 0.) {
            return Err(Error::Validation("invalid opening or pre-ex spot".into()));
        }
        let events = process.interval_events(t, dt, end);
        let jump = match events {
            [] => None,
            [(date, event)] if end.map_or((*date - t).eq(&dt), |right| date.eq(&right)) => {
                Some(event)
            }
            _ => {
                return Err(Error::Validation(
                    "exact dividend step cannot cross an ex boundary".into(),
                ));
            }
        };
        let p = process.params();
        let pre = if x[0] == 0. {
            0.
        } else {
            super::exact::flat_spot(x[0], p.r, p.q, p.sigma, dt, z[0])?
        };
        x[0] = if let Some(event) = jump {
            event.jump(pre)?.1
        } else {
            pre
        };
        Ok(())
    }
}

impl Discretization<GbmWithDividends> for ExactGbmWithDividends {
    fn preparation_bytes(&self, _process: &GbmWithDividends, steps: usize) -> usize {
        steps.saturating_add(1).saturating_mul(size_of::<f64>())
    }
    fn prepare(&mut self, _process: &GbmWithDividends, time_grid: &TimeGrid) {
        // The stored right knot can differ from t + (right - t) by one ulp.
        self.times = time_grid.get_times().to_vec();
    }

    fn step_at(
        &self,
        interval: StepInterval,
        process: &GbmWithDividends,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> Result<()> {
        let StepInterval { index, t, dt } = interval;
        let end = self.times.get(index..).and_then(|pair| match pair {
            [left, right, ..]
                if left.to_bits() == t.to_bits() && (right - left).to_bits() == dt.to_bits() =>
            {
                Some(*right)
            }
            _ => None,
        });
        if !self.times.is_empty() && end.is_none() {
            return Err(Error::Validation(
                "dividend interval differs from prepared grid".into(),
            ));
        }
        Self::advance(process, t, dt, end, x, z)
    }

    fn step(
        &self,
        process: &GbmWithDividends,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> Result<()> {
        Self::advance(process, t, dt, None, x, z)
    }

    fn work_size(&self, _process: &GbmWithDividends) -> usize {
        0
    }

    fn scheme_id(&self) -> &'static str {
        // Satisfies `GbmWithDividends::dedicated_scheme` — this is the only
        // scheme that applies the discrete dividend jumps.
        "exact_gbm_with_dividends"
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::process::gbm::GbmParams;
    use super::super::super::process::gbm_dividends::Dividend;
    use super::*;

    #[test]
    fn dividend_step_uses_integrated_variance_before_applying_cash() {
        let dt = 1e-310;
        let p = GbmWithDividends::new(
            GbmParams::new(0.0, 0.0, 1e155).unwrap(),
            vec![(dt, Dividend::Cash(10.0))],
        )
        .unwrap();
        let mut state = [100.0];
        ExactGbmWithDividends::new()
            .step(&p, 0.0, dt, &mut state, &[1.0], &mut [])
            .unwrap();
        // Analytic GBM log return 0.5 before the $10 ex-date payment.
        assert!((state[0] - 154.87212707001282).abs() < 1e-12);
    }

    #[test]
    fn dividend_after_maturity_is_rejected_and_each_tiny_leg_uses_its_own_draw() {
        let t = 0.03_f64;
        let end = 0.29_f64;
        let dt = end - t;
        assert_eq!(t + dt, end.next_up());
        let grid = TimeGrid::from_times(vec![0.0, t, end]).unwrap();
        let process = GbmWithDividends::new(
            GbmParams::new(0.0, 0.0, 0.0).unwrap(),
            vec![
                (end, Dividend::Cash(1.0)),
                (end.next_up(), Dividend::Cash(25.0)),
            ],
        )
        .unwrap();
        use crate::monte_carlo::traits::StochasticProcess;
        assert!(process.validate_time_grid(&grid).is_err());
        let process = GbmWithDividends::new(
            GbmParams::new(0., 0., 0.).unwrap(),
            vec![(end, Dividend::Cash(1.))],
        )
        .unwrap();
        process.validate_time_grid(&grid).unwrap();
        let mut disc = ExactGbmWithDividends::new();
        disc.prepare(&process, &grid);
        let mut spot = [100.0];
        disc.step_at(
            StepInterval { index: 1, t, dt },
            &process,
            &mut spot,
            &[0.0],
            &mut [],
        )
        .unwrap();
        assert_eq!(spot[0], 99.0);

        let process = GbmWithDividends::new(
            GbmParams::new(0.5, 0.0, 1.0).unwrap(),
            vec![(1e-12, Dividend::Cash(1.0))],
        )
        .unwrap();
        let mut spot = [100.0];
        assert!(
            disc.step(&process, 0.0, 1.0, &mut spot, &[1.0], &mut [])
                .is_err()
        );
        disc.step(&process, 0.0, 1e-12, &mut spot, &[1.0], &mut [])
            .unwrap();
        disc.step(&process, 1e-12, 0.999999999999, &mut spot, &[0.0], &mut [])
            .unwrap();
        // Log return 1e-6 in the first leg and zero in the second.
        assert!((spot[0] - 99.00010000005).abs() < 1e-12);
    }

    #[test]
    fn test_exact_gbm_div_no_dividends() {
        // Without dividends, should behave like standard GBM
        let gbm_div = GbmWithDividends::new(
            GbmParams::new(0.05, 0.02, 0.2).unwrap(),
            vec![], // No dividends
        )
        .unwrap();

        let disc = ExactGbmWithDividends::new();
        let mut x = vec![100.0];
        let z = vec![0.5];
        let mut work = vec![];

        disc.step(&gbm_div, 0., 0.005, &mut x, &z, &mut work)
            .unwrap();
        disc.step(&gbm_div, 0.005, 0.005, &mut x, &z, &mut work)
            .unwrap();

        // Should have evolved
        assert!(x[0] > 0.0);
        assert!(x[0] != 100.0);
    }

    #[test]
    fn test_exact_gbm_div_with_cash_dividend() {
        // With cash dividend, spot should jump down
        let dividends = vec![(0.005, Dividend::Cash(1.0))]; // Dividend at t=0.005

        let gbm_div =
            GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), dividends).unwrap();

        let disc = ExactGbmWithDividends::new();
        let mut x = vec![100.0];
        let z = vec![0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0., 0.005, &mut x, &z, &mut work)
            .unwrap();
        disc.step(&gbm_div, 0.005, 0.005, &mut x, &z, &mut work)
            .unwrap();

        // Spot should be less than 100 due to dividend
        // (exact value depends on GBM evolution + dividend jump)
        assert!(x[0] < 100.0);
        assert!(x[0] > 0.0);
    }

    #[test]
    fn test_exact_gbm_div_multiple_dividends() {
        // Each ex boundary receives its own step
        let dividends = vec![(0.003, Dividend::Cash(0.5)), (0.007, Dividend::Cash(0.5))];

        let gbm_div = GbmWithDividends::new(
            GbmParams::new(0.05, 0.0, 0.1).unwrap(), // Low vol for stability
            dividends,
        )
        .unwrap();

        let disc = ExactGbmWithDividends::new();
        let mut x = vec![100.0];
        let z = vec![0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0., 0.003, &mut x, &z, &mut work)
            .unwrap();
        disc.step(&gbm_div, 0.003, 0.004, &mut x, &z, &mut work)
            .unwrap();
        disc.step(&gbm_div, 0.007, 0.003, &mut x, &z, &mut work)
            .unwrap();

        // Should have applied both dividends
        assert!(x[0] < 100.0);
        assert!(x[0] > 98.0); // Approximately 100 - 0.5 - 0.5 = 99 (plus GBM drift)
    }

    #[test]
    fn test_exact_gbm_div_proportional_dividend() {
        let dividends = vec![(0.005, Dividend::Proportional(0.02))]; // 2% dividend

        let gbm_div = GbmWithDividends::new(
            GbmParams::new(0.05, 0.0, 0.0).unwrap(), // Zero vol for deterministic test
            dividends,
        )
        .unwrap();

        let disc = ExactGbmWithDividends::new();
        let mut x = vec![100.0];
        let z = vec![0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0., 0.005, &mut x, &z, &mut work)
            .unwrap();
        disc.step(&gbm_div, 0.005, 0.005, &mut x, &z, &mut work)
            .unwrap();

        // With zero vol and small dt, should be close to 100 * (1 - 0.02) = 98
        // (plus small drift effect)
        assert!(x[0] < 100.0);
        assert!(x[0] > 95.0);
    }

    #[test]
    fn test_spot_remains_positive() {
        // Large dividend that could make spot negative
        let dividends = vec![(0.005, Dividend::Cash(150.0))];

        let gbm_div =
            GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), dividends).unwrap();

        let disc = ExactGbmWithDividends::new();
        let mut x = vec![100.0];
        let z = vec![0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0., 0.005, &mut x, &z, &mut work)
            .unwrap();
        disc.step(&gbm_div, 0.005, 0.005, &mut x, &z, &mut work)
            .unwrap();

        // Dividend application should prevent negative spot
        assert!(x[0] >= 0.0);
    }
}
