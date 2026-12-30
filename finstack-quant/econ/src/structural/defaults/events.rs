//! Simulation and event windows for [`crate::sovereign_default()`]. Burn-in affects
//! the state inherited at the first retained observation. New defaults need a complete
//! window to contribute to the profile.

use super::{
    borrower::{DefaultMethod, decide, interpolate},
    sovereign::{DefaultSpec, State},
};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Reproducible path and symmetric or asymmetric event windows in model periods.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultSimulation {
    /// Positive sample length after burn-in, large enough to contain a complete event
    /// window.
    pub periods: usize,
    /// Initial simulated periods discarded before computing moments or identifying
    /// events.
    pub burn_in: usize,
    /// Retained periods required before each new default. Together with the default
    /// date and `after`, the window must fit inside `periods`.
    pub before: usize,
    /// Number of complete post-default periods required per event.
    pub after: usize,
    /// Zero-based row of the income transition matrix at the start of burn-in.
    pub initial_income: usize,
    /// Zero-based initial inherited debt node. The borrower starts with access.
    pub initial_debt: usize,
    /// PCG seed, zero through 2^53 minus one.
    pub seed: u64,
}

impl DefaultSimulation {
    pub(super) fn validate(&self, n: usize, b: usize) -> Result<usize> {
        if self.seed >= 1u64 << 53
            || self.initial_income >= n
            || self.initial_debt >= b
            || self.before.saturating_add(self.after) >= self.periods
        {
            return Err(Error::Validation(
                "Invalid default simulation seed, starting node or event window".into(),
            ));
        }
        Ok(self.periods.saturating_add(self.burn_in))
    }
}

/// Averages across complete default windows at one relative date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultEvent {
    /// Periods from default, with zero denoting a new default.
    pub horizon: i32,
    /// Average output in goods after any losses at this relative date.
    pub output: f64,
    /// Mean consumption in goods including any repayment-endowment shock at this
    /// relative date.
    pub consumption: f64,
    /// Inherited debt divided by contemporaneous output.
    pub debt_to_output: f64,
    /// Output less consumption divided by output.
    pub trade_balance_share: f64,
    /// Mean decimal spread on chosen issues with positive prices, absent without quotes.
    pub spread: Option<f64>,
}

/// Simulated sovereign moments and averages around new default episodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultStudy {
    /// Number of retained periods used as the denominator of the unconditional default
    /// rate.
    pub periods: usize,
    /// Count of new defaults, excluding periods already in autarky.
    pub defaults: usize,
    /// Unconditional new defaults per retained period.
    pub default_rate: f64,
    /// Fraction without access, including the date of default.
    pub exclusion_share: f64,
    /// Average inherited debt as a fraction of realized output.
    pub mean_debt_to_output: f64,
    /// Mean decimal issue spread, absent if no positive price was observed during repayment.
    pub mean_spread: Option<f64>,
    /// Number of default dates with complete windows.
    pub events: usize,
    /// Relative-date means in ascending order. Empty without complete events.
    pub profile: Vec<DefaultEvent>,
}

struct Date {
    default: bool,
    excluded: bool,
    output: f64,
    consumption: f64,
    ratio: f64,
    spread: Option<f64>,
}

fn average(values: impl Iterator<Item = f64>) -> Result<Option<f64>> {
    let mut n = 0;
    let total = neumaier_sum(values.inspect(|_| n += 1))?;
    Ok((n > 0).then(|| total / n as f64))
}

pub(super) fn study(
    spec: &DefaultSpec,
    sim: &DefaultSimulation,
    state: &State,
    continuation: &[Vec<f64>],
) -> Result<DefaultStudy> {
    let mut rng = Pcg64Rng::new(sim.seed, 2);
    let mut income = sim.initial_income;
    let mut debt = spec.debt[sim.initial_debt];
    let mut excluded = false;
    let mut history = Vec::with_capacity(sim.periods);
    for t in 0..sim.periods + sim.burn_in {
        let draw = rng.uniform();
        let decision = if excluded {
            None
        } else {
            Some(decide(
                spec,
                income,
                debt,
                &state.prices[income],
                &continuation[income],
                state.excluded[income],
            )?)
        };
        let default = decision.as_ref().is_some_and(|a| draw < a.probability);
        let blocked = default || excluded;
        let (output, consumption, spread, next) = if blocked {
            (
                spec.default_output[income],
                spec.default_output[income],
                None,
                0.,
            )
        } else {
            let choice =
                decision.ok_or_else(|| Error::Computation("Missing repayment decision".into()))?;
            let mut sum = choice.probability;
            let mut next = 0.;
            for (b, p) in choice.debt {
                sum += p;
                next = b;
                if draw < sum {
                    break;
                }
            }
            let shock = match spec.method {
                DefaultMethod::ChatterjeeEyigungor { width } => width * (2. * draw - 1.),
                _ => 0.,
            };
            let price = interpolate(&spec.debt, &state.prices[income], next);
            let y = spec.income[income] + shock;
            let c = y - spec.service() * debt + price * (next - (1. - spec.maturity) * debt);
            (y, c, spec.spread(price)?, next)
        };
        if !(output > 0. && consumption > 0. && consumption.is_finite()) {
            return Err(Error::Computation(
                "Nonpositive realized sovereign output or consumption".into(),
            ));
        }
        if t >= sim.burn_in {
            history.push(Date {
                default,
                excluded: blocked,
                output,
                consumption,
                ratio: debt / output,
                spread,
            });
        }
        debt = next;
        excluded = blocked && rng.uniform() >= spec.reentry;
        let draw = rng.uniform();
        let mut cumulative = 0.;
        income = spec.transition[income]
            .iter()
            .position(|&p| {
                cumulative += p;
                draw < cumulative
            })
            .unwrap_or(spec.income.len() - 1);
    }
    let defaults = history.iter().filter(|d| d.default).count();
    let events: Vec<_> = (sim.before..sim.periods - sim.after)
        .filter(|&t| history[t].default)
        .collect();
    let mut profile = Vec::new();
    if !events.is_empty() {
        for offset in 0..=sim.before + sim.after {
            let rows = || events.iter().map(|&t| &history[t - sim.before + offset]);
            let mean = |metric: fn(&Date) -> f64| -> Result<f64> {
                Ok(neumaier_sum(rows().map(metric))? / events.len() as f64)
            };
            profile.push(DefaultEvent {
                horizon: offset as i32 - sim.before as i32,
                output: mean(|d| d.output)?,
                consumption: mean(|d| d.consumption)?,
                debt_to_output: mean(|d| d.ratio)?,
                trade_balance_share: mean(|d| 1. - d.consumption / d.output)?,
                spread: average(rows().filter_map(|d| d.spread))?,
            });
        }
    }
    Ok(DefaultStudy {
        periods: sim.periods,
        defaults,
        default_rate: defaults as f64 / sim.periods as f64,
        exclusion_share: history.iter().filter(|d| d.excluded).count() as f64 / sim.periods as f64,
        mean_debt_to_output: neumaier_sum(history.iter().map(|d| d.ratio))? / sim.periods as f64,
        mean_spread: average(history.iter().filter_map(|d| d.spread))?,
        events: events.len(),
        profile,
    })
}
