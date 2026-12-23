//! Discretization scheme for the credit-line multi-factor process.
//!
//! Handles three correlated factors:
//! - Utilization: exact OU transition, clamped to [0, 1]
//! - Short rate: ExactHullWhite1F (for floating) or constant (for fixed)
//! - Credit spread: QeCir (CIR process)
//!
//! When correlation is present, applies Cholesky decomposition to generate
//! correlated Brownian motions.

use crate::monte_carlo::discretization::qe_common::{QeStepConstants, qe_regime_from_constants};
use crate::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, InterestRateSpec, interpolate_rate,
};
use crate::monte_carlo::traits::{Discretization, StepInterval};
use crate::rates::hull_white::ou_transition_std_dev;
use finstack_quant_core::math::linalg::{CorrelationFactor, factor_correlation_matrix};
use finstack_quant_core::math::time_grid::TimeGrid;

#[derive(Debug, Clone, Copy)]
enum RateStep {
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

/// Transition constants of one credit-line interval.
#[derive(Debug, Clone, Copy)]
struct CreditLineStep {
    t: f64,
    dt: f64,
    util_one_minus_exp_kappa_dt: f64,
    util_std: f64,
    rate: RateStep,
    cir_qe: QeStepConstants,
}

impl CreditLineStep {
    #[inline]
    fn compute(
        params: &CreditLineProcessParams,
        t: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<Self> {
        let util = &params.utilization;
        let cir = &params.credit_spread.cir;
        // The curve-aligned model clock; the offset can be negative.
        let start = params.time_offset + t;
        let rate = match &params.interest_rate {
            InterestRateSpec::Fixed { .. } => RateStep::Fixed,
            // Exact Hull-White transition: the piecewise theta and volatility
            // schedules are integrated across every knot in the step.
            InterestRateSpec::Floating { params: hw, .. } => RateStep::Floating {
                exp_kappa_dt: (-hw.model.kappa * dt).exp(),
                theta_contribution: hw.theta_mean_contribution(start, dt),
                std_dev: hw.sigma_variance(start, dt)?.sqrt(),
            },
            InterestRateSpec::DeterministicForward { times, rates } => {
                RateStep::DeterministicForward {
                    rate: interpolate_rate(start + dt, times, rates),
                }
            }
        };
        Ok(Self {
            t,
            dt,
            util_one_minus_exp_kappa_dt: -(-util.kappa * dt).exp_m1(),
            util_std: ou_transition_std_dev(util.kappa, util.sigma, dt),
            rate,
            cir_qe: QeStepConstants::new(cir.kappa, cir.theta, cir.sigma, dt),
        })
    }

    /// Advance `[utilization, short rate, credit spread]` by correlated shocks.
    #[inline]
    fn apply(
        &self,
        params: &CreditLineProcessParams,
        x: &mut [f64],
        z: &[f64; 3],
    ) -> finstack_quant_core::Result<()> {
        // The exact OU transition carries the conditional mean and variance
        // for any step. Adverse selection moves its target with the
        // start-of-step spread, so `x[2]` is stepped last. Utilization is a
        // fraction, so the effective process is a clamped OU: the clamp fires
        // on tail excursions, or often when the target sits near a boundary
        // (documented on `UtilizationProcess::MeanReverting`).
        let util = &params.utilization;
        let theta = spread_linked_target(
            util.theta,
            util.spread_sensitivity,
            x[2].max(0.0),
            params.credit_spread.initial,
        );
        x[0] = (x[0] + (theta - x[0]) * self.util_one_minus_exp_kappa_dt + self.util_std * z[0])
            .clamp(0.0, 1.0);

        match self.rate {
            RateStep::Fixed => {}
            RateStep::Floating {
                exp_kappa_dt,
                theta_contribution,
                std_dev,
            } => {
                let mean = x[1] * exp_kappa_dt + theta_contribution;
                x[1] = mean + std_dev * z[1];
            }
            RateStep::DeterministicForward { rate } => x[1] = rate,
        }

        // CIR credit spread: Andersen QE with ψ_c = 1.5.
        let sigma = params.credit_spread.cir.sigma;
        x[2] = qe_regime_from_constants(x[2], sigma, self.dt, 1.5, self.cir_qe).sample(z[2])?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct PreparedCreditLine {
    process_id: u64,
    steps: Vec<CreditLineStep>,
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
    let one_minus_exp_kappa_dt = -(-kappa * dt).exp_m1();
    let std = ou_transition_std_dev(kappa, sigma, dt);
    x + (theta - x) * one_minus_exp_kappa_dt + std * z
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
    /// Check the state and shock lengths and return the correlated shocks.
    #[inline]
    fn correlate(&self, x: &[f64], z: &[f64]) -> finstack_quant_core::Result<[f64; 3]> {
        let (3, &[z_util, z_rate, z_spread]) = (x.len(), z) else {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        };
        let mut correlated = [z_util, z_rate, z_spread];
        if let Some(factor) = &self.cholesky_factor {
            factor.apply(z, &mut correlated).map_err(|err| {
                finstack_quant_core::Error::Validation(format!(
                    "correlating credit-line shocks: {err}"
                ))
            })?;
        }
        Ok(correlated)
    }

    /// Advance the credit line and return the correlated rate innovation for joint bank sampling.
    ///
    /// # Arguments
    ///
    /// * `process` - Utilization, rate and credit dynamics with the configured factor ordering.
    /// * `t` - Interval start on the process clock in years.
    /// * `dt` - Length of the simulation interval in years.
    /// * `x` - Mutable utilization, short-rate and credit-spread coordinates, in that order.
    /// * `z` - Three independent standard normal shocks in the process factor order.
    pub fn step_with_rate_shock(
        &self,
        process: &CreditLineProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
    ) -> finstack_quant_core::Result<f64> {
        let z = self.correlate(x, z)?;
        let params = process.get_params();
        CreditLineStep::compute(params, t, dt)?.apply(params, x, &z)?;
        Ok(z[1])
    }
}

impl Discretization<CreditLineProcess> for CreditLineDiscretization {
    fn scheme_id(&self) -> &'static str {
        "credit_line"
    }

    fn prepare(&mut self, process: &CreditLineProcess, time_grid: &TimeGrid) {
        self.prepared = None;
        if time_grid.num_steps() == 0 {
            return;
        }
        let steps: finstack_quant_core::Result<Vec<_>> = (0..time_grid.num_steps())
            .map(|i| {
                CreditLineStep::compute(process.get_params(), time_grid.time(i), time_grid.dt(i))
            })
            .collect();
        // An invalid coefficient is reported by the direct step.
        self.prepared = steps.ok().map(|steps| PreparedCreditLine {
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
            && let Some(step) = prep.steps.get(interval.index)
            && step.t.to_bits() == interval.t.to_bits()
            && step.dt.to_bits() == interval.dt.to_bits()
        {
            let z = self.correlate(x, z)?;
            return step.apply(process.get_params(), x, &z);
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
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.step_with_rate_shock(process, t, dt, x, z).map(|_| ())
    }

    fn work_size(&self, _process: &CreditLineProcess) -> usize {
        0
    }

    fn applies_correlation_internally(&self) -> bool {
        self.cholesky_factor.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::process::credit_line::{CreditSpreadParams, UtilizationParams};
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
        // Piecewise OU transition from 0.3 to 0.8, Decimal 60-digit precision.
        let expected = 0.020684822921351407;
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
        disc.step(
            &process,
            0.0,
            0.1,
            &mut state,
            &[0.3, -0.4, 1.0],
            &mut [0.0; 3],
        )
        .unwrap();
        // Rank-two Gaussian loading at rho=-.5. Exact OU transitions
        // (Decimal) and Andersen's quadratic CIR branch (Python math).
        let expected = [
            0.6092545299052754,
            0.04843802956379041,
            0.015464886320940235,
        ];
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
        assert!((x[0] - 0.5004987520807318).abs() < 1e-14);

        // Fixed rate should stay constant
        assert_eq!(x[1], 0.05);

        // Credit spread should drift toward mean
        assert!((x[2] - 0.015008748045993633).abs() < 1e-14);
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
        // Andersen (2008) exponential mixture sampled with Python erfc tails.
        for (z, expected) in [
            (2., 0.011752892780175184),
            (2.5, 0.05008247271919813),
            (3., 0.09513102939654636),
            (3.5, 0.1470357425932941),
        ] {
            assert!((step(z) - expected).abs() < 1e-13);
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
        let u0 = 0.2_f64;

        let mut x = [u0, 0.05, 0.015];
        let z = [0.0, 0.0, 0.0];
        let mut work = vec![0.0; disc.work_size(&process)];
        disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        // Exact OU conditional mean, Decimal 60-digit evaluation.
        assert!((x[0] - 0.31804080208621).abs() < 1e-12);
    }

    /// Item 7: the exact OU transition must also carry the correct conditional
    /// variance, again without the clamp doing the work. Averaging the stepped
    /// utilization over many independent shocks (with θ interior and modest σ
    /// so the clamp essentially never fires) must recover the exact mean.
    #[test]
    fn utilization_step_matches_conditional_mean_and_variance() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let utilization = UtilizationParams::new(1.0, 0.5, 0.05).expect("valid utilization params");
        let interest_rate = InterestRateSpec::Fixed { rate: 0.05 };
        let credit_spread = CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap();
        let params = CreditLineProcessParams::new(utilization, interest_rate, credit_spread);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).expect("ok");

        let dt = 0.08333333333333333;
        let u0 = 0.5_f64; // start at the mean → simulated mean must stay at θ

        let n = 20_000usize;
        let mut rng = PhiloxRng::new(20240517);
        let mut normals = vec![0.0f64; n];
        rng.fill_std_normals(&mut normals).expect("normal draws");

        let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
        let mut work = vec![0.0; disc.work_size(&process)];
        for &z0 in &normals {
            let mut x = [u0, 0.05, 0.015];
            let z = [z0, 0.0, 0.0];
            disc.step(&process, 0.0, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");
            stats.update(x[0]).unwrap();
        }
        // Analytic OU moments at 1/12Y, kappa 1 and sigma .05.
        // Four Gaussian sample standard errors for 20,000 independent shocks.
        let mean = stats.get_mean().unwrap().unwrap();
        let variance = stats.get_variance().unwrap().unwrap();
        assert!((mean - 0.5).abs() < 0.000392, "mean {mean}");
        assert!(
            (variance - 0.00019189784388673237).abs() < 0.000007676,
            "variance {variance}"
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
        let expected = 0.03999000499833375;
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
