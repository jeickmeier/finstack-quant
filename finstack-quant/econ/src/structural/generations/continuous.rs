//! Monotone finite-volume chain approximation to a log-utility savings problem.
//!
//! Use [`crate::continuous_economy()`] with transition intensities per unit time. The
//! forward equation evolves cell masses. Density on an irregular grid also depends on
//! cell widths.

use super::cohorts::{bracket, controls, failed, invalid};
use crate::{
    SparseIoEdge, check_finite, check_work, check_workspace, macro_econ::sparse_io::sparse_solve,
};
use finstack_quant_core::math::elementary::{log, pow};
use finstack_quant_core::{Result, math::summation::scaled_dot};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

/// Asset price closure in continuous time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ContinuousMarket {
    /// Partial equilibrium, with income and interest paid continuously.
    Fixed {
        /// Net real asset return per time unit.
        rate: f64,
        /// Positive flow of real wages per labor efficiency unit per unit time.
        wage: f64,
    },
    /// Cobb-Douglas production financed by both types of saving.
    Production {
        /// Positive flow output per unit time at unit capital and labor inputs.
        productivity: f64,
        /// Elasticity of flow output to capital, strictly between zero and one.
        capital_share: f64,
        /// Nonnegative proportional capital loss rate per unit of generator time.
        depreciation: f64,
        /// Positive bracket for stationary per-capita capital demand.
        capital_bounds: [f64; 2],
    },
}

/// Illiquid holdings pay their return as liquid dividends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IlliquidGrid {
    /// Increasing holdings starting at zero with at least two nodes.
    pub assets: Vec<f64>,
    /// Increasing menu of transfer rates from liquid to illiquid wealth,
    /// including withdrawal, inaction and deposit.
    pub transfers: Vec<f64>,
    /// Nonnegative coefficient on half the squared transfer rate in liquid costs.
    pub cost: f64,
    /// Nonnegative liquid holding cost per unit of positive assets per time unit.
    pub liquidity_fee: f64,
}

/// Continuous-time savings with Poisson labor risk and state constraints.
///
/// [`crate::continuous_economy()`] uses intensities per unit time. Each productivity
/// multiplier lasts one `step`. An empty shock sequence requests only the stationary
/// allocation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContinuousSpec {
    /// At least two strictly increasing liquid holdings in consumption units. The
    /// first node sets the borrowing limit.
    pub assets: Vec<f64>,
    /// Positive labor efficiencies in generator order.
    pub income: Vec<f64>,
    /// Square generator with one row per current income state. Off-diagonal entries
    /// are nonnegative jump intensities to destination states. Choose diagonal entries
    /// so each row sums to zero within 1e-12.
    pub generator: Vec<Vec<f64>>,
    /// Positive instantaneous discount rate in the time units of the income generator.
    pub discount: f64,
    /// Fixed prices or endogenous wage and return.
    pub market: ContinuousMarket,
    /// Illiquid stock and transfer menu. Omit to allow only liquid saving.
    pub illiquid: Option<IlliquidGrid>,
    /// Temporary positive productivity multipliers by interval under production.
    /// Beyond the last interval productivity returns to its stationary level.
    #[serde(default)]
    pub shocks: Vec<f64>,
    /// Positive length of each announced productivity interval in generator time
    /// units. Required even for a stationary solve.
    pub step: f64,
    /// Absolute equation and market tolerance in [1e-14, 1e-4].
    pub tolerance: f64,
    /// Maximum ceiling probability and terminal L1 mass discrepancy in (0, 0.1].
    pub boundary_tolerance: f64,
    /// Positive limit per policy iteration, root and transition solve.
    pub max_iterations: usize,
}

