//! Frequency response of named cycle filters.
use super::response::validate_grid;
use crate::{check_work, check_workspace, filters::baxter_king_weights};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Time-series filter whose theoretical transfer function is evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ResponseFilter {
    /// Infinite-history HP trend.
    HpTrend {
        /// Finite nonnegative second-difference penalty.
        lambda: f64,
    },
    /// Infinite-history HP cycle.
    HpCycle {
        /// Finite nonnegative second-difference penalty.
        lambda: f64,
    },
    /// Symmetric truncated band pass with zero mean response.
    BaxterKing {
        /// Shortest cycle length in observations, at least two.
        low: f64,
        /// Longest cycle length in observations, above low.
        high: f64,
        /// Positive truncation length on each side.
        order: usize,
    },
    /// One-sided differencing benchmark, independent of estimated slopes.
    HamiltonDifference {
        /// Positive difference lag in observations.
        horizon: u32,
    },
}

/// Analytical filter evaluation grid and parameter values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilterResponseSpec {
    /// Selected filter and its parameters.
    pub filter: ResponseFilter,
    /// Increasing frequencies in cycles per observation from zero to 0.5.
    pub frequency: Vec<f64>,
}

/// Full complex filter response on the requested grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilterResponseFit {
    /// Filter and supplied parameters.
    pub filter: ResponseFilter,
    /// Frequencies in cycles per observation.
    pub frequency: Vec<f64>,
    /// Signed in-phase weights.
    pub real: Vec<f64>,
    /// Quadrature weights using negative exponent convention.
    pub imaginary: Vec<f64>,
    /// Dimensionless amplitude response.
    pub gain: Vec<f64>,
    /// Signed angle in radians, absent at gain zero.
    pub phase: Vec<Option<f64>>,
}

/// Evaluate analytical HP responses, a finite symmetric band pass or a horizon difference.
///
/// # Arguments
///
/// * `spec` - Filter parameters and increasing nonnegative frequencies in cycles
///   per observation. HP describes the interior limit without boundary corrections.
///
/// # Errors
///
/// Rejects unsupported grids, penalties, windows or horizons and excessive work.
pub fn filter_response(spec: &FilterResponseSpec) -> Result<FilterResponseFit> {
    validate_grid(&spec.frequency)?;
    let n = spec.frequency.len();
    let order = match spec.filter {
        ResponseFilter::BaxterKing { order, .. } => order,
        _ => 0,
    };
    check_workspace(
        n.saturating_mul(6)
            .saturating_add(order.saturating_mul(2))
            .saturating_add(1),
    )?;
    check_work(n.saturating_mul(order.saturating_add(1)), "Filter response")?;
    let weights = match spec.filter {
        ResponseFilter::BaxterKing { low, high, order } => baxter_king_weights(low, high, order)?,
        ResponseFilter::HamiltonDifference { horizon: 0 } => {
            return Err(Error::Validation(
                "Difference horizon must be positive".into(),
            ));
        }
        ResponseFilter::HpCycle { lambda } | ResponseFilter::HpTrend { lambda }
            if !lambda.is_finite() || lambda < 0. =>
        {
            return Err(Error::Validation(
                "HP penalty must be nonnegative and finite".into(),
            ));
        }
        _ => Vec::new(),
    };
    let mut fit = FilterResponseFit {
        filter: spec.filter,
        frequency: spec.frequency.clone(),
        real: Vec::with_capacity(n),
        imaginary: Vec::with_capacity(n),
        gain: Vec::with_capacity(n),
        phase: Vec::with_capacity(n),
    };
    for &f in &spec.frequency {
        let (re, im) = match spec.filter {
            ResponseFilter::HpCycle { lambda } | ResponseFilter::HpTrend { lambda } => {
                let v = elementary::powi(2. * elementary::sin(PI * f), 4);
                let w = lambda * v;
                let trend = if w.is_infinite() {
                    (1. / lambda) / v
                } else {
                    1. / (1. + w)
                };
                let cycle = if w.is_infinite() { 1. } else { w / (1. + w) };
                (
                    if matches!(spec.filter, ResponseFilter::HpCycle { .. }) {
                        cycle
                    } else {
                        trend
                    },
                    0.,
                )
            }
            ResponseFilter::BaxterKing { order, .. } => {
                let response = neumaier_sum((1..=order).map(|j| {
                    -4. * weights[order + j]
                        * elementary::powi(elementary::sin(PI * f * j as f64), 2)
                }))?;
                (response, 0.)
            }
            ResponseFilter::HamiltonDifference { horizon } => {
                let t = (f * f64::from(horizon)).fract();
                // An exact half-turn has no quadrature component.
                if t.total_cmp(&0.5).is_eq() {
                    (2., 0.)
                } else {
                    (
                        2. * elementary::powi(elementary::sin(PI * t), 2),
                        elementary::sin(TAU * t),
                    )
                }
            }
        };
        let gain = elementary::hypot(re, im);
        fit.real.push(re);
        fit.imaginary.push(im);
        fit.gain.push(gain);
        fit.phase
            .push((gain > 0.).then(|| elementary::atan2(im, re)));
    }
    Ok(fit)
}
