//! Discounted finite-state decisions. See [Discrete State Dynamic Programming](https://tools-techniques.quantecon.org/discrete_dp.html)
//! for the Bellman operator and Howard policy iteration.

use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        stats::exact::{rational, rational_to_f64},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVectorViewMut};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Iteration used to maximize expected discounted rewards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BellmanMethod {
    /// Apply the optimal Bellman operator to all states simultaneously, starting at zero.
    ValueIteration,
    /// Evaluate a fixed policy by linear solve and improve it, starting with immediate rewards.
    PolicyIteration,
    /// Type-II Anderson mixing of the five most recent update differences,
    /// accepting an extrapolation only when its Bellman residual improves.
    Anderson,
}

/// Stationary infinite-horizon decision problem with n states and k actions.
///
/// Arrays are flat and row-major. Each state needs at least one feasible
/// action. Only feasible actions participate in the maximization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BellmanSpec {
    /// Nonempty, unique labels for the n states in current and next-state order.
    pub states: Vec<String>,
    /// Nonempty, unique labels for the k actions. Earlier indices win ties
    /// in the greedy policy.
    pub actions: Vec<String>,
    /// Finite n × k one-period rewards in common units. Infeasible entries are ignored.
    pub rewards: Vec<f64>,
    /// Boolean n × k mask, true when the action is available in the current state.
    pub feasible: Vec<bool>,
    /// Probabilities in n × k × n order by current state, action and next state.
    /// Feasible rows must sum to one within 1e−12 and remain contractive after
    /// discounting. Infeasible rows must contain only zeros.
    pub transitions: Vec<f64>,
    /// One-period discount factor in [0, 1).
    pub discount: f64,
    /// Choose simultaneous value updates, Howard policy iteration or safeguarded Anderson mixing.
    pub method: BellmanMethod,
    /// Positive finite upper bound on the absolute Bellman residual in reward units.
    pub tolerance: f64,
    /// Positive limit on value updates or policy evaluations.
    pub max_iterations: usize,
}

/// A stationary policy and a value approximation checked against all feasible actions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BellmanFit {
    /// State names in value, policy and transition order.
    pub states: Vec<String>,
    /// Action names indexed by the policy.
    pub actions: Vec<String>,
    /// Estimated maximal discounted sum of rewards for each initial state.
    pub values: Vec<f64>,
    /// Zero-based greedy action index per state. Exact ties favor the first available action.
    pub policy: Vec<usize>,
    /// Flat row-major n × n transition probabilities under the selected actions.
    pub transition: Vec<f64>,
    /// Iteration used to compute the values and policy.
    pub method: BellmanMethod,
    /// Completed value updates or policy evaluations, excluding the final residual check.
    pub iterations: usize,
    /// Maximum absolute difference between a value and its optimal one-step update.
    pub residual: f64,
}

impl BellmanSpec {
    fn validate(&self) -> Result<()> {
        let n = self.states.len();
        let k = self.actions.len();
        if n == 0
            || k == 0
            || n.checked_mul(k) != Some(self.rewards.len())
            || self.feasible.len() != self.rewards.len()
            || self.rewards.len().checked_mul(n) != Some(self.transitions.len())
        {
            return Err(Error::Validation(
                "Bellman requires positive state and action counts, n × k rewards and mask, and n × k × n transitions".into()
            ));
        }
        if !(0.0..1.0).contains(&self.discount)
            || !self.tolerance.is_finite()
            || self.tolerance <= 0.0
            || self.max_iterations == 0
        {
            return Err(Error::Validation(
                "Bellman requires discount in [0,1), finite positive tolerance and a positive iteration limit".into()
            ));
        }
        // A policy evaluation factors one n × n matrix in place. Charge
        // label copies, the returned matrix, work vectors and permutations.
        let label_bytes = self
            .states
            .iter()
            .chain(&self.actions)
            .map(String::len)
            .fold(0usize, usize::saturating_add);
        check_workspace(
            n.saturating_mul(n)
                .saturating_mul(2)
                .saturating_add(n.saturating_mul(20))
                .saturating_add(k.saturating_mul(8))
                .saturating_add(label_bytes.div_ceil(size_of::<f64>())),
        )?;
        check_names(&self.states, false)?;
        check_names(&self.actions, false)?;
        if self.rewards.iter().any(|reward| !reward.is_finite()) {
            return Err(Error::Validation("Bellman rewards must be finite".into()));
        }
        for (s, mask) in self.feasible.chunks_exact(k).enumerate() {
            if !mask.iter().any(|&available| available) {
                return Err(Error::Validation(format!(
                    "Bellman state {:?} has no feasible action",
                    self.states[s]
                )));
            }
        }
        for (index, row) in self.transitions.chunks_exact(n).enumerate() {
            let valid = if self.feasible[index] {
                if row.iter().all(|p| (0.0..=1.0).contains(p)) {
                    let mass = neumaier_sum(row.iter().copied())?;
                    (mass - 1.0).abs() <= 1e-12 && self.discount * mass < 1.0
                } else {
                    false
                }
            } else {
                row.iter().all(|&p| p == 0.0)
            };
            if !valid {
                return Err(Error::Validation(format!(
                    "Invalid transition probabilities for state {:?}, action {:?}",
                    self.states[index / k],
                    self.actions[index % k]
                )));
            }
        }
        Ok(())
    }

