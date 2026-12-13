//! Discretization scheme for the credit-line multi-factor process.
//!
//! Handles three correlated factors:
//! - Utilization: exact OU transition, clamped to [0, 1]
//! - Short rate: ExactHullWhite1F (for floating) or constant (for fixed)
//! - Credit spread: QeCir (CIR process)
//!
//! When correlation is present, applies Cholesky decomposition to generate
//! correlated Brownian motions.

use crate::monte_carlo::discretization::qe_common::{
    QeStepConstants, qe_regime_from_constants, qe_step_variance,
};
use crate::monte_carlo::process::credit_line::{CreditLineProcess, InterestRateSpec};
use crate::monte_carlo::traits::{Discretization, StepInterval};
use finstack_quant_core::math::linalg::{CorrelationFactor, factor_correlation_matrix};
use finstack_quant_core::math::time_grid::TimeGrid;

#[derive(Debug, Clone, Copy)]
enum PreparedRateStep {
    Fixed,
    Floating {
        exp_kappa_dt: f64,
        theta_contribution: f64,
        std_dev: f64,
    },
    DeterministicForward {
        rate: f64,
    },
}

#[derive(Debug, Clone, Copy)]
struct PreparedCreditLineStep {
    t_bits: u64,
    dt_bits: u64,
    util_exp_kappa_dt: f64,
    util_std: f64,
    rate: PreparedRateStep,
    cir_qe: QeStepConstants,
}

#[derive(Debug, Clone)]
struct PreparedCreditLine {
    process_id: u64,
    steps: Vec<PreparedCreditLineStep>,
}

/// Discretization scheme for revolving credit process.
///
/// Uses specialized schemes for each component:
/// - Utilization: exact OU transition, clamped to [0, 1]
/// - Short rate: exact Hull-White transition inlined for floating rates
/// - Credit spread: QeCir for CIR process
///
/// Correlation is handled via pivoted Cholesky decomposition when present.
#[derive(Debug, Clone)]
pub struct CreditLineDiscretization {
    /// Pivoted Cholesky factor of correlation matrix (if correlation is used), in
    /// original variable order [utilization, rate, credit].
    cholesky_factor: Option<CorrelationFactor>,
    /// Per-step precomputed OU, short-rate, and CIR-QE constants populated by
    /// [`Discretization::prepare`].
    prepared: Option<PreparedCreditLine>,
}

impl CreditLineDiscretization {
    /// Create a new discretization scheme.
    ///
    /// # Arguments
    ///
    /// * `correlation` - Optional 3×3 correlation matrix in utilization, rate
    ///   and credit order. `None` uses independent shocks.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the matrix violates the coefficient bounds,
    /// unit diagonal, symmetry or positive-semidefiniteness requirements.
    pub fn new(correlation: Option<&[[f64; 3]; 3]>) -> finstack_quant_core::Result<Self> {
        let cholesky_factor = correlation
            .map(|matrix| factor_correlation_matrix(matrix.as_flattened(), 3))
            .transpose()?;

        Ok(Self {
            cholesky_factor,
            prepared: None,
        })
    }

    /// Create from process (test convenience method).
    #[cfg(test)]
    pub fn from_process(process: &CreditLineProcess) -> finstack_quant_core::Result<Self> {
        Self::new(process.correlation())
    }
}

/// One exact Ornstein–Uhlenbeck transition `dX = κ(θ − X)dt + σ dW`.
///
/// `X_{t+Δt} = θ + (X_t − θ)e^{−κΔt} + σ√[(1 − e^{−2κΔt})/(2κ)]·Z`, which
/// carries the exact conditional mean and variance for any step; the
/// small-`κΔt` limit `σ√Δt` avoids `0/0`.
///
/// # Arguments
///
/// * `x` - State at the start of the step.
/// * `theta` - Long-run level the state reverts to.
/// * `kappa` - Mean-reversion speed per year (must be positive).
/// * `sigma` - Annualized volatility; `0.0` gives the deterministic drift.
/// * `dt` - Step length in years.
/// * `z` - Standard normal shock.
pub fn ou_exact_step(x: f64, theta: f64, kappa: f64, sigma: f64, dt: f64, z: f64) -> f64 {
    let exp_kappa_dt = (-kappa * dt).exp();
    let std = if (kappa * dt).abs() < 1e-8 {
        sigma * dt.sqrt()
    } else {
        sigma * ((1.0 - (-2.0 * kappa * dt).exp()) / (2.0 * kappa)).sqrt()
    };
    theta + (x - theta) * exp_kappa_dt + std * z
}

