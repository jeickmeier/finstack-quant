//! Endowment and production economies with optional asset clearing.
//!
//! [`crate::household()`] solves the stationary policy and invariant population before
//! evaluating any sequence derivatives or anticipated transition path.

use super::{
    grid::{Policy, Stationary},
    matching::{Job, Search},
    types::*,
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::pow,
        summation::{neumaier_sum, scaled_dot},
    },
};
use std::cell::Cell;

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("Household: {message}"))
}
pub(super) fn failed(message: &str) -> Error {
    Error::Computation(format!("Household: {message}"))
}

#[derive(Clone)]
pub(crate) struct Prices {
    pub rate: f64,
    pub income: Vec<f64>,
    pub transition: Vec<Vec<f64>>,
    pub job: Option<Job>,
    pub wage: f64,
    pub capital: f64,
}

pub(crate) struct Model<'a> {
    pub spec: &'a HouseholdSpec,
    pub grid: Vec<f64>,
    pub(super) search: Option<Search>,
    pub step: f64,
    work: Cell<usize>,
}

pub(super) fn probabilities<'a>(values: impl Iterator<Item = &'a f64>) -> Result<()> {
    let mut sum = 0.;
    for &x in values {
        if !(0.0..=1.0).contains(&x) {
            return Err(invalid("probabilities must be in [0,1]"));
        }
        sum += x;
    }
    if (sum - 1.).abs() > 1e-13 {
        return Err(invalid("probabilities must sum to one"));
    }
    Ok(())
}

impl<'a> Model<'a> {
    pub(crate) fn new(s: &'a HouseholdSpec) -> Result<Self> {
        let m = s.income.len();
        let n = s.grid.len();
        let h = s.horizon.max(s.shocks.len());
        if m == 0
            || n < 2
            || s.transition.len() != m
            || s.transition.iter().any(|r| r.len() != m)
            || s.grid
                .windows(2)
                .any(|x| x[0] >= x[1] || !(x[1] - x[0]).is_finite())
            || s.income.iter().any(|&x| x <= 0.)
            || !(s.beta > 0. && s.beta < 1. && s.rate > -1. && s.risk_aversion > 0.)
        {
            return Err(invalid(
                "invalid grid, income, transition dimensions or preferences",
            ));
        }
        check_finite(
            s.grid
                .iter()
                .chain(&s.income)
                .chain([&s.risk_aversion, &s.rate]),
        )?;
        if s.refinements > 12
            || s.inputs.len() > 6
            || (s.horizon == 0) != s.inputs.is_empty()
            || s.inputs
                .iter()
                .enumerate()
                .any(|(i, x)| s.inputs[..i].contains(x))
        {
            return Err(invalid(
                "specify unique Jacobian inputs with a positive horizon and at most twelve refinements",
            ));
        }
        let cells = n.saturating_mul(1 << s.refinements).saturating_mul(m);
        let steps = h.saturating_add(1);
        // Dated prices retain the full income transition on every date.
        // A non-clearing nonlinear path alone does not allocate a dense SSJ.
        let dated = s.shocks.len().saturating_add(1);
        let square = if s.market.is_some() { steps } else { s.horizon };
        check_workspace(
            cells
                .saturating_mul(
                    64usize
                        // Sparse transitions, including both asset neighbours
                        // and the reverse graph used to find closed classes.
                        .saturating_add(16usize.saturating_mul(m))
                        .saturating_add(16usize.saturating_mul(steps)),
                )
                .saturating_add(m.saturating_mul(m).saturating_mul(dated).saturating_mul(2))
                .saturating_add(128usize.saturating_mul(dated))
                .saturating_add(square.saturating_mul(square).saturating_mul(96)),
        )?;
        check_work(
            cells
                .saturating_mul(m)
                .saturating_mul(steps)
                .saturating_mul(10),
            "household grid",
        )?;
        if s.market.is_some() || s.inputs.contains(&HouseholdInput::Productivity) {
            check_work(
                square.saturating_pow(3).saturating_mul(8),
                "household path solve",
            )?;
        }
        for row in &s.transition {
            probabilities(row.iter())?;
        }
        if let Some(init) = &s.initial {
            if init.len() != m || init.iter().any(|r| r.len() != n) {
                return Err(invalid(
                    "initial probability dimensions must match income by assets",
                ));
            }
            probabilities(init.iter().flatten())?;
        }
        let step = s.step.unwrap_or(1e-5);
        if !((2. * step).is_finite() && step >= 1e-9)
            || s.curvature_step
                .is_some_and(|x| !(2. * x * x).is_finite() || x < 1e-6 || s.shocks.is_empty())
        {
            return Err(invalid(
                "invalid derivative step or absent expansion direction",
            ));
        }
        if let Some(market) = &s.market {
            check_finite([&market.bonds, &market.lower_rate, &market.upper_rate])?;
            if !(market.lower_rate > -1.
                && market.lower_rate < market.upper_rate
                && (market.lower_rate..=market.upper_rate).contains(&s.rate))
            {
                return Err(invalid("invalid market-clearing rate bracket"));
            }
            if let Some(firm) = &market.firm
                && (s.search.is_some()
                    || !(firm.productivity.is_finite()
                        && firm.productivity > 0.
                        && firm.share > 0.
                        && firm.share < 1.
                        && (0.0..=1.).contains(&firm.depreciation)
                        && market.lower_rate + firm.depreciation > 0.))
            {
                return Err(invalid(
                    "invalid competitive firm or incompatible matching technology",
                ));
            }
        }
        for z in &s.shocks {
            check_finite([
                &z.rate,
                &z.transfer,
                &z.wage,
                &z.finding,
                &z.separation,
                &z.productivity,
            ])?;
            if (s.market.is_some() && z.rate != 0.)
                || (s.search.is_none() && z.productivity != 0.)
                || ((z.finding != 0. || z.separation != 0.) && m != 2)
                || (s.search.is_some() && (z.wage != 0. || z.finding != 0. || z.separation != 0.))
                || (s.market.as_ref().is_some_and(|x| x.firm.is_some())
                    && (z.finding != 0. || z.separation != 0.))
            {
                return Err(invalid(
                    "shock conflicts with market closure, income process or matching block",
                ));
            }
        }
        if (s.search.is_none() && s.inputs.contains(&HouseholdInput::Productivity))
            || (m != 2
                && s.inputs
                    .iter()
                    .any(|x| matches!(x, HouseholdInput::Finding | HouseholdInput::Separation)))
        {
            return Err(invalid(
                "Jacobian input requires a different income process",
            ));
        }
        let search = s.search.map(|p| Search::new(s, p)).transpose()?;
        Ok(Self {
            spec: s,
            grid: s.grid.clone(),
            step,
            search,
            work: Cell::new(0),
        })
    }

