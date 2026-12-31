//! Discretization scheme for the credit-line multi-factor process.
//!
//! Handles three correlated factors:
//! - Utilization: exact OU transition, clamped to [0, 1]
//! - Short rate: ExactHullWhite1F (for floating) or constant (for fixed)
//! - Credit spread: QeCir (CIR process)
//!
//! When correlation is present, applies Cholesky decomposition to generate
//! correlated latent endpoint normals. The QE transform and clamping can
//! alter realized correlations.

use super::exact_hw1f::HullWhiteStep;

use crate::monte_carlo::discretization::qe_common::{QeStepConstants, qe_regime_from_constants};
use crate::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, InterestRateSpec, interpolate_rate,
};
use crate::monte_carlo::traits::{Discretization, StepInterval};
use finstack_quant_core::math::linalg::{PsdFactor, factor_correlation_matrix};
use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_sum};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

#[derive(Debug, Clone, Copy)]
enum RateStep {
    Fixed(f64),
    Floating(HullWhiteStep),
    DeterministicForward { opening: f64, rate: f64 },
}

/// Transition constants of one credit-line interval.
#[derive(Debug, Clone, Copy)]
struct CreditLineStep {
    t: f64,
    end: f64,
    dt: f64,
    util: UtilizationStep,
    rate: RateStep,
    cir_qe: Option<(QeStepConstants, f64)>,
}

/// Coefficients of the bounded utilization transition. Keep the diffusion
/// scaled until its shock has been applied, including when 2κ overflows.
#[derive(Debug, Clone, Copy)]
struct UtilizationStep {
    decay: f64,
    gain: f64,
    noise: ScaledFloat,
}

impl UtilizationStep {
    fn new(kappa: f64, sigma: f64, h: f64) -> Result<Self> {
        if !kappa.is_finite()
            || kappa <= 0.
            || !sigma.is_finite()
            || sigma < 0.
            || !h.is_finite()
            || h <= 0.
        {
            return Err(Error::Validation(
                "invalid utilization transition parameters".into(),
            ));
        }
        let a = kappa * h;
        let y = 2. * a;
        let variance = if y == 0. {
            ScaledFloat::new(h)
        } else if y < 1. {
            ScaledFloat::new(h).mul_scaled(ScaledFloat::new(-(-y).exp_m1() / y))
        } else {
            ScaledFloat::new(-0.5 * (-y).exp_m1()).div_scaled(ScaledFloat::new(kappa))
        };
        Ok(Self {
            decay: (-a).exp(),
            gain: -(-a).exp_m1(),
            noise: ScaledFloat::new(sigma).mul_scaled(variance.sqrt()?),
        })
    }

    fn apply(self, x: f64, theta: f64, z: f64) -> Result<f64> {
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&theta) || !z.is_finite() {
            return Err(Error::Validation(
                "invalid utilization state, target or shock".into(),
            ));
        }
        bounded(scaled_float_sum([
            ScaledFloat::new(x).mul_scaled(ScaledFloat::new(self.decay)),
            ScaledFloat::new(theta).mul_scaled(ScaledFloat::new(self.gain)),
            self.noise.mul_scaled(ScaledFloat::new(z)),
        ])?)
    }
}

fn bounded(value: ScaledFloat) -> Result<f64> {
    if value.significand() <= 0. {
        Ok(0.)
    } else if value.exponent() > 0 {
        Ok(1.)
    } else {
        value.checked_value()
    }
}