/// Policy at the beginning of an interval and population entering that interval.
///
/// Node vectors follow the ordering in [`crate::ContinuousFit`]. Use `mass` for
/// population averages and `density` for comparison across cells of different widths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContinuousDate {
    /// Net real return before liquid holding costs.
    pub rate: f64,
    /// Real wage flow per unit of labor efficiency at the start of the interval.
    pub wage: f64,
    /// Expected discounted lifetime utility by node.
    pub value: Vec<f64>,
    /// Optimal consumption per unit time at each joint wealth and income node.
    pub consumption: Vec<f64>,
    /// Liquid saving rates net of transfers and costs.
    pub drift: Vec<f64>,
    /// Signed illiquid deposits by node, zero without a second asset.
    pub transfers: Vec<f64>,
    /// Probability per node, distinct from density on irregular grids.
    pub mass: Vec<f64>,
    /// Probability density with respect to the reported grid weights.
    pub density: Vec<f64>,
    /// Marginal cell mass summed over both asset dimensions in generator order.
    pub income_mass: Vec<f64>,
    /// Aggregate net liquid plus illiquid wealth.
    pub capital: f64,
    /// Population-weighted consumption per person per unit time.
    pub consumption_mean: f64,
    /// Fraction at the liquid borrowing constraint.
    pub hand_to_mouth: f64,
    /// Probability on either upper truncation boundary.
    pub ceiling_mass: f64,
    /// Outward probability flow per unit time across all asset boundaries.
    pub boundary_flux: f64,
    /// Wealth supplied less producer capital demand, absent at fixed prices.
    pub clearing_error: Option<f64>,
    /// Maximum absolute discrete Hamilton-Jacobi-Bellman residual.
    pub hjb_error: f64,
    /// Maximum absolute forward equation residual on cell probabilities.
    pub kfe_error: f64,
    /// Policy evaluations used to solve the value equation at this date.
    pub iterations: usize,
}

/// Stationary and perfect-foresight solutions. Liquid assets run fastest,
/// then illiquid assets and finally the income state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContinuousFit {
    /// Liquid grid in ascending order, the fastest-varying state coordinate.
    pub assets: Vec<f64>,
    /// Illiquid holdings, a single zero for a one-asset problem.
    pub illiquid_assets: Vec<f64>,
    /// Labor efficiency labels in the row order of the income generator.
    pub income: Vec<f64>,
    /// Product of finite-volume cell widths at each state.
    pub weights: Vec<f64>,
    /// Stationary policy and invariant cell masses before the first announced change.
    pub stationary: ContinuousDate,
    /// Response in chronological order, one record per requested interval.
    pub path: Vec<ContinuousDate>,
    /// Population immediately after the last interval.
    pub terminal_mass: Vec<f64>,
    /// L1 distance of terminal mass from the baseline invariant law.
    pub terminal_error: f64,
    /// Number of complete transition sweeps, zero for a stationary request.
    pub iterations: usize,
}

#[derive(Clone, Copy)]
struct Prices {
    rate: f64,
    wage: f64,
    demand: Option<f64>,
}

struct Grid<'a> {
    s: &'a ContinuousSpec,
    b: &'a [f64],
    menu: &'a [f64],
    size: usize,
    block: usize,
    weights: Vec<f64>,
    labor: f64,
    work: Cell<usize>,
    reserved: usize,
}

struct Policy {
    edges: Vec<SparseIoEdge>,
    exit: Vec<f64>,
    consumption: Vec<f64>,
    drift: Vec<f64>,
    transfers: Vec<f64>,
}

struct Solution {
    prices: Prices,
    policy: Policy,
    value: Vec<f64>,
    error: f64,
    iterations: usize,
}

fn increasing(x: &[f64]) -> bool {
    x.windows(2)
        .all(|v| v[0] < v[1] && (v[1] - v[0]).is_finite())
        && x.iter().all(|v| v.is_finite())
}

fn width(grid: &[f64], i: usize) -> f64 {
    if grid.len() == 1 {
        1.
    } else {
        (grid[(i + 1).min(grid.len() - 1)] - grid[i.saturating_sub(1)]) * 0.5
    }
}

impl Policy {
    fn new(n: usize) -> Self {
        Self {
            edges: vec![],
            exit: vec![0.; n],
            consumption: vec![0.; n],
            drift: vec![0.; n],
            transfers: vec![0.; n],
        }
    }
    fn connect(&mut self, i: usize, j: usize, q: f64) {
        if q > 0. {
            self.exit[i] += q;
            self.edges.push(SparseIoEdge {
                supplier: i,
                purchaser: j,
                value: q,
            });
        }
    }
    fn income(&mut self, generator: &[Vec<f64>], block: usize) {
        for (z, row) in generator.iter().enumerate() {
            for (j, &rate) in row.iter().enumerate() {
                if z != j && rate > 0. {
                    for offset in 0..block {
                        self.connect(z * block + offset, j * block + offset, rate);
                    }
                }
            }
        }
    }
    fn apply(&self, x: &[f64], transpose: bool) -> Vec<f64> {
        let mut y: Vec<_> = x.iter().zip(&self.exit).map(|(v, q)| -v * q).collect();
        for edge in &self.edges {
            let (i, j) = (edge.supplier, edge.purchaser);
            if transpose {
                y[j] += edge.value * x[i];
            } else {
                y[i] += edge.value * x[j];
            }
        }
        y
    }

