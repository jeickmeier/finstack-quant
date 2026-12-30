//! Endogenous-grid updates and sparse Young lotteries.
//!
//! Income transitions select the next income state. Interpolation between neighboring
//! asset nodes allocates probability to preserve the saving choice in expectation.

use super::{
    economy::{Model, Prices, failed, invalid},
    histogram,
    types::HouseholdGrid,
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::pow,
        summation::{neumaier_sum, scaled_dot},
    },
};

#[derive(Clone, Copy)]
struct Lottery {
    lo: usize,
    weight: f64,
}

impl Lottery {
    fn at(grid: &[f64], x: f64) -> Self {
        let lo = grid
            .partition_point(|&a| a <= x)
            .saturating_sub(1)
            .min(grid.len() - 2);
        Self {
            lo,
            weight: (x - grid[lo]) / (grid[lo + 1] - grid[lo]),
        }
    }
    fn interpolate(self, values: &[f64]) -> f64 {
        (1. - self.weight) * values[self.lo] + self.weight * values[self.lo + 1]
    }
}

pub(crate) struct Policy {
    pub c: Vec<f64>,
    pub a: Vec<f64>,
    lots: Vec<Lottery>,
}

pub(super) struct Stationary {
    pub prices: Prices,
    pub policy: Policy,
    pub mass: Vec<f64>,
    pub policy_error: f64,
    pub distribution_error: f64,
    pub policy_iterations: usize,
    pub distribution_iterations: usize,
}