impl CreditLineStep {
    #[inline]
    fn compute(params: &CreditLineProcessParams, t: f64, end: f64) -> Result<Self> {
        params.validate()?;
        let dt = end - t;
        let start = params.time_offset + t;
        let finish = params.time_offset + end;
        if !t.is_finite()
            || t < 0.
            || !end.is_finite()
            || dt <= 0.
            || !start.is_finite()
            || !finish.is_finite()
            || finish <= start
        {
            return Err(Error::Validation("invalid credit-line interval".into()));
        }
        let rate = match &params.interest_rate {
            InterestRateSpec::Fixed { rate } => RateStep::Fixed(*rate),
            InterestRateSpec::Floating { params: hw, .. } => {
                RateStep::Floating(HullWhiteStep::compute(hw, start, finish)?)
            }
            InterestRateSpec::DeterministicForward { times, rates } => {
                RateStep::DeterministicForward {
                    opening: interpolate_rate(start, times, rates)?,
                    rate: interpolate_rate(finish, times, rates)?,
                }
            }
        };
        let util = &params.utilization;
        Ok(Self {
            t,
            end,
            dt,
            rate,
            util: UtilizationStep::new(util.kappa, util.sigma, dt)?,
            cir_qe: params.credit_spread.cir.as_ref().map(|cir| {
                (
                    QeStepConstants::new(cir.get_kappa(), cir.get_theta(), cir.get_sigma(), dt),
                    cir.get_sigma(),
                )
            }),
        })
    }

    fn apply(&self, params: &CreditLineProcessParams, x: &mut [f64], z: &[f64; 3]) -> Result<()> {
        let [u, rate, spread] = x else {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        };
        if !rate.is_finite()
            || !spread.is_finite()
            || *spread < 0.
            || z.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Validation(
                "invalid rate, credit spread or latent innovation".into(),
            ));
        }
        let util = &params.utilization;
        let theta = spread_linked_target(
            util.theta,
            util.spread_sensitivity,
            *spread,
            params.credit_spread.initial,
        )?;
        let next_util = self.util.apply(*u, theta, z[0])?;
        let next_rate = match self.rate {
            RateStep::Fixed(level) if level.eq(rate) => level,
            RateStep::DeterministicForward {
                opening,
                rate: level,
            } if opening.eq(rate) => level,
            RateStep::Floating(step) => step.apply(*rate, z[1])?,
            _ => {
                return Err(Error::Validation(
                    "opening deterministic rate disagrees with schedule".into(),
                ));
            }
        };
        let next_spread = match self.cir_qe {
            Some((constants, sigma)) => {
                qe_regime_from_constants(*spread, sigma, self.dt, 1.5, constants)?.sample(z[2])?
            }
            None if params.credit_spread.initial.eq(spread) => *spread,
            None => {
                return Err(Error::Validation(
                    "opening spread disagrees with constant level".into(),
                ));
            }
        };
        x.copy_from_slice(&[next_util, next_rate, next_spread]);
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
    cholesky_factor: Option<PsdFactor>,
    correlation: Option<[[f64; 3]; 3]>,
    /// Per-step precomputed OU, short-rate, and CIR-QE constants populated by
    /// [`Discretization::prepare`].
    prepared: Option<PreparedCreditLine>,
    preparation_error: Option<String>,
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
            .map(|matrix| factor_correlation_matrix(matrix.as_flattened(), 3, 0.0))
            .transpose()?;

        Ok(Self {
            cholesky_factor,
            correlation: correlation.copied(),
            prepared: None,
            preparation_error: None,
        })
    }

    /// Prepare and check every credit-line interval before drawing.
    ///
    /// # Arguments
    ///
    /// * `process` - Immutable dynamics with the same latent correlation as this scheme.
    /// * `grid` - Complete ACT/365F model-year grid, including contractual events.
    pub fn bind_grid(&mut self, process: &CreditLineProcess, grid: &TimeGrid) -> Result<()> {
        self.prepared = None;
        self.preparation_error = None;
        self.validate_pair(process)?;
        process.get_params().validate()?;
        let count = grid.get_num_steps();
        if count == 0 {
            return Ok(());
        }
        if self.preparation_bytes(process, count) > finstack_quant_core::math::MAX_WORKSPACE_BYTES {
            return Err(Error::Validation(
                "credit-line transition grid exceeds workspace budget".into(),
            ));
        }
        let mut steps = Vec::new();
        steps
            .try_reserve_exact(count)
            .map_err(|_| Error::Internal("credit-line transition allocation failed".into()))?;
        for pair in grid.get_times().windows(2) {
            steps.push(CreditLineStep::compute(
                process.get_params(),
                pair[0],
                pair[1],
            )?);
        }
        self.prepared = Some(PreparedCreditLine {
            process_id: process.instance_id(),
            steps,
        });
        Ok(())
    }

    /// Create from process (test convenience method).
    #[cfg(test)]
    pub fn from_process(process: &CreditLineProcess) -> finstack_quant_core::Result<Self> {
        Self::new(process.correlation())
    }
}