    // A recurrent state is reachable from every node iff there is a single
    // closed class. Find a mother vertex of the reversed graph and verify it.
    fn anchor(&self) -> Result<usize> {
        let mut predecessors = vec![vec![]; self.exit.len()];
        for e in &self.edges {
            predecessors[e.purchaser].push(e.supplier);
        }
        let mut seen = vec![false; self.exit.len()];
        let visit = |index: usize, seen: &mut [bool]| {
            let mut stack = vec![index];
            while let Some(i) = stack.pop() {
                if !seen[i] {
                    seen[i] = true;
                    stack.extend_from_slice(&predecessors[i]);
                }
            }
        };
        let mut root = 0;
        for i in 0..seen.len() {
            if !seen[i] {
                root = i;
                visit(i, &mut seen);
            }
        }
        seen.fill(false);
        visit(root, &mut seen);
        if seen.contains(&false) {
            return Err(failed(
                "multiple invariant classes require an explicit selection",
            ));
        }
        Ok(root)
    }
}

impl<'a> Grid<'a> {
    fn new(s: &'a ContinuousSpec) -> Result<Self> {
        controls(s.tolerance, s.max_iterations)?;
        let (b, menu): (&[f64], &[f64]) = s
            .illiquid
            .as_ref()
            .map_or((&[0.][..], &[0.][..]), |q| (&q.assets, &q.transfers));
        let block = s.assets.len().saturating_mul(b.len());
        let nz = s.income.len();
        let size = block.saturating_mul(nz);
        let count = s.shocks.len().saturating_add(3);
        let reserved = size
            .saturating_mul(count)
            .saturating_mul(256usize.saturating_add(nz.saturating_mul(12)));
        check_workspace(reserved)?;
        check_work(
            size.saturating_mul(count)
                .saturating_mul(nz.saturating_add(menu.len())),
            "continuous household grid",
        )?;
        if s.assets.len() < 2
            || !increasing(&s.assets)
            || nz == 0
            || s.generator.len() != nz
            || !(s.step > 0. && s.step.is_finite() && (1. / s.step).is_finite())
            || !(s.discount > 0. && s.discount.is_finite())
            || !(s.boundary_tolerance > 0. && s.boundary_tolerance <= 0.1)
            || s.income
                .iter()
                .chain(&s.shocks)
                .any(|&v| v <= 0. || !v.is_finite())
        {
            return Err(invalid(
                "invalid asset grid, income, discount or time controls",
            ));
        }
        for (i, row) in s.generator.iter().enumerate() {
            check_finite(row)?;
            if row.len() != nz
                || row.iter().enumerate().any(|(j, &v)| j != i && v < 0.)
                || row[i] > 0.
                || row.iter().sum::<f64>().abs() > 1e-12
            {
                return Err(invalid(
                    "Poisson generator requires nonnegative intensities and zero row sums",
                ));
            }
        }
        if let Some(q) = &s.illiquid
            && (b.len() < 2
                || b[0] != 0.
                || !increasing(b)
                || !increasing(menu)
                || !menu.contains(&0.)
                || menu[0] >= 0.
                || menu[menu.len() - 1] <= 0.
                || !(q.cost >= 0. && q.cost.is_finite())
                || !(q.liquidity_fee >= 0. && q.liquidity_fee.is_finite()))
        {
            return Err(invalid("invalid illiquid grid, transfer menu or costs"));
        }
        match s.market {
            ContinuousMarket::Fixed { rate, wage } => {
                if !s.shocks.is_empty() || !rate.is_finite() || !(wage > 0. && wage.is_finite()) {
                    return Err(invalid(
                        "fixed prices require finite rates, positive wages and no production shock",
                    ));
                }
            }
            ContinuousMarket::Production {
                productivity,
                capital_share,
                depreciation,
                ..
            } => {
                if !(productivity > 0.
                    && productivity.is_finite()
                    && capital_share > 0.
                    && capital_share < 1.
                    && depreciation >= 0.
                    && depreciation.is_finite())
                {
                    return Err(invalid("invalid continuous production parameters"));
                }
            }
        }
        let mut weights = Vec::with_capacity(size);
        for i in 0..size {
            let cell =
                width(&s.assets, i % s.assets.len()) * width(b, (i % block) / s.assets.len());
            if !(cell > 0. && cell.is_finite()) {
                return Err(invalid("unresolved grid weights"));
            }
            weights.push(cell);
        }
        let mut g = Self {
            s,
            b,
            menu,
            size,
            block,
            weights,
            labor: 0.,
            work: Cell::new(0),
            reserved,
        };
        let mut income = Policy::new(nz);
        income.income(&s.generator, 1);
        let (mass, _) = g.forward(&income, None)?;
        g.labor = scaled_dot(&mass, &s.income)?;
        Ok(g)
    }