    fn row(&self, index: usize) -> &[f64] {
        let n = self.states.len();
        &self.transitions[index * n..(index + 1) * n]
    }

    // For each action, subtract the starting value before discarding the
    // compensation. A rounded update can equal its input while the true
    // Bellman residual still exceeds the caller's tolerance.
    fn improve(
        &self,
        values: &[f64],
        next: &mut [f64],
        policy: &mut [usize],
    ) -> Result<(f64, bool)> {
        let k = self.actions.len();
        let mut residual = 0.0_f64;
        let mut changed = false;
        for (s, mask) in self.feasible.chunks_exact(k).enumerate() {
            let mut best_gain = f64::NEG_INFINITY;
            let mut choice = 0;
            for (a, &available) in mask.iter().enumerate() {
                if !available {
                    continue;
                }
                let index = s * k + a;
                let map_overflow =
                    |error| crate::checks::map_core_numeric("Bellman update overflowed", error);
                let mut score = NeumaierAccumulator::new();
                score.add(self.rewards[index]).map_err(map_overflow)?;
                for (&p, &v) in self.row(index).iter().zip(values) {
                    // Recover both product errors before the rounded terms
                    // cancel against the starting value.
                    let flow = p * v;
                    let discounted = flow * self.discount;
                    score.add(discounted).map_err(map_overflow)?;
                    score
                        .add(flow.mul_add(self.discount, -discounted))
                        .map_err(map_overflow)?;
                    score
                        .add(p.mul_add(v, -flow) * self.discount)
                        .map_err(map_overflow)?;
                }
                let candidate = score.get_total().map_err(map_overflow)?;
                score.add(-values[s]).map_err(map_overflow)?;
                let gain = score.get_total().map_err(map_overflow)?;
                // When the prior value dwarfs both candidates, subtraction
                // can round distinct gains to the same number.
                if gain > best_gain
                    || (gain.partial_cmp(&best_gain) == Some(std::cmp::Ordering::Equal)
                        && candidate > next[s])
                {
                    best_gain = gain;
                    next[s] = candidate;
                    choice = a;
                }
            }
            changed |= choice != policy[s];
            policy[s] = choice;
            residual = residual.max(best_gain.abs());
        }
        Ok((residual, changed))
    }

    fn resolution(&self, values: &[f64], residual: f64) -> f64 {
        let scale = values
            .iter()
            .chain(&self.rewards)
            .map(|x| x.abs())
            .fold(0., f64::max);
        // Three contributions per transition, plus reward and prior value.
        // First-order product and summation errors are compensated. Allow
        // second-order growth, final rounding and subnormal terms.
        let terms = (3 * values.len() + 2) as f64;
        8. * elementary::powi(terms * f64::EPSILON, 2) * scale
            + residual * f64::EPSILON
            + terms * f64::from_bits(1)
    }

    // At a tolerance boundary the remaining rounding of the compensated
    // sum and products can decide acceptance. Check those rare cases with
    // the exact binary inputs, including all competing actions.
    fn certify(&self, values: &[f64], residual: f64) -> Result<f64> {
        if self.tolerance - residual > self.resolution(values, residual) {
            return Ok(residual);
        }
        let zero = rational(0.)?;
        let discount = rational(self.discount)?;
        let mut largest = zero.clone();
        for (s, mask) in self.feasible.chunks_exact(self.actions.len()).enumerate() {
            let mut best = None;
            for (a, &available) in mask.iter().enumerate() {
                if !available {
                    continue;
                }
                let index = s * self.actions.len() + a;
                let mut continuation = zero.clone();
                for (&p, &v) in self.row(index).iter().zip(values) {
                    continuation += rational(p)? * rational(v)?;
                }
                let gain = rational(self.rewards[index])? + &discount * continuation
                    - rational(values[s])?;
                best = Some(match best {
                    Some(prior) => gain.max(prior),
                    None => gain,
                });
            }
            if let Some(gain) = best {
                largest = largest.max(if gain < zero { -gain } else { gain });
            }
        }
        if largest > rational(self.tolerance)? {
            return Err(Error::Computation(
                "Bellman residual exceeds the requested tolerance at numerical resolution".into(),
            ));
        }
        rational_to_f64(&largest)
            .map_err(|err| crate::map_core_numeric("Bellman residual cannot be represented", err))
    }