impl Model<'_> {
    // Expected discounted marginal utility, at fixed *next* asset nodes.
    fn continuation(&self, p: &Prices, next_rate: f64, next: &[f64]) -> Result<Vec<f64>> {
        self.charge(2)?;
        let n = self.grid.len();
        let marginal: Vec<_> = next
            .iter()
            .map(|&x| self.spec.beta * (1. + next_rate) * pow(x, -self.spec.risk_aversion))
            .collect();
        let mut values = vec![0.; next.len()];
        for (row, to) in p.transition.iter().zip(values.chunks_mut(n)) {
            for (&prob, from) in row.iter().zip(marginal.chunks(n)) {
                for (y, &x) in to.iter_mut().zip(from) {
                    *y += prob * x;
                }
            }
        }
        if values.iter().any(|&x| !(x > 0. && x.is_finite())) {
            return Err(failed("invalid continuation marginal utility"));
        }
        Ok(values)
    }

    pub(crate) fn backward(&self, p: &Prices, next_rate: f64, next: &[f64]) -> Result<Policy> {
        let mu = self.continuation(p, next_rate, next)?;
        let n = self.grid.len();
        let mut c = Vec::with_capacity(next.len());
        let mut a = Vec::with_capacity(next.len());
        let mut lots = Vec::with_capacity(next.len());
        let gamma = self.spec.risk_aversion;
        let mut cash_nodes = vec![0.; n];
        for (&income, em) in p.income.iter().zip(mu.chunks(n)) {
            for ((x, &asset), &m) in cash_nodes.iter_mut().zip(&self.grid).zip(em) {
                *x = asset + pow(m, -1. / gamma);
            }
            if !cash_nodes[n - 1].is_finite() || cash_nodes.windows(2).any(|w| w[1] <= w[0]) {
                return Err(failed(
                    "endogenous asset nodes must be finite and increasing",
                ));
            }
            for &asset in &self.grid {
                let cash = (1. + p.rate) * asset + income;
                if !(cash > self.grid[0] && cash.is_finite()) {
                    return Err(invalid("nonpositive consumption at the borrowing limit"));
                }
                let saving = if cash <= cash_nodes[0] {
                    self.grid[0]
                } else if cash >= cash_nodes[n - 1] {
                    self.grid[n - 1]
                } else {
                    // Invert the endogenous grid, then correct interpolation on
                    // that cell to enforce Euler equality under the same lottery.
                    let lot = Lottery::at(&cash_nodes, cash);
                    let mut x = lot.interpolate(&self.grid);
                    let (mut l, mut r) = (self.grid[lot.lo], self.grid[lot.lo + 1]);
                    let slope = (em[lot.lo + 1] - em[lot.lo]) / (r - l);
                    for _ in 0..52 {
                        let m = em[lot.lo] + slope * (x - self.grid[lot.lo]);
                        let spending = pow(m, -1. / gamma);
                        let error = x + spending - cash;
                        if error.abs() <= 4. * f64::EPSILON * cash.abs().max(spending) {
                            break;
                        }
                        if error > 0. {
                            r = x;
                        } else {
                            l = x;
                        }
                        let trial = x - error / (1. - spending * slope / (gamma * m));
                        x = if trial > l && trial < r {
                            trial
                        } else {
                            l + (r - l) * 0.5
                        };
                    }
                    x
                };
                let consumption = cash - saving;
                if !(consumption > 0. && consumption.is_finite()) {
                    return Err(failed("infeasible endogenous-grid decision"));
                }
                c.push(consumption);
                a.push(saving);
                lots.push(Lottery::at(&self.grid, saving));
            }
        }
        Ok(Policy { c, a, lots })
    }

    pub(super) fn steady(&self, p: Prices) -> Result<Stationary> {
        let mut c: Vec<f64> = p
            .income
            .iter()
            .flat_map(|&y| self.grid.iter().map(move |&a| y + p.rate * a))
            .collect();
        if c.iter().any(|&x| x <= 0.) {
            c = p
                .income
                .iter()
                .flat_map(|&y| {
                    self.grid
                        .iter()
                        .map(move |&a| y + (1. + p.rate) * a - self.grid[0])
                })
                .collect();
        }
        for i in 1..=10000 {
            let policy = self.backward(&p, p.rate, &c)?;
            let error = policy
                .c
                .iter()
                .zip(&c)
                .map(|(x, y)| (x - y).abs())
                .fold(0., f64::max);
            if error <= 1e-12 {
                let (mass, distribution_iterations, distribution_error) =
                    self.invariant(&p, &policy)?;
                return Ok(Stationary {
                    prices: p,
                    policy,
                    mass,
                    policy_iterations: i,
                    policy_error: error,
                    distribution_error,
                    distribution_iterations,
                });
            }
            c = policy.c;
        }
        Err(failed("endogenous-grid iteration failed to converge"))
    }

    // Each current state branches to at most two asset neighbours per income outcome.
    fn edges(&self, p: &Prices, policy: &Policy, mut visit: impl FnMut(usize, usize, f64)) {
        let n = self.grid.len();
        for (i, lot) in policy.lots.iter().enumerate() {
            for (j, &prob) in p.transition[i / n].iter().enumerate() {
                let to = j * n + lot.lo;
                if prob > 0. && lot.weight < 1. {
                    visit(i, to, prob * (1. - lot.weight));
                }
                if prob > 0. && lot.weight > 0. {
                    visit(i, to + 1, prob * lot.weight);
                }
            }
        }
    }

    pub(crate) fn forward(&self, p: &Prices, policy: &Policy, mass: &[f64]) -> Result<Vec<f64>> {
        self.charge(2)?;
        let mut next = vec![0.; mass.len()];
        self.edges(p, policy, |i, j, w| next[j] += w * mass[i]);
        if (neumaier_sum(next.iter().copied())? - 1.).abs() > 1e-9 || next.iter().any(|&x| x < 0.) {
            return Err(failed("histogram lost probability mass"));
        }
        Ok(next)
    }

    pub(super) fn expectation(&self, ss: &Stationary, y: &[f64]) -> Result<Vec<f64>> {
        self.charge(2)?;
        let mut next = vec![0.; y.len()];
        self.edges(&ss.prices, &ss.policy, |i, j, w| next[i] += w * y[j]);
        Ok(next)
    }

    fn invariant(&self, p: &Prices, policy: &Policy) -> Result<(Vec<f64>, usize, f64)> {
        let initial = self.spec.initial.as_ref().map(|init| {
            let mut out = vec![0.; policy.a.len()];
            for (i, &a) in self.spec.grid.iter().enumerate() {
                let j = self.grid.partition_point(|&x| x < a);
                for (k, row) in init.iter().enumerate() {
                    out[k * self.grid.len() + j] = row[i];
                }
            }
            out
        });
        let mut edges = Vec::new();
        self.edges(p, policy, |i, j, w| {
            if w > 0. {
                edges.push((i, j, w))
            }
        });
        histogram::stationary(policy.a.len(), &edges, initial, || self.charge(2))
    }

    pub(super) fn diagnostics(&self, ss: &Stationary) -> Result<(HouseholdGrid, Vec<bool>)> {
        let n = self.grid.len();
        let em = self.continuation(&ss.prices, ss.prices.rate, &ss.policy.c)?;
        let mut errors = vec![0.0_f64; n - 1];
        let mut euler = 0.0_f64;
        let mut lower = 0.;
        let mut upper = 0.;
        for (k, row) in em.chunks(n).enumerate() {
            let violation = |x: f64, c: f64| -> Result<f64> {
                let gap = 1.
                    - Lottery::at(&self.grid, x).interpolate(row) * pow(c, self.spec.risk_aversion);
                if !gap.is_finite() {
                    return Err(failed("nonfinite Euler error"));
                }
                Ok(if x <= self.grid[0] {
                    (-gap).max(0.)
                } else if x >= self.grid[n - 1] {
                    gap.max(0.)
                } else {
                    gap.abs()
                })
            };
            lower += ss.mass[k * n];
            upper += ss.mass[k * n + n - 1];
            for i in 0..n {
                let j = k * n + i;
                let a = &ss.policy.a;
                let c = &ss.policy.c;
                euler = euler.max(violation(a[j], c[j])?);
                if let Some(error) = errors.get_mut(i) {
                    *error =
                        error.max(violation(0.5 * (a[j] + a[j + 1]), 0.5 * (c[j] + c[j + 1]))?);
                }
            }
        }
        if euler > 1e-8 {
            return Err(failed("Euler inequality failed on the asset grid"));
        }
        let midpoint_error = errors.iter().copied().fold(0., f64::max);
        let refine = errors.iter().map(|&x| x >= 0.25 * midpoint_error).collect();
        let assets = scaled_dot(&ss.policy.a, &ss.mass)?;
        let consumption = scaled_dot(&ss.policy.c, &ss.mass)?;
        let income = neumaier_sum(
            ss.mass
                .chunks(n)
                .zip(&ss.prices.income)
                .map(|(m, y)| m.iter().sum::<f64>() * y),
        )?;
        let resource_error = (consumption - ss.prices.rate * assets - income).abs();
        if !resource_error.is_finite() || resource_error > 1e-9 * (1. + consumption.abs()) {
            return Err(failed("stationary household resources do not balance"));
        }
        Ok((
            HouseholdGrid {
                nodes: n,
                assets,
                consumption,
                euler_error: euler,
                midpoint_error,
                lower_mass: lower,
                upper_mass: upper,
                resource_error,
            },
            refine,
        ))
    }
}
