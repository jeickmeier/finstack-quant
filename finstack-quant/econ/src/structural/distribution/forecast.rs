//! Krusell–Smith iteration with exact household mass propagation.
//!
//! Estimate the perceived law on the training path after burn-in. The audit
//! path starts with stationary capital and feeds forecasts back into the law,
//! keeping realized levels separate for the accuracy calculation.
use super::{
    AggregateLawFit, AggregateLawSpec, ForecastAudit,
    study::{baseline, failed, invalid},
};
use crate::{
    HouseholdFirm, HouseholdShock, check_finite, check_work, check_workspace,
    structural::household::{
        economy::{Model, Prices},
        grid::Policy,
    },
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log, pow},
        stats::LeastSquares,
    },
};

fn predict(b: [f64; 3], k: f64, z: f64) -> Result<f64> {
    let next = exp(b[0] + b[1] * log(k) + b[2] * z);
    if !next.is_finite() || next <= 0. {
        return Err(failed("nonpositive or nonfinite capital forecast"));
    }
    Ok(next)
}

pub(super) fn audit(
    initial: f64,
    reference: &[f64],
    z: &[f64],
    coefficients: [f64; 3],
) -> Result<ForecastAudit> {
    if reference.is_empty()
        || reference.len() != z.len()
        || initial <= 0.
        || reference.iter().any(|v| *v <= 0.)
    {
        return Err(invalid(
            "positive initial capital and equal nonempty forecast axes required",
        ));
    }
    check_finite(
        reference
            .iter()
            .chain(z)
            .chain(&coefficients)
            .chain([&initial]),
    )?;
    check_workspace(reference.len().saturating_mul(8))?;
    let mut k = initial;
    let mut forecast = Vec::with_capacity(z.len());
    let mut errors = Vec::with_capacity(z.len());
    for (&shock, &truth) in z.iter().zip(reference) {
        k = predict(coefficients, k, shock)?;
        forecast.push(k);
        errors.push(100. * (log(truth) - log(k)).abs());
    }
    let maximum = errors.iter().copied().fold(0., f64::max);
    let mean = errors.iter().sum::<f64>() / z.len() as f64;
    Ok(ForecastAudit {
        reference: reference.to_vec(),
        forecast,
        errors,
        maximum,
        mean,
    })
}

struct Economy<'a> {
    model: Model<'a>,
    firm: &'a HouseholdFirm,
    bonds: f64,
    nodes: &'a [f64],
    z: &'a [f64],
    transition: &'a [Vec<f64>],
    initial: f64,
    mass: Vec<f64>,
}

impl Economy<'_> {
    fn prices(&self, k: f64, j: usize) -> Result<Prices> {
        let f = self.firm;
        let output = f.productivity * exp(self.z[j]) * pow(k, f.share);
        let rate = f.share * output / k - f.depreciation;
        let wage = (1. - f.share) * output;
        let mut p = self.model.prices(rate, None, HouseholdShock::default())?;
        p.capital = k;
        p.wage = wage;
        for (y, units) in p.income.iter_mut().zip(&self.model.spec.income) {
            *y = wage * units;
        }
        Ok(p)
    }

    fn bracket(&self, k: f64) -> Result<(usize, f64)> {
        if k < self.nodes[0] || k > self.nodes[self.nodes.len() - 1] || !k.is_finite() {
            return Err(failed("capital escaped the supplied aggregate grid"));
        }
        let i = self.nodes.partition_point(|x| *x < k).saturating_sub(1);
        Ok((i, (k - self.nodes[i]) / (self.nodes[i + 1] - self.nodes[i])))
    }

    fn decide(&self, c: &[Vec<f64>], b: [f64; 3], k: f64, j: usize) -> Result<(Prices, Policy)> {
        let kp = predict(b, k, self.z[j])?;
        let (i, w) = self.bracket(kp)?;
        let gamma = self.model.spec.risk_aversion;
        let mut equivalent = vec![0.; self.mass.len()];
        // Integrate next gross returns times marginal utilities over the
        // aggregate shock before the model applies the independent income chain.
        for (s, &prob) in self.transition[j].iter().enumerate() {
            let gross = 1. + self.prices(kp, s)?.rate;
            let idx = s * self.nodes.len() + i;
            for ((value, &left), &right) in equivalent.iter_mut().zip(&c[idx]).zip(&c[idx + 1]) {
                *value += prob * gross * pow((1. - w) * left + w * right, -gamma);
            }
        }
        for x in &mut equivalent {
            *x = pow(*x, -1. / gamma);
        }
        let p = self.prices(k, j)?;
        let policy = self.model.backward(&p, 0., &equivalent)?;
        Ok((p, policy))
    }

    fn solve_policy(&self, c: &mut Vec<Vec<f64>>, b: [f64; 3]) -> Result<()> {
        for _ in 0..2000 {
            let mut next = Vec::with_capacity(c.len());
            let mut delta = 0_f64;
            for j in 0..self.z.len() {
                for &k in self.nodes {
                    let policy = self.decide(c, b, k, j)?.1;
                    for (x, y) in policy.c.iter().zip(&c[next.len()]) {
                        delta = delta.max((x - y).abs());
                    }
                    next.push(policy.c);
                }
            }
            *c = next;
            if delta <= 1e-10 {
                return Ok(());
            }
        }
        Err(failed("aggregate-state household policy did not converge"))
    }

    fn simulate(&self, c: &[Vec<f64>], b: [f64; 3], regimes: &[usize]) -> Result<Vec<f64>> {
        let mut mass = self.mass.clone();
        let mut k = self.initial;
        let mut path = vec![k];
        for &j in regimes {
            let (p, policy) = self.decide(c, b, k, j)?;
            mass = self.model.forward(&p, &policy, &mass)?;
            k = mass
                .iter()
                .zip(self.model.grid.iter().cycle())
                .map(|(m, a)| m * a)
                .sum::<f64>()
                - self.bonds;
            self.bracket(k)?;
            path.push(k);
        }
        Ok(path)
    }
}

