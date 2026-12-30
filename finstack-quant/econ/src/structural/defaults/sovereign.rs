//! Joint borrower and zero-profit lender equations.
use super::{
    borrower::{Choice, DefaultMethod, decide, interpolate, utility},
    events::{DefaultSimulation, DefaultStudy, study},
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Markov endowment economy with geometric debt maturity. All debt is
/// recorded as nonnegative face liabilities in the same real units as income.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultSpec {
    /// Strictly increasing positive real income levels.
    pub income: Vec<f64>,
    /// Income probabilities by current row and next column, each row summing to one.
    pub transition: Vec<Vec<f64>>,
    /// Positive output in default and exclusion, at most each income level.
    /// Supply the loss schedule directly to express caps or nonlinear penalties.
    pub default_output: Vec<f64>,
    /// Increasing debt nodes starting at zero, including at least one positive issue.
    pub debt: Vec<f64>,
    /// Borrower discount factor strictly between zero and one.
    pub discount: f64,
    /// Positive CRRA coefficient. One gives log utility.
    pub risk_aversion: f64,
    /// Nonnegative decimal risk-free return per period.
    pub rate: f64,
    /// Probability of re-entry next period at zero debt, in (0,1].
    pub reentry: f64,
    /// Fraction of face maturing each period, in (0,1]. One gives short debt.
    pub maturity: f64,
    /// Nonnegative per-period coupon per unit of unmatured face.
    pub coupon: f64,
    /// Fraction of scheduled debt service recovered by lenders upon default, in `[0, 1]`.
    pub recovery: f64,
    /// Nonnegative exponent on inverse next-income in the normalized lender kernel.
    /// Zero prices risk neutrally.
    pub lender_risk: f64,
    /// Repayment choice and transitory shock model.
    pub method: DefaultMethod,
    /// Price update weight in (0,1]. Residuals use the undamped price equation.
    pub damping: f64,
    /// Positive absolute tolerance for price, value and policy changes.
    pub tolerance: f64,
    /// Positive joint fixed-point iteration limit.
    pub max_iterations: usize,
    /// Optional reproducible simulation and default event study.
    pub simulation: Option<DefaultSimulation>,
}

/// Jointly checked equilibrium. All matrices have current income rows and debt columns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultFit {
    /// Income levels labelling rows.
    pub income: Vec<f64>,
    /// Debt levels labelling columns, inherited for decisions and issued for prices.
    pub debt: Vec<f64>,
    /// Market access values before contemporaneous choices or shocks.
    pub values: Vec<Vec<f64>>,
    /// Values under current default or continued exclusion at each income.
    pub excluded: Vec<f64>,
    /// Conditional mean next debt given repayment. Absent where repayment has no mass.
    pub policy: Vec<Vec<Option<f64>>>,
    /// Current default probability at inherited debt, before transitory shocks.
    pub default_probability: Vec<Vec<f64>>,
    /// Issue price per unit face for each promised next debt.
    pub prices: Vec<Vec<f64>>,
    /// Gross issuance revenue equal to face times price.
    pub revenue: Vec<Vec<f64>>,
    /// Lowest debt maximizing gross revenue at each income on the issue grid.
    pub peak_debt: Vec<f64>,
    /// Per-period decimal yield less the safe rate. Absent for zero prices.
    pub spread: Vec<Vec<Option<f64>>>,
    /// Joint iterations including the final equation check.
    pub iterations: usize,
    /// Maximum absolute access and exclusion equation residual.
    pub bellman_residual: f64,
    /// Maximum absolute lender zero-profit error in price units.
    pub pricing_residual: f64,
    /// Largest change in default probability or repayment policy since the prior update.
    pub policy_residual: f64,
    /// Per-iteration maximum of the undamped pricing and Bellman residuals.
    pub residual_history: Vec<f64>,
    /// Optional simulated moments and complete-window event profiles.
    pub study: Option<DefaultStudy>,
}

fn invalid() -> Error {
    Error::Validation(
        "Invalid sovereign income, probabilities, debt, preferences, contract or solver controls"
            .into(),
    )
}

impl DefaultSpec {
    pub(super) fn service(&self) -> f64 {
        self.maturity + (1. - self.maturity) * self.coupon
    }

    pub(super) fn spread(&self, price: f64) -> Result<Option<f64>> {
        if price == 0. {
            return Ok(None);
        }
        Ok(Some(crate::ensure_finite_computation(
            self.service() / price - self.maturity - self.rate,
            "Sovereign yield overflowed",
        )?))
    }

