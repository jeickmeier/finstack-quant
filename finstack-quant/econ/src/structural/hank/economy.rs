//! Household Euler and distribution recursions inside a dated market-clearing solve.
use super::{
    credit::{Benchmark, failed, finance, invalid},
    types::*,
};
use crate::{
    HouseholdShock, check_finite, check_work, check_workspace, household,
    structural::household::{
        economy::{Model, Prices},
        grid::Policy,
    },
};
use finstack_quant_core::{
    Result,
    math::{elementary::exp, summation::neumaier_sum},
};
use nalgebra::{DMatrix, DVector};

fn check(spec: &HankSpec) -> Result<usize> {
    let h = spec.shocks.len();
    let home = &spec.household;
    let m = home.income.len();
    let nodes = home.grid.len().saturating_mul(
        1usize
            .checked_shl(home.refinements.try_into().unwrap_or(u32::MAX))
            .unwrap_or(usize::MAX),
    );
    let cells = nodes.saturating_mul(m);
    // Simultaneous trial and accepted paths, dense sequence operator and LU,
    // Markov matrices by date, consumption, savings and lottery arrays.
    let steps = h.saturating_add(1);
    check_workspace(
        steps
            .saturating_pow(2)
            .saturating_mul(8)
            .saturating_add(steps.saturating_mul(192))
            .saturating_add(
                cells.saturating_mul(
                    m.saturating_mul(8)
                        .saturating_add(160)
                        .saturating_add(steps.saturating_mul(12)),
                ),
            )
            .saturating_add(m.saturating_pow(2).saturating_mul(steps).saturating_mul(4)),
    )?;
    let trial =
        steps.saturating_mul(100usize.saturating_add(cells.saturating_mul(m.saturating_add(12))));
    check_work(trial, "HANK dated grid")?;
    if h == 0
        || !(spec.slope > 0.
            && spec.slope.is_finite()
            && spec.tolerance > 0.
            && spec.tolerance < 1.)
        || spec.max_iterations == 0
    {
        return Err(invalid(
            "provide news, positive slope, tolerance in (0,1) and a positive update limit",
        ));
    }
    if home.market.is_some()
        || home.search.is_some()
        || home.horizon != 0
        || !home.inputs.is_empty()
        || !home.shocks.is_empty()
        || home.curvature_step.is_some()
    {
        return Err(invalid(
            "supply only the stationary household block, with no separate market, search or path",
        ));
    }
    let b = spec.bank;
    check_finite(&[b.leverage, b.spread, b.duration, b.sensitivity, b.payout])?;
    if b.leverage <= 1.
        || b.spread <= 0.
        || b.duration <= 0.
        || b.sensitivity < 0.
        || !(0.0..=1.0).contains(&b.payout)
    {
        return Err(invalid("invalid intermediary parameters"));
    }
    for rule in std::iter::once(spec.rule).chain(spec.counterfactual) {
        check_finite(&[rule.inflation, rule.output, rule.smoothing])?;
        if rule.inflation < 0.
            || rule.output < 0.
            || !(0.0..1.0).contains(&rule.smoothing)
            || rule.floor.is_some_and(|r| !(r > -1. && r <= home.rate))
        {
            return Err(invalid(
                "invalid monetary rule or a floor inconsistent with steady rates",
            ));
        }
    }
    for z in &spec.shocks {
        check_finite(&[
            z.monetary,
            z.cost,
            z.purchases,
            z.default,
            z.finding,
            z.separation,
        ])?;
        if z.purchases < 0.
            || !(0.0..=1.0).contains(&z.default)
            || (m != 2 && (z.finding != 0. || z.separation != 0.))
        {
            return Err(invalid("invalid purchase, default or transition shock"));
        }
    }
    Ok(trial)
}

fn dot(a: &[f64], b: &[f64]) -> Result<f64> {
    neumaier_sum(a.iter().zip(b).map(|(x, y)| x * y))
}

struct Economy<'a> {
    spec: &'a HankSpec,
    model: Model<'a>,
    ss: Benchmark,
    mass: Vec<f64>,
    incomes: Vec<f64>,
    continuation: Vec<f64>,
    cost: usize,
    work: usize,
}