/// Utilization target linked to the simulated credit spread:
/// `clamp(θ + β · (s / s₀ − 1), 0, 1)`.
///
/// # Arguments
///
/// * `theta` - Unlinked target utilization in `[0, 1]`.
/// * `spread_sensitivity` - Target shift per unit of relative spread change (`β`).
/// * `spread` - Current simulated spread (decimal).
/// * `spread_0` - Initial spread the relative change is measured from; a
///   non-positive value disables the link.
pub fn spread_linked_target(
    theta: f64,
    spread_sensitivity: f64,
    spread: f64,
    spread_0: f64,
) -> f64 {
    if spread_sensitivity == 0.0 || spread_0 <= 0.0 {
        return theta;
    }
    (theta + spread_sensitivity * (spread / spread_0 - 1.0)).clamp(0.0, 1.0)
}

impl CreditLineDiscretization {
    /// Advance the credit line and return the correlated rate innovation for joint bank sampling.
    ///
    /// # Arguments
    ///
    /// * `process` - Utilization, rate and credit dynamics with the configured factor ordering.
    /// * `t` - Interval start on the process clock in years.
    /// * `dt` - Length of the simulation interval in years.
    /// * `x` - Mutable utilization, short-rate and credit-spread coordinates, in that order.
    /// * `z` - Three independent standard normal shocks in the process factor order.
    /// * `work` - Scratch space of the size requested by the discretization.
    pub fn step_with_rate_shock(
        &self,
        process: &CreditLineProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<f64> {
        if x.len() != 3 || z.len() != 3 || work.len() < self.work_size(process) {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        }
        // Apply correlation if present
        let z_corr = if let Some(ref chol) = self.cholesky_factor {
            // Split work buffer: [z_corr | ...]
            let z_corr_buf = &mut work[0..3];
            chol.apply(z, z_corr_buf).map_err(|err| {
                finstack_quant_core::Error::Validation(format!(
                    "correlating credit-line shocks: {err}"
                ))
            })?;
            z_corr_buf
        } else {
            // No correlation, use original shocks
            z
        };

        // Step 1: Utilization (OU process) — exact transition.
        //
        // dU = κ_U (θ_U - U) dt + σ_U dW
        //
        // The exact (analytical) conditional distribution of an OU process is
        //   U_{t+Δt} = θ + (U_t - θ) e^{-κΔt}
        //              + σ √[(1 - e^{-2κΔt}) / (2κ)] · Z
        // which has the exact mean and variance for any Δt. The previous
        // Euler-Maruyama step `U += κ(θ-U)Δt + σ√Δt·Z` has an O(Δt) bias in
        // both moments, and that bias was being *masked* by the hard [0,1]
        // clamp — i.e. the clamp was load-bearing for the simulated mean. With
        // the exact transition the moments are correct before any clamp, so
        // the (retained) clamp is now purely a defensive guard against rare
        // tail excursions rather than a bias-correction crutch.
        let util_params = &process.get_params().utilization;
        // Adverse selection: the target follows the start-of-step spread
        // relative to its initial level (`x[2]` is stepped afterwards).
        let theta = spread_linked_target(
            util_params.theta,
            util_params.spread_sensitivity,
            x[2].max(0.0),
            process.get_params().credit_spread.initial,
        );
        x[0] = ou_exact_step(
            x[0],
            theta,
            util_params.kappa,
            util_params.sigma,
            dt,
            z_corr[0],
        );
        // Utilization is a fraction in [0, 1], so the effective process is a
        // *clamped* OU. With θ well inside the interval and moderate σ the
        // exact transition already carries the correct moments and the clamp
        // fires only on rare tail excursions; with θ near a boundary or high
        // σ the clamp binds often and biases the simulated mean toward the
        // interior (documented on `UtilizationProcess::MeanReverting`).
        x[0] = x[0].clamp(0.0, 1.0);

        // Step 2: Short rate
        match &process.get_params().interest_rate {
            InterestRateSpec::Fixed { .. } => {
                // Fixed rate: no change
                // x[1] stays constant
            }
            InterestRateSpec::Floating { params, .. } => {
                // Floating rate: exact Hull-White transition, inlined.
                //
                // For HW1F:
                // Integrate the piecewise theta schedule across every knot in the step.
                let kappa = params.model.kappa;
                let theta_contribution =
                    params.theta_mean_contribution(process.get_params().time_offset + t, dt);

                let exp_kappa_dt = (-kappa * dt).exp();
                let mean = x[1] * exp_kappa_dt + theta_contribution;

                let std_dev = params
                    .sigma_variance(process.get_params().time_offset + t, dt)?
                    .sqrt();

                x[1] = mean + std_dev * z_corr[1];
            }
            InterestRateSpec::DeterministicForward { times, rates } => {
                // Deterministic forward curve: set short rate to fwd(time_offset + t+dt).
                // The spec is validated at the path-generator boundary (equal
                // lengths, strictly increasing finite knots, finite rates), so
                // interpolation is total and cannot produce non-finite values.
                let t_total = process.get_params().time_offset + t + dt;
                x[1] = crate::monte_carlo::process::credit_line::interpolate_rate(
                    t_total, times, rates,
                );
            }
        }

        // Step 3: Credit spread (CIR process): Andersen QE with ψ_c = 1.5.
        let cir = &process.get_params().credit_spread.cir;
        x[2] = qe_step_variance(x[2], cir.kappa, cir.theta, cir.sigma, dt, z_corr[2], 1.5)?;
        Ok(z_corr[1])
    }
}
impl Discretization<CreditLineProcess> for CreditLineDiscretization {
    fn scheme_id(&self) -> &'static str {
        "credit_line"
    }

