//! A discrete-continuous Bellman envelope with a liquid account and lumpy illiquid investment.
//!
//! [`crate::household_choices()`] optimizes saving conditional on each stock and work
//! alternative, then uses choice probabilities to transport the population across
//! states.

use super::{
    economy::{failed, invalid, probabilities},
    histogram,
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Result,
    math::elementary::{exp, expm1, log, pow},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Per-period extensive-margin employment decision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Participation {
    /// Positive nonmarket income in goods for a nonworker.
    pub outside_income: f64,
    /// Nonnegative utility deduction in each period of work, measured in felicity
    /// units.
    pub work_cost: f64,
}

/// Choice over next-period illiquid positions, participation and continuous liquid saving.
///
/// [`crate::household_choices()`] compares feasible stock and work alternatives
/// conditional on the inherited state. Each alternative has its own liquid saving
/// decision. Positive taste dispersion allows several alternatives to receive mass at
/// the same node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdChoiceSpec {
    /// At least two finite increasing liquid nodes, whose endpoints constrain saving.
    pub grid: Vec<f64>,
    /// Nonempty increasing nonnegative stock positions. One node fixes the stock.
    pub illiquid: Vec<f64>,
    /// Positive work income per productivity state in goods.
    pub income: Vec<f64>,
    /// Productivity probabilities with current states in rows and next states in
    /// columns, each row summing to one.
    pub transition: Vec<Vec<f64>>,
    /// One-period weight on continuation utility, strictly between zero and one.
    pub beta: f64,
    /// Positive curvature of CRRA felicity, normalized to zero at unit consumption.
    pub risk_aversion: f64,
    /// Net liquid return above -1, in decimal units.
    pub rate: f64,
    /// Net illiquid return above -1, in decimal units.
    pub illiquid_rate: f64,
    /// Nonnegative goods paid whenever the stock position changes.
    pub adjustment_cost: f64,
    /// Optional work decision. Absent means everyone works.
    pub participation: Option<Participation>,
    /// Nonnegative scale of independent mean-zero type-I extreme-value tastes in
    /// utility units. Defaults to zero, selecting the first maximizing action.
    #[serde(default)]
    pub taste_scale: f64,
    /// One probability per joint state, summing to one across income, illiquid stock
    /// and liquid assets with liquid assets varying fastest. Omit for a unique
    /// invariant class.
    pub initial: Option<Vec<f64>>,
}

/// Conditional policy for one feasible discrete action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdOption {
    /// Next-period index on the illiquid stock grid.
    pub stock: usize,
    /// Whether this action earns work income.
    pub works: bool,
    /// Choice probability, conditional on the current state.
    pub probability: f64,
    /// Optimal liquid saving in goods conditional on this discrete action.
    pub saving: f64,
    /// Consumption in goods after saving and any stock adjustment cost.
    pub consumption: f64,
}

/// Stationary solution, flattened by income, illiquid stock and liquid wealth, fastest last.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HouseholdChoiceFit {
    /// Income, illiquid and liquid axis lengths.
    pub shape: [usize; 3],
    /// Expected value before observing current tastes.
    pub value: Vec<f64>,
    /// Feasible alternatives in increasing stock order, working before nonworking.
    pub choices: Vec<Vec<HouseholdOption>>,
    /// Invariant mass in the same flattened order as `value`, summing to one over all
    /// joint states.
    pub distribution: Vec<f64>,
    /// Population average liquid asset choice, in consumption goods.
    pub assets: f64,
    /// Population average illiquid position after current stock adjustments.
    pub illiquid_assets: f64,
    /// Mean spending on consumption in goods across states and chosen actions.
    pub consumption: f64,
    /// Population fraction choosing work, one when participation is fixed.
    pub employment: f64,
    /// Fraction changing the illiquid position.
    pub adjustment: f64,
    /// Absolute aggregate budget error including fixed costs.
    pub resource_error: f64,
    /// Supremum one-step Bellman error at returned values.
    pub bellman_error: f64,
    /// L1 discrepancy between the reported mass and one further policy update.
    pub distribution_error: f64,
    /// Number of Bellman evaluations during value iteration.
    pub iterations: usize,
    /// Number of policy-induced updates used to find the invariant population.
    pub distribution_iterations: usize,
}

