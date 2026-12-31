//! Exact discretization for Hull-White 1-factor model.
//!
//! Provides analytical solution for the OU/HW1F SDE with piecewise-constant θ(t).
//!
//! # SDE
//!
//! ```text
//! dr_t = κ[θ(t) - r_t]dt + σ dW_t
//! ```
//!
//! # Exact Solution
//!
//! For θ constant over [t, t+Δt]:
//!
//! ```text
//! r_{t+Δt} = r_t e^{-κΔt} + θ(1 - e^{-κΔt}) + σ√[(1-e^{-2κΔt})/(2κ)] Z
//! ```
//!
//! where Z ~ N(0, 1).
//!
//! When a simulation step straddles θ knots, each constant segment contributes
//! its exact exponentially weighted integral to the conditional mean.

use super::super::process::ou::{HullWhite1FParams, HullWhite1FProcess};
use super::super::traits::{Discretization, StepInterval};
use crate::monte_carlo::process::ou::decay;
use finstack_quant_core::Error;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::math::{MAX_WORKSPACE_BYTES, scaled::ScaledFloat as Scale};

#[derive(Debug, Clone, Copy)]
struct PreparedHw1fInterval {
    t: f64,
    dt: f64,
    step: HullWhiteStep,
}

#[derive(Debug, Clone)]
struct PreparedHw1fGrid {
    process_id: u64,
    intervals: Vec<PreparedHw1fInterval>,
}

/// Exact discretization for Hull-White 1-factor.
///
/// Uses the analytical solution to the OU SDE, providing zero discretization
/// error for the conditional distribution.
///
/// # Advantages
///
/// - Exact (no approximation error)
/// - Unconditionally stable (any step size)
/// - Fast evaluation (no iterations)
///
/// # Formula
///
/// ```text
/// r_{t+Δt} = E[r_{t+Δt}|r_t] + Std[r_{t+Δt}|r_t] * Z
///
/// where:
///   E[r_{t+Δt}|r_t] = r_t e^{-κΔt} + θ(1 - e^{-κΔt})
///   Std[r_{t+Δt}|r_t] = σ√[(1 - e^{-2κΔt}) / (2κ)]
/// ```
#[derive(Debug, Clone, Default)]
pub struct ExactHullWhite1F {
    preparation_error: Option<String>,
    /// Per-interval prepared transitions indexed in O(1) by [`Discretization::step_at`],
    /// supporting both constant and piecewise sigma/theta schedules.
    prepared_grid: Option<PreparedHw1fGrid>,
}

/// Exact Hull-White transition coefficients for one grid interval.
///
/// Built per step by [`ExactHullWhite1F`]. The interval's calibrated
/// parameters and time bounds are frozen; applying it requires only the current
/// decimal short rate and one independent standard-normal innovation.
#[derive(Debug, Clone, Copy)]
pub(super) struct HullWhiteStep {
    exp_kappa_dt: Scale,
    theta_contribution: Scale,
    std_dev: f64,
}

impl HullWhiteStep {
    pub(super) fn compute(
        params: &HullWhite1FParams,
        t: f64,
        end: f64,
    ) -> finstack_quant_core::Result<Self> {
        Ok(Self {
            theta_contribution: params.theta_mean_contribution(t, end)?,
            exp_kappa_dt: decay(params.model.kappa, end - t),
            std_dev: params.model.endpoint_loading(t, end)?,
        })
    }