    pub(super) fn charge(&self, times: usize) -> Result<()> {
        let cost = self
            .spec
            .income
            .len()
            .saturating_pow(2)
            .saturating_mul(self.grid.len())
            .saturating_mul(times);
        self.work.set(self.work.get().saturating_add(cost));
        check_work(self.work.get(), "household iteration")
    }

    pub(crate) fn prices(&self, rate: f64, job: Option<Job>, z: HouseholdShock) -> Result<Prices> {
        if !(rate > -1. && rate.is_finite()) {
            return Err(invalid("gross asset returns must be positive and finite"));
        }
        let mut transition = self.spec.transition.clone();
        let mut income = self.spec.income.clone();
        let mut wage = 1.;
        let mut capital = 0.;
        if let Some(j) = job {
            wage = j.wage;
            income[1] = wage + z.wage;
        } else {
            if let Some(f) = self.spec.market.as_ref().and_then(|m| m.firm.as_ref()) {
                capital = pow(
                    f.productivity * f.share / (rate + f.depreciation),
                    1. / (1. - f.share),
                );
                wage = (1. - f.share) * f.productivity * pow(capital, f.share);
                if !(capital > 0. && capital.is_finite()) {
                    return Err(invalid("invalid capital demand"));
                }
            }
            for y in &mut income {
                *y *= wage + z.wage;
            }
        }
        if transition.len() == 2 {
            let f = job.map_or(transition[0][1], |j| j.finding) + z.finding;
            let s = job.map_or(transition[1][0], |j| j.separation) + z.separation;
            transition[0] = vec![1. - f, f];
            transition[1] = vec![s, 1. - s];
            for row in &transition {
                probabilities(row.iter())?;
            }
        }
        for y in &mut income {
            *y += z.transfer;
        }
        check_finite(&income)?;
        Ok(Prices {
            rate,
            income,
            transition,
            job,
            wage: wage + z.wage,
            capital,
        })
    }