/// One clamped exact Ornstein–Uhlenbeck utilization step, with support `[0,1]`.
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
pub fn ou_exact_step(x: f64, theta: f64, kappa: f64, sigma: f64, dt: f64, z: f64) -> Result<f64> {
    UtilizationStep::new(kappa, sigma, dt)?.apply(x, theta, z)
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
///   nonzero sensitivity requires a positive reference.
pub fn spread_linked_target(
    theta: f64,
    spread_sensitivity: f64,
    spread: f64,
    spread_0: f64,
) -> Result<f64> {
    if !(0.0..=1.0).contains(&theta)
        || !spread_sensitivity.is_finite()
        || !spread.is_finite()
        || spread < 0.
        || !spread_0.is_finite()
        || spread_0 < 0.
        || (spread_0 == 0. && spread_sensitivity != 0.)
    {
        return Err(Error::Validation("invalid utilization spread link".into()));
    }
    if spread_sensitivity == 0. || spread.eq(&spread_0) {
        return Ok(theta);
    }
    let shift = ScaledFloat::new(spread - spread_0)
        .mul_scaled(ScaledFloat::new(spread_sensitivity))
        .div_scaled(ScaledFloat::new(spread_0));
    bounded(ScaledFloat::new(theta).add_scaled(shift))
}

impl CreditLineDiscretization {
    /// Check the state and shock lengths and return the correlated shocks.
    #[inline]
    fn correlate(&self, process: &CreditLineProcess, x: &[f64], z: &[f64]) -> Result<[f64; 3]> {
        self.validate_pair(process)?;
        if z.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("nonfinite credit-line shock".into()));
        }
        let (3, &[z_util, z_rate, z_spread]) = (x.len(), z) else {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        };
        if let Some(err) = &self.preparation_error {
            return Err(Error::Validation(err.clone()));
        }
        let mut correlated = [z_util, z_rate, z_spread];
        if let Some(factor) = &self.cholesky_factor {
            factor.apply(z, &mut correlated)?;
        }
        Ok(correlated)
    }

    fn validate_pair(&self, process: &CreditLineProcess) -> Result<()> {
        if self.correlation.as_ref() != process.correlation() {
            return Err(Error::Validation(
                "credit-line scheme correlation disagrees with process".into(),
            ));
        }
        Ok(())
    }

    /// Advance the credit line and return the correlated rate innovation for joint bank sampling.
    ///
    /// # Arguments
    ///
    /// * `process` - Utilization, rate and credit dynamics with the configured factor ordering.
    /// * `t` - Interval start on the process clock in years.
    /// * `end` - Actual interval endpoint on the same clock in years.
    /// * `x` - Mutable utilization, short-rate and credit-spread coordinates, in that order.
    /// * `z` - Three independent standard normal shocks in the process factor order.
    pub fn step_with_rate_shock(
        &self,
        process: &CreditLineProcess,
        t: f64,
        end: f64,
        x: &mut [f64],
        z: &[f64],
    ) -> Result<f64> {
        let z = self.correlate(process, x, z)?;
        let params = process.get_params();
        if let Some(prep) = &self.prepared
            && prep.process_id == process.instance_id()
            && let Ok(index) = prep.steps.binary_search_by(|step| step.t.total_cmp(&t))
            && prep.steps[index].end.eq(&end)
        {
            prep.steps[index].apply(params, x, &z)?;
        } else {
            CreditLineStep::compute(params, t, end)?.apply(params, x, &z)?;
        }
        Ok(z[1])
    }
}