    /// Advance the short rate over this interval using its frozen coefficients.
    ///
    /// # Arguments
    ///
    /// * `short_rate` - Decimal short rate at this interval's left grid node;
    ///   negative rates are supported.
    /// * `standard_normal` - Standard-normal shock for this interval, with no
    ///   time scaling applied; negate the same shock for an antithetic leg.
    ///
    /// # Returns
    ///
    /// Decimal short rate at this interval's right grid node. The operation does
    /// not draw randomness or change the prepared coefficients.
    #[inline]
    pub(super) fn apply(
        &self,
        short_rate: f64,
        standard_normal: f64,
    ) -> finstack_quant_core::Result<f64> {
        // Fuse decay and forcing at a common binary scale. Rounding the
        // decayed rate first can move a stationary state by one ulp.
        let rate = Scale::new(short_rate);
        let base = rate.exponent() + self.exp_kappa_dt.exponent();
        let exponent = if self.theta_contribution.is_zero() {
            base
        } else {
            base.max(self.theta_contribution.exponent())
        };
        let mean = rate
            .at_exponent(exponent - self.exp_kappa_dt.exponent())
            .mul_add(
                self.exp_kappa_dt.significand(),
                self.theta_contribution.at_exponent(exponent),
            );
        Scale::normalize(mean, exponent)
            .add_scaled(Scale::new(self.std_dev).mul_scaled(Scale::new(standard_normal)))
            .checked_value()
    }
}

impl ExactHullWhite1F {
    /// Create a new exact HW1F discretization.
    pub fn new() -> Self {
        Self::default()
    }

    fn check_size(grid: &TimeGrid) -> finstack_quant_core::Result<()> {
        if grid.get_num_steps() > MAX_WORKSPACE_BYTES / size_of::<PreparedHw1fInterval>() {
            return Err(Error::Validation(
                "Hull-White transition grid exceeds workspace budget".into(),
            ));
        }
        Ok(())
    }

    fn build(
        process: &HullWhite1FProcess,
        grid: &TimeGrid,
    ) -> finstack_quant_core::Result<PreparedHw1fGrid> {
        Self::check_size(grid)?;
        let mut intervals = Vec::new();
        intervals
            .try_reserve_exact(grid.get_num_steps())
            .map_err(|_| Error::Internal("Hull-White transition allocation failed".into()))?;
        for nodes in grid.get_times().windows(2) {
            let (t, end) = (nodes[0], nodes[1]);
            let step = HullWhiteStep::compute(process.params(), t, end)?;
            intervals.push(PreparedHw1fInterval {
                t,
                dt: end - t,
                step,
            });
        }
        Ok(PreparedHw1fGrid {
            process_id: process.instance_id(),
            intervals,
        })
    }
}

