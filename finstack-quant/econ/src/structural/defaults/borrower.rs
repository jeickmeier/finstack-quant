//! Conditional sovereign choices and integration of transitory shocks.
//!
//! For a given inherited face value, compare the exclusion value with the best
//! feasible repayment choice. Lenders use the resulting probabilities when updating
//! issue prices.

use super::sovereign::DefaultSpec;
use finstack_quant_core::{
    Error, Result,
    math::elementary::{exp, expm1, log, log1p, pow},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Method for integrating the borrower's conditional choice.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DefaultMethod {
    /// Exhaustive choice on the supplied grid, breaking repayment ties toward lower debt.
    Discrete,
    /// Continuous issuance with piecewise-linear continuation values and prices.
    Interpolated,
    /// Integrate the upper envelope of CRRA utilities under a uniform repayment shock.
    ChatterjeeEyigungor {
        /// Positive half-width of the additive shock, below the lowest income.
        width: f64,
    },
    /// Independent, mean-centered extreme-value shocks at each choice stage.
    TasteShocks {
        /// Positive utility scale for conditional borrowing choices.
        debt_scale: f64,
        /// Positive utility scale for the default versus repayment decision.
        default_scale: f64,
    },
}

pub(super) fn utility(c: f64, g: f64) -> f64 {
    if c <= 0. {
        return f64::NEG_INFINITY;
    }
    let p = 1. - g;
    if p == 0. {
        log(c)
    } else {
        expm1(p * log(c)) / p
    }
}

// Average utility over [c, c + width]. Factor out c^(1-g) before
// integrating so that narrow intervals and g near one or two are stable.
fn mean_utility(c: f64, width: f64, g: f64) -> f64 {
    let p = 1. - g;
    let d = width / c;
    if d == 0. {
        return utility(c, g);
    }
    let w = log1p(d);
    if p == 0. {
        log(c) + ((1. + d) * (w / d) - 1.)
    } else if p.abs() < 0.5 {
        let excess = ((1. + d) * (expm1(p * w) / d) - p) / (1. + p);
        (expm1(p * log(c)) * (1. + excess) + excess) / p
    } else {
        let exponent = 1. + p;
        let factor = if exponent == 0. {
            w / d
        } else {
            expm1(exponent * w) / (exponent * d)
        };
        (exp(p * log(c)) * factor - 1.) / p
    }
}

pub(super) fn interpolate(grid: &[f64], row: &[f64], face: f64) -> f64 {
    let upper = grid.partition_point(|&b| b <= face);
    if upper == 0 {
        return row[0];
    }
    if upper == grid.len() {
        return row[upper - 1];
    }
    let lower = upper - 1;
    let t = (face - grid[lower]) / (grid[upper] - grid[lower]);
    row[lower] * (1. - t) + row[upper] * t
}

#[derive(Clone, Copy)]
struct Action {
    face: f64,
    consumption: f64,
    continuation: f64,
}

impl Action {
    fn value(&self, g: f64, m: f64) -> f64 {
        utility(self.consumption + m, g) + self.continuation
    }
}

#[derive(Clone)]
pub(super) struct Choice {
    pub value: f64,
    pub probability: f64,
    // Unconditional masses, ordered by repayment-shock intervals in CE mode.
    pub debt: Vec<(f64, f64)>,
    pub policy: Option<f64>,
}

impl Choice {
    fn new(value: f64, probability: f64, debt: Vec<(f64, f64)>) -> Result<Self> {
        let mass = debt.iter().map(|(_, w)| *w).sum::<f64>();
        if !value.is_finite()
            || !(0.0..=1.).contains(&probability)
            || (1. - mass - probability).abs() > 1e-10
            || debt
                .iter()
                .any(|(b, w)| !b.is_finite() || !(0.0..=1.).contains(w))
        {
            return Err(Error::Computation(
                "Invalid integrated sovereign decision".into(),
            ));
        }
        let policy = (mass > 0.).then(|| debt.iter().map(|(b, w)| b * (w / mass)).sum());
        Ok(Self {
            value,
            probability,
            debt,
            policy,
        })
    }

    fn deterministic(best: f64, face: f64, default: f64) -> Result<Self> {
        if default > best {
            Self::new(default, 1., vec![])
        } else {
            Self::new(best, 0., vec![(face, 1.)])
        }
    }

    fn logit(actions: &[Action], g: f64, d: f64, sigma: f64, tau: f64) -> Result<Self> {
        let best = actions
            .iter()
            .map(|a| a.value(g, 0.))
            .fold(f64::NEG_INFINITY, f64::max);
        if best == f64::NEG_INFINITY {
            return Self::new(d, 1., vec![]);
        }
        let mut weights: Vec<_> = actions
            .iter()
            .filter(|a| a.consumption > 0.)
            .map(|a| (a.face, exp((a.value(g, 0.) - best) / sigma)))
            .collect();
        let total = weights.iter().map(|(_, w)| w).sum::<f64>();
        let repay = best + sigma * log(total);
        let center = repay.max(d);
        let wd = exp((d - center) / tau);
        let wr = exp((repay - center) / tau);
        for (_, weight) in &mut weights {
            *weight *= wr / (total * (wd + wr));
        }
        Self::new(center + tau * log(wd + wr), wd / (wd + wr), weights)
    }