    fn trial(&self, rate: f64) -> Result<Stationary> {
        let p = self.prices(
            rate,
            self.search.map(|x| x.steady),
            HouseholdShock::default(),
        )?;
        let ss = self.steady(p)?;
        if ss.prices.capital > 0. {
            let labor = neumaier_sum(
                ss.mass
                    .chunks(self.grid.len())
                    .zip(&self.spec.income)
                    .map(|(m, y)| m.iter().sum::<f64>() * y),
            )?;
            if (labor - 1.).abs() > 1e-9 {
                return Err(invalid("stationary mean labour efficiency must equal one"));
            }
        }
        Ok(ss)
    }

    fn equilibrium(&self) -> Result<Stationary> {
        let Some(market) = &self.spec.market else {
            return self.trial(self.spec.rate);
        };
        let gap = |ss: &Stationary| -> Result<f64> {
            Ok(scaled_dot(&ss.policy.a, &ss.mass)? - ss.prices.capital - market.bonds)
        };
        let (mut l, mut r) = (market.lower_rate, market.upper_rate);
        let low = gap(&self.trial(l)?)?;
        let high = gap(&self.trial(r)?)?;
        if low.abs() <= 1e-10 && high.abs() <= 1e-10 {
            return Err(invalid("unidentified asset-market rate"));
        }
        if low * high > 0. && low.abs().min(high.abs()) > 1e-10 {
            return Err(invalid(
                "asset-market residuals do not bracket a clearing rate",
            ));
        }
        if low.abs() <= 1e-10 {
            return self.trial(l);
        }
        if high.abs() <= 1e-10 {
            return self.trial(r);
        }
        let mut x = self.spec.rate;
        for _ in 0..72 {
            let trial = self.trial(x)?;
            let g = gap(&trial)?;
            if g.abs() <= 1e-10 {
                return Ok(trial);
            }
            if g.signum() == low.signum() {
                l = x;
            } else {
                r = x;
            }
            x = l + 0.5 * (r - l);
        }
        Err(failed("market bracket collapsed without clearing"))
    }

    pub(super) fn aggregate(
        &self,
        p: &Prices,
        policy: &Policy,
        mass: &[f64],
        next: &Prices,
    ) -> Result<HouseholdPeriod> {
        let capital = next.capital;
        let n = self.grid.len();
        let state_mass = mass
            .chunks(n)
            .map(|row| neumaier_sum(row.iter().copied()))
            .collect::<Result<Vec<_>>>()?;
        let assets = scaled_dot(&policy.a, mass)?;
        let consumption = scaled_dot(&policy.c, mass)?;
        let inherited = neumaier_sum(
            mass.iter()
                .zip(self.grid.iter().cycle())
                .map(|(m, x)| m * x),
        )?;
        let resource_error = (consumption + assets
            - (1. + p.rate) * inherited
            - scaled_dot(&p.income, &state_mass)?)
        .abs();
        let clearing_error = self
            .spec
            .market
            .as_ref()
            .map(|m| assets - capital - m.bonds);
        if !resource_error.is_finite()
            || resource_error > 1e-9 * (1. + consumption.abs() + assets.abs())
            || clearing_error.is_some_and(|g| !g.is_finite())
        {
            return Err(failed("aggregate household budget failed"));
        }
        Ok(HouseholdPeriod {
            rate: p.rate,
            next_rate: next.rate,
            wage: p.wage,
            capital,
            assets,
            consumption,
            clearing_error,
            resource_error,
            jobs: p.job.map(|job| job.outcomes(state_mass[0])),
            state_mass,
        })
    }
}