impl Discretization<CreditLineProcess> for CreditLineDiscretization {
    fn preparation_bytes(&self, _process: &CreditLineProcess, steps: usize) -> usize {
        steps.saturating_mul(size_of::<CreditLineStep>())
    }

    fn scheme_id(&self) -> &'static str {
        "credit_line"
    }

    fn validate_grid(&self, process: &CreditLineProcess, grid: &TimeGrid) -> Result<()> {
        if self.preparation_bytes(process, grid.get_num_steps())
            > finstack_quant_core::math::MAX_WORKSPACE_BYTES
        {
            return Err(Error::Validation(
                "credit-line transition grid exceeds workspace budget".into(),
            ));
        }
        self.validate_pair(process)?;
        process.get_params().validate()?;
        for pair in grid.get_times().windows(2) {
            CreditLineStep::compute(process.get_params(), pair[0], pair[1])?;
        }
        Ok(())
    }

    fn prepare(&mut self, process: &CreditLineProcess, time_grid: &TimeGrid) {
        if let Err(error) = self.bind_grid(process, time_grid) {
            self.preparation_error = Some(error.to_string());
        }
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
            let z = self.correlate(process, x, z)?;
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
        self.step_with_rate_shock(process, t, t + dt, x, z)
            .map(|_| ())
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
    fn utilization_retains_scaled_noise_and_spread_response() {
        // Exact binary examples from the accepted credit-line record.
        assert_eq!(
            spread_linked_target(0.25, f64::from_bits(1), 2f64.powi(72), 2f64.powi(-1000)).unwrap(),
            0.5
        );
        assert_eq!(
            ou_exact_step(0.4, 0.5, 2f64.powi(1023), 2f64.powi(512), 1., 0.25).unwrap(),
            0.75
        );
        assert!(spread_linked_target(0.25, 0.2, 0., 0.).is_err());
        assert_eq!(spread_linked_target(0.25, 0., 0., 0.).unwrap(), 0.25);
        assert!((spread_linked_target(0.25, 0.2, 0., 0.02).unwrap() - 0.05).abs() < 1e-15);
    }

    #[test]
    fn deterministic_reversion_uses_opening_spread_and_commits_atomically() {
        // Independent one-year half-life examples from record 11.
        let params = CreditLineProcessParams::new(
            UtilizationParams::new(std::f64::consts::LN_2, 0.25, 0.)
                .unwrap()
                .with_spread_sensitivity(0.2)
                .unwrap(),
            InterestRateSpec::Fixed { rate: -0.01 },
            CreditSpreadParams::new(std::f64::consts::LN_2, 0., 0., 0.02).unwrap(),
        );
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::from_process(&process).unwrap();
        for (spread, expected_u, expected_s) in [(0.04, 0.425, 0.02), (0.02, 0.325, 0.01)] {
            let mut state = [0.4, -0.01, spread];
            disc.step_with_rate_shock(&process, 0., 1., &mut state, &[3., 2., 1.])
                .unwrap();
            assert!((state[0] - expected_u).abs() < 1e-15);
            assert!((state[2] - expected_s).abs() < 1e-15);
        }
        let mut invalid = [0.4, 0.01, 0.02];
        assert!(
            disc.step_with_rate_shock(&process, 0., 1., &mut invalid, &[0.; 3])
                .is_err()
        );
        assert_eq!(invalid, [0.4, 0.01, 0.02]);
    }

    #[test]
    fn literal_spread_and_closed_forward_grid() {
        let process = CreditLineProcess::new(CreditLineProcessParams::new(
            UtilizationParams::new(1., 0.25, 0.).unwrap(),
            InterestRateSpec::DeterministicForward {
                times: vec![0., 0.5],
                rates: vec![-0.01, 0.03],
            },
            CreditSpreadParams::constant(0.).unwrap(),
        ));
        let disc = CreditLineDiscretization::from_process(&process).unwrap();
        let mut state = process.get_params().initial_state(0.25).unwrap();
        assert!(
            disc.validate_grid(&process, &TimeGrid::uniform(1., 2).unwrap())
                .is_err()
        );
        disc.step_with_rate_shock(&process, 0., 0.5, &mut state, &[2., -1., 3.])
            .unwrap();
        assert_eq!(state[1], 0.03);
        assert_eq!(state[2], 0.);
        assert!(
            disc.step_with_rate_shock(&process, 0.5, 0.75, &mut state, &[0.; 3])
                .is_err()
        );
        assert!(process.get_params().initial_state(1.01).is_err());
    }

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

    #[test]
    fn clamped_proposal_has_boundary_mass_and_grid_dependent_mean() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;
        use finstack_quant_core::math::stats::OnlineStats;
        // Record 11: a one-year Gaussian proposal with mean .1 and
        // standard deviation .4. The two-cell reference is the independent
        // integral over the first cell's interior and its two boundary atoms.
        const K: f64 = std::f64::consts::LN_2;
        const VOL: f64 = 0.543_822_394_756_698_1;
        let mut rng = PhiloxRng::with_stream(1826, 0);
        let mut normals = vec![0.; 300_000];
        rng.fill_std_normals(&mut normals).unwrap();
        let mut one = OnlineStats::new();
        let mut two = OnlineStats::new();
        let mut outcomes = Vec::with_capacity(100_000);
        for z in normals.as_chunks::<3>().0 {
            let terminal = ou_exact_step(0.2, 0., K, VOL, 1., z[0]).unwrap();
            outcomes.push(terminal);
            one.update(terminal).unwrap();
            let mid = ou_exact_step(0.2, 0., K, VOL, 0.5, z[1]).unwrap();
            two.update(ou_exact_step(mid, 0., K, VOL, 0.5, z[2]).unwrap())
                .unwrap();
        }
        // Five binomial standard errors for counts. For means use the
        // bounded-variable SD limit of .5 over 100,000 independent trials.
        assert!(
            outcomes
                .iter()
                .filter(|&&u| u == 0.)
                .count()
                .abs_diff(40_129)
                <= 776
        );
        assert!(
            outcomes
                .iter()
                .filter(|&&u| u == 1.)
                .count()
                .abs_diff(1_222)
                <= 175
        );
        assert!((one.get_mean().unwrap().unwrap() - 0.212_844_04).abs() < 0.00791);
        assert!((two.get_mean().unwrap().unwrap() - 0.230_815_68).abs() < 0.00791);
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
        let mut rng = PhiloxRng::with_stream(20240517, 0);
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

            let mut x_prep = proc.get_params().initial_state(0.5).unwrap();
            let mut x_dir = x_prep;
            let mut w_prep = vec![0.0; prepared.work_size(&proc)];
            let mut w_dir = vec![0.0; direct.work_size(&proc)];
            for i in 0..grid.get_num_steps() {
                let z = [
                    ((i as f64 + 1.0) * 0.27).sin(),
                    ((i as f64 + 2.0) * 0.41).cos(),
                    ((i as f64 + 3.0) * 0.53).sin(),
                ];
                let iv = StepInterval {
                    index: i,
                    t: grid.get_time(i).unwrap(),
                    dt: grid.get_dt(i).unwrap(),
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
                let mut x_o_prep = [0.4, 0.045, 0.018];
                let mut x_o_dir = x_o_prep;
                let iv = StepInterval {
                    index: 2,
                    t: grid.get_time(2).unwrap(),
                    dt: grid.get_dt(2).unwrap(),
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