    fn prepare(&mut self, process: &CreditLineProcess, time_grid: &TimeGrid) {
        self.prepared = None;
        let num_steps = time_grid.num_steps();
        if num_steps == 0 {
            return;
        }
        let params = process.get_params();
        let util = &params.utilization;
        let cir = &params.credit_spread.cir;
        let time_offset = params.time_offset;

        let mut steps = Vec::with_capacity(num_steps);
        for idx in 0..num_steps {
            let t = time_grid.time(idx);
            let dt = time_grid.dt(idx);

            let util_exp_kappa_dt = (-util.kappa * dt).exp();
            let util_std = if (util.kappa * dt).abs() < 1e-8 {
                util.sigma * dt.sqrt()
            } else {
                util.sigma * ((1.0 - (-2.0 * util.kappa * dt).exp()) / (2.0 * util.kappa)).sqrt()
            };

            let rate = match &params.interest_rate {
                InterestRateSpec::Fixed { .. } => PreparedRateStep::Fixed,
                InterestRateSpec::Floating { params: hw, .. } => {
                    let kappa = hw.model.kappa;
                    let Ok(sigma_var) = hw.sigma_variance(time_offset + t, dt) else {
                        return;
                    };
                    PreparedRateStep::Floating {
                        exp_kappa_dt: (-kappa * dt).exp(),
                        theta_contribution: hw.theta_mean_contribution(time_offset + t, dt),
                        std_dev: sigma_var.sqrt(),
                    }
                }
                InterestRateSpec::DeterministicForward { times, rates } => {
                    PreparedRateStep::DeterministicForward {
                        rate: crate::monte_carlo::process::credit_line::interpolate_rate(
                            time_offset + t + dt,
                            times,
                            rates,
                        ),
                    }
                }
            };

            steps.push(PreparedCreditLineStep {
                t_bits: t.to_bits(),
                dt_bits: dt.to_bits(),
                util_exp_kappa_dt,
                util_std,
                rate,
                cir_qe: QeStepConstants::new(cir.kappa, cir.theta, cir.sigma, dt),
            });
        }
        self.prepared = Some(PreparedCreditLine {
            process_id: process.instance_id(),
            steps,
        });
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &CreditLineProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if let Some(prep) = &self.prepared
            && prep.process_id == process.instance_id()
            && let Some(&s) = prep.steps.get(interval.index)
            && s.t_bits == interval.t.to_bits()
            && s.dt_bits == interval.dt.to_bits()
            && x.len() == 3
            && z.len() == 3
            && work.len() >= self.work_size(process)
        {
            let mut z_buf = [0.0_f64; 3];
            let z_corr: &[f64] = if let Some(ref chol) = self.cholesky_factor {
                chol.apply(z, &mut z_buf).map_err(|err| {
                    finstack_quant_core::Error::Validation(format!(
                        "correlating credit-line shocks: {err}"
                    ))
                })?;
                &z_buf
            } else {
                z
            };

            let params = process.get_params();
            let util = &params.utilization;
            let theta = spread_linked_target(
                util.theta,
                util.spread_sensitivity,
                x[2].max(0.0),
                params.credit_spread.initial,
            );
            x[0] = (theta + (x[0] - theta) * s.util_exp_kappa_dt + s.util_std * z_corr[0])
                .clamp(0.0, 1.0);

            match s.rate {
                PreparedRateStep::Fixed => {}
                PreparedRateStep::Floating {
                    exp_kappa_dt,
                    theta_contribution,
                    std_dev,
                } => {
                    let mean = x[1] * exp_kappa_dt + theta_contribution;
                    x[1] = mean + std_dev * z_corr[1];
                }
                PreparedRateStep::DeterministicForward { rate } => {
                    x[1] = rate;
                }
            }

            let cir = &params.credit_spread.cir;
            x[2] = qe_regime_from_constants(x[2], cir.sigma, interval.dt, 1.5, s.cir_qe)
                .sample(z_corr[2])?;
            return Ok(());
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    fn step(
        &self,
        process: &CreditLineProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.step_with_rate_shock(process, t, dt, x, z, work)
            .map(|_| ())
    }

    fn work_size(&self, _process: &CreditLineProcess) -> usize {
        // Need space for correlated shocks (3) + any additional workspace
        if self.cholesky_factor.is_some() {
            3 // For z_corr
        } else {
            0 // No workspace needed if no correlation
        }
    }

    fn applies_correlation_internally(&self) -> bool {
        self.cholesky_factor.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::process::credit_line::{
        CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
        UtilizationParams,
    };
    use crate::monte_carlo::process::ou::HullWhite1FParams;

    #[test]
    fn floating_rate_step_integrates_theta_knots_on_the_curve_clock() {
        let kappa = 0.7_f64;
        let hw = HullWhite1FParams::with_time_dependent_theta(
            kappa,
            0.01,
            vec![0.02, 0.04, 0.03],
            vec![0.0, 0.4, 0.7],
        )
        .expect("valid theta schedule");
        let params = CreditLineProcessParams::new(
            UtilizationParams::new(0.5, 0.6, 0.1).expect("utilization"),
            InterestRateSpec::Floating {
                params: hw,
                initial: 0.015,
            },
            CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).expect("credit spread"),
        )
        .with_time_offset(0.2);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("discretization");
        let mut x = [0.5, 0.015, 0.015];
        let mut work = vec![0.0; disc.work_size(&process)];
        // Path time 0.1 maps to curve time 0.3; the half-year step crosses 0.4 and 0.7.
        disc.step(&process, 0.1, 0.5, &mut x, &[0.0; 3], &mut work)
            .expect("valid simulation step");
        let weighted_segment = |level: f64, start: f64, end: f64| {
            level * ((-kappa * (0.8 - end)).exp() - (-kappa * (0.8 - start)).exp())
        };
        let expected = 0.015 * (-kappa * 0.5).exp()
            + weighted_segment(0.02, 0.3, 0.4)
            + weighted_segment(0.04, 0.4, 0.7)
            + weighted_segment(0.03, 0.7, 0.8);
        assert!(
            (x[1] - expected).abs() < 1e-14,
            "actual={} expected={expected}",
            x[1]
        );
    }

    #[test]
    fn test_discretization_creation() {
        let disc = CreditLineDiscretization::new(None).expect("should succeed");
        assert!(disc.cholesky_factor.is_none());
    }

    #[test]
    fn test_discretization_with_correlation() {
        let correlation = [[1.0, 0.2, 0.1], [0.2, 1.0, 0.3], [0.1, 0.3, 1.0]];
        let disc = CreditLineDiscretization::new(Some(&correlation)).expect("should succeed");
        assert!(disc.cholesky_factor.is_some());
        assert!(disc.applies_correlation_internally());

        let params = CreditLineProcessParams::new(
            UtilizationParams::new(0.5, 0.6, 0.1).expect("utilization"),
            InterestRateSpec::Fixed { rate: 0.05 },
            CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).expect("credit spread"),
        )
        .with_correlation(correlation);
        let process = CreditLineProcess::new(params);
        let engine_factor = crate::monte_carlo::engine::build_correlation_factor(&process, &disc)
            .expect("valid correlation check");
        assert!(
            engine_factor.is_none(),
            "engine must not apply Cholesky a second time when CreditLineDiscretization correlates internally"
        );
    }

    #[test]
    fn credit_line_handles_singular_process_correlations() {
        let matrix = |rho| [[1.0, rho, rho], [rho, 1.0, rho], [rho, rho, 1.0]];
        let params = CreditLineProcessParams::new(
            UtilizationParams::new(0.5, 0.6, 0.1).unwrap(),
            InterestRateSpec::Floating {
                params: HullWhite1FParams::new(0.1, 0.01, 0.05).unwrap(),
                initial: 0.05,
            },
            CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap(),
        )
        .with_correlation(matrix(-0.5));
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).unwrap();
        let mut state = [0.6, 0.05, 0.015];
        let mut expected = state;
        disc.step(
            &process,
            0.0,
            0.1,
            &mut state,
            &[0.3, -0.4, 1.0],
            &mut [0.0; 3],
        )
        .unwrap();
        // The first two independent shocks generate all three factor moves.
        let second = -0.15 - 0.2 * 3.0_f64.sqrt();
        let shocks = [0.3, second, -0.3 - second];
        CreditLineDiscretization::new(None)
            .unwrap()
            .step(&process, 0.0, 0.1, &mut expected, &shocks, &mut [])
            .unwrap();
        for (actual, expected) in state.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-14);
        }
        assert!(CreditLineDiscretization::new(Some(&matrix(-0.5001))).is_err());
        let mut invalid_diagonal = matrix(0.0);
        invalid_diagonal[0][0] = 2.0;
        assert!(CreditLineDiscretization::new(Some(&invalid_diagonal)).is_err());
    }

    #[test]
    fn test_discretization_step_fixed_rate() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("should succeed");

        let mut x = [0.5, 0.05, 0.015];
        let z = [0.0, 0.0, 0.0]; // No shocks
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Utilization should drift toward mean
        assert!(x[0] > 0.5 && x[0] < 0.6);

        // Fixed rate should stay constant
        assert_eq!(x[1], 0.05);

        // Credit spread should drift toward mean
        assert!(x[2] > 0.015 && x[2] < 0.02);
    }

    /// The CIR spread leg's QE Case B (ψ > 1.5, here ψ ≈ 60) must map larger
    /// shocks to larger spreads (Andersen 2008 eq. 25); an inverted inverse
    /// CDF keeps the marginal but breaks the shock coupling.
    #[test]
    fn credit_spread_case_b_is_increasing_in_the_shock() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let credit_spread = CreditSpreadParams::new(0.3, 0.001, 0.5, 0.001).unwrap();
        let params = CreditLineProcessParams::new(
            utilization,
            InterestRateSpec::Fixed { rate: 0.05 },
            credit_spread,
        );
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("should succeed");
        let mut work = vec![0.0; disc.work_size(&process)];

        let mut step = |z: f64| {
            let mut x = [0.5, 0.05, 0.001];
            disc.step(&process, 0.0, 0.25, &mut x, &[0.0, 0.0, z], &mut work)
                .expect("valid simulation step");
            x[2]
        };
        // Below the atom probability p ≈ 0.97 the draw is exactly zero.
        assert_eq!(step(0.5), 0.0);
        let spreads: Vec<f64> = [2.0, 2.5, 3.0, 3.5].into_iter().map(&mut step).collect();
        for pair in spreads.windows(2) {
            assert!(pair[1] > pair[0], "spread must increase in z: {spreads:?}");
        }
    }

    /// Item 7 regression: the utilization OU step must use the exact
    /// transition so the simulated conditional mean is unbiased — the clamp to
    /// [0,1] must not be load-bearing for the mean.
    ///
    /// A single exact OU step from `U_t` has conditional mean
    /// `θ + (U_t - θ)·e^{-κΔt}` exactly. The Euler step has an O(Δt) bias.
    /// With θ in the interior and a single deterministic shock `z = 0`, the
    /// stepped value must equal the exact conditional mean (no clamp involved),
    /// which the Euler scheme would miss.
    #[test]
    fn utilization_step_uses_exact_ou_transition_mean() {
        let utilization = UtilizationParams::new(2.0, 0.5, 0.2).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();
        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("ok");

        // A large step so the exact transition and the Euler scheme diverge
        // visibly, but with z = 0 so only the (deterministic) mean is tested.
        let dt = 0.25_f64;
        let kappa = 2.0_f64;
        let theta = 0.5_f64;
        let u0 = 0.2_f64;

        let mut x = [u0, 0.05, 0.015];
        let z = [0.0, 0.0, 0.0];
        let mut work = vec![0.0; disc.work_size(&process)];
        disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Exact OU conditional mean.
        let exact_mean = theta + (u0 - theta) * (-kappa * dt).exp();
        // The (incorrect) Euler-Maruyama mean, for contrast.
        let euler_mean = u0 + kappa * (theta - u0) * dt;

        assert!(
            (x[0] - exact_mean).abs() < 1e-12,
            "utilization step {} should equal exact OU mean {exact_mean}, not Euler {euler_mean}",
            x[0]
        );
        // Confirm the test actually discriminates: exact vs Euler differ.
        assert!(
            (exact_mean - euler_mean).abs() > 1e-3,
            "exact OU mean {exact_mean} and Euler mean {euler_mean} should differ \
             enough to make this test meaningful"
        );
    }

    /// Item 7: the exact OU transition must also carry the correct conditional
    /// variance, again without the clamp doing the work. Averaging the stepped
    /// utilization over many independent shocks (with θ interior and modest σ
    /// so the clamp essentially never fires) must recover the exact mean.
    #[test]
    fn utilization_step_unbiased_mean_across_shocks() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let utilization = UtilizationParams::new(1.0, 0.5, 0.05).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();
        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("ok");

        let dt = 1.0 / 12.0;
        let kappa = 1.0_f64;
        let theta = 0.5_f64;
        let u0 = 0.5_f64; // start at the mean → simulated mean must stay at θ

        let n = 20_000usize;
        let mut rng = PhiloxRng::new(20240517);
        let mut normals = vec![0.0f64; n];
        rng.fill_std_normals(&mut normals).expect("normal draws");

        let mut sum = 0.0;
        let mut work = vec![0.0; disc.work_size(&process)];
        for &z0 in &normals {
            let mut x = [u0, 0.05, 0.015];
            let z = [z0, 0.0, 0.0];
            disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");
            sum += x[0];
        }
        let mean = sum / n as f64;

        // Starting at the mean, the exact OU conditional mean is exactly θ.
        let exact_mean = theta + (u0 - theta) * (-kappa * dt).exp();
        assert!(
            (exact_mean - theta).abs() < 1e-12,
            "sanity: starting at the mean, exact OU mean equals theta"
        );
        // Monte-Carlo mean must match θ within sampling error — the clamp is
        // not biasing it (θ=0.5 interior, σ small).
        assert!(
            (mean - theta).abs() < 5e-3,
            "simulated utilization mean {mean} should equal exact OU mean {theta} \
             within MC error (clamp must not be load-bearing)"
        );
    }

    #[test]
    fn test_discretization_step_floating_rate() {
        let utilization = UtilizationParams::new(0.5, 0.6, 0.1).expect("valid utilization params");
        let hw_params =
            HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters");
        let interest_rate = InterestRateSpec::Floating {
            params: hw_params,
            initial: 0.04,
        };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();

        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("should succeed");

        let mut x = [0.5, 0.04, 0.015];
        let z = [0.0, 0.0, 0.0]; // No shocks
        let mut work = vec![0.0; disc.work_size(&process)];

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // A constant theta has the exact OU mean, without step-size bias.
        let expected = 0.03 + (0.04 - 0.03) * (-0.1_f64 * 0.01).exp();
        assert!((x[1] - expected).abs() < 1e-14);
    }

    #[test]
    fn prepared_step_at_matches_direct_bits_across_rate_specs_and_invalidates() {
        let corr = [[1.0, 0.2, 0.3], [0.2, 1.0, 0.15], [0.3, 0.15, 1.0]];
        let grid = TimeGrid::uniform(1.0, 12).expect("uniform 12-step grid");
        let specs = [
            InterestRateSpec::Fixed { rate: 0.045 },
            InterestRateSpec::Floating {
                params: HullWhite1FParams::with_time_dependent_theta(
                    0.5,
                    0.012,
                    vec![0.02, 0.04, 0.03],
                    vec![0.0, 0.3, 0.7],
                )
                .expect("valid hw1f"),
                initial: 0.03,
            },
            InterestRateSpec::DeterministicForward {
                times: vec![0.0, 0.5, 1.5],
                rates: vec![0.025, 0.035, 0.045],
            },
        ];

        let mut alt_process = None;
        for rate_spec in specs {
            let params = CreditLineProcessParams::new(
                UtilizationParams::new(0.6, 0.55, 0.12)
                    .expect("util")
                    .with_spread_sensitivity(0.2)
                    .expect("sensitivity"),
                rate_spec,
                CreditSpreadParams::new(0.4, 0.02, 0.08, 0.018).expect("spread"),
            )
            .with_correlation(corr)
            .with_time_offset(0.15);
            let proc = CreditLineProcess::new(params);
            let mut prepared = CreditLineDiscretization::from_process(&proc).expect("disc");
            prepared.prepare(&proc, &grid);
            assert!(prepared.prepared.is_some());
            let direct = CreditLineDiscretization::from_process(&proc).expect("disc");

            let mut x_prep = [0.5, 0.03, 0.018];
            let mut x_dir = x_prep;
            let mut w_prep = vec![0.0; prepared.work_size(&proc)];
            let mut w_dir = vec![0.0; direct.work_size(&proc)];
            for i in 0..grid.num_steps() {
                let z = [
                    ((i as f64 + 1.0) * 0.27).sin(),
                    ((i as f64 + 2.0) * 0.41).cos(),
                    ((i as f64 + 3.0) * 0.53).sin(),
                ];
                let iv = StepInterval {
                    index: i,
                    t: grid.time(i),
                    dt: grid.dt(i),
                };
                prepared
                    .step_at(iv, &proc, &mut x_prep, &z, &mut w_prep)
                    .expect("prepared credit line step");
                direct
                    .step(&proc, iv.t, iv.dt, &mut x_dir, &z, &mut w_dir)
                    .expect("direct credit line step");
                for k in 0..3 {
                    assert_eq!(x_prep[k].to_bits(), x_dir[k].to_bits());
                }
            }

            if let Some(ref other) = alt_process {
                let mut x_o_prep = [0.4, 0.03, 0.018];
                let mut x_o_dir = x_o_prep;
                let iv = StepInterval {
                    index: 2,
                    t: grid.time(2),
                    dt: grid.dt(2),
                };
                prepared
                    .step_at(iv, other, &mut x_o_prep, &[0.5, -0.4, 0.3], &mut w_prep)
                    .expect("fallback different process");
                direct
                    .step(
                        other,
                        iv.t,
                        iv.dt,
                        &mut x_o_dir,
                        &[0.5, -0.4, 0.3],
                        &mut w_dir,
                    )
                    .expect("direct other process");
                for k in 0..3 {
                    assert_eq!(x_o_prep[k].to_bits(), x_o_dir[k].to_bits());
                }
            } else {
                alt_process = Some(proc.clone());
            }

            let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
            prepared.prepare(&proc, &empty);
            assert!(prepared.prepared.is_none());
        }
    }
}