    fn evaluate(&self, policy: &[usize], values: &mut [f64]) -> Result<()> {
        let n = self.states.len();
        let k = self.actions.len();
        // (I - discount P_policy) v = reward_policy. The discounted row
        // sums are strictly below one, so this system is diagonally dominant.
        let matrix = DMatrix::from_fn(n, n, |i, j| {
            let p = self.row(i * k + policy[i])[j];
            (-self.discount).mul_add(p, f64::from(i == j))
        });
        for (s, &a) in policy.iter().enumerate() {
            values[s] = self.rewards[s * k + a];
        }
        if !matrix
            .lu()
            .solve_mut(&mut DVectorViewMut::from_slice(values, n))
            || values.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Computation(
                "Bellman policy evaluation failed".into(),
            ));
        }
        Ok(())
    }
}

// Walker and Ni (2011), type-II Anderson. Use SVD for the small
// least-squares problem because adjacent fixed-point changes can coincide.
#[derive(Default)]
struct MixingHistory {
    updates: std::collections::VecDeque<nalgebra::DVector<f64>>,
    errors: std::collections::VecDeque<nalgebra::DVector<f64>>,
}

impl MixingHistory {
    fn candidate(&mut self, values: &[f64], next: &[f64]) -> Option<Vec<f64>> {
        let update = nalgebra::DVector::from_column_slice(next);
        let error = &update - nalgebra::DVectorView::from_slice(values, values.len());
        if self.updates.len() == 6 {
            self.updates.pop_front();
            self.errors.pop_front();
        }
        self.updates.push_back(update);
        self.errors.push_back(error);
        let m = self.updates.len() - 1;
        if m == 0 {
            return None;
        }
        let changes = |history: &std::collections::VecDeque<nalgebra::DVector<f64>>| {
            DMatrix::from_fn(values.len(), m, |i, j| history[j + 1][i] - history[j][i])
        };
        let d = changes(&self.errors);
        let tol = 64. * f64::EPSILON * d.amax();
        if tol == 0. || !tol.is_finite() {
            return None;
        }
        let svd = nalgebra::linalg::SVD::try_new(d, true, true, f64::EPSILON, 100)?;
        let gamma = svd.solve(&self.errors[m], tol).ok()?;
        let candidate = &self.updates[m] - changes(&self.updates) * gamma;
        candidate
            .iter()
            .all(|v| v.is_finite())
            .then(|| candidate.as_slice().to_vec())
    }
}

