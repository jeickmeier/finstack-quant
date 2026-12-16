//! Signed partial sums as in Shin, Yu and Greenwood-Nimmo (2014),
//! *Modelling Asymmetric Cointegration and Dynamic Multipliers in a Nonlinear ARDL Framework*.

use crate::{ArdlFit, ArdlSpec, WaldSpec, WaldTest, check_workspace, forecast::ardl, wald_test};
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ordered quarterly levels and candidate orders for an asymmetric distributed lag model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NardlSpec {
    /// Consecutive fiscal quarter ordinals. Q1 is divisible by four.
    pub periods: Vec<i32>,
    /// Released outcomes in one unit per quarter. A missing value excludes affected lags.
    pub y: Vec<Option<f64>>,
    /// Complete raw driver levels in period-major order, one column per dynamics name.
    pub x: Vec<Vec<f64>>,
    /// Driver names, BIC candidate orders and optional seasonal effects.
    pub dynamics: ArdlSpec,
    /// Last reported response horizon in quarters. Zero returns only the impact.
    pub horizon: usize,
}

/// Dynamic response to a permanent one-unit change in one original driver.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NardlResponse {
    /// Driver label before the partial-sum decomposition.
    pub name: String,
    /// Outcome changes after a +1 step from impact to the requested horizon.
    pub increase: Vec<f64>,
    /// Outcome changes after a −1 step, including the sign of the change.
    pub decrease: Vec<f64>,
    /// Limiting effect of a +1 step, absent for unresolved adjustment.
    pub long_run_increase: Option<f64>,
    /// Limiting effect of a −1 step, absent for unresolved adjustment.
    pub long_run_decrease: Option<f64>,
    /// Classical F test that the positive and negative coefficients coincide at every lag.
    pub lag_symmetry: Option<WaldTest>,
    /// Classical F test that their sums coincide, conditional on stable adjustment.
    pub long_run_symmetry: Option<WaldTest>,
    /// Explanations for missing multiplier estimates or unsupported restrictions.
    pub warnings: Vec<String>,
}

/// Stable asymmetric equation and driver-specific dynamic multipliers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NardlFit {
    /// Selected model on cumulative increases (+) and cumulative signed decreases (−).
    pub equation: ArdlFit,
    /// One pair of signed step responses per original driver, in column order.
    pub responses: Vec<NardlResponse>,
}

fn signed_spec(spec: &ArdlSpec) -> ArdlSpec {
    ArdlSpec {
        names: spec
            .names
            .iter()
            .flat_map(|name| [format!("{name}+"), format!("{name}-")])
            .collect(),
        orders: spec.orders.clone(),
        seasonal: spec.seasonal,
        start: spec.start,
    }
}

type Matrix = BTreeMap<i32, Vec<f64>>;

pub(crate) fn signed_sums(x: &Matrix, start: i32) -> Result<Matrix> {
    let mut rows = x.range(start..);
    let (&first, mut previous) = rows
        .next()
        .ok_or_else(|| Error::Validation("Missing NARDL driver history".into()))?;
    check_workspace(
        x.len()
            .saturating_mul(previous.len().saturating_mul(6).saturating_add(12)),
    )?;
    if previous.is_empty() || previous.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "NARDL requires finite driver levels".into(),
        ));
    }
    let mut sums = vec![NeumaierAccumulator::new(); previous.len() * 2];
    let mut result = BTreeMap::from([(first, vec![0.; sums.len()])]);
    let mut last = first;
    for (&period, row) in rows {
        if last.checked_add(1) != Some(period) || row.len() != previous.len() {
            return Err(Error::Validation(
                "NARDL requires consecutive quarters of complete driver levels".into(),
            ));
        }
        for (j, (level, prior)) in row.iter().zip(previous).enumerate() {
            let delta = level - prior;
            sums[2 * j + usize::from(delta < 0.)].add(delta)?;
        }
        result.insert(
            period,
            sums.iter()
                .map(NeumaierAccumulator::get_total)
                .collect::<Result<_>>()?,
        );
        previous = row;
        last = period;
    }
    Ok(result)
}

// A permanent step enters every distributed lag once it reaches that lag.
// Multipliers for decreases carry the negative sign of the unit shock.
fn step(ar: &[f64], changes: &[f64], horizon: usize) -> Result<Vec<f64>> {
    let mut effects = Vec::with_capacity(horizon + 1);
    let mut cumulative = NeumaierAccumulator::new();
    for t in 0..=horizon {
        if let Some(&coefficient) = changes.get(t) {
            cumulative.add(coefficient)?;
        }
        let effect = neumaier_sum(
            ar.iter()
                .zip(effects.iter().rev())
                .map(|(a, e)| a * e)
                .chain([cumulative.get_total()?]),
        )?;
        effects.push(effect);
    }
    Ok(effects)
}

pub(crate) fn select_nardl(
    spec: &ArdlSpec,
    y: &BTreeMap<i32, f64>,
    x: &Matrix,
    start: i32,
) -> Result<ardl::Selection> {
    spec.validate()?;
    let last = y
        .range(start..)
        .next_back()
        .ok_or_else(|| Error::Validation("NARDL needs a released outcome".into()))?
        .0;
    let width = spec.names.len();
    check_workspace(x.len().saturating_mul(width.saturating_add(12)))?;
    let history: Matrix = x
        .range(start..=*last)
        .map(|(&t, row)| (t, row.clone()))
        .collect();
    if history.values().any(|r| r.len() != width) || !history.contains_key(last) {
        return Err(Error::Validation(
            "NARDL requires all named drivers through the last outcome quarter".into(),
        ));
    }
    let sums = signed_sums(&history, start)?;
    ardl::select(&signed_spec(spec), y, &sums, start)
}

