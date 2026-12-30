//! Exact discretization for GBM with discrete dividends.
//!
//! Handles the jump discontinuity at ex-dividend dates while maintaining
//! exact GBM evolution between dividends.
//!
//! # Algorithm
//!
//! For each time step [t, t+Δt]:
//! 1. Identify dividends in (t, t+Δt]
//! 2. Sub-divide interval at dividend times
//! 3. Apply exact GBM evolution between sub-intervals
//! 4. Apply dividend jumps at ex-dividend times
//!
//! # Example
//!
//! ```text
//! Time:     t=0      t=0.25 (div)    t=0.5
//!           |-----------|--------------|
//! Step 1:   S₀ → S₁   (exact GBM)
//! Step 2:   S₁ → S₁'  (dividend jump: S₁' = S₁ - D)
//! Step 3:   S₁' → S₂  (exact GBM)
//! ```
//!
//! # Brownian shocks across sub-intervals
//!
//! Each GBM leg uses an independent standard normal from the `z` slice so that
//! sub-increment variances add correctly. Reusing one shock with
//! `√(Δtᵢ/Δt)` scaling fixes the total variance but distorts intermediate
//! marginals (path-dependent and dividend timing).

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
        let params = process.params();
        let sigma = params.sigma;
        let mut shocks = z.iter();
        let mut evolve = |spot: f64, length: f64| -> Result<f64> {
            let shock = shocks.next().ok_or_else(|| {
                Error::Validation(
                    "each dividend-separated GBM interval requires its own shock".into(),
                )
            })?;
            let drift = super::exact::flat_drift(params.r, params.q, sigma, length);
            super::exact::gbm_spot(spot, drift + sigma * length.sqrt() * *shock)
        };
        let mut spot = x[0];
        let mut previous = t;
        for (date, dividend) in process.interval_events(t, dt, end) {
            spot = dividend.apply(evolve(spot, *date - previous)?);
            previous = *date;
        }
        let tail = end.map_or(dt - (previous - t), |boundary| boundary - previous);
        if tail > 0.0 {
            spot = evolve(spot, tail)?;
        }
        x[0] = spot;
        Ok(())
    }
}

impl Discretization<GbmWithDividends> for ExactGbmWithDividends {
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
    fn dividend_after_maturity_is_excluded_and_each_tiny_leg_uses_its_own_draw() {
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
        let mut disc = ExactGbmWithDividends::new();
        disc.prepare(&process, &grid);
        let mut spot = [100.0];
        disc.step_at(
            StepInterval { index: 1, t, dt },
            &process,
            &mut spot,
            &[0.0; 3],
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
        disc.step(&process, 0.0, 1.0, &mut spot, &[1.0, 0.0], &mut [])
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

        disc.step(&gbm_div, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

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
        // Two GBM legs: [t, div) and (div, t+dt]; matches `num_factors = 1 + schedule.len()`.
        let z = vec![0.0, 0.0];
        let mut work = vec![];

        // Step that crosses dividend
        disc.step(&gbm_div, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Spot should be less than 100 due to dividend
        // (exact value depends on GBM evolution + dividend jump)
        assert!(x[0] < 100.0);
        assert!(x[0] > 0.0);
    }

    #[test]
    fn test_exact_gbm_div_multiple_dividends() {
        // Multiple dividends in one step
        let dividends = vec![(0.003, Dividend::Cash(0.5)), (0.007, Dividend::Cash(0.5))];

        let gbm_div = GbmWithDividends::new(
            GbmParams::new(0.05, 0.0, 0.1).unwrap(), // Low vol for stability
            dividends,
        )
        .unwrap();

        let disc = ExactGbmWithDividends::new();
        let mut x = vec![100.0];
        let z = vec![0.0, 0.0, 0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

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
        let z = vec![0.0, 0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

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
        let z = vec![0.0, 0.0];
        let mut work = vec![];

        disc.step(&gbm_div, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Dividend application should prevent negative spot
        assert!(x[0] >= 0.0);
    }
}