impl Discretization<HullWhite1FProcess> for ExactHullWhite1F {
    fn preparation_bytes(&self, _process: &HullWhite1FProcess, steps: usize) -> usize {
        steps.saturating_mul(size_of::<PreparedHw1fInterval>())
    }
    fn scheme_id(&self) -> &'static str {
        "exact_hw1f"
    }

    fn validate_grid(
        &self,
        process: &HullWhite1FProcess,
        grid: &TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        Self::check_size(grid)?;
        for nodes in grid.get_times().windows(2) {
            HullWhiteStep::compute(process.params(), nodes[0], nodes[1])?;
        }
        Ok(())
    }

    fn step(
        &self,
        process: &HullWhite1FProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        super::euler::validate_step(1, t, dt, x, z)?;
        let interval = HullWhiteStep::compute(process.params(), t, t + dt)?;
        x[0] = interval.apply(x[0], z[0])?;
        Ok(())
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &HullWhite1FProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if let Some(error) = &self.preparation_error {
            return Err(Error::Internal(error.clone()));
        }
        if let Some(cache) = &self.prepared_grid
            && cache.process_id == process.instance_id()
            && let Some(entry) = cache.intervals.get(interval.index)
            && entry.t.to_bits() == interval.t.to_bits()
            && entry.dt.to_bits() == interval.dt.to_bits()
        {
            super::euler::validate_step(1, interval.t, interval.dt, x, z)?;
            x[0] = entry.step.apply(x[0], z[0])?;
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    fn prepare(&mut self, process: &HullWhite1FProcess, time_grid: &TimeGrid) {
        *self = Self::default();
        if time_grid.get_num_steps() > 0 {
            match Self::build(process, time_grid) {
                Ok(grid) => self.prepared_grid = Some(grid),
                Err(error) => self.preparation_error = Some(error.to_string()),
            }
        }
    }

    fn work_size(&self, _process: &HullWhite1FProcess) -> usize {
        0 // No workspace needed
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::process::ou::{HullWhite1FParams, HullWhite1FProcess};
    use super::*;

    // MODELS-MONTE-CARLO-07, independently tabulated powers of two.
    #[test]
    fn endpoint_keeps_representable_products_at_extreme_scales() {
        for (kappa, h, theta, sigma, expected, tolerance) in [
            (
                2.409919865102884e-181,
                2.409919865102884e-181,
                6.668014432879854e240,
                0.,
                3.8725919148493183e-121,
                1e-135,
            ),
            (0., 1., -0.02, 1e-200, 1e-200, 1e-213),
            (
                8.98846567431158e307,
                1.,
                0.,
                1.3407807929942597e154,
                1.,
                1e-14,
            ),
        ] {
            let process =
                HullWhite1FProcess::new(HullWhite1FParams::new(kappa, sigma, theta).unwrap());
            let mut x = [0.];
            ExactHullWhite1F::new()
                .step(&process, 0., h, &mut x, &[1.], &mut [])
                .unwrap();
            assert!((x[0] - expected).abs() < tolerance);
        }
    }

    #[test]
    fn stored_endpoint_includes_the_last_theta_segment() {
        // MODELS-MONTE-CARLO-07. At start 2^-53, adding the rounded
        // width gives 1, losing the last 2^-52 years of forcing.
        let process = HullWhite1FProcess::new(
            HullWhite1FParams::with_time_dependent_theta(
                1.,
                0.,
                vec![0., 4503599627370496.],
                vec![0., 1.],
            )
            .unwrap(),
        );
        let grid =
            TimeGrid::from_times(vec![0., 1.1102230246251565e-16, 1.0000000000000002]).unwrap();
        let mut scheme = ExactHullWhite1F::new();
        scheme.validate_grid(&process, &grid).unwrap();
        scheme.prepare(&process, &grid);
        let mut x = [0.];
        scheme
            .step_at(
                StepInterval {
                    index: 1,
                    t: 1.1102230246251565e-16,
                    dt: 1.,
                },
                &process,
                &mut x,
                &[0.],
                &mut [],
            )
            .unwrap();
        assert!((x[0] - 0.9999999999999999).abs() < 1e-15);
    }

    #[test]
    fn failed_step_does_not_commit_a_nonfinite_rate() {
        let process = HullWhite1FProcess::new(HullWhite1FParams::new(0., 1., 0.).unwrap());
        let scheme = ExactHullWhite1F::new();
        let mut x = [f64::MAX];
        for z in [&[][..], &[f64::NAN], &[f64::MAX]] {
            assert!(scheme.step(&process, 0., 1., &mut x, z, &mut []).is_err());
            assert_eq!(x, [f64::MAX]);
        }
    }

    // Independent OU transitions from 60-digit Decimal exponential
    // integrals over each theta and volatility segment.

    #[test]
    fn test_exact_hw1f_mean_reversion() {
        let params = HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters");
        let process = HullWhite1FProcess::new(params);
        let disc = ExactHullWhite1F::new();

        let t: f64 = 0.0;
        let dt: f64 = 1.0;
        let mut x = vec![0.05]; // Start above mean
        let z = vec![0.0]; // No shock
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, t, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Should move toward mean (0.03)
        assert!(x[0] < 0.05);
        assert!(x[0] > 0.03);

        // Check exact formula
        let expected = 0.04809674836071919;
        assert!((x[0] - expected).abs() < 1e-10);
    }

    #[test]
    fn test_exact_hw1f_positive_shock() {
        let params = HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters");
        let process = HullWhite1FProcess::new(params);
        let disc = ExactHullWhite1F::new();

        let t: f64 = 0.0;
        let dt: f64 = 0.1;
        let mut x = vec![0.03]; // Start at mean
        let z = vec![2.0]; // Positive shock
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, t, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // With positive shock, rate should increase
        assert!(x[0] > 0.03);

        assert!((x[0] - 0.03629306391088549).abs() < 1e-14);
    }

    #[test]
    fn test_exact_hw1f_time_dependent_theta() {
        let theta_curve = vec![0.02, 0.04];
        let theta_times = vec![0.0, 0.5];

        let params =
            HullWhite1FParams::with_time_dependent_theta(0.1, 0.01, theta_curve, theta_times)
                .expect("valid Hull-White theta schedule");
        let process = HullWhite1FProcess::new(params);
        let disc = ExactHullWhite1F::new();

        // Step in first regime (θ = 0.02)
        let t1: f64 = 0.0;
        let dt: f64 = 0.1;
        let mut x1 = vec![0.03];
        let z = vec![0.0];
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, t1, dt, &mut x1, &z, &mut work)
            .expect("valid simulation step");

        let expected1 = 0.02990049833749168;
        assert!((x1[0] - expected1).abs() < 1e-10);

        // Step in second regime (θ = 0.04)
        let t2: f64 = 0.6;
        let mut x2 = vec![0.03];
        disc.step(&process, t2, dt, &mut x2, &z, &mut work)
            .expect("valid simulation step");

        let expected2 = 0.03009950166250832;
        assert!((x2[0] - expected2).abs() < 1e-10);

        // Should move toward different means
        assert!(x2[0] > x1[0]);
    }

    /// A step straddling a θ knot must use the exponential OU weighting.
    #[test]
    fn test_exact_hw1f_theta_exponentially_weighted_across_knot() {
        let params = HullWhite1FParams::with_time_dependent_theta(
            1.0,
            0.01,
            vec![0.02, 0.04],
            vec![0.0, 0.5],
        )
        .expect("valid Hull-White theta schedule");
        let process = HullWhite1FProcess::new(params);
        let disc = ExactHullWhite1F::new();

        // Ordinary θ averaging would incorrectly leave the mean at 3%.
        let t: f64 = 0.0;
        let dt: f64 = 1.0;
        let mut x = vec![0.03];
        let z = vec![0.0];
        let mut work = vec![0.0; disc.work_size(&process)];
        disc.step(&process, t, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        let expected = 0.03154818121746176;
        assert!(
            (x[0] - expected).abs() < 1e-14,
            "step across θ knot should equal composition of exact steps: got {}, expected {expected}",
            x[0]
        );
    }

    #[test]
    fn exact_hw1f_multi_knot_mean_equals_composed_exact_transitions() {
        for (kappa, expected) in [
            (1e-10, 0.0300000000003),
            (0.1, 0.030284921629687253),
            (1., 0.031833151847217175),
            (20., 0.03963393200706701),
        ] {
            let params = HullWhite1FParams::with_time_dependent_theta(
                kappa,
                0.01,
                vec![-0.01, 0.06, 0.02, 0.04],
                vec![0.0, 0.2, 0.5, 0.9],
            )
            .expect("valid theta curve");
            let process = HullWhite1FProcess::new(params);
            let disc = ExactHullWhite1F::new();
            let mut single = [0.03];
            disc.step(&process, 0.1, 1.0, &mut single, &[0.0], &mut [])
                .expect("valid simulation step");
            let mut composed = [0.03];
            for (start, end) in [(0.1, 0.2), (0.2, 0.5), (0.5, 0.9), (0.9, 1.1)] {
                disc.step(&process, start, end - start, &mut composed, &[0.0], &mut [])
                    .expect("valid simulation step");
            }
            assert!((single[0] - expected).abs() < 1e-14);
            assert!((single[0] - composed[0]).abs() < 1e-14, "κ={kappa}");
        }
    }

    #[test]
    fn exact_step_uses_integrated_piecewise_sigma_variance() {
        let params = HullWhite1FParams::with_piecewise_sigma(
            0.1,
            vec![0.0, 1.0],
            vec![0.01, 0.02],
            vec![0.03],
            vec![0.0],
        )
        .expect("valid Hull-White schedules");
        let process = HullWhite1FProcess::new(params);
        let disc = ExactHullWhite1F::new();
        let mut x = vec![0.03];
        let mut work = vec![];
        let z = vec![1.0];

        disc.step(&process, 0.0, 2.0, &mut x, &z, &mut work)
            .expect("valid simulation step");

        let expected = 0.05089841734115786;
        assert!((x[0] - expected).abs() < 1.0e-12);
    }

    #[test]
    fn unrepresentable_variance_can_have_representable_loading() {
        let params = HullWhite1FParams::with_piecewise_sigma(
            0.1,
            vec![0.0, 1.0],
            vec![1e-250; 2],
            vec![0.03],
            vec![0.0],
        )
        .unwrap();
        let error = params.sigma_variance(0., 1.).unwrap_err();
        assert!(matches!(error, finstack_quant_core::Error::Internal(_)));
        let process = HullWhite1FProcess::new(params);
        let mut x = [0.03];
        ExactHullWhite1F::new()
            .step(&process, 0.0, 1.0, &mut x, &[1.0], &mut [])
            .unwrap();
        assert_eq!(x, [0.03]);
    }

    // Decimal(60) piecewise Gaussian transition rows in scenario/grid order:
    // decay, theta integral, standard deviation, shock, three rate paths,
    // absolute precision. The constant-volatility branch subtracts nearly
    // equal exponentials at kappa*dt = 1e-8. The resulting cancellation
    // permits up to 4e-11 there. Prepared/direct bit parity remains exact.
    fn assert_prepared_matches_reference(
        process: &HullWhite1FProcess,
        grid: &TimeGrid,
        rows: &mut std::str::Lines<'_>,
    ) {
        let mut cached = ExactHullWhite1F::new();
        cached.prepare(process, grid);
        let direct = ExactHullWhite1F::new();
        let mut rates = [-0.03, 0., 0.07];
        let mut direct_rates = rates;
        for step in 0..grid.get_num_steps() {
            let row: Vec<f64> = rows
                .next()
                .expect("scenario row")
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            let [decay, theta, sd, shock, r1, r2, r3, tol]: [f64; 8] = row.try_into().unwrap();
            let (t, dt) = (grid.get_time(step).unwrap(), grid.get_dt(step).unwrap());
            let transition = cached.prepared_grid.as_ref().unwrap().intervals[step].step;
            let inline =
                HullWhiteStep::compute(process.params(), t, grid.get_time(step + 1).unwrap())
                    .unwrap();
            for (prepared, raw, target) in [
                (
                    transition.exp_kappa_dt.to_f64().unwrap(),
                    inline.exp_kappa_dt.to_f64().unwrap(),
                    decay,
                ),
                (
                    transition.theta_contribution.to_f64().unwrap(),
                    inline.theta_contribution.to_f64().unwrap(),
                    theta,
                ),
                (transition.std_dev, inline.std_dev, sd),
            ] {
                assert_eq!(prepared.to_bits(), raw.to_bits());
                assert!(
                    (prepared - target).abs() < tol,
                    "step {step}: {prepared} vs {target}"
                );
            }
            for (index, target) in [r1, r2, r3].into_iter().enumerate() {
                rates[index] = transition.apply(rates[index], shock).unwrap();
                direct
                    .step(
                        process,
                        t,
                        dt,
                        std::slice::from_mut(&mut direct_rates[index]),
                        &[shock],
                        &mut [],
                    )
                    .unwrap();
                assert_eq!(rates[index].to_bits(), direct_rates[index].to_bits());
                assert!(
                    (rates[index] - target).abs() < tol,
                    "step {step}: {} vs {target}",
                    rates[index]
                );
            }
        }
    }

    #[test]
    fn prepared_hw1f_coefficients_and_paths_preserve_direct_bits() {
        let mut rows = include_str!("tests/hw1f_schedules.txt").lines();
        let grids = [
            TimeGrid::uniform(1.0, 12).expect("uniform grid"),
            TimeGrid::from_times(vec![0.0, 0.125, 0.25, 0.5, 0.75, 1.0])
                .expect("knot-aligned grid"),
            TimeGrid::from_times(vec![0.0, 0.05, 0.4, 1.0, 2.0])
                .expect("grid straddling several knots"),
        ];
        // The last grid includes a unit interval, covering both sides of the
        // existing kappa*dt threshold without changing its approximation.
        for kappa in [1e-10, 0.999999999e-8, 1e-8, 1.000000001e-8, 0.1, 20.0] {
            for piecewise_sigma in [false, true] {
                let params = if piecewise_sigma {
                    HullWhite1FParams::with_piecewise_sigma(
                        kappa,
                        vec![0.0, 0.125, 0.5],
                        vec![0.01, 0.025, 0.007],
                        vec![-0.02, 0.05, 0.01, -0.03],
                        vec![0.0, 0.1, 0.2, 0.75],
                    )
                } else {
                    HullWhite1FParams::with_time_dependent_theta(
                        kappa,
                        0.01,
                        vec![-0.02, 0.05, 0.01, -0.03],
                        vec![0.0, 0.1, 0.2, 0.75],
                    )
                }
                .expect("valid parameter schedules");
                let process = HullWhite1FProcess::new(params);
                for grid in &grids {
                    assert_prepared_matches_reference(&process, grid, &mut rows);
                }
            }
        }
        assert_eq!(rows.next(), None);

        // Zero and sub-threshold mean reversion preserve prepared/direct bit parity
        // and non-zero OU innovation scaling over 1/12 year at kappa = 1e-17.
        for kappa in [0.0, 1e-17] {
            let params = HullWhite1FParams::with_time_dependent_theta(
                kappa,
                0.01,
                vec![-0.02, 0.05, 0.01, -0.03],
                vec![0.0, 0.1, 0.2, 0.75],
            )
            .expect("valid tiny-kappa schedule");
            let process = HullWhite1FProcess::new(params);
            let mut cached = ExactHullWhite1F::new();
            cached.prepare(&process, &grids[0]);
            let direct = ExactHullWhite1F::new();
            let mut prep_rate = [-0.03];
            let mut dir_rate = [-0.03];
            for step in 0..grids[0].get_num_steps() {
                let (t, dt) = (
                    grids[0].get_time(step).unwrap(),
                    grids[0].get_dt(step).unwrap(),
                );
                let prepared = cached.prepared_grid.as_ref().unwrap().intervals[step].step;
                let inline = HullWhiteStep::compute(
                    process.params(),
                    t,
                    grids[0].get_time(step + 1).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    prepared.exp_kappa_dt.to_f64().unwrap().to_bits(),
                    inline.exp_kappa_dt.to_f64().unwrap().to_bits()
                );
                assert_eq!(
                    prepared.theta_contribution.to_f64().unwrap().to_bits(),
                    inline.theta_contribution.to_f64().unwrap().to_bits()
                );
                assert_eq!(prepared.std_dev.to_bits(), inline.std_dev.to_bits());
                assert!(
                    (prepared.std_dev - 0.002_886_751_345_948_129).abs() < 1e-12,
                    "tiny kappa step {step} sd={}",
                    prepared.std_dev
                );
                prep_rate[0] = prepared.apply(prep_rate[0], 0.5).unwrap();
                direct
                    .step(&process, t, dt, &mut dir_rate, &[0.5], &mut [])
                    .unwrap();
                assert_eq!(prep_rate[0].to_bits(), dir_rate[0].to_bits());
            }
        }
    }

    #[test]
    fn prepared_hw1f_rebuilds_for_changed_grids_and_parameters() {
        let mut rows = include_str!("tests/hw1f_rebuild.txt").lines();
        let grids = [
            TimeGrid::from_times(vec![0.0, 0.25, 0.5, 1.0]).expect("first grid"),
            TimeGrid::from_times(vec![0.0, 0.5, 0.75, 1.0]).expect("same-length changed grid"),
            TimeGrid::from_times(vec![0.0]).expect("zero-step grid"),
            TimeGrid::uniform(2.0, 5).expect("different-length grid"),
        ];
        let parameters = [
            HullWhite1FParams::new(0.1, 0.01, -0.02).expect("constant parameters"),
            HullWhite1FParams::with_time_dependent_theta(
                0.2,
                0.03,
                vec![0.04, -0.03],
                vec![0.0, 0.4],
            )
            .expect("changed kappa, sigma and theta"),
            HullWhite1FParams::with_piecewise_sigma(
                0.2,
                vec![0.0, 0.3],
                vec![0.03, 0.015],
                vec![-0.01, 0.02, 0.05],
                vec![0.0, 0.25, 0.6],
            )
            .expect("changed sigma and theta schedules"),
        ];
        for params in parameters {
            let process = HullWhite1FProcess::new(params);
            for grid in &grids {
                assert_prepared_matches_reference(&process, grid, &mut rows);
            }
        }
        assert_eq!(rows.next(), None);
    }

    #[test]
    fn direct_hw1f_cache_checks_process_and_clears_empty_preparation() {
        let initial = HullWhite1FProcess::new(
            HullWhite1FParams::new(0.1, 0.01, 0.03).expect("initial parameters"),
        );
        let grid = TimeGrid::uniform(1.0, 4).expect("grid");
        let mut disc = ExactHullWhite1F::new();
        disc.prepare(&initial, &grid);
        assert!(disc.prepared_grid.is_some());
        let processes = [
            initial.clone(),
            HullWhite1FProcess::new(
                HullWhite1FParams::new(0.2, 0.01, 0.03).expect("changed kappa"),
            ),
            HullWhite1FProcess::new(
                HullWhite1FParams::new(0.1, 0.02, 0.03).expect("changed sigma"),
            ),
            HullWhite1FProcess::new(
                HullWhite1FParams::with_piecewise_sigma(
                    0.1,
                    vec![0.0, 0.2],
                    vec![0.01, 0.025],
                    vec![-0.01, 0.04],
                    vec![0.0, 0.3],
                )
                .expect("changed sigma and theta schedules"),
            ),
        ];
        for process in &processes {
            // Equal widths, different starts and arbitrary off-grid intervals
            // must all use the current process rather than stale coefficients.
            for (t, dt) in [(0.0, 0.25), (0.25, 0.25), (0.13, 0.17)] {
                let mut actual = [-0.02];
                let mut expected = actual;
                disc.step(process, t, dt, &mut actual, &[0.7], &mut [])
                    .expect("valid simulation step");
                ExactHullWhite1F::new()
                    .step(process, t, dt, &mut expected, &[0.7], &mut [])
                    .expect("valid simulation step");
                assert_eq!(actual[0].to_bits(), expected[0].to_bits());
            }
        }
        let empty = TimeGrid::from_times(vec![0.0]).expect("zero-step grid");
        disc.prepare(&initial, &empty);
        assert!(disc.prepared_grid.is_none());
        disc.prepare(&processes[2], &grid);
        assert!(disc.prepared_grid.is_some());
        let mut actual = [0.03];
        let mut expected = actual;
        disc.step(&processes[2], 0.0, 0.25, &mut actual, &[-1.0], &mut [])
            .expect("valid simulation step");
        ExactHullWhite1F::new()
            .step(&processes[2], 0.0, 0.25, &mut expected, &[-1.0], &mut [])
            .expect("valid simulation step");
        assert_eq!(actual[0].to_bits(), expected[0].to_bits());
        disc.prepare(&processes[3], &grid);
        assert!(disc.prepared_grid.is_some());
    }

    #[test]
    fn prepared_step_at_is_bit_identical_and_invalidates_on_process_or_interval_mismatch() {
        let const_proc = HullWhite1FProcess::new(
            HullWhite1FParams::new(0.1, 0.01, 0.03).expect("constant hw1f"),
        );
        let piecewise_proc = HullWhite1FProcess::new(
            HullWhite1FParams::with_piecewise_sigma(
                0.15,
                vec![0.0, 0.25, 0.6],
                vec![0.01, 0.025, 0.008],
                vec![0.02, 0.05, 0.01],
                vec![0.0, 0.3, 0.75],
            )
            .expect("piecewise hw1f"),
        );
        let alt_theta = HullWhite1FProcess::new(
            HullWhite1FParams::with_time_dependent_theta(
                0.1,
                0.01,
                vec![0.02, 0.08],
                vec![0.0, 0.4],
            )
            .expect("alt theta"),
        );

        let grid = TimeGrid::uniform(1.0, 20).expect("uniform 20-step grid");
        let direct = ExactHullWhite1F::new();

        for proc in [&const_proc, &piecewise_proc] {
            let mut disc = ExactHullWhite1F::new();
            disc.prepare(proc, &grid);
            assert!(disc.prepared_grid.is_some());

            let mut x_prep = [0.025];
            let mut x_dir = [0.025];
            let shocks = [
                1.229472026768219,
                0.5154686194740705,
                -0.38446636234128406,
                -1.145722803116661,
                -1.4937124868085918,
                -1.3029141549707473,
                -0.6421495222805907,
                0.2502409887753325,
                1.052368583147379,
                1.4749026576638768,
                1.3654334965910742,
                0.7634470602975152,
                -0.11391775718543978,
                -0.950191988046412,
                -1.443728201964356,
                -1.416505930048992,
                -0.8783443536976921,
                -0.02336048693917044,
                0.8400496000664974,
                1.400450466111956,
            ];
            for (i, shock) in shocks.into_iter().enumerate() {
                let z = [shock];
                let interval = StepInterval {
                    index: i,
                    t: grid.get_time(i).unwrap(),
                    dt: grid.get_dt(i).unwrap(),
                };
                disc.step_at(interval, proc, &mut x_prep, &z, &mut [])
                    .expect("prepared step_at");
                direct
                    .step(proc, interval.t, interval.dt, &mut x_dir, &z, &mut [])
                    .expect("direct step");
                assert_eq!(x_prep[0].to_bits(), x_dir[0].to_bits());
            }

            // Calling step_at with a different process must bypass the cache.
            let mut x_alt_prep = [0.03];
            let mut x_alt_dir = [0.03];
            let iv = StepInterval {
                index: 10,
                t: grid.get_time(10).unwrap(),
                dt: grid.get_dt(10).unwrap(),
            };
            disc.step_at(iv, &alt_theta, &mut x_alt_prep, &[0.5], &mut [])
                .expect("fallback different process");
            direct
                .step(&alt_theta, iv.t, iv.dt, &mut x_alt_dir, &[0.5], &mut [])
                .expect("direct alt");
            assert_eq!(x_alt_prep[0].to_bits(), x_alt_dir[0].to_bits());

            // Mismatched interval and out-of-bounds index bypass the cache.
            for bad_iv in [
                StepInterval {
                    index: 0,
                    t: 0.25,
                    dt: 0.1,
                },
                StepInterval {
                    index: 99,
                    t: 0.25,
                    dt: 0.1,
                },
            ] {
                let mut a = [0.03];
                let mut b = [0.03];
                disc.step_at(bad_iv, proc, &mut a, &[-0.8], &mut [])
                    .expect("fallback mismatched interval");
                direct
                    .step(proc, bad_iv.t, bad_iv.dt, &mut b, &[-0.8], &mut [])
                    .expect("direct mismatched");
                assert_eq!(a[0].to_bits(), b[0].to_bits());
            }

            // Empty grid clears prepared_grid.
            let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
            disc.prepare(proc, &empty);
            assert!(disc.prepared_grid.is_none());
        }
    }
}