fn report(spec: &ArdlSpec, selection: ardl::Selection, horizon: usize) -> Result<NardlFit> {
    let width = spec.names.len();
    check_workspace(
        width
            .saturating_mul(horizon.saturating_add(1))
            .saturating_mul(4),
    )?;
    let equation = &selection.equation;
    let order = selection.order;
    let ar = &equation.coefficients[1..=order.p];
    let adjustment = neumaier_sum([1.].into_iter().chain(ar.iter().map(|a| -a)))?;
    let scale = neumaier_sum(ar.iter().map(|a| a.abs()).chain([1.]))?;
    if width
        .saturating_mul(horizon.saturating_add(1))
        .saturating_mul(order.p.max(1))
        .saturating_add(equation.rank.saturating_pow(3))
        > 1_000_000_000
    {
        return Err(Error::Validation(
            "NARDL responses exceed work budget".into(),
        ));
    }
    let mut responses = Vec::with_capacity(width);
    for (j, name) in spec.names.iter().enumerate() {
        let mut positive = Vec::new();
        let mut negative = Vec::new();
        let mut equal_lags = Vec::new();
        let mut equal_sum = vec![0.; equation.rank];
        for lag in 0..=order.q {
            let col = 1 + order.p + 2 * (lag * width + j);
            positive.push(equation.coefficients[col]);
            negative.push(-equation.coefficients[col + 1]);
            let mut restriction = vec![0.; equation.rank];
            restriction[col] = 1.;
            restriction[col + 1] = -1.;
            equal_sum[col] = 1.;
            equal_sum[col + 1] = -1.;
            equal_lags.push(restriction);
        }
        let mut warnings = Vec::new();
        let mut test = |label: &str, restrictions: Vec<Vec<f64>>| {
            let targets = vec![0.; restrictions.len()];
            match wald_test(
                equation,
                &WaldSpec {
                    restrictions,
                    targets,
                },
            ) {
                Ok(result) => Some(result),
                Err(error) => {
                    warnings.push(format!("{label}: {error}"));
                    None
                }
            }
        };
        let lag_symmetry = test("Lag symmetry", equal_lags);
        let up = neumaier_sum(positive.iter().copied())? / adjustment;
        let down = neumaier_sum(negative.iter().copied())? / adjustment;
        let resolved =
            adjustment.abs() > f64::EPSILON.sqrt() * scale && up.is_finite() && down.is_finite();
        let long_run_symmetry = if resolved {
            test("Long-run symmetry", vec![equal_sum])
        } else {
            warnings.push("Long-run effects unavailable because adjustment is unresolved".into());
            None
        };
        responses.push(NardlResponse {
            name: name.clone(),
            increase: step(ar, &positive, horizon)?,
            decrease: step(ar, &negative, horizon)?,
            long_run_increase: resolved.then_some(up),
            long_run_decrease: resolved.then_some(down),
            lag_symmetry,
            long_run_symmetry,
            warnings,
        });
    }
    Ok(NardlFit {
        equation: selection.into_fit(),
        responses,
    })
}

/// Estimate a nonlinear ARDL on separate cumulative increases and decreases.
///
/// Changes are accumulated from zero at the first supplied driver observation.
/// BIC compares stable candidates on identical rows. Classical symmetry tests
/// condition on the selected order and assume homoskedastic independent errors.
/// They neither adjust for model search nor establish cointegration.
///
/// # Arguments
///
/// * `spec` - Chronological quarterly outcomes, complete driver levels, lag grid
///   and last step-response horizon. Each driver must move in both directions.
///
/// # Errors
///
/// Rejects misaligned levels, gaps in driver quarters, unidentified candidates,
/// lack of a stable equation and excessive projection work.
pub fn nardl(spec: &NardlSpec) -> Result<NardlFit> {
    let n = spec.periods.len();
    if n == 0
        || spec.y.len() != n
        || spec.x.len() != n
        || spec
            .periods
            .windows(2)
            .any(|w| w[0].checked_add(1) != Some(w[1]))
        || spec.y.iter().flatten().any(|v| !v.is_finite())
        || spec
            .x
            .iter()
            .any(|r| r.len() != spec.dynamics.names.len() || r.iter().any(|v| !v.is_finite()))
    {
        return Err(Error::Validation(
            "NARDL needs consecutive aligned quarters with finite drivers and released outcomes"
                .into(),
        ));
    }
    check_workspace(n.saturating_mul(spec.dynamics.names.len().saturating_add(20)))?;
    let y = spec
        .periods
        .iter()
        .zip(&spec.y)
        .filter_map(|(&t, &v)| v.map(|z| (t, z)))
        .collect();
    let x = spec
        .periods
        .iter()
        .copied()
        .zip(spec.x.iter().cloned())
        .collect();
    let selection = select_nardl(&spec.dynamics, &y, &x, spec.periods[0])?;
    report(&spec.dynamics, selection, spec.horizon)
}

pub(crate) fn nardl_example() -> NardlSpec {
    NardlSpec {
        periods: (0..16).collect(),
        x: [
            2., 4., 3., 6., 2., 3., 4., 3., 1., 4., 3., 5., 3., 4., 7., 5.,
        ]
        .into_iter()
        .map(|x| vec![x])
        .collect(),
        y: [
            3., 5., 4., 6., 4., 3., 5., 4., 2., 4., 4., 6., 4., 4., 7., 5.,
        ]
        .into_iter()
        .map(Some)
        .collect(),
        dynamics: ArdlSpec {
            names: vec!["cost".into()],
            seasonal: false,
            orders: vec![crate::ArdlOrder { p: 1, q: 1 }],
            start: None,
        },
        horizon: 4,
    }
}
