//! Histories, conditional means and second moments of checked policy solutions.
//!
//! [`crate::dynamics()`] returns levels for simulations and forecasts. Impulse and
//! history components measure changes from the steady state. The impact date counts
//! toward the response horizon.

use crate::{
    PolicyFit, PolicySpec, check_finite, check_work, check_workspace,
    linear_states::stationary_covariance, solve_policy,
};
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dated innovations and a policy derived from structural equations.
///
/// [`crate::dynamics()`] advances one period per row regardless of gaps in date
/// labels. A stationary policy allows unconditional moments. A unique marginal policy
/// still permits finite-horizon propagation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicsSpec {
    /// Declared equilibrium and solution method. The policy must be unique and have at
    /// least one named innovation. A unit root precludes unconditional covariance.
    pub policy: PolicySpec,
    /// Number of impulse periods counting impact and future conditional means.
    pub horizon: usize,
    /// Levels just before the first realization. Omit for the model steady state.
    pub initial: Option<Vec<f64>>,
    /// Unit innovations in declaration order, one row per date. Empty for no history.
    #[serde(default)]
    pub innovations: Vec<Vec<f64>>,
    /// Strictly increasing integer labels, one per innovation row. Gaps affect labels
    /// only. Omit for zero-based indices.
    pub dates: Option<Vec<i32>>,
}

/// Linear responses and exact additive decomposition in original variable units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DynamicsFit {
    /// Row ordering for all variable vectors.
    pub variables: Vec<String>,
    /// Innovation order in impulses and contributions.
    pub shocks: Vec<String>,
    /// Fixed point about which responses and contributions are measured.
    pub levels: Vec<f64>,
    /// One period label per simulated row. Forecast dates follow the last observation
    /// and are excluded here.
    pub dates: Vec<i32>,
    /// Levels after each observed innovation in date by variable rows.
    pub simulation: Vec<Vec<f64>>,
    /// Expected future levels at leads one through horizon, conditional on the final observation.
    pub forecast: Vec<Vec<f64>>,
    /// Impulse deviations in flat horizon by variable by shock order, starting at zero.
    pub responses: Vec<f64>,
    /// Cumulative forecast variance by horizon and variable, starting with one step.
    pub variance: Vec<f64>,
    /// Cumulative variance shares with the same layout as responses, null at zero variance.
    pub shares: Vec<Option<f64>>,
    /// Initial condition contribution in deviations, one row per observation.
    pub initial_effect: Vec<Vec<f64>>,
    /// Contributions of realized innovations, flat date by variable by shock.
    pub history: Vec<f64>,
    /// Unconditional row-major covariance for stationary solutions only, unit shock covariance.
    pub covariance: Option<Vec<f64>>,
    /// Largest absolute discrepancy when reconstructing the simulated deviations.
    pub reconstruction_error: f64,
}

/// A unique graph unpacked once for matrix propagation. A marginal graph is
/// admissible for finite paths. Callers requesting stationary moments must check
/// the status separately.
pub(super) struct Linear {
    pub fit: PolicyFit,
    pub a: DMatrix<f64>,
    pub b: DMatrix<f64>,
}

pub(super) fn flat(m: &DMatrix<f64>) -> Vec<f64> {
    m.transpose().as_slice().to_vec()
}

// BB' can have exact linear dependencies. Reconcile only the rounding
// of generated cross-products before the strict Lyapunov input checks.
pub(super) fn policy_covariance(
    a: &DMatrix<f64>,
    b: &DMatrix<f64>,
    variance: f64,
) -> Result<Vec<f64>> {
    let mut q = b * b.transpose() * variance;
    crate::series::state_space::checked_projection(&mut q)?;
    stationary_covariance(&flat(a), q.as_slice(), a.nrows())
}