    fn prices(&self, k: f64, scale: f64) -> Result<Prices> {
        match self.s.market {
            ContinuousMarket::Fixed { rate, wage } => Ok(Prices {
                rate,
                wage,
                demand: None,
            }),
            ContinuousMarket::Production {
                productivity,
                capital_share,
                depreciation,
                ..
            } => {
                let y = productivity
                    * scale
                    * pow(k, capital_share)
                    * pow(self.labor, 1. - capital_share);
                let rate = capital_share * y / k - depreciation;
                let wage = (1. - capital_share) * y / self.labor;
                check_finite(&[rate, wage])?;
                if k <= 0. || wage <= 0. {
                    return Err(failed("infeasible capital or efficiency wage"));
                }
                Ok(Prices {
                    rate,
                    wage,
                    demand: Some(k),
                })
            }
        }
    }

    // D - B = D(I - D^-1 B). For the transpose, divide the solution
    // instead of the right hand side. Sparse LU accounts for actual fill.
    fn linear(
        &self,
        p: &Policy,
        shift: f64,
        anchor: Option<usize>,
        mut rhs: Vec<f64>,
        transpose: bool,
    ) -> Result<Vec<f64>> {
        let diagonal: Vec<_> = p
            .exit
            .iter()
            .enumerate()
            .map(|(i, &q)| q + shift + f64::from(anchor == Some(i)))
            .collect();
        if diagonal.iter().any(|&v| v <= 0. || !v.is_finite()) {
            return Err(failed("unresolved generator diagonal"));
        }
        let edges: Vec<_> = p
            .edges
            .iter()
            .map(|&e| SparseIoEdge {
                value: e.value / diagonal[e.supplier],
                ..e
            })
            .collect();
        if !transpose {
            for (r, d) in rhs.iter_mut().zip(&diagonal) {
                *r /= d;
            }
        }
        let mut x = sparse_solve(
            rhs.len(),
            &edges,
            &rhs,
            transpose,
            &self.work,
            self.reserved,
        )?;
        if transpose {
            for (v, d) in x.iter_mut().zip(diagonal) {
                *v /= d;
            }
        }
        check_finite(&x)?;
        Ok(x)
    }

    fn forward(&self, p: &Policy, prior: Option<&[f64]>) -> Result<(Vec<f64>, f64)> {
        let mass = if let Some(previous) = prior {
            let shift = 1. / self.s.step;
            self.linear(
                p,
                shift,
                None,
                previous.iter().map(|v| v * shift).collect(),
                true,
            )?
        } else {
            // (e_j e_j' - G')m=e_j pins m_j=1 before normalization.
            let j = p.anchor()?;
            let mut rhs = vec![0.; p.exit.len()];
            rhs[j] = 1.;
            let mut x = self.linear(p, 0., Some(j), rhs, true)?;
            let total = x.iter().sum::<f64>();
            for v in &mut x {
                *v /= total;
            }
            x
        };
        check_finite(&mass)?;
        if mass.iter().any(|&v| v < 0.) || (mass.iter().sum::<f64>() - 1.).abs() > self.s.tolerance
        {
            return Err(failed("forward probability mass escaped the grid"));
        }
        let mut residual = p.apply(&mass, true);
        if let Some(previous) = prior {
            for (i, v) in residual.iter_mut().enumerate() {
                *v -= (mass[i] - previous[i]) / self.s.step;
            }
        }
        check_finite(&residual)?;
        let error = crate::max_abs(&residual);
        if error > self.s.tolerance {
            return Err(failed("forward Kolmogorov residual exceeded tolerance"));
        }
        Ok((mass, error))
    }

