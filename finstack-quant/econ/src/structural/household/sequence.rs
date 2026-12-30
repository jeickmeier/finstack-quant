//! Sparse fake news, job-market chain rules and perfect foresight with anticipated shocks.
//!
//! A Jacobian column changes one input at one date. The path solver can change several
//! inputs together and include endogenous price feedback.

use super::{
    economy::{Model, Prices, failed, invalid},
    grid::Stationary,
    types::*,
};
use finstack_quant_core::{
    Result,
    math::summation::{neumaier_sum, scaled_dot},
};
use nalgebra::{DMatrix, DVector};

impl HouseholdShock {
    fn scaled(self, scale: f64) -> Self {
        Self {
            rate: self.rate * scale,
            transfer: self.transfer * scale,
            wage: self.wage * scale,
            finding: self.finding * scale,
            separation: self.separation * scale,
            productivity: self.productivity * scale,
        }
    }
}

fn blank(input: HouseholdInput, n: usize) -> HouseholdJacobian {
    HouseholdJacobian {
        input,
        assets: vec![vec![0.; n]; n],
        consumption: vec![vec![0.; n]; n],
    }
}

impl Model<'_> {
    fn shifted(&self, ss: &Stationary, input: HouseholdInput, h: f64) -> Result<Prices> {
        let mut z = HouseholdShock::default();
        match input {
            HouseholdInput::Rate => z.rate = h,
            HouseholdInput::Transfer => z.transfer = h,
            HouseholdInput::Wage => z.wage = h,
            HouseholdInput::Finding => z.finding = h,
            HouseholdInput::Separation => z.separation = h,
            HouseholdInput::Productivity => {
                return Err(invalid("productivity derivative requires job creation"));
            }
        }
        self.prices(ss.prices.rate + z.rate, ss.prices.job, z)
    }

    pub(super) fn jacobian(
        &self,
        ss: &Stationary,
        input: HouseholdInput,
        n: usize,
    ) -> Result<HouseholdJacobian> {
        if input == HouseholdInput::Productivity {
            return self.productivity(ss, n);
        }
        let h = self.step;
        let plus = self.shifted(ss, input, h)?;
        let minus = self.shifted(ss, input, -h)?;
        let change = |a: &[f64], b: &[f64]| -> Result<Vec<f64>> {
            let v: Vec<_> = a.iter().zip(b).map(|(x, y)| (x - y) / (2. * h)).collect();
            if v.iter().any(|x| !x.is_finite()) {
                return Err(failed("nonfinite fake-news derivative"));
            }
            Ok(v)
        };
        let mut news = blank(input, n);
        let mut dm = Vec::with_capacity(n);
        let mut cp = ss.policy.c.clone();
        let mut cm = cp.clone();
        // News at date s affects today's decisions through s backward steps.
        // Differentiate both the saving lottery and the income transition.
        for s in 0..n {
            let (p, m) = if s == 0 {
                (&plus, &minus)
            } else {
                (&ss.prices, &ss.prices)
            };
            let rp = if s == 1 { plus.rate } else { ss.prices.rate };
            let rm = if s == 1 { minus.rate } else { ss.prices.rate };
            let a = self.backward(p, rp, &cp)?;
            let b = self.backward(m, rm, &cm)?;
            news.assets[0][s] = scaled_dot(&ss.mass, &change(&a.a, &b.a)?)?;
            news.consumption[0][s] = scaled_dot(&ss.mass, &change(&a.c, &b.c)?)?;
            dm.push(change(
                &self.forward(p, &a, &ss.mass)?,
                &self.forward(m, &b, &ss.mass)?,
            )?);
            cp = a.c;
            cm = b.c;
        }
        let mut ea = ss.policy.a.clone();
        let mut ec = ss.policy.c.clone();
        for t in 1..n {
            self.charge(2 * n)?;
            for (s, d) in dm.iter().enumerate() {
                let (previous_a, previous_c) = if s == 0 {
                    (0., 0.)
                } else {
                    (news.assets[t - 1][s - 1], news.consumption[t - 1][s - 1])
                };
                news.assets[t][s] = scaled_dot(&ea, d)? + previous_a;
                news.consumption[t][s] = scaled_dot(&ec, d)? + previous_c;
            }
            ea = self.expectation(ss, &ea)?;
            ec = self.expectation(ss, &ec)?;
        }
        finite(news)
    }

    fn productivity(&self, ss: &Stationary, n: usize) -> Result<HouseholdJacobian> {
        let search = self
            .search
            .ok_or_else(|| invalid("productivity requires search"))?;
        let mut result = blank(HouseholdInput::Productivity, n);
        let mut plus = search.steady;
        let mut minus = plus;
        let mut leads = vec![];
        for i in 0..n {
            let bump = if i == 0 { self.step } else { 0. };
            plus = search.news(bump, plus)?;
            minus = search.news(-bump, minus)?;
            leads.push([
                plus.wage - minus.wage,
                plus.finding - minus.finding,
                plus.separation - minus.separation,
            ]);
        }
        // The job block is forward looking. Each dated input perturbs
        // earlier wages and hiring through continuation values.
        for (k, x) in [
            HouseholdInput::Wage,
            HouseholdInput::Finding,
            HouseholdInput::Separation,
        ]
        .into_iter()
        .enumerate()
        {
            if leads.iter().all(|row| row[k] == 0.) {
                continue;
            }
            let partial = self.jacobian(ss, x, n)?;
            for t in 0..n {
                for s in 0..n {
                    for (lead, delta) in leads.iter().take(s + 1).enumerate() {
                        let w = delta[k] / (2. * self.step);
                        result.assets[t][s] += w * partial.assets[t][s - lead];
                        result.consumption[t][s] += w * partial.consumption[t][s - lead];
                    }
                }
            }
        }
        finite(result)
    }

    fn dated(&self, ss: &Stationary, scale: f64, rates: &[f64]) -> Result<Vec<HouseholdPeriod>> {
        let t = self.spec.shocks.len();
        let mut prices = Vec::with_capacity(t + 1);
        let mut continuation = ss.prices.job;
        for (i, &rate) in rates.iter().enumerate().rev() {
            let z = self
                .spec
                .shocks
                .get(i)
                .copied()
                .unwrap_or_default()
                .scaled(scale);
            if let (Some(search), Some(next)) = (self.search, continuation) {
                continuation = Some(search.news(z.productivity, next)?);
            }
            prices.push(self.prices(rate + z.rate, continuation, z)?);
        }
        prices.reverse();
        let mut policies = Vec::with_capacity(t + 1);
        let mut future = &ss.policy;
        let mut next_rate = ss.prices.rate;
        for p in prices.iter().rev() {
            let current = self.backward(p, next_rate, &future.c)?;
            policies.push(current);
            future = &policies[policies.len() - 1];
            next_rate = p.rate;
        }
        let mut mass = ss.mass.clone();
        let mut path = Vec::with_capacity(t);
        for (pair, policy) in prices.windows(2).zip(policies.iter().rev()) {
            path.push(self.aggregate(&pair[0], policy, &mass, &pair[1])?);
            mass = self.forward(&pair[0], policy, &mass)?;
        }
        Ok(path)
    }

    fn solve_path(
        &self,
        ss: &Stationary,
        scale: f64,
        jac: Option<&DMatrix<f64>>,
        tolerance: f64,
    ) -> Result<Vec<HouseholdPeriod>> {
        let t = self.spec.shocks.len();
        let mut rates = vec![ss.prices.rate; t + 1];
        let mut path = self.dated(ss, scale, &rates)?;
        let (Some(j), Some(market)) = (jac, &self.spec.market) else {
            return Ok(path);
        };
        let norm = |path: &[HouseholdPeriod]| {
            path.iter()
                .map(|p| p.clearing_error.unwrap_or_default().abs())
                .fold(0., f64::max)
        };
        let lu = j.clone().lu();
        for _ in 0..60 {
            let error = norm(&path);
            if error <= tolerance {
                return Ok(path);
            }
            let rhs = DVector::from_iterator(
                t,
                path.iter().map(|p| -p.clearing_error.unwrap_or_default()),
            );
            let step = lu
                .solve(&rhs)
                .ok_or_else(|| failed("singular sequence-space asset clearing"))?;
            let mut improved = false;
            for k in 0..18 {
                let mut candidate = rates.clone();
                for (x, delta) in candidate[1..].iter_mut().zip(step.iter()) {
                    *x += delta / (1_u32 << k) as f64;
                }
                if candidate
                    .iter()
                    .any(|&x| !(market.lower_rate..=market.upper_rate).contains(&x))
                {
                    continue;
                }
                let trial = self.dated(ss, scale, &candidate)?;
                if norm(&trial) < error {
                    rates = candidate;
                    path = trial;
                    improved = true;
                    break;
                }
            }
            if !improved {
                return Err(failed("no feasible decrease in the asset-clearing path"));
            }
        }
        Err(failed("asset-clearing path failed to converge"))
    }

    pub(super) fn responses(
        &self,
        ss: &Stationary,
    ) -> Result<(Vec<HouseholdPeriod>, Option<HouseholdExpansion>)> {
        let t = self.spec.shocks.len();
        if t == 0 {
            return Ok((vec![], None));
        }
        let jac = if let Some(m) = &self.spec.market {
            // Returns paid today are predetermined. Saving today supplies
            // capital and bonds that pay tomorrow's return.
            let j = self.jacobian(ss, HouseholdInput::Rate, t + 1)?;
            let slope = m.firm.as_ref().map_or(0., |f| {
                -ss.prices.capital / ((1. - f.share) * (ss.prices.rate + f.depreciation))
            });
            Some(DMatrix::from_fn(t, t, |i, k| {
                j.assets[i][k + 1] - if i == k { slope } else { 0. }
            }))
        } else {
            None
        };
        let path = self.solve_path(ss, 1., jac.as_ref(), 1e-9)?;
        let Some(h) = self.spec.curvature_step else {
            return Ok((path, None));
        };
        // A second difference scales clearing errors by the inverse squared
        // amplitude. Resolve its three paths close to machine precision.
        let p = self.solve_path(ss, h, jac.as_ref(), 1e-13)?;
        let m = self.solve_path(ss, -h, jac.as_ref(), 1e-13)?;
        let base = self.solve_path(ss, 0., jac.as_ref(), 1e-13)?;
        let derivatives = |select: fn(&HouseholdPeriod) -> f64| -> Result<(Vec<f64>, Vec<f64>)> {
            let mut linear = vec![];
            let mut quadratic = vec![];
            for i in 0..t {
                let up = select(&p[i]) - select(&base[i]);
                let down = select(&m[i]) - select(&base[i]);
                let first = (up - down) / (2. * h);
                let second = neumaier_sum([up, down])? / (2. * h * h);
                if !first.is_finite() || !second.is_finite() {
                    return Err(failed("nonfinite directional curvature"));
                }
                linear.push(first);
                quadratic.push(second);
            }
            Ok((linear, quadratic))
        };
        let (consumption_linear, consumption_quadratic) = derivatives(|x| x.consumption)?;
        let (assets_linear, assets_quadratic) = derivatives(|x| x.assets)?;
        Ok((
            path,
            Some(HouseholdExpansion {
                consumption_linear,
                consumption_quadratic,
                assets_linear,
                assets_quadratic,
            }),
        ))
    }
}

fn finite(j: HouseholdJacobian) -> Result<HouseholdJacobian> {
    if j.consumption
        .iter()
        .chain(&j.assets)
        .flatten()
        .any(|x| !x.is_finite())
    {
        return Err(failed("sequence-space derivatives overflowed"));
    }
    Ok(j)
}