struct Solver<'a> {
    s: &'a HouseholdChoiceSpec,
    n: usize,
    k: usize,
    size: usize,
    work: usize,
}

impl<'a> Solver<'a> {
    fn new(s: &'a HouseholdChoiceSpec) -> Result<Self> {
        let (n, k, m) = (s.grid.len(), s.illiquid.len(), s.income.len());
        check_finite(s.grid.iter().chain(&s.illiquid).chain(&s.income).chain([
            &s.rate,
            &s.illiquid_rate,
            &s.adjustment_cost,
            &s.taste_scale,
            &s.risk_aversion,
        ]))?;
        if n < 2
            || k == 0
            || m == 0
            || s.transition.len() != m
            || s.income.iter().any(|&x| x <= 0.)
            || s.transition.iter().any(|p| p.len() != m)
            || s.illiquid[0] < 0.
            || s.grid
                .windows(2)
                .chain(s.illiquid.windows(2))
                .any(|x| x[1] <= x[0] || !(x[1] - x[0]).is_finite())
            || !(s.beta > 0. && s.beta < 1.)
            || s.risk_aversion <= 0.
            || s.rate <= -1.
            || s.illiquid_rate <= -1.
            || s.adjustment_cost < 0.
            || s.taste_scale < 0.
        {
            return Err(invalid(
                "invalid portfolio grid, income, probability dimensions or preferences",
            ));
        }
        for row in &s.transition {
            probabilities(row.iter())?;
        }
        if let Some(part) = &s.participation {
            check_finite([&part.outside_income, &part.work_cost])?;
            if part.outside_income <= 0. || part.work_cost < 0. {
                return Err(invalid("invalid participation parameters"));
            }
        }
        let size = n.saturating_mul(k).saturating_mul(m);
        check_workspace(
            size.saturating_mul(k)
                .saturating_mul(80usize.saturating_add(36usize.saturating_mul(m))),
        )?;
        check_work(
            size.saturating_mul(k)
                .saturating_mul(n.saturating_add(m))
                .saturating_mul(2),
            "portfolio envelope",
        )?;
        if let Some(init) = &s.initial {
            if init.len() != size {
                return Err(invalid("portfolio initial mass length mismatch"));
            }
            probabilities(init.iter())?;
        }
        Ok(Self {
            s,
            n,
            k,
            size,
            work: 0,
        })
    }
    fn charge(&mut self, cost: usize) -> Result<()> {
        self.work = self.work.saturating_add(cost);
        check_work(self.work, "portfolio iteration")
    }

    // On each linear continuation segment, invert marginal utility at
    // the segment slope and project onto that interval. Comparing all
    // segment optima also handles nonconcavity from the fixed cost.
    fn envelope(&self, cash: f64, continuation: &[f64]) -> Result<Option<(f64, f64)>> {
        let g = &self.s.grid;
        if !cash.is_finite() {
            return Err(failed("portfolio income overflow"));
        }
        if cash <= g[0] {
            return Ok(None);
        }
        let mut best = (f64::NEG_INFINITY, 0.);
        let gamma = self.s.risk_aversion;
        for (pair, v) in g.windows(2).zip(continuation.windows(2)) {
            if pair[0] >= cash {
                break;
            }
            let slope = (v[1] - v[0]) / (pair[1] - pair[0]);
            let saving = if slope > 0. {
                (cash - pow(slope, -1. / gamma)).clamp(pair[0], pair[1])
            } else {
                pair[0]
            };
            let c = cash - saving;
            if !(c > 0. && c.is_finite() && slope.is_finite()) {
                return Err(failed("invalid portfolio candidate"));
            }
            let exponent = 1. - gamma;
            let felicity = if exponent == 0. {
                log(c)
            } else {
                expm1(exponent * log(c)) / exponent
            };
            let value = felicity + v[0] + (saving - pair[0]) * slope;
            if !value.is_finite() {
                return Err(failed("portfolio value overflow"));
            }
            if value > best.0 {
                best = (value, saving);
            }
        }
        Ok(Some(best))
    }