    // Sort by current consumption. As income rises, a lower-consumption
    // choice with a higher continuation value overtakes each earlier choice
    // at most once. The constant default option precedes every repayment.
    fn envelope(mut actions: Vec<Action>, g: f64, d: f64, width: f64) -> Result<Self> {
        actions.sort_by(|a, b| b.consumption.total_cmp(&a.consumption));
        let mut stack: Vec<(Option<Action>, f64)> = vec![(None, -width)];
        for action in actions {
            let mut start = -width;
            while let Some(&(prior, left)) = stack.last() {
                let wins = |m: f64| action.value(g, m) > prior.map_or(d, |p| p.value(g, m));
                if !wins(width) {
                    start = width;
                    break;
                }
                if wins(left) {
                    stack.pop();
                    continue;
                }
                let (mut lo, mut hi) = (left, width);
                for _ in 0..62 {
                    let mid = 0.5 * (lo + hi);
                    if wins(mid) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                start = hi;
                break;
            }
            if start < width {
                stack.push((Some(action), start));
            }
        }
        let mut value = 0.;
        let mut debt = vec![];
        let mut probability = 0.;
        for (i, &(action, lo)) in stack.iter().enumerate() {
            let hi = stack.get(i + 1).map_or(width, |(_, m)| *m);
            if hi <= lo {
                continue;
            }
            let mass = (hi - lo) / (2. * width);
            if let Some(a) = action {
                let l = a.consumption + lo;
                if l <= 0. {
                    return Err(Error::Computation(
                        "Unresolved consumption interval in shock envelope".into(),
                    ));
                }
                let avg = mean_utility(l, hi - lo, g);
                value += mass * (avg + a.continuation);
                debt.push((a.face, mass));
            } else {
                probability = mass;
                value += mass * d;
            }
        }
        Self::new(value, probability, debt)
    }
}

fn roots(a: f64, b: f64, c: f64) -> Vec<f64> {
    if a == 0. {
        return if b == 0. { vec![] } else { vec![-c / b] };
    }
    let disc = b * b - 4. * a * c;
    if disc < 0. {
        return vec![];
    }
    let q = -0.5 * (b + disc.sqrt().copysign(b));
    if q == 0. {
        vec![0.]
    } else {
        vec![q / a, c / q]
    }
}

// On one interpolation cell consumption is quadratic a t² + b t + c.
// Split at feasibility and curvature roots so the derivative on each
// surviving interval is monotone. This also handles rising price segments.
fn continuous(actions: &[Action], q: &[f64], g: f64, default: f64) -> Result<Choice> {
    let mut best = f64::NEG_INFINITY;
    let mut face = 0.;
    for (i, cell) in actions.windows(2).enumerate() {
        let delta = cell[1].face - cell[0].face;
        let a = (q[i + 1] - q[i]) * delta;
        let c = cell[0].consumption;
        let b = cell[1].consumption - c - a;
        let k = cell[1].continuation - cell[0].continuation;
        let consumption = |t: f64| (a * t + b) * t + c;
        let slope = |t: f64| 2. * a * t + b + k * pow(consumption(t).max(0.), g);
        let mut cuts = vec![0., 1.];
        cuts.extend(roots(a, b, c));
        cuts.extend(roots(
            2. * a * a * (1. - 2. * g),
            2. * a * b * (1. - 2. * g),
            2. * a * c - g * b * b,
        ));
        cuts.retain(|t| (0.0..=1.).contains(t));
        cuts.sort_unstable_by(f64::total_cmp);
        for segment in cuts.windows(2) {
            let (mut l, mut r) = (segment[0], segment[1]);
            if consumption(0.5 * (l + r)) <= 0. {
                continue;
            }
            let mut trial = vec![l, r];
            if slope(l) > 0. && slope(r) < 0. {
                for _ in 0..60 {
                    let mid = (l + r) * 0.5;
                    if slope(mid) > 0. {
                        l = mid;
                    } else {
                        r = mid;
                    }
                }
                trial.push((l + r) * 0.5);
            }
            for t in trial {
                let value = utility(consumption(t), g) + cell[0].continuation + k * t;
                if value > best {
                    best = value;
                    face = cell[0].face + t * delta;
                }
            }
        }
    }
    Choice::deterministic(best, face, default)
}

pub(super) fn decide(
    spec: &DefaultSpec,
    y: usize,
    face: f64,
    prices: &[f64],
    continuation: &[f64],
    default: f64,
) -> Result<Choice> {
    let actions: Vec<_> = spec
        .debt
        .iter()
        .enumerate()
        .map(|(j, &b)| Action {
            face: b,
            consumption: spec.income[y] - spec.service() * face
                + prices[j] * (b - (1. - spec.maturity) * face),
            continuation: continuation[j],
        })
        .collect();
    if actions
        .iter()
        .any(|a| !a.consumption.is_finite() || !a.continuation.is_finite())
        || !default.is_finite()
    {
        return Err(Error::Computation("Sovereign budget overflowed".into()));
    }
    let g = spec.risk_aversion;
    match spec.method {
        DefaultMethod::Discrete => {
            let mut best = f64::NEG_INFINITY;
            let mut b = 0.;
            for a in actions {
                let value = a.value(g, 0.);
                if value > best {
                    best = value;
                    b = a.face;
                }
            }
            Choice::deterministic(best, b, default)
        }
        DefaultMethod::Interpolated => continuous(&actions, prices, g, default),
        DefaultMethod::TasteShocks {
            debt_scale,
            default_scale,
        } => Choice::logit(&actions, g, default, debt_scale, default_scale),
        DefaultMethod::ChatterjeeEyigungor { width } => {
            Choice::envelope(actions, g, default, width)
        }
    }
}
