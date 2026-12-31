//! Per-request controls and actual work for the finite-pool projection.
use super::pricer::{
    CdsTranchePricer, GRID_STEP, INTEGRATION_MAX_DEPTH, INTEGRATION_MAX_EVALS,
    INTEGRATION_TOLERANCE,
};
use crate::cds_tranche::{CdsTranche, TrancheLimits};
use finstack_quant_core::{Error, Result};
use std::sync::{Arc, Mutex};

/// Operational diagnostics of a complete daily tranche projection.
/// Quadrature estimates measure panel and scale agreement, not true model error.
#[derive(Debug, Default, Clone, Copy)]
pub struct TrancheWork {
    /// Number of factor nodes, including both Student-t rules and nested normals.
    pub factor_evaluations: u64,
    /// Finite conditional distribution state visits over all dates and legs.
    pub state_visits: u64,
    /// Largest per-cap one-sided adjacent-grid allowance, in original pool units.
    pub grid_allowance: f64,
    /// Largest observed adaptive panel sum or scale-rule allowance in solver units.
    pub estimator: f64,
    /// Number of live civil closes.
    pub closes: usize,
    /// Absolute allowance per normalized erosion channel, including cap differencing.
    pub channel_allowance: f64,
    /// Two-sided normal mass charged per truncated factor axis.
    pub omitted_normal_mass: f64,
    /// Maximum arithmetic allowance per normalized erosion channel.
    pub arithmetic_allowance: f64,
}

#[derive(Clone)]
pub(super) struct ProjectionBudget {
    limits: TrancheLimits,
    pub(super) tolerance: f64,
    pub(super) scale: f64,
    width: f64,
    pub(super) step: f64,
    pub(super) work: Arc<Mutex<TrancheWork>>,
}

impl CdsTranchePricer {
    pub(super) fn for_projection(&self, tranche: &CdsTranche) -> Result<Self> {
        let erosion = tranche.erosion()?;
        let limits = tranche.settlement.limits;
        let direct = erosion.eff_detach - erosion.eff_attach <= 2.0 * INTEGRATION_TOLERANCE;
        let scale = if direct {
            1.0
        } else {
            erosion.pool_factor / erosion.interval.width()
        };
        let tolerance = (limits.normalized_tolerance / (8.0 * scale)).min(INTEGRATION_TOLERANCE);
        let arithmetic_allowance = 32.0 * f64::EPSILON * scale;
        let omitted_normal_mass = 1.524e-23;
        let channel_allowance =
            2.0 * scale * (tolerance + 2.0 * omitted_normal_mass) + arithmetic_allowance;
        if !scale.is_finite() || tolerance <= 0.0 || channel_allowance > limits.normalized_tolerance
        {
            return Err(Error::Validation(
                "unresolved normalized tranche loss precision".into(),
            ));
        }
        let mut scoped = self.clone();
        scoped.budget = Some(ProjectionBudget {
            limits,
            tolerance,
            scale,
            width: erosion.interval.width(),
            step: limits.grid_step / erosion.pool_factor,
            work: Arc::new(Mutex::new(TrancheWork {
                channel_allowance,
                omitted_normal_mass,
                arithmetic_allowance,
                ..TrancheWork::default()
            })),
        });
        Ok(scoped)
    }

    pub(super) fn integration_tolerance(&self) -> f64 {
        self.budget
            .as_ref()
            .map_or(INTEGRATION_TOLERANCE, |b| b.tolerance)
    }
    pub(super) fn integration_depth(&self) -> usize {
        self.budget
            .as_ref()
            .map_or(INTEGRATION_MAX_DEPTH, |b| b.limits.max_depth)
    }
    pub(super) fn step(&self) -> f64 {
        self.budget.as_ref().map_or(GRID_STEP, |b| b.step)
    }
    pub(super) fn remaining_factors(&self) -> usize {
        self.budget.as_ref().map_or(INTEGRATION_MAX_EVALS, |b| {
            let used = b
                .work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .factor_evaluations;
            usize::try_from(b.limits.max_factor_evaluations.saturating_sub(used))
                .unwrap_or(usize::MAX)
                .min(INTEGRATION_MAX_EVALS)
        })
    }
    pub(super) fn charge_work(&self, factors: usize, states: usize) -> Result<()> {
        if let Some(b) = &self.budget {
            let mut work = b
                .work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            work.factor_evaluations = work
                .factor_evaluations
                .checked_add(factors as u64)
                .filter(|&n| n <= b.limits.max_factor_evaluations)
                .ok_or_else(|| {
                    Error::Validation("aggregate tranche factor budget exhausted".into())
                })?;
            work.state_visits = work
                .state_visits
                .checked_add(states as u64)
                .filter(|&n| n <= b.limits.max_state_visits)
                .ok_or_else(|| {
                    Error::Validation("aggregate tranche state budget exhausted".into())
                })?;
        }
        Ok(())
    }
    pub(super) fn record_estimate(&self, value: f64) {
        if let Some(b) = &self.budget {
            let mut work = b
                .work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            work.estimator = work.estimator.max(value);
        }
    }
    pub(super) fn check_grid(&self, live_allowance: f64) -> Result<()> {
        if let Some(b) = &self.budget {
            let mut work = b
                .work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // A direct band is supplied in normalized tranche units. A
            // cap is supplied in fractions of the live pool. Convert each
            // to the original pool basis used by the reported allowance.
            let allowance = live_allowance * b.scale * b.width;
            if !allowance.is_finite() || allowance > work.grid_allowance {
                if !allowance.is_finite()
                    || work.channel_allowance + 2.0 * b.scale * live_allowance
                        > b.limits.normalized_tolerance
                {
                    return Err(Error::Validation(
                        "adjacent tranche grid cannot resolve requested tolerance".into(),
                    ));
                }
                work.grid_allowance = allowance;
            }
        }
        Ok(())
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl ProjectionBudget {
    /// Launch independent closes only when the remaining budget can pay
    /// for every selected date even at its hard per-integral ceiling.
    /// The last few closes run serially under their exact residual limits.
    pub(super) fn batch(&self, states_per_factor: usize, integrals: usize) -> usize {
        let used = self
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let factors = integrals as u64 * INTEGRATION_MAX_EVALS as u64;
        let factor_room = self
            .limits
            .max_factor_evaluations
            .saturating_sub(used.factor_evaluations)
            / factors;
        let state_room = self
            .limits
            .max_state_visits
            .saturating_sub(used.state_visits)
            / (factors * states_per_factor as u64);
        factor_room.min(state_room).clamp(1, 32) as usize
    }

    pub(super) fn merge(&self, day: TrancheWork) {
        let mut aggregate = self
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        aggregate.factor_evaluations += day.factor_evaluations;
        aggregate.state_visits += day.state_visits;
        aggregate.estimator = aggregate.estimator.max(day.estimator);
    }
}