impl Economy<'_> {
    fn spend(&mut self, amount: usize) -> Result<()> {
        self.work = self.work.saturating_add(amount);
        check_work(self.work, "HANK equilibrium")
    }

    // Income transitions do not depend on saving. Forecasting their marginal
    // distribution first fixes the wage per efficiency unit at every date.
    fn prices(&self, periods: &mut [HankPeriod]) -> Result<Vec<Prices>> {
        let mut marginal = self.incomes.clone();
        let mut prices = Vec::with_capacity(periods.len() + 1);
        let mut rate = self.spec.household.rate;
        for (period, z) in periods.iter_mut().zip(&self.spec.shocks) {
            let wage =
                self.ss.earnings * exp(period.gap) / dot(&marginal, &self.spec.household.income)?;
            if !(wage > 0. && wage.is_finite()) {
                return Err(failed("nonfinite or nonpositive labor efficiency price"));
            }
            period.wage = wage;
            let p = self.model.prices(
                rate,
                None,
                HouseholdShock {
                    wage: wage - 1.,
                    transfer: period.transfer,
                    finding: z.finding,
                    separation: z.separation,
                    ..Default::default()
                },
            )?;
            marginal = (0..marginal.len())
                .map(|j| {
                    neumaier_sum(
                        marginal
                            .iter()
                            .zip(&p.transition)
                            .map(|(prob, row)| prob * row[j]),
                    )
                })
                .collect::<Result<_>>()?;
            prices.push(p);
            rate = period.real_rate;
        }
        // One payoff date for final deposits at their promised return. From
        // then on the continuation is the stationary consumption function.
        prices.push(self.model.prices(rate, None, HouseholdShock::default())?);
        Ok(prices)
    }

    fn policies(&self, prices: &[Prices]) -> Result<Vec<Policy>> {
        let mut policies = Vec::<Policy>::with_capacity(prices.len());
        let mut next_rate = self.spec.household.rate;
        for p in prices.iter().rev() {
            let next = policies
                .last()
                .map_or(&self.continuation, |policy| &policy.c);
            let choice = self.model.backward(p, next_rate, next)?;
            policies.push(choice);
            next_rate = p.rate;
        }
        policies.reverse();
        Ok(policies)
    }

    fn path(&self, gaps: &[f64], rule: HankRule) -> Result<HankPath> {
        let mut periods = finance(self.spec, &self.ss, rule, gaps)?;
        let prices = self.prices(&mut periods)?;
        let policies = self.policies(&prices)?;
        let n = self.model.grid.len();
        let mut mass = self.mass.clone();
        let mut active_dates = vec![];
        let mut max_error = 0_f64;
        for ((period, p), policy) in periods.iter_mut().zip(&prices).zip(&policies) {
            let t = period.date;
            if rule.floor.is_some_and(|floor| period.shadow_rate < floor) {
                active_dates.push(t);
            }
            period.state_mass = mass
                .chunks_exact(n)
                .map(|r| neumaier_sum(r.iter().copied()))
                .collect::<Result<_>>()?;
            period.consumption_by_state = mass
                .chunks_exact(n)
                .zip(policy.c.chunks_exact(n))
                .map(|(m, c)| dot(m, c))
                .collect::<Result<_>>()?;
            period.lower_mass = neumaier_sum(mass.iter().step_by(n).copied())?;
            period.deposits = dot(&mass, &policy.a)?;
            period.consumption = dot(&mass, &policy.c)?;
            let inherited = neumaier_sum(
                mass.iter()
                    .zip(self.model.grid.iter().cycle())
                    .map(|(m, a)| m * a),
            )?;
            let earnings = dot(&period.state_mass, &p.income)?;
            period.budget_error = neumaier_sum([
                period.consumption,
                period.deposits,
                -(1. + p.rate) * inherited,
                -earnings,
            ])?
            .abs();
            period.credit_error = neumaier_sum([period.deposits, period.net_worth, -period.loans])?;
            period.goods_error = neumaier_sum([
                period.output,
                -period.consumption,
                -self.spec.shocks[t].purchases,
                -period.investment,
            ])?;
            mass = self.model.forward(p, policy, &mass)?;
            let drift = (neumaier_sum(mass.iter().copied())? - 1.).abs();
            max_error = max_error
                .max(period.goods_error.abs())
                .max(period.credit_error.abs())
                .max(period.loan_error)
                .max(period.budget_error)
                .max(drift);
        }
        let terminal_distribution = mass.chunks_exact(n).map(<[f64]>::to_vec).collect();
        Ok(HankPath {
            rule,
            periods,
            active_dates,
            terminal_distribution,
            max_error,
            iterations: 0,
        })
    }

    fn solve(&mut self, rule: HankRule) -> Result<HankPath> {
        let h = self.spec.shocks.len();
        let mut gaps = vec![0.; h];
        self.spend(self.cost)?;
        let mut fit = self.path(&gaps, rule)?;
        let step = self.model.step;
        for iteration in 0..=self.spec.max_iterations {
            if fit.max_error <= self.spec.tolerance {
                fit.iterations = iteration;
                return Ok(fit);
            }
            if iteration == self.spec.max_iterations {
                break;
            }
            self.spend(
                h.saturating_pow(3)
                    .saturating_add(self.cost.saturating_mul(h).saturating_mul(2)),
            )?;
            let mut jac = DMatrix::zeros(h, h);
            for j in 0..h {
                let mut up = gaps.clone();
                let mut down = gaps.clone();
                up[j] += step;
                down[j] -= step;
                let plus = self.path(&up, rule)?;
                let minus = self.path(&down, rule)?;
                for (i, (a, b)) in plus.periods.iter().zip(&minus.periods).enumerate() {
                    jac[(i, j)] = (a.credit_error - b.credit_error) / (2. * step);
                }
            }
            check_finite(jac.as_slice())?;
            let target = DVector::from_iterator(h, fit.periods.iter().map(|p| -p.credit_error));
            let correction = jac
                .lu()
                .solve(&target)
                .ok_or_else(|| failed("singular deposit-clearing sequence Jacobian"))?;
            check_finite(correction.as_slice())?;
            let mut weight = 1.;
            let mut accepted = false;
            for _ in 0..30 {
                self.spend(self.cost)?;
                let trial = gaps
                    .iter()
                    .zip(&correction)
                    .map(|(g, d)| g + weight * d)
                    .collect::<Vec<_>>();
                if let Ok(next) = self.path(&trial, rule)
                    && next.max_error < fit.max_error
                {
                    fit = next;
                    gaps = trial;
                    accepted = true;
                    break;
                }
                weight *= 0.5;
            }
            if !accepted {
                return Err(failed("no feasible decrease in market residuals"));
            }
        }
        Err(failed(
            "market clearing did not reach the required tolerance",
        ))
    }
}