    fn validate(&self) -> Result<()> {
        let n = self.income.len();
        let b = self.debt.len();
        let positive = |x: f64| x > 0. && x.is_finite();
        let unit = |x: f64| x > 0. && x <= 1.;
        let ordered =
            |v: &[f64]| v.iter().all(|x| x.is_finite()) && v.windows(2).all(|w| w[0] < w[1]);
        if n == 0
            || b < 2
            || self.debt[0] != 0.
            || !ordered(&self.debt)
            || !ordered(&self.income)
            || self.transition.len() != n
            || self.default_output.len() != n
            || !self
                .income
                .iter()
                .zip(&self.default_output)
                .all(|(&y, &d)| positive(d) && d <= y)
            || !unit(self.discount)
            || self.discount >= 1.
            || !positive(self.risk_aversion)
            || !unit(self.reentry)
            || !unit(self.maturity)
            || !unit(self.damping)
            || !(0.0..=1.).contains(&self.recovery)
            || [self.rate, self.coupon, self.lender_risk]
                .iter()
                .any(|x| !x.is_finite() || *x < 0.)
            || self.max_iterations == 0
            || !positive(self.tolerance)
        {
            return Err(invalid());
        }
        for row in &self.transition {
            if row.len() != n
                || !row.iter().all(|p| (0.0..=1.).contains(p))
                || (neumaier_sum(row.iter().copied())? - 1.).abs() > 1e-12
            {
                return Err(invalid());
            }
        }
        let factor = match self.method {
            DefaultMethod::ChatterjeeEyigungor { width }
                if !positive(width) || width >= self.income[0] =>
            {
                return Err(invalid());
            }
            DefaultMethod::TasteShocks {
                debt_scale,
                default_scale,
            } if !(positive(debt_scale) && positive(default_scale)) => return Err(invalid()),
            DefaultMethod::ChatterjeeEyigungor { .. } => 128usize,
            DefaultMethod::Interpolated => 64,
            DefaultMethod::Discrete | DefaultMethod::TasteShocks { .. } => 1,
        };
        let count = n.saturating_mul(b);
        let mut scratch = count
            .saturating_mul(48usize.saturating_add(4usize.saturating_mul(b)))
            .saturating_add(n.saturating_mul(n))
            .saturating_add(self.max_iterations.saturating_mul(2));
        let mut work = count
            .saturating_mul(self.max_iterations)
            .saturating_mul(n.saturating_add(b.saturating_mul(factor)));
        if let Some(sim) = &self.simulation {
            let total = sim.validate(n, b)?;
            scratch = scratch.saturating_add(total.saturating_mul(24));
            work = work.saturating_add(
                total.saturating_mul(
                    n.saturating_add(b.saturating_mul(factor))
                        .saturating_add(sim.before)
                        .saturating_add(sim.after),
                ),
            );
        }
        check_workspace(scratch)?;
        check_work(work, "Sovereign equilibrium")
    }

    fn kernel(&self) -> Result<Vec<Vec<f64>>> {
        self.transition
            .iter()
            .map(|p| {
                let logs: Vec<_> = p
                    .iter()
                    .zip(&self.income)
                    .map(|(&w, &y)| {
                        if w == 0. {
                            f64::NEG_INFINITY
                        } else {
                            log(w) - self.lender_risk * log(y)
                        }
                    })
                    .collect();
                let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                if !max.is_finite() {
                    return Err(invalid());
                }
                let weights: Vec<_> = logs.iter().map(|&l| exp(l - max)).collect();
                let mass = neumaier_sum(weights.iter().copied())?;
                Ok(weights
                    .into_iter()
                    .map(|w| w / mass / (1. + self.rate))
                    .collect())
            })
            .collect()
    }
}

pub(super) struct State {
    pub values: Vec<Vec<f64>>,
    pub excluded: Vec<f64>,
    pub prices: Vec<Vec<f64>>,
}

struct Update {
    choices: Vec<Vec<Choice>>,
    continuation: Vec<Vec<f64>>,
    excluded: Vec<f64>,
    prices: Vec<Vec<f64>>,
    pricing: f64,
    decision: f64,
}

