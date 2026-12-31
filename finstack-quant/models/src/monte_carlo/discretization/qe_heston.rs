//! Quadratic-Exponential (QE) scheme for Heston variance process.
//!
//! The QE scheme (Andersen, 2008) samples a nonnegative variance at each step.
//!
//! Reference: Andersen (2008) - "Simple and efficient simulation of the Heston stochastic volatility model".
//!

use super::super::process::heston::HestonProcess;
use super::super::traits::{Discretization, PathState, StateKey, StepInterval};
use super::qe_common::{QeStepConstants, qe_regime_from_constants};
use finstack_quant_core::math::scaled::ScaledFloat as Scale;

/// QE discretization for Heston model.
///
/// This scheme evolves the CIR variance and the spot price together.
///
/// # Algorithm
///
/// For variance:
/// - Compute ψ = s²/m² (scaled variance)
/// - If ψ <= ψ_c: use a squared shifted normal.
/// - If ψ > ψ_c: use an exponential mixture with a point mass at zero.
///
/// For spot:
/// - Use a martingale-corrected log update with integrated variance approximation
///
/// # Integrated Variance
///
/// With positive volatility of variance, the spot update uses Andersen's
/// trapezoidal estimate `dt * (v_left + v_right) / 2`. Deterministic
/// variance uses the exact mean-reverting integral. Each receiving event
/// carries the same full integral under [`StateKey::HestonIntegratedVariance`],
/// before the leverage split into correlated and independent shocks.
#[derive(Debug, Clone)]
pub struct QeHeston {
    /// Process identity for which `prepared_steps` were computed.
    prepared_process_id: Option<u64>,
    /// Interval constants shared by paths on the prepared grid.
    prepared_steps: Vec<QeHestonStepConstants>,
}

/// Per-step precomputed QE-Heston constants for one grid interval.
#[derive(Debug, Clone, Copy)]
struct QeHestonStepConstants {
    t: f64,
    end: f64,
    dt: f64,
    qe: QeStepConstants,
    log_drift_increment: Option<f64>,
    a_times_sigma: Scale,
    one_minus_rho_sq: f64,
}

impl QeHeston {
    pub(in crate::monte_carlo) const STEP_BYTES: usize = size_of::<QeHestonStepConstants>();

    /// Create a new QE Heston discretization with default settings.
    pub fn new() -> Self {
        Self {
            prepared_process_id: None,
            prepared_steps: Vec::new(),
        }
    }

    /// Keep the ordinary QE-M arithmetic, but avoid losing either half
    /// when a subnormal width or product can round it away.
    #[inline]
    fn integrated_variance(v_t: f64, v_next: f64, dt: f64) -> f64 {
        let half = 0.5 * dt;
        let value = half * v_t + half * v_next;
        if half < f64::MIN_POSITIVE || value < f64::MIN_POSITIVE {
            Scale::new(v_t)
                .add_scaled(Scale::new(v_next))
                .mul_scaled(Scale::new(dt))
                .mul_scaled(Scale::new(0.5))
                .at_exponent(0)
        } else {
            value
        }
    }

    #[inline]
    fn interval(
        &self,
        process: &HestonProcess,
        t: f64,
        end: f64,
        dt: f64,
    ) -> QeHestonStepConstants {
        let model = process.params().model;
        let qe = QeStepConstants::new(
            model.get_kappa(),
            model.get_theta(),
            model.get_vol_of_vol(),
            dt,
        );
        let rho = model.get_rho();
        // Factor rho before the width and retain kappa-rho*sigma/2
        // as a signed scaled value through the entire coefficient.
        let rate = Scale::new(model.get_kappa()).add_scaled(
            Scale::new(-0.5)
                .mul_scaled(Scale::new(rho))
                .mul_scaled(Scale::new(model.get_vol_of_vol())),
        );
        let a_times_sigma = Scale::new(rho).mul_scaled(
            Scale::new(1.0).add_scaled(rate.mul_scaled(Scale::new(dt)).mul_scaled(Scale::new(0.5))),
        );
        QeHestonStepConstants {
            t,
            end,
            dt,
            qe,
            log_drift_increment: process.log_drift_increment(t, end).ok(),
            a_times_sigma,
            one_minus_rho_sq: (1.0 - rho) * (1.0 + rho),
        }
    }

    #[inline]
    fn indexed_interval(
        &self,
        process: &HestonProcess,
        interval: StepInterval,
    ) -> QeHestonStepConstants {
        if self.prepared_process_id == Some(process.instance_id())
            && let Some(c) = self.prepared_steps.get(interval.index)
            && c.t.to_bits() == interval.t.to_bits()
            && c.dt.to_bits() == interval.dt.to_bits()
        {
            return *c;
        }
        self.interval(process, interval.t, interval.t + interval.dt, interval.dt)
    }