impl Linear {
    /// Solve and unpack a graph for shock propagation.
    ///
    /// # Arguments
    ///
    /// * `spec` - Dated model with at least one named innovation.
    ///
    /// # Returns
    ///
    /// The classified fit and its transition and impact in model order.
    ///
    /// # Errors
    ///
    /// Rejects failed policy solves, nonunique graphs and empty innovation axes.
    pub fn solve(spec: &PolicySpec) -> Result<Self> {
        let fit = solve_policy(spec)?;
        let n = fit.variables.len();
        let m = fit.shocks.len();
        let (Some(a), Some(b)) = (&fit.transition, &fit.impact) else {
            return Err(Error::Validation(format!(
                "Cannot propagate policy with status {:?}",
                fit.status
            )));
        };
        if !fit.exists || !fit.unique || m == 0 || n == 0 || a.len() != n * n || b.len() != n * m {
            return Err(Error::Validation(
                "Need a determinate policy and at least one named innovation".into(),
            ));
        }
        let a = DMatrix::from_row_slice(n, n, a);
        let b = DMatrix::from_row_slice(n, m, b);
        Ok(Self { fit, a, b })
    }

    /// Compute unconditional moments for independent unit shocks.
    ///
    /// # Returns
    ///
    /// Row-major covariance of deviations in model variable order.
    ///
    /// # Errors
    ///
    /// Propagates covariance validation and stationary Lyapunov solve failures.
    pub fn covariance(&self) -> Result<Vec<f64>> {
        policy_covariance(&self.a, &self.b, 1.)
    }
}

