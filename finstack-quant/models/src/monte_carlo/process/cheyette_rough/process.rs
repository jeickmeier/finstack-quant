//! Cheyette rough-volatility process parameters and [`StochasticProcess`] implementation.

use super::base_volatility::BaseVolatility;
use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::traits::{PathState, ProcessMetadata, StateKey, StochasticProcess};
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::math::{interp::Interpolator, summation::scaled_sum};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_CHEYETTE_ROUGH_PROCESS_ID: AtomicU64 = AtomicU64::new(1);

/// Cheyette + rough stochastic volatility model parameters.
///
/// Encapsulates all inputs required to define the Cheyette dynamics with a
/// rough vol driver. Serialization preserves both the base-volatility curve
/// and initial-forward curve; deserialization validates the complete model
/// through the same constructor used for market inputs.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, try_from = "RawCheyetteRoughVolParams")]
#[schemars(!try_from)]
pub struct CheyetteRoughVolParams {
    /// Mean reversion of the short rate (κ ≥ 0).
    pub(crate) kappa: f64,
    /// Base volatility term structure σ₀(t) for the rate process.
    pub(crate) sigma_base: BaseVolatility,
    /// Hurst exponent H ∈ (0, 0.5) for the rough vol driver.
    pub(crate) hurst: HurstExponent,
    /// Vol-of-vol scaling (η ≥ 0).
    pub(crate) eta: f64,
    /// Correlation between rate and vol innovations ρ ∈ [-1, 1].
    pub(crate) rho: f64,
    /// Time knots for the initial forward rate curve φ(t) = f(0, t).
    phi_times: Vec<f64>,
    /// Value knots for the initial forward rate curve φ(t) = f(0, t).
    phi_values: Vec<f64>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCheyetteRoughVolParams {
    kappa: f64,
    sigma_base: BaseVolatility,
    hurst: HurstExponent,
    eta: f64,
    rho: f64,
    phi_times: Vec<f64>,
    phi_values: Vec<f64>,
}

impl TryFrom<RawCheyetteRoughVolParams> for CheyetteRoughVolParams {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawCheyetteRoughVolParams) -> finstack_quant_core::Result<Self> {
        if raw.phi_times.len() != raw.phi_values.len() {
            return Err(finstack_quant_core::Error::Validation(
                "CheyetteRoughVol phi times and values must have equal length".to_string(),
            ));
        }
        let phi_points: Vec<_> = raw.phi_times.into_iter().zip(raw.phi_values).collect();
        Self::new(
            raw.kappa,
            raw.sigma_base,
            raw.hurst,
            raw.eta,
            raw.rho,
            &phi_points,
        )
    }
}

impl CheyetteRoughVolParams {
    /// Create new Cheyette + rough vol parameters with full validation.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean reversion speed (must be nonnegative and finite)
    /// * `sigma_base` - Deterministic rate volatility σ₀(t), in decimal rate units per square-root model year.
    /// * `hurst` - Hurst exponent; must be strictly between zero and one half
    /// * `eta` - Vol-of-vol (must be nonnegative and finite)
    /// * `rho` - Rate-vol correlation (must be in \[-1, 1\] and finite)
    /// * `phi_points` - Initial forward rate curve as (time, rate) pairs;
    ///   must have at least one point, times non-negative and increasing
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when any parameter is out
    /// of range.
    pub fn new(
        kappa: f64,
        sigma_base: BaseVolatility,
        hurst: HurstExponent,
        eta: f64,
        rho: f64,
        phi_points: &[(f64, f64)],
    ) -> finstack_quant_core::Result<Self> {
        let (phi_times, phi_values): (Vec<f64>, Vec<f64>) = phi_points.iter().copied().unzip();
        let params = Self {
            kappa,
            sigma_base,
            hurst,
            eta,
            rho,
            phi_times,
            phi_values,
        };
        params.validate()?;
        Ok(params)
    }