    fn cash(&self, prices: Prices, i: usize) -> f64 {
        let n = self.s.assets.len();
        let a = self.s.assets[i % n];
        let b = self.b[(i % self.block) / n];
        let fee = self.s.illiquid.as_ref().map_or(0., |q| q.liquidity_fee);
        prices.wage * self.s.income[i / self.block] + prices.rate * (a + b) - fee * a.max(0.)
    }

    fn improve(&self, prices: Prices, value: &[f64]) -> Result<Policy> {
        let operations = self.size.saturating_mul(
            self.s
                .income
                .len()
                .saturating_add(self.menu.len().saturating_mul(3)),
        );
        self.work.set(self.work.get().saturating_add(operations));
        check_work(self.work.get(), "continuous household policy")?;
        let mut p = Policy::new(self.size);
        p.income(&self.s.generator, self.block);
        let grid = &self.s.assets;
        let n = grid.len();
        let cost = self.s.illiquid.as_ref().map_or(0., |q| q.cost);
        for i in 0..self.size {
            let a = i % n;
            let b = (i % self.block) / n;
            let income = self.cash(prices, i);
            if !(income > 0. && income.is_finite()) {
                return Err(failed(
                    "inaction requires positive disposable cash at every grid point",
                ));
            }
            let mut best = f64::NEG_INFINITY;
            for &transfer in self.menu {
                let change = if transfer > 0. {
                    if b + 1 == self.b.len() {
                        continue;
                    }
                    transfer * (value[i + n] - value[i]) / (self.b[b + 1] - self.b[b])
                } else if transfer < 0. {
                    if b == 0 {
                        continue;
                    }
                    transfer * (value[i] - value[i - n]) / (self.b[b] - self.b[b - 1])
                } else {
                    0.
                };
                let available = income - transfer - 0.5 * cost * transfer * transfer;
                // Optimize independently on the positive and negative drift
                // half-lines. Their kink (consume available income) is feasible
                // even at both reflecting state constraints.
                let mut consider = |c: f64, gradient: f64| {
                    let score = log(c) + gradient * (available - c) + change;
                    if score > best {
                        best = score;
                        p.consumption[i] = c;
                        p.drift[i] = available - c;
                        p.transfers[i] = transfer;
                    }
                };
                if available > 0. {
                    consider(available, 0.);
                }
                if a + 1 < n {
                    let gradient = (value[i + 1] - value[i]) / (grid[a + 1] - grid[a]);
                    if gradient > 0. && 1. / gradient < available {
                        consider(1. / gradient, gradient);
                    }
                }
                if a > 0 {
                    let gradient = (value[i] - value[i - 1]) / (grid[a] - grid[a - 1]);
                    if gradient <= 0. {
                        return Err(failed("unresolved liquid marginal utility on this grid"));
                    }
                    if 1. / gradient > available {
                        consider(1. / gradient, gradient);
                    }
                }
            }
            if !best.is_finite() {
                return Err(failed("infeasible consumption policy"));
            }
            let drift = p.drift[i];
            if drift > 0. {
                p.connect(i, i + 1, drift / (grid[a + 1] - grid[a]));
            } else if drift < 0. {
                p.connect(i, i - 1, -drift / (grid[a] - grid[a - 1]));
            }
            let d = p.transfers[i];
            if d > 0. {
                p.connect(i, i + n, d / (self.b[b + 1] - self.b[b]));
            } else if d < 0. {
                p.connect(i, i - n, -d / (self.b[b] - self.b[b - 1]));
            }
        }
        Ok(p)
    }