/// Maximize expected discounted rewards over a finite set of stationary decisions.
///
/// For each state, maximize the sum of current reward and discounted expected
/// continuation value over available actions. Return only after checking the
/// Bellman residual at the reported values. Policy iteration also requires
/// a fixed greedy policy. The tolerance concerns the one-step equation error,
/// which can be smaller than the error in the lifetime value. In exact
/// arithmetic the latter is at most `residual / (1 - rho)` in maximum norm,
/// where `rho` is the largest discounted transition row sum.
///
/// # Arguments
///
/// * `spec` - [`crate::BellmanSpec`] defines n ordered states and k actions. Flatten
///   the finite rewards and feasibility mask in state-by-action order with
///   at least one available action per state. Supply n × k × n transition
///   probabilities with next state varying fastest. Use all zeros for
///   infeasible rows and unit mass within `1e-12` for feasible rows. A
///   one-period discount factor in [0, 1) must leave each row contractive.
///   Choose an iteration method, a positive iteration cap and a positive
///   absolute residual tolerance in the same units as one-period rewards.
///
/// # Returns
///
/// A [`BellmanFit`] with values, zero-based greedy actions and the induced
/// transition matrix in state order. The residual bounds the discrepancy
/// of one further optimal update, measured in reward units.
///
/// # References
///
/// * QuantEcon, [Discrete Dynamic Programming](https://quanteconpy.readthedocs.io/en/stable/markov/ddp.html),
///   for discounted value iteration and policy iteration.
/// * Walker and Ni (2011), [Anderson Acceleration for Fixed-Point
///   Iterations](https://doi.org/10.1137/10078356X). The accelerated solver
///   here checks the Bellman residual before accepting an extrapolation.
///
/// # Errors
///
/// Returns a validation error for invalid dimensions, labels, probabilities,
/// rewards, solver controls, oversized workspaces or states without a choice.
/// Returns a computation error on overflow, failed policy evaluation, stalled
/// iteration, a tolerance missed at numerical resolution or iteration exhaustion.
///
/// # Examples
///
/// A store restocks empty inventory after one period. Selling a stocked unit
/// earns two now and leaves the store empty next period.
///
/// ```
/// use finstack_quant_econ::{BellmanMethod, BellmanSpec, bellman};
/// let fit = bellman(&BellmanSpec {
///     states: vec!["empty".into(), "stocked".into()],
///     actions: vec!["hold".into(), "sell".into()],
///     rewards: vec![0., 0., 0., 2.],
///     feasible: vec![true, false, true, true],
///     transitions: vec![0., 1., 0., 0., 0., 1., 1., 0.],
///     discount: 0.5,
///     method: BellmanMethod::PolicyIteration,
///     tolerance: 1e-10,
///     max_iterations: 100,
/// })?;
/// assert_eq!(fit.policy, [0, 1]);
/// assert!((fit.values[1] - 2.6666666666666665).abs() < 1e-10);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn bellman(spec: &BellmanSpec) -> Result<BellmanFit> {
    spec.validate()?;
    let n = spec.states.len();
    let mut mixing = MixingHistory::default();
    if spec.method == BellmanMethod::Anderson {
        crate::check_work(
            spec.max_iterations.saturating_mul(
                spec.transitions
                    .len()
                    .saturating_mul(2)
                    .saturating_add(n.saturating_mul(25)),
            ),
            "Anderson acceleration",
        )?;
        check_workspace(n.saturating_mul(n.saturating_add(64)))?;
    }
    let mut values = vec![0.0; n];
    let mut next = vec![0.0; n];
    let mut policy = vec![0; n];
    // At zero continuation value, the first value update and the initial
    // greedy policy both follow directly from immediate rewards.
    spec.improve(&values, &mut next, &mut policy)?;
    for iterations in 1..=spec.max_iterations {
        let trial = if spec.method == BellmanMethod::Anderson {
            mixing.candidate(&values, &next)
        } else {
            None
        };
        match spec.method {
            BellmanMethod::ValueIteration | BellmanMethod::Anderson => {
                std::mem::swap(&mut values, &mut next)
            }
            BellmanMethod::PolicyIteration => spec.evaluate(&policy, &mut values)?,
        }
        let (mut residual, changed) = spec.improve(&values, &mut next, &mut policy)?;
        if let Some(trial) = trial {
            let mut trial_next = vec![0.; n];
            let mut trial_policy = vec![0; n];
            if let Ok((error, _)) = spec.improve(&trial, &mut trial_next, &mut trial_policy)
                && error < residual
            {
                values = trial;
                next = trial_next;
                policy = trial_policy;
                residual = error;
            }
        }
        let fixed = spec.method != BellmanMethod::PolicyIteration || !changed;
        if fixed && residual <= spec.tolerance + spec.resolution(&values, residual) {
            match spec.certify(&values, residual) {
                Ok(residual) => {
                    let mut transition = Vec::with_capacity(n * n);
                    for (s, &a) in policy.iter().enumerate() {
                        transition.extend_from_slice(spec.row(s * spec.actions.len() + a));
                    }
                    return Ok(BellmanFit {
                        states: spec.states.clone(),
                        actions: spec.actions.clone(),
                        values,
                        policy,
                        transition,
                        method: spec.method,
                        iterations,
                        residual,
                    });
                }
                Err(error @ Error::Internal(_)) => return Err(error),
                Err(error) if residual <= spec.tolerance => return Err(error),
                Err(_) => {}
            }
        }
        let stalled = match spec.method {
            BellmanMethod::ValueIteration | BellmanMethod::Anderson => values == next,
            BellmanMethod::PolicyIteration => !changed,
        };
        if stalled {
            return Err(Error::Computation(format!(
                "Bellman iteration stalled at numerical resolution with absolute residual {residual}"
            )));
        }
    }
    Err(Error::Computation(format!(
        "Bellman iteration did not converge within {} iterations",
        spec.max_iterations
    )))
}