    #[inline]
    fn advance(
        &self,
        process: &HestonProcess,
        c: QeHestonStepConstants,
        x: &mut [f64],
        z: &[f64],
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::Error;
        if !c.t.is_finite()
            || c.t < 0.0
            || !c.end.is_finite()
            || c.end <= c.t
            || !c.dt.is_finite()
            || c.dt <= 0.0
        {
            return Err(Error::Validation("invalid Heston QE-M interval".into()));
        }
        if x.len() != 2 || z.len() != 2 {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        }
        let m = process.params().model;
        let v = x[1];
        if !v.is_finite()
            || v < 0.0
            || !x[0].is_finite()
            || x[0] <= 0.0
            || !z[0].is_finite()
            || !z[1].is_finite()
        {
            return Err(Error::Validation(
                "invalid Heston state or innovations".into(),
            ));
        }
        let rho = m.get_rho();
        if !(rho > -1.0 && rho < 1.0) {
            return Err(Error::Validation("invalid Heston correlation".into()));
        }
        let regime = qe_regime_from_constants(v, m.get_vol_of_vol(), c.dt, 1.5, c.qe)?;
        let (v_next, leverage, integrated) = if m.get_vol_of_vol() == 0.0 {
            let v_next = regime.sample(z[1])?;
            let integral = crate::volatility::heston::HestonParams::new(
                v,
                m.get_kappa(),
                m.get_theta(),
                m.get_vol_of_vol(),
                m.get_rho(),
            )?
            .mean_integral(c.dt)?
            .checked_value()?;
            (v_next, 0.0, integral)
        } else {
            let (v_next, leverage) =
                regime.sample_and_leverage(z[1], c.a_times_sigma, m.get_vol_of_vol())?;
            (v_next, leverage, Self::integrated_variance(v, v_next, c.dt))
        };
        if !v_next.is_finite()
            || v_next < 0.0
            || !integrated.is_finite()
            || integrated < 0.0
            || (integrated == 0.0 && (v > 0.0 || v_next > 0.0 || m.get_vol_of_vol() == 0.0))
        {
            return Err(Error::Internal(
                "Heston QE-M cell variance is not representable".into(),
            ));
        }
        let residual_variance = if m.get_vol_of_vol() == 0.0 {
            integrated
        } else {
            c.one_minus_rho_sq * integrated
        };
        let log_growth = c
            .log_drift_increment
            .ok_or_else(|| Error::Validation("Heston carry unavailable on interval".into()))?
            + leverage
            - 0.5 * residual_variance
            + if residual_variance < f64::MIN_POSITIVE && m.get_vol_of_vol() > 0.0 {
                c.one_minus_rho_sq.sqrt() * integrated.sqrt() * z[0]
            } else {
                residual_variance.sqrt() * z[0]
            };
        let spot = super::exact::gbm_spot(x[0], log_growth)?;
        x[0] = spot;
        x[1] = v_next;
        Ok(integrated)
    }
}

impl Default for QeHeston {
    fn default() -> Self {
        Self::new()
    }
}

impl Discretization<HestonProcess> for QeHeston {
    fn preparation_bytes(&self, _process: &HestonProcess, steps: usize) -> usize {
        steps.saturating_mul(Self::STEP_BYTES)
    }
    fn scheme_id(&self) -> &'static str {
        "qe_heston"
    }

    fn step(
        &self,
        process: &HestonProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.advance(process, self.interval(process, t, t + dt, dt), x, z)
            .map(|_| ())
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &HestonProcess,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.advance(process, self.indexed_interval(process, interval), x, z)
            .map(|_| ())
    }

    #[inline]
    fn step_at_with_state(
        &self,
        interval: StepInterval,
        process: &HestonProcess,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
        node: &mut PathState,
    ) -> finstack_quant_core::Result<()> {
        if (node.time - interval.t).to_bits() != interval.dt.to_bits() {
            return Err(finstack_quant_core::Error::Validation(
                "Heston node does not match its interval".into(),
            ));
        }
        let c = if self.prepared_process_id == Some(process.instance_id())
            && let Some(c) = self.prepared_steps.get(interval.index)
            && c.t.to_bits() == interval.t.to_bits()
            && c.end.to_bits() == node.time.to_bits()
        {
            *c
        } else {
            self.interval(process, interval.t, node.time, interval.dt)
        };
        let integrated = self.advance(process, c, x, z)?;
        node.set(StateKey::HestonIntegratedVariance, integrated);
        Ok(())
    }

    fn validate_grid(
        &self,
        process: &HestonProcess,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        for pair in grid.get_times().windows(2) {
            process.log_drift_increment(pair[0], pair[1])?;
        }
        Ok(())
    }

    fn prepare(
        &mut self,
        process: &HestonProcess,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        if grid.get_num_steps() == 0 {
            self.prepared_steps.clear();
            self.prepared_process_id = None;
            return;
        }
        self.prepared_steps = grid
            .get_times()
            .windows(2)
            .zip(grid.get_dts())
            .map(|(pair, &dt)| self.interval(process, pair[0], pair[1], dt))
            .collect();
        self.prepared_process_id = Some(process.instance_id());
    }

    fn work_size(&self, _process: &HestonProcess) -> usize {
        0
    }

    fn applies_correlation_internally(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "tests/qe_heston.rs"]
mod tests;