    fn backward(&self, prices: Prices, future: Option<&[f64]>) -> Result<Solution> {
        let rho = self.s.discount;
        let shift = if future.is_some() {
            1. / self.s.step
        } else {
            0.
        };
        let continuation = |i: usize| future.map_or(0., |v| v[i] * shift);
        let mut value = if let Some(next) = future {
            next.to_vec()
        } else {
            let grid = &self.s.assets;
            (0..self.size)
                .map(|i| {
                    log(1. + grid[i % grid.len()] - grid[0]
                        + self.b[(i % self.block) / grid.len()]
                        + prices.wage * self.s.income[i / self.block])
                        / rho
                })
                .collect()
        };
        check_finite(&value)?;
        let mut policy = self.improve(prices, &value)?;
        for iterations in 1..=self.s.max_iterations {
            let rhs = policy
                .consumption
                .iter()
                .enumerate()
                .map(|(i, &c)| log(c) + continuation(i))
                .collect();
            value = self.linear(&policy, rho + shift, None, rhs, false)?;
            policy = self.improve(prices, &value)?;
            let mut residual = policy.apply(&value, false);
            for (i, v) in residual.iter_mut().enumerate() {
                *v += (log(policy.consumption[i]) + continuation(i)) - (rho + shift) * value[i];
            }
            check_finite(&residual)?;
            let error = crate::max_abs(&residual);
            if error <= self.s.tolerance {
                return Ok(Solution {
                    prices,
                    policy,
                    value,
                    error,
                    iterations,
                });
            }
        }
        Err(failed("HJB iteration did not converge"))
    }

    fn report(&self, solution: Solution, mass: Vec<f64>, kfe_error: f64) -> Result<ContinuousDate> {
        let Solution {
            prices,
            policy,
            value,
            error,
            iterations,
        } = solution;
        let mut income_mass = vec![0.; self.s.income.len()];
        let mut capital = 0.;
        let mut consumption_mean = 0.;
        let mut hand_to_mouth = 0.;
        let mut ceiling_mass = 0.;
        let mut boundary_flux = 0.;
        let n = self.s.assets.len();
        for (i, &probability) in mass.iter().enumerate() {
            let a = i % n;
            let b = (i % self.block) / n;
            income_mass[i / self.block] += probability;
            capital += probability * (self.s.assets[a] + self.b[b]);
            consumption_mean += probability * policy.consumption[i];
            if a == 0 {
                hand_to_mouth += probability;
                boundary_flux += probability * (-policy.drift[i]).max(0.);
            }
            if a + 1 == n || (self.b.len() > 1 && b + 1 == self.b.len()) {
                ceiling_mass += probability;
            }
            if a + 1 == n {
                boundary_flux += probability * policy.drift[i].max(0.);
            }
            if b == 0 {
                boundary_flux += probability * (-policy.transfers[i]).max(0.);
            }
            if b + 1 == self.b.len() {
                boundary_flux += probability * policy.transfers[i].max(0.);
            }
        }
        let density: Vec<_> = mass.iter().zip(&self.weights).map(|(p, w)| p / w).collect();
        check_finite(&density)?;
        check_finite(&[capital, consumption_mean, boundary_flux])?;
        if boundary_flux > self.s.tolerance {
            return Err(failed("probability escaped a state constraint"));
        }
        Ok(ContinuousDate {
            rate: prices.rate,
            wage: prices.wage,
            value,
            consumption: policy.consumption,
            drift: policy.drift,
            transfers: policy.transfers,
            mass,
            density,
            income_mass,
            capital,
            consumption_mean,
            hand_to_mouth,
            ceiling_mass,
            boundary_flux,
            clearing_error: prices.demand.map(|k| capital - k),
            hjb_error: error,
            kfe_error,
            iterations,
        })
    }

    fn stationary(&self) -> Result<ContinuousDate> {
        let evaluate = |k: f64| {
            let solution = self.backward(self.prices(k, 1.)?, None)?;
            let (mass, error) = self.forward(&solution.policy, None)?;
            let date = self.report(solution, mass, error)?;
            Ok((date.clearing_error.unwrap_or_default(), date))
        };
        let date = match self.s.market {
            ContinuousMarket::Fixed { .. } => evaluate(0.)?.1,
            ContinuousMarket::Production { capital_bounds, .. } => bracket(
                capital_bounds,
                self.s.tolerance,
                self.s.max_iterations,
                evaluate,
            )?,
        };
        if date.ceiling_mass > self.s.boundary_tolerance {
            return Err(failed(
                "stationary upper grid boundary holds excessive probability",
            ));
        }
        Ok(date)
    }