    fn actions(&self, i: usize, ev: &[f64]) -> Result<(f64, Vec<HouseholdOption>)> {
        let s = self.s;
        let (state, stock, liquid) = (i / self.n / self.k, i / self.n % self.k, i % self.n);
        let wealth = (1. + s.rate) * s.grid[liquid] + (1. + s.illiquid_rate) * s.illiquid[stock];
        let mut actions = vec![];
        let mut utilities = vec![];
        for (next, v) in ev.chunks(self.n).enumerate() {
            let expense = s.illiquid[next] + if next == stock { 0. } else { s.adjustment_cost };
            for works in [true, false] {
                let (income, cost) = if works {
                    (
                        s.income[state],
                        s.participation.as_ref().map_or(0., |p| p.work_cost),
                    )
                } else if let Some(p) = &s.participation {
                    (p.outside_income, 0.)
                } else {
                    continue;
                };
                let cash = wealth + income - expense;
                if let Some((value, saving)) = self.envelope(cash, v)? {
                    utilities.push(value - cost);
                    actions.push(HouseholdOption {
                        stock: next,
                        works,
                        saving,
                        consumption: cash - saving,
                        probability: 0.,
                    });
                }
            }
        }
        let Some((index, &best)) = utilities
            .iter()
            .enumerate()
            .rev()
            .max_by(|a, b| a.1.total_cmp(b.1))
        else {
            return Err(invalid("no feasible portfolio action at a grid node"));
        };
        if !best.is_finite() {
            return Err(failed("invalid portfolio utility"));
        }
        if s.taste_scale == 0. {
            actions[index].probability = 1.;
            return Ok((best, actions));
        }
        let mut total = 0.;
        for (option, value) in actions.iter_mut().zip(utilities) {
            option.probability = exp((value - best) / s.taste_scale);
            total += option.probability;
        }
        for option in &mut actions {
            option.probability /= total;
        }
        let inclusive = best + s.taste_scale * log(total);
        if !inclusive.is_finite() {
            return Err(failed("portfolio inclusive value overflow"));
        }
        Ok((inclusive, actions))
    }

    fn solve(&mut self) -> Result<HouseholdChoiceFit> {
        let mut value = vec![0.; self.size];
        let width = self.n * self.k;
        let m = self.s.income.len();
        for iteration in 1..=20000 {
            self.charge(self.size * (m + 2 * width))?;
            let mut next = vec![];
            let mut policies = vec![];
            for (state, probs) in self.s.transition.iter().enumerate() {
                let mut ev = vec![0.; width];
                for (&prob, v) in probs.iter().zip(value.chunks(width)) {
                    for (x, &y) in ev.iter_mut().zip(v) {
                        *x += self.s.beta * prob * y;
                    }
                }
                for j in 0..width {
                    let (v, a) = self.actions(state * width + j, &ev)?;
                    next.push(v);
                    policies.push(a);
                }
            }
            let error = next
                .iter()
                .zip(&value)
                .map(|(x, y)| (x - y).abs())
                .fold(0., f64::max);
            if error <= 1e-11 {
                return self.aggregate(value, policies, iteration, error);
            }
            value = next;
        }
        Err(failed("portfolio Bellman iteration failed to converge"))
    }