/// Solve a one-asset heterogeneous-agent New Keynesian economy with bank lending.
///
/// The steady household deposit supply calibrates bank equity and financed
/// capital at target leverage. The policy rule and forward Phillips curve
/// set real deposit returns via the Fisher equation. Dated output adjusts
/// to clear bank funding against the endogenous household distribution.
/// Goods clearing and household budgets are checked separately. Beyond the
/// horizon inflation is zero and deposits pay their promised return before
/// household decisions revert to the stationary continuation.
///
/// # Arguments
///
/// * `spec` - Stationary household income risk and preferences, bank leverage
///   and spread schedule, positive Phillips slope, monetary rule and optional
///   comparison rule, and dated news known from the start. All rates are
///   per-period net decimals and goods are real levels per person.
///
/// # Errors
///
/// Rejects incompatible household options, nonpositive aggregate saving,
/// invalid probabilities or prices, insolvent banks, excessive resource
/// requests and unresolved budget or market-clearing errors.
pub fn hank(spec: &HankSpec) -> Result<HankFit> {
    let cost = check(spec)?;
    let initial = household(&spec.household)?;
    let ss = Benchmark::new(spec, &initial)?;
    let mut model = Model::new(&spec.household)?;
    model.grid = initial.grid;
    let mut economy = Economy {
        spec,
        model,
        ss,
        mass: initial.distribution.iter().flatten().copied().collect(),
        incomes: initial.state_mass,
        continuation: initial.consumption_policy.into_iter().flatten().collect(),
        cost,
        work: 0,
    };
    let baseline = economy.solve(spec.rule)?;
    let counterfactual = spec
        .counterfactual
        .map(|rule| economy.solve(rule))
        .transpose()?;
    Ok(HankFit {
        grid: economy.model.grid,
        distribution: initial.distribution,
        steady_output: economy.ss.output,
        steady_deposits: economy.ss.deposits,
        steady_net_worth: economy.ss.equity,
        steady_loans: economy.ss.loans,
        baseline,
        counterfactual,
    })
}