/// Solve a declared economy, attribute observed shocks and forecast its levels.
///
/// # Arguments
///
/// * `spec` - [`crate::DynamicsSpec`]. Use a unique policy with at least one declared
///   innovation. Supply any initial levels in variable order immediately before the
///   first date, defaulting to steady state. Each history row covers one period and
///   contains one innovation in model units per declared shock. Leave the history empty
///   to forecast from the initial condition. Optional labels must increase strictly and
///   match the row count. The positive horizon counts impact for responses and starts
///   one period ahead for forecasts. Variance accounting assumes orthogonal unit
///   innovations.
///
/// # Returns
///
/// A [`crate::DynamicsFit`] with a level history and forecast, shock contributions,
/// impact-first responses and cumulative variance shares. Zero variance leaves a share
/// undefined. Only stationary graphs have unconditional covariance.
///
/// # Errors
///
/// Rejects undetermined dynamics, invalid input axes, numerical overflow,
/// excessive work, or a decomposition that fails to recover the history.
///
/// # References
///
/// - Sims (1980), [Macroeconomics and Reality](https://doi.org/10.2307/1912017).
///   Background on impulse responses and innovation accounting. Here the policy
///   supplies the structural innovations and their impact directions.
///
/// # Examples
///
/// Use the published scalar autoregression with one innovation followed by two quiet
/// periods. The same three-step horizon produces impact-first responses and three
/// future forecasts.
///
/// ```
/// use finstack_quant_core::schema::find_schema_artifact;
/// use finstack_quant_econ::{DynamicsSpec, dynamics, schema::ARTIFACTS};
///
/// let document = find_schema_artifact(ARTIFACTS, "policy_spec.schema.json")?.generate()?;
/// let fit = dynamics(&DynamicsSpec {
///     policy: serde_json::from_value(document["examples"][0].clone())?,
///     horizon: 3, initial: None, dates: Some(vec![2024, 2025, 2026]),
///     innovations: vec![vec![1.0], vec![0.0], vec![0.0]],
/// })?;
/// assert_eq!(fit.dates, [2024, 2025, 2026]);
/// assert_eq!(fit.forecast.len(), 3);
/// assert!(fit.covariance.is_some());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn dynamics(spec: &DynamicsSpec) -> Result<DynamicsFit> {
    let linear = Linear::solve(&spec.policy)?;
    let (a, b) = (&linear.a, &linear.b);
    let (n, k) = b.shape();
    let t = spec.innovations.len();
    let h = spec.horizon;
    if h == 0
        || t > i32::MAX as usize
        || spec.innovations.iter().any(|row| row.len() != k)
        || spec.initial.as_ref().is_some_and(|v| v.len() != n)
        || spec
            .dates
            .as_ref()
            .is_some_and(|v| v.len() != t || v.windows(2).any(|d| d[0] >= d[1]))
    {
        return Err(Error::Validation(
            "Check structural horizon, initial levels, shock widths and chronological dates".into(),
        ));
    }
    check_finite(
        spec.innovations
            .iter()
            .flatten()
            .chain(spec.initial.iter().flatten()),
    )?;
    let size = h
        .saturating_add(t)
        .saturating_add(2)
        .saturating_mul(n)
        .saturating_mul(k.saturating_add(2));
    check_workspace(
        size.saturating_mul(8)
            .saturating_add(n.saturating_mul(n).saturating_mul(16)),
    )?;
    check_work(
        size.saturating_mul(n).saturating_mul(2),
        "structural dynamics",
    )?;
    let covariance = linear
        .fit
        .stationary
        .then(|| linear.covariance())
        .transpose()?;
    let mu = DVector::from_column_slice(&linear.fit.levels);
    let mut state = spec.initial.as_ref().map_or_else(
        || DVector::zeros(n),
        |x| DVector::from_column_slice(x) - &mu,
    );
    let mut inherited = state.clone();
    let mut realized = DMatrix::zeros(n, k);
    let mut history = Vec::with_capacity(t * n * k);
    let mut simulation = Vec::with_capacity(t);
    let mut initial_effect = Vec::with_capacity(t);
    let mut reconstruction_error = 0.0_f64;
    for row in &spec.innovations {
        state = a * state + b * DVector::from_column_slice(row);
        inherited = a * inherited;
        realized = a * realized;
        for (j, &value) in row.iter().enumerate() {
            realized.column_mut(j).axpy(value, &b.column(j), 1.);
        }
        let delta = &state - &inherited - realized.column_sum();
        let scale = state
            .amax()
            .max(inherited.amax())
            .max(realized.amax())
            .max(1.);
        if delta.amax() > 1e-10 * scale || !delta.iter().all(|x| x.is_finite()) {
            return Err(Error::Computation(
                "Unresolved shock contribution residual".into(),
            ));
        }
        reconstruction_error = reconstruction_error.max(delta.amax());
        history.extend(flat(&realized));
        simulation.push((&state + &mu).as_slice().to_vec());
        initial_effect.push(inherited.as_slice().to_vec());
    }
    let mut forecast = Vec::with_capacity(h);
    let mut responses = Vec::with_capacity(h * n * k);
    let mut variance = Vec::with_capacity(h * n);
    let mut shares = Vec::with_capacity(h * n * k);
    let mut squares = DMatrix::<f64>::zeros(n, k);
    let mut impulse = b.clone();
    for step in 0..h {
        state = a * state;
        forecast.push((&state + &mu).as_slice().to_vec());
        responses.extend(flat(&impulse));
        squares += impulse.component_mul(&impulse);
        for row in squares.row_iter() {
            let total = row.sum();
            variance.push(total);
            shares.extend(row.iter().map(|v| (total > 0.).then(|| v / total)));
        }
        if step + 1 < h {
            impulse = a * impulse;
        }
    }
    check_finite(
        responses
            .iter()
            .chain(&history)
            .chain(&variance)
            .chain(forecast.iter().flatten())
            .chain(simulation.iter().flatten())
            .chain(initial_effect.iter().flatten()),
    )?;
    Ok(DynamicsFit {
        variables: linear.fit.variables,
        shocks: linear.fit.shocks,
        levels: linear.fit.levels,
        dates: spec
            .dates
            .clone()
            .unwrap_or_else(|| (0..t as i32).collect()),
        simulation,
        forecast,
        responses,
        variance,
        shares,
        initial_effect,
        history,
        covariance,
        reconstruction_error,
    })
}