    fn transition(self) -> Result<ContinuousFit> {
        let stationary = self.stationary()?;
        let mut demand = vec![stationary.capital; self.s.shocks.len()];
        let mut iterations = 0;
        loop {
            if !demand.is_empty() {
                iterations += 1;
            }
            let mut reversed: Vec<Solution> = Vec::with_capacity(demand.len());
            for (&k, &shock) in demand.iter().zip(&self.s.shocks).rev() {
                let future = reversed.last().map_or(&stationary.value, |x| &x.value);
                reversed.push(self.backward(self.prices(k, shock)?, Some(future))?);
            }
            let mut mass = stationary.mass.clone();
            let mut path = Vec::with_capacity(demand.len());
            let mut error = 0_f64;
            for (k, solution) in demand.iter_mut().zip(reversed.into_iter().rev()) {
                let (next, kfe_error) = self.forward(&solution.policy, Some(&mass))?;
                let date = self.report(solution, mass, kfe_error)?;
                let gap = date.clearing_error.unwrap_or_default();
                error = error.max(gap.abs());
                *k += 0.5 * gap;
                mass = next;
                path.push(date);
            }
            if error <= self.s.tolerance {
                let terminal_error = mass
                    .iter()
                    .zip(&stationary.mass)
                    .map(|(x, y)| (x - y).abs())
                    .sum::<f64>();
                if terminal_error > self.s.boundary_tolerance
                    || path
                        .iter()
                        .any(|date| date.ceiling_mass > self.s.boundary_tolerance)
                {
                    return Err(failed(
                        "extend transition or grid to resolve terminal and boundary mass",
                    ));
                }
                return Ok(ContinuousFit {
                    assets: self.s.assets.clone(),
                    illiquid_assets: self.b.to_vec(),
                    income: self.s.income.clone(),
                    weights: self.weights,
                    stationary,
                    path,
                    terminal_mass: mass,
                    terminal_error,
                    iterations,
                });
            }
            if iterations >= self.s.max_iterations {
                return Err(failed("transition capital markets did not clear"));
            }
        }
    }
}

/// Solve an upwind continuous-time savings model and optional production shocks.
///
/// # Arguments
///
/// * `spec` - [`crate::ContinuousSpec`]. Supply at least two increasing liquid nodes and
///   a square generator in income order. Each off-diagonal entry is a nonnegative jump
///   intensity per unit time and each row sums to zero. Use that time unit for the
///   positive discount rate and interval length. With fixed prices leave shocks empty.
///   With production, each positive shock multiplier applies for one interval before
///   productivity eventually returns to baseline. Adding [`crate::IlliquidGrid`] permits
///   costly transfers between assets.
///
/// # Returns
///
/// A [`crate::ContinuousFit`] with grid weights, invariant population and policy, plus
/// one allocation per requested interval. The terminal mass and its distance from
/// stationarity refer to the end of the final interval.
///
/// # Errors
///
/// Rejects invalid intensities, multiple invariant classes, unproductive grids,
/// unpaid borrowing costs, escaping mass, excessive work or storage, unresolved
/// terminal conditions and unsuccessful policy or price iterations.
///
/// # References
///
/// - Achdou, Han, Lasry, Lions and Moll (2017), [Income and Wealth Distribution in
///   Macroeconomics: A Continuous-Time Approach](https://doi.org/10.3386/w23732).
///   The coupled value and distribution equations motivate the scheme. This solver
///   uses log utility and a finite menu for any illiquid transfers.
///
/// # Examples
///
/// Use a two-state intensity matrix with stationary production and a single liquid
/// asset. The diagonal entries offset the outgoing intensities.
///
/// ```
/// use finstack_quant_econ::{ContinuousMarket, ContinuousSpec, continuous_economy};
///
/// let fit = continuous_economy(&ContinuousSpec {
///     assets: vec![1.0, 2.0, 3.0], income: vec![1.0, 1.0],
///     generator: vec![vec![-2.0, 2.0], vec![1.0, -1.0]], discount: 2.0,
///     market: ContinuousMarket::Production {
///         productivity: 1.0, capital_share: 0.5, depreciation: 0.0,
///         capital_bounds: [0.5, 1.5],
///     },
///     illiquid: None, shocks: vec![], step: 1.0, tolerance: 1e-10,
///     boundary_tolerance: 1e-6, max_iterations: 100,
/// })?;
/// assert_eq!(fit.stationary.income_mass.len(), 2);
/// assert!(fit.path.is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn continuous_economy(spec: &ContinuousSpec) -> Result<ContinuousFit> {
    Grid::new(spec)?.transition()
}