    fn aggregate(
        &mut self,
        value: Vec<f64>,
        choices: Vec<Vec<HouseholdOption>>,
        iterations: usize,
        bellman_error: f64,
    ) -> Result<HouseholdChoiceFit> {
        let s = self.s;
        let mut edges = vec![];
        for (i, options) in choices.iter().enumerate() {
            for a in options.iter().filter(|a| a.probability > 0.) {
                let lo = s
                    .grid
                    .partition_point(|&x| x <= a.saving)
                    .saturating_sub(1)
                    .min(self.n - 2);
                let right = (a.saving - s.grid[lo]) / (s.grid[lo + 1] - s.grid[lo]);
                for (j, &prob) in s.transition[i / self.n / self.k].iter().enumerate() {
                    let base = (j * self.k + a.stock) * self.n + lo;
                    for (dest, w) in [(base, 1. - right), (base + 1, right)] {
                        let p = prob * a.probability * w;
                        if p > 0. {
                            edges.push((i, dest, p));
                        }
                    }
                }
            }
        }
        let (distribution, distribution_iterations, distribution_error) =
            histogram::stationary(self.size, &edges, s.initial.clone(), || {
                self.charge(edges.len())
            })?;
        let mut assets = 0.;
        let mut illiquid_assets = 0.;
        let mut consumption = 0.;
        let mut employment = 0.;
        let mut adjustment = 0.;
        let mut income = 0.;
        for (i, options) in choices.iter().enumerate() {
            for a in options {
                let w = distribution[i] * a.probability;
                assets += w * a.saving;
                illiquid_assets += w * s.illiquid[a.stock];
                consumption += w * a.consumption;
                if a.stock != i / self.n % self.k {
                    adjustment += w;
                }
                if a.works {
                    employment += w;
                    income += w * s.income[i / self.n / self.k];
                } else if let Some(p) = &s.participation {
                    income += w * p.outside_income;
                }
            }
        }
        let resource_error = (consumption + adjustment * s.adjustment_cost
            - income
            - s.rate * assets
            - s.illiquid_rate * illiquid_assets)
            .abs();
        if !resource_error.is_finite() || resource_error > 1e-9 * (1. + consumption.abs()) {
            return Err(failed("portfolio resources failed to balance"));
        }
        Ok(HouseholdChoiceFit {
            shape: [s.income.len(), self.k, self.n],
            value,
            choices,
            distribution,
            assets,
            illiquid_assets,
            consumption,
            employment,
            adjustment,
            resource_error,
            bellman_error,
            distribution_error,
            iterations,
            distribution_iterations,
        })
    }
}

/// Solve the global discrete-continuous envelope and the induced joint invariant law.
///
/// # Arguments
///
/// * `spec` - [`crate::HouseholdChoiceSpec`]. Specify at least two increasing liquid
///   nodes and a nonempty increasing menu of nonnegative illiquid positions. Supply
///   positive work incomes and a square current-to-next productivity matrix with unit
///   row sums. Returns are net decimals above −1 and adjustment costs are in goods. Omit
///   participation to require work. A zero taste scale selects the first maximizing
///   action. If several invariant classes are reachable, supply initial probabilities in
///   income, illiquid, liquid order.
///
/// # Returns
///
/// A [`crate::HouseholdChoiceFit`] with feasible actions and probabilities at each
/// state, invariant mass and aggregate outcomes. Liquid assets vary fastest within
/// each stock and productivity state.
///
/// # Errors
///
/// Rejects invalid choices, infeasible nodes, ambiguous invariant measures without a selection,
/// excessive iteration work, numerical failure and missing convergence.
///
/// # References
///
/// - Iskhakov, Jørgensen, Rust and Schjerning (2017), [The endogenous grid method
///   for discrete-continuous dynamic choice models with (or without) taste
///   shocks](https://doi.org/10.3982/QE643). Discusses choice envelopes and taste
///   shocks. This solver evaluates conditional saving over liquid grid intervals for
///   each discrete action.
///
/// # Examples
///
/// Allow two illiquid positions while keeping the work decision fixed. The final axis
/// indexes liquid assets.
///
/// ```
/// use finstack_quant_econ::{HouseholdChoiceSpec, household_choices};
///
/// let fit = household_choices(&HouseholdChoiceSpec {
///     grid: vec![0.0, 1.0, 2.0], illiquid: vec![0.0, 1.0],
///     income: vec![1.0], transition: vec![vec![1.0]],
///     beta: 0.5, risk_aversion: 1.0, rate: 0.0, illiquid_rate: 0.0,
///     adjustment_cost: 0.0, participation: None, taste_scale: 0.0, initial: None,
/// })?;
/// assert_eq!(fit.shape, [1, 2, 3]);
/// assert_eq!(fit.choices.len(), 6);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn household_choices(spec: &HouseholdChoiceSpec) -> Result<HouseholdChoiceFit> {
    Solver::new(spec)?.solve()
}