/// Solve a finite-grid CRRA savings problem and its stationary histogram and optional transition.
///
/// # Arguments
///
/// * `spec` - [`crate::HouseholdSpec`]. Specify at least two increasing asset nodes in
///   goods, positive state incomes and a square current-to-next transition matrix with
///   unit row sums. The net decimal rate applies to inherited wealth. To solve for it,
///   supply a market bracket containing the trial rate. Search requires two states
///   ordered unemployed then employed. Request derivatives with distinct inputs and a
///   positive horizon. Supply announced shocks separately, one row per period, for a
///   transition from the stationary population.
///
/// # Returns
///
/// A [`crate::HouseholdFit`] with savings, consumption and population by income and
/// asset node on the final grid. Refinement diagnostics include the initial grid.
/// Requested Jacobians and dated transitions appear separately.
///
/// # Errors
///
/// Rejects invalid or infeasible inputs, ambiguous invariant measures, excessive work,
/// singular market closures, failed Euler checks and nonconvergent iterations.
///
/// # References
///
/// - Carroll (2005), [The Method of Endogenous Gridpoints for Solving Dynamic
///   Stochastic Optimization Problems](https://doi.org/10.3386/t0309). The Euler
///   inversion supplies the stationary saving policy.
/// - Auclert, Bardóczy, Rognlie and Straub (2019), [Using the Sequence-Space
///   Jacobian to Solve and Estimate Heterogeneous-Agent
///   Models](https://doi.org/10.3386/w26123). The fake-news calculation propagates
///   household policy and population effects into dated derivatives.
///
/// # Examples
///
/// Solve a stationary endowment economy with two income states and four asset nodes.
/// Set the Jacobian horizon to zero for a stationary request.
///
/// ```
/// use finstack_quant_econ::{HouseholdSpec, household};
///
/// let fit = household(&HouseholdSpec {
///     grid: vec![0.0, 1.0, 2.0, 4.0], income: vec![1.0, 1.0],
///     transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
///     beta: 0.9, risk_aversion: 1.0, rate: 0.0,
///     initial: None, market: None, search: None, refinements: 0,
///     horizon: 0, inputs: vec![], shocks: vec![], step: None, curvature_step: None,
/// })?;
/// assert_eq!(fit.distribution.len(), 2);
/// assert_eq!(fit.distribution[0].len(), 4);
/// assert!(fit.jacobians.is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn household(spec: &HouseholdSpec) -> Result<HouseholdFit> {
    let mut model = Model::new(spec)?;
    let mut refinement = vec![];
    let ss = loop {
        let current = model.equilibrium()?;
        let (diag, selected) = model.diagnostics(&current)?;
        refinement.push(diag);
        if refinement.len() > spec.refinements {
            break current;
        }
        let mut grid = vec![model.grid[0]];
        for (pair, refine) in model.grid.windows(2).zip(selected) {
            if refine {
                let x = pair[0] + 0.5 * (pair[1] - pair[0]);
                if x <= pair[0] || x >= pair[1] {
                    return Err(invalid(
                        "grid refinement exhausted floating point precision",
                    ));
                }
                grid.push(x);
            }
            grid.push(pair[1]);
        }
        model.grid = grid;
    };
    let n = model.grid.len();
    let rows = |v: &[f64]| v.chunks(n).map(<[f64]>::to_vec).collect();
    let y = model.aggregate(&ss.prices, &ss.policy, &ss.mass, &ss.prices)?;
    let jacobians = spec
        .inputs
        .iter()
        .map(|&x| model.jacobian(&ss, x, spec.horizon))
        .collect::<Result<_>>()?;
    let (path, expansion) = model.responses(&ss)?;
    Ok(HouseholdFit {
        grid: model.grid,
        transition: ss.prices.transition,
        savings: rows(&ss.policy.a),
        consumption_policy: rows(&ss.policy.c),
        distribution: rows(&ss.mass),
        state_mass: y.state_mass,
        assets: y.assets,
        consumption: y.consumption,
        rate: y.rate,
        wage: y.wage,
        capital: y.capital,
        jobs: y.jobs,
        clearing_error: y.clearing_error,
        policy_error: ss.policy_error,
        policy_iterations: ss.policy_iterations,
        distribution_error: ss.distribution_error,
        distribution_iterations: ss.distribution_iterations,
        mass_error: (neumaier_sum(ss.mass.iter().copied())? - 1.).abs(),
        refinement,
        jacobians,
        path,
        expansion,
    })
}