    /// Check the parameter domains and complete shift schedule.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when any parameter is
    /// out of range.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let Self {
            kappa,
            hurst,
            eta,
            rho,
            ..
        } = *self;
        if kappa < 0.0 || !kappa.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CheyetteRoughVol parameter kappa must be nonnegative and finite, got {kappa}"
            )));
        }
        if eta < 0.0 || !eta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CheyetteRoughVol parameter eta must be nonnegative and finite, got {eta}"
            )));
        }
        if !(-1.0..=1.0).contains(&rho) || !rho.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CheyetteRoughVol parameter rho must be in [-1, 1], got {rho}"
            )));
        }
        super::super::validate_piecewise_knots(
            &self.phi_times,
            &self.phi_values,
            true,
            "CheyetteRoughVol phi_points",
        )?;

        if !hurst.is_rough() {
            return Err(finstack_quant_core::Error::Validation(
                "rough paths require 0 < H < 0.5".into(),
            ));
        }

        Ok(())
    }

    /// Interpolate the initial forward rate φ(t) = f(0, t) at time `t`.
    ///
    /// Uses linear interpolation between knots and flat extrapolation at the
    /// boundaries.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite nonnegative time in model years for the signed annual rate.
    pub fn phi(&self, t: f64) -> finstack_quant_core::Result<f64> {
        if !t.is_finite() || t < 0. {
            return Err(finstack_quant_core::Error::Validation(
                "invalid Cheyette shift time".into(),
            ));
        }
        let i = self.phi_times.partition_point(|&v| v <= t);
        if i == 0 || i == self.phi_times.len() {
            return Ok(self.phi_values[i.saturating_sub(1)]);
        }
        Interpolator::linear_segment(
            (self.phi_times[i - 1], self.phi_values[i - 1]),
            (self.phi_times[i], self.phi_values[i]),
            t,
        )
    }
}

/// Cheyette + rough stochastic volatility process.
///
/// State: \[x, y\] where x is the rate deviation from the initial forward
/// curve and y is the accumulated variance state.
///
/// Factors are Brownian drive, newest-cell residual and independent innovation.
///
/// The short rate is reconstructed as r(t) = x(t) + φ(t) and written to
/// [`crate::monte_carlo::traits::StateKey::ShortRate`] in [`populate_path_state`](StochasticProcess::populate_path_state).
#[derive(Debug, Clone)]
pub struct CheyetteRoughVolProcess {
    /// Monotonic process identity for O(1) discretization cache matching.
    id: u64,
    /// Model parameters.
    params: CheyetteRoughVolParams,
}

impl CheyetteRoughVolProcess {
    /// Create an immutable rough process.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated dynamics and schedules on the model-year clock.
    pub fn new(params: CheyetteRoughVolParams) -> Self {
        Self {
            id: NEXT_CHEYETTE_ROUGH_PROCESS_ID.fetch_add(1, Ordering::Relaxed),
            params,
        }
    }

    /// Get a reference to the process parameters.
    pub fn params(&self) -> &CheyetteRoughVolParams {
        &self.params
    }

    /// Monotonic identity for O(1) discretization cache matching.
    #[inline]
    pub(crate) fn id(&self) -> u64 {
        self.id
    }
}

impl StochasticProcess for CheyetteRoughVolProcess {
    fn dim(&self) -> usize {
        2 // x (rate state) and y (variance state)
    }

    fn num_factors(&self) -> usize {
        3
    } // Brownian drive, near residual, independent model draw

    fn hurst_exponent(&self) -> Option<f64> {
        Some(self.params.hurst.get_value())
    }

    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("cheyette_rough_frozen_amplitude")
    }

    fn drift(&self, _t: f64, _x: &[f64], _out: &mut [f64]) -> finstack_quant_core::Result<()> {
        Err(finstack_quant_core::Error::Validation(
            "rough drift requires a grid-bound history".into(),
        ))
    }

    fn diffusion(&self, _t: f64, _x: &[f64], _out: &mut [f64]) -> finstack_quant_core::Result<()> {
        Err(finstack_quant_core::Error::Validation(
            "rough diffusion requires a grid-bound history".into(),
        ))
    }

    #[inline]
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        self.validate_initial_state(x)?;
        let rate = scaled_sum(&[x[0], self.params.phi(state.time)?])?;
        state.set(StateKey::ShortRate, rate);
        Ok(())
    }

    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        if initial_state[1] < 0. {
            return Err(finstack_quant_core::Error::Validation(
                "Cheyette y must be nonnegative".into(),
            ));
        }
        Ok(())
    }
}

impl ProcessMetadata for CheyetteRoughVolProcess {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("CheyetteRoughVol");
        params.add_param("kappa", self.params.kappa);
        params.add_param("H", self.params.hurst.get_value());
        params.add_param("eta", self.params.eta);
        params.add_param("rho", self.params.rho);

        params.with_factors(vec!["x".to_string(), "y".to_string()])
    }
}