fn update(spec: &DefaultSpec, state: &State, kernel: &[Vec<f64>]) -> Result<Update> {
    let b = spec.debt.len();
    let mut pricing = 0_f64;
    let mut decision = 0_f64;
    let mut continuation = vec![];
    let mut excluded = vec![];
    let mut choices = vec![];
    let mut payoff = vec![];
    for (i, p) in spec.transition.iter().enumerate() {
        let d = utility(spec.default_output[i], spec.risk_aversion)
            + spec.discount
                * neumaier_sum(p.iter().enumerate().map(|(k, w)| {
                    w * ((1. - spec.reentry) * state.excluded[k]
                        + spec.reentry * state.values[k][0])
                }))?;
        decision = decision.max((d - state.excluded[i]).abs());
        let ev = (0..b)
            .map(|j| {
                neumaier_sum(
                    p.iter()
                        .zip(&state.values)
                        .map(|(w, row)| spec.discount * w * row[j]),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let mut signals = Vec::with_capacity(b);
        let mut pay = Vec::with_capacity(b);
        for (j, &face) in spec.debt.iter().enumerate() {
            let action = decide(spec, i, face, &state.prices[i], &ev, d)?;
            decision = decision.max((action.value - state.values[i][j]).abs());
            let resale = neumaier_sum(
                action
                    .debt
                    .iter()
                    .map(|&(next, w)| w * interpolate(&spec.debt, &state.prices[i], next)),
            )?;
            pay.push(
                spec.service() * (1. - action.probability + spec.recovery * action.probability)
                    + (1. - spec.maturity) * resale,
            );
            signals.push(action);
        }
        continuation.push(ev);
        excluded.push(d);
        choices.push(signals);
        payoff.push(pay);
    }
    let mut prices = vec![];
    for (i, row) in kernel.iter().enumerate() {
        let mut next = Vec::with_capacity(b);
        for j in 0..b {
            let q = neumaier_sum(row.iter().zip(&payoff).map(|(m, p)| m * p[j]))?;
            pricing = pricing.max((q - state.prices[i][j]).abs());
            next.push(q);
        }
        prices.push(next);
    }
    Ok(Update {
        choices,
        continuation,
        excluded,
        prices,
        pricing,
        decision,
    })
}

fn changes(old: &[Vec<Choice>], new: &[Vec<Choice>]) -> f64 {
    old.iter()
        .flatten()
        .zip(new.iter().flatten())
        .map(|(a, b)| {
            let policy = match (a.policy, b.policy) {
                (Some(x), Some(y)) => (x - y).abs(),
                (None, None) => 0.,
                _ => 1.,
            };
            policy.max((a.probability - b.probability).abs())
        })
        .fold(0., f64::max)
}

fn result(
    spec: &DefaultSpec,
    state: State,
    step: Update,
    history: Vec<f64>,
    change: f64,
) -> Result<DefaultFit> {
    let mut revenue = vec![];
    let mut peak_debt = vec![];
    let mut spread = vec![];
    for row in &state.prices {
        let sales: Vec<_> = spec.debt.iter().zip(row).map(|(b, q)| b * q).collect();
        check_finite(&sales)?;
        let peak = sales
            .iter()
            .enumerate()
            .fold(0, |best, (j, &v)| if v > sales[best] { j } else { best });
        peak_debt.push(spec.debt[peak]);
        spread.push(
            row.iter()
                .map(|&q| spec.spread(q))
                .collect::<Result<Vec<_>>>()?,
        );
        revenue.push(sales);
    }
    let study = spec
        .simulation
        .as_ref()
        .map(|sim| study(spec, sim, &state, &step.continuation))
        .transpose()?;
    Ok(DefaultFit {
        income: spec.income.clone(),
        debt: spec.debt.clone(),
        values: state.values,
        excluded: state.excluded,
        prices: state.prices,
        policy: step
            .choices
            .iter()
            .map(|row| row.iter().map(|a| a.policy).collect())
            .collect(),
        default_probability: step
            .choices
            .iter()
            .map(|row| row.iter().map(|a| a.probability).collect())
            .collect(),
        revenue,
        peak_debt,
        spread,
        iterations: history.len(),
        bellman_residual: step.decision,
        pricing_residual: step.pricing,
        policy_residual: change,
        residual_history: history,
        study,
    })
}

/// Solve the sovereign's Markov decision problem jointly with its bond prices.
///
/// A repayment delivers the maturing principal, coupons on continuing debt
/// and its resale value. Default extinguishes liabilities and starts exclusion.
/// The lender receives a specified fraction of scheduled service from outside
/// the sovereign budget. Default ties favor repayment. See
/// [Arellano (2008)](https://doi.org/10.1257/aer.98.3.690) for the short-debt model.
///
/// # Arguments
///
/// * `spec` - Income states, default output, debt faces in income units,
///   transition probabilities, borrower preferences, lender pricing and
///   debt terms, absolute stopping criteria and optional simulation settings.
///
/// # Errors
///
/// Rejects invalid domains, oversized work, numerical overflow and failure
/// of any of the value, price or policy checks within the iteration budget.
pub fn sovereign_default(spec: &DefaultSpec) -> Result<DefaultFit> {
    spec.validate()?;
    let kernel = spec.kernel()?;
    let n = spec.income.len();
    let b = spec.debt.len();
    let safe = spec.service() / (spec.rate + spec.maturity);
    let mut state = State {
        values: vec![vec![0.; b]; n],
        excluded: vec![0.; n],
        prices: vec![vec![safe; b]; n],
    };
    let mut history = Vec::new();
    let mut previous: Option<Vec<Vec<Choice>>> = None;
    for _ in 0..spec.max_iterations {
        let step = update(spec, &state, &kernel)?;
        history.push(step.pricing.max(step.decision));
        if let Some(ref old) = previous {
            let change = changes(old, &step.choices);
            if step.pricing <= spec.tolerance
                && step.decision <= spec.tolerance
                && change <= spec.tolerance
            {
                return result(spec, state, step, history, change);
            }
        }
        for (i, row) in step.choices.iter().enumerate() {
            for (j, choice) in row.iter().enumerate() {
                state.values[i][j] = choice.value;
                state.prices[i][j] += spec.damping * (step.prices[i][j] - state.prices[i][j]);
            }
        }
        state.excluded = step.excluded;
        previous = Some(step.choices);
    }
    Err(Error::Computation(
        "Sovereign value, price and policy iteration did not converge".into(),
    ))
}