pub(super) fn solve(spec: &AggregateLawSpec) -> Result<AggregateLawFit> {
    let AggregateLawSpec::KrusellSmith {
        household,
        capital_grid: nodes,
        productivity: z,
        transition,
        training,
        audit: holdout,
        burn_in,
        tolerance,
        max_iterations,
    } = spec
    else {
        return Err(invalid("expected Krusell–Smith study"));
    };
    check_finite(nodes.iter().chain(z).chain([tolerance]))?;
    let n = z.len();
    if n < 2
        || nodes.len() < 2
        || nodes[0] <= 0.
        || nodes.windows(2).any(|w| w[0] >= w[1])
        || !(0. < *tolerance && *tolerance <= 1e-3)
        || *max_iterations == 0
        || training.len().saturating_sub(*burn_in) < 4
        || holdout.is_empty()
        || training.iter().chain(holdout).any(|j| *j >= n)
        || transition.len() != n
        || transition.iter().any(|row| {
            row.len() != n
                || row.iter().any(|x| !(0.0..=1.).contains(x))
                || (row.iter().sum::<f64>() - 1.).abs() > 1e-12
        })
    {
        return Err(invalid(
            "invalid capital grid, transition, regime path or forecast controls",
        ));
    }
    let cells = household.income.len().saturating_mul(household.grid.len());
    let policy_size = cells.saturating_mul(n).saturating_mul(nodes.len());
    let steps = training.len().saturating_add(holdout.len());
    check_workspace(
        policy_size
            .saturating_mul(8)
            .saturating_add(steps.saturating_mul(16)),
    )?;
    check_work(
        policy_size
            .saturating_add(steps.saturating_mul(cells))
            .saturating_mul(n)
            .saturating_mul(*max_iterations),
        "aggregate forecast",
    )?;
    if z.iter().enumerate().any(|(i, x)| z[..i].contains(x))
        || [training, holdout]
            .iter()
            .any(|path| path.windows(2).any(|w| transition[w[0]][w[1]] == 0.))
    {
        return Err(invalid(
            "repeated productivity state or impossible regime transition",
        ));
    }
    let market = household
        .market
        .as_ref()
        .ok_or_else(|| invalid("production market required"))?;
    let firm = market
        .firm
        .as_ref()
        .ok_or_else(|| invalid("competitive firm required"))?;
    let (model, steady) = baseline(household)?;
    let initial = steady.capital;
    let economy = Economy {
        model,
        firm,
        bonds: market.bonds,
        nodes,
        z,
        transition,
        initial,
        mass: steady.distribution.into_iter().flatten().collect(),
    };
    economy.bracket(initial)?;
    let mut c = vec![
        steady
            .consumption_policy
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        nodes.len() * n
    ];
    let mut b = [0.1 * log(initial), 0.9, 0.];
    for iterations in 1..=*max_iterations {
        economy.solve_policy(&mut c, b)?;
        let path = economy.simulate(&c, b, training)?;
        let mut x = vec![];
        let mut y = vec![];
        for (t, &regime) in training.iter().enumerate().skip(*burn_in) {
            x.extend([log(path[t]), z[regime]]);
            y.push(log(path[t + 1]));
        }
        let fit = LeastSquares::fit(&x, 2, &y, true, None)?;
        let new = fit.coefficients();
        let residual = b
            .iter()
            .zip(new)
            .map(|(x, y)| (x - y).abs())
            .fold(0., f64::max);
        if residual <= *tolerance {
            let actual = economy.simulate(&c, b, holdout)?;
            let shocks: Vec<_> = holdout.iter().map(|j| z[*j]).collect();
            return Ok(AggregateLawFit::KrusellSmith {
                coefficients: b,
                r_squared: fit
                    .r_squared()
                    .ok_or_else(|| failed("constant aggregate capital"))?,
                residual,
                iterations,
                audit: audit(initial, &actual[1..], &shocks, b)?,
            });
        }
        for (value, estimate) in b.iter_mut().zip(new) {
            *value = 0.5 * (*value + estimate);
        }
    }
    Err(failed("perceived law of motion did not converge"))
}
