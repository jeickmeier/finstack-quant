//! Finite-age annuity income, pension budgets and anticipated tax reforms. Each date
//! describes a cross section. Following one cohort forward requires advancing both
//! calendar date and age.

use super::cohorts::{CohortFit, bracket, controls, failed, invalid};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::math::elementary::pow;
use finstack_quant_core::{Result, math::summation::scaled_dot};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Deterministic finite-age CRRA economy with no borrowing or bequests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LifeCycleSpec {
    /// One-period subjective discount factor in (0, 1].
    pub discount: f64,
    /// Positive coefficient of relative risk aversion.
    pub risk_aversion: f64,
    /// One conditional probability per age, starting at entry. Use at least two ages,
    /// probabilities in (0, 1] before the final age and zero at death.
    pub survival: Vec<f64>,
    /// Positive labor efficiencies for consecutive working ages starting at entry. The
    /// length is the first retired age index. Include at least one working and one
    /// retired age.
    pub efficiency: Vec<f64>,
    /// Positive output productivity in units of the consumption good.
    pub productivity: f64,
    /// Cobb-Douglas capital exponent in (0, 1).
    pub capital_share: f64,
    /// Per-period physical depreciation fraction in [0, 1].
    pub depreciation: f64,
    /// Payroll tax before reform in [0, 1).
    pub initial_tax: f64,
    /// Nonempty payroll tax path in [0, 1), announced at date zero. The last rate
    /// persists permanently. Include enough dates for inherited age profiles to
    /// approach the terminal allocation.
    pub taxes: Vec<f64>,
    /// Positive lower and upper per-capita capital bracket for both steady states.
    pub capital_bounds: [f64; 2],
    /// Bound on absolute and relative capital gaps and relative aggregate
    /// resource errors, in [1e-14, 1e-4].
    pub tolerance: f64,
    /// Positive upper bound on relative final cohort asset errors, at most 0.1.
    pub terminal_tolerance: f64,
    /// Evaluation limit per stationary root and per reform path.
    pub max_iterations: usize,
}

/// Per-capita accounts and age-specific household policies for one date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CohortDate {
    /// Per-capita capital used to set prices.
    pub capital: f64,
    /// Gross one-period capital return before annuity credits.
    pub gross_return: f64,
    /// Gross real wage per efficiency unit before payroll deductions.
    pub wage: f64,
    /// Fraction of labor earnings paid into the pension system this date.
    pub tax: f64,
    /// Benefit in goods per retired household at this date.
    pub pension: f64,
    /// Total payroll contributions per capita.
    pub contributions: f64,
    /// Total pension disbursements per capita.
    pub benefits: f64,
    /// Asset holdings entering the date after annuity credits.
    pub assets: Vec<f64>,
    /// Disposable labor income or pension at each age.
    pub income: Vec<f64>,
    /// Gross wealth plus disposable income at each age.
    pub resources: Vec<f64>,
    /// Consumption in real goods from entry through the final age.
    pub consumption: Vec<f64>,
    /// End-of-period assets by age from entry through the final age, before mortality
    /// redistribution.
    pub saving: Vec<f64>,
    /// Capital supplied at the start of the date minus production demand.
    pub clearing_error: f64,
    /// Undepreciated capital plus output minus consumption and saving.
    pub resource_error: f64,
}

struct Demography<'a> {
    spec: &'a LifeCycleSpec,
    population: Vec<f64>,
    labor: f64,
    retired: f64,
}

// At each age the minimum of affine functions of cash on hand is the
// constrained CRRA policy. Each line corresponds to one exhaustion date.
type Policies = Vec<Vec<(f64, f64)>>;

impl<'a> Demography<'a> {
    fn new(s: &'a LifeCycleSpec) -> Result<Self> {
        controls(s.tolerance, s.max_iterations)?;
        let n = s.survival.len();
        let t = s.taxes.len();
        check_workspace(
            n.saturating_add(2)
                .saturating_mul(t.saturating_add(4))
                .saturating_mul(192usize.saturating_add(n.saturating_mul(2))),
        )?;
        check_work(
            n.saturating_mul(n)
                .saturating_mul(t.saturating_add(2))
                .saturating_mul(s.max_iterations),
            "life-cycle transition",
        )?;
        check_finite(&s.survival)?;
        check_finite(&s.efficiency)?;
        check_finite(&[s.productivity, s.risk_aversion])?;
        if n < 2
            || s.efficiency.is_empty()
            || s.efficiency.len() >= n
            || t == 0
            || s.efficiency.iter().any(|x| *x <= 0.)
            || s.survival[n - 1] != 0.
            || s.survival[..n - 1].iter().any(|&p| p <= 0. || p > 1.)
            || !(s.discount > 0. && s.discount <= 1.)
            || s.risk_aversion <= 0.
            || s.productivity <= 0.
            || !(s.capital_share > 0. && s.capital_share < 1.)
            || !(0.0..=1.).contains(&s.depreciation)
            || !(s.terminal_tolerance > 0. && s.terminal_tolerance <= 0.1)
            || s.taxes
                .iter()
                .chain([&s.initial_tax])
                .any(|x| !(0.0..1.).contains(x))
        {
            return Err(invalid(
                "invalid survival, retirement, taxes or life-cycle parameters",
            ));
        }
        let mut population = vec![1.; n];
        for age in 1..n {
            population[age] = population[age - 1] * s.survival[age - 1];
        }
        let total = population.iter().sum::<f64>();
        for p in &mut population {
            *p /= total;
        }
        let (working, retired) = population.split_at(s.efficiency.len());
        let labor = scaled_dot(&s.efficiency, working)?;
        let retired = retired.iter().sum::<f64>();
        if !labor.is_finite() || labor <= 0. || population[n - 1] <= 0. {
            return Err(invalid("unresolved cohort weights"));
        }
        Ok(Self {
            spec: s,
            population,
            labor,
            retired,
        })
    }
    fn prices(&self, k: f64, tax: f64) -> Result<CohortDate> {
        let s = self.spec;
        let output =
            s.productivity * pow(k, s.capital_share) * pow(self.labor, 1. - s.capital_share);
        let wage = (1. - s.capital_share) * output / self.labor;
        let gross_return = 1. - s.depreciation + s.capital_share * output / k;
        let contributions = tax * wage * self.labor;
        let pension = contributions / self.retired;
        check_finite(&[k, wage, gross_return, pension])?;
        if k <= 0. || wage <= 0. || gross_return <= 0. {
            return Err(failed("nonpositive production prices"));
        }
        let n = self.population.len();
        let mut income = vec![pension; n];
        for (x, e) in income.iter_mut().zip(&s.efficiency) {
            *x = (1. - tax) * wage * e;
        }
        Ok(CohortDate {
            capital: k,
            gross_return,
            wage,
            tax,
            pension,
            contributions,
            benefits: pension * self.retired,
            assets: vec![0.; n],
            income,
            resources: vec![0.; n],
            consumption: vec![0.; n],
            saving: vec![0.; n],
            clearing_error: 0.,
            resource_error: output + (1. - s.depreciation) * k,
        })
    }

    fn backward(&self, next: &CohortDate, future: Option<&Policies>) -> Result<Policies> {
        let s = self.spec;
        let n = self.population.len();
        let mut policies: Policies = vec![vec![(1., 0.)]; n];
        let growth = pow(s.discount * next.gross_return, 1. / s.risk_aversion);
        if !growth.is_finite() || growth <= 0. {
            return Err(failed("unresolved Euler growth rate"));
        }
        for age in (0..n - 1).rev() {
            let continuation = &future.unwrap_or(&policies)[age + 1];
            let mut choices = Vec::with_capacity(continuation.len() + 1);
            choices.push((1., 0.));
            for &(slope, intercept) in continuation {
                let marginal = slope * next.gross_return / s.survival[age];
                let a = marginal / (growth + marginal);
                let b = (slope * next.income[age + 1] + intercept) / (growth + marginal);
                if !(a > 0. && a < 1. && b.is_finite()) {
                    return Err(failed("unresolved life-cycle policy"));
                }
                choices.push((a, b));
            }
            policies[age] = choices;
        }
        Ok(policies)
    }

    fn allocate(
        &self,
        date: &mut CohortDate,
        policies: &Policies,
        prior: Option<&[f64]>,
    ) -> Result<Vec<f64>> {
        let n = self.population.len();
        let mut next = vec![0.; n];
        let mut capital = 0.;
        for age in 0..n {
            let assets = prior.map_or(next[age], |a| a[age]);
            let cash = assets * date.gross_return + date.income[age];
            let consumption = policies[age]
                .iter()
                .map(|(a, b)| a * cash + b)
                .fold(cash, f64::min);
            let saving = cash - consumption;
            if !(cash.is_finite() && consumption > 0. && saving >= 0.) {
                return Err(failed("infeasible life-cycle consumption or saving"));
            }
            date.assets[age] = assets;
            date.resources[age] = cash;
            date.consumption[age] = consumption;
            date.saving[age] = saving;
            if age + 1 < n {
                next[age + 1] = saving / self.spec.survival[age];
            }
            capital += assets * self.population[age];
            date.resource_error -= cash * self.population[age];
        }
        date.clearing_error = capital - date.capital;
        check_finite(&next)?;
        check_finite(&[date.clearing_error, date.resource_error])?;
        Ok(next)
    }

    fn market_gap(&self, date: &CohortDate) -> Result<f64> {
        let gap = date.clearing_error / date.capital.min(1.);
        // Factor income includes the value of undepreciated capital.
        let goods = date.gross_return * date.capital + date.wage * self.labor;
        if !(gap.is_finite() && goods > 0. && goods.is_finite()) {
            return Err(failed("unresolved aggregate capital or resources"));
        }
        if gap.abs() <= self.spec.tolerance
            && date.resource_error.abs() / goods > self.spec.tolerance
        {
            return Err(failed("aggregate resources do not clear"));
        }
        Ok(gap)
    }

    fn stationary(&self, tax: f64) -> Result<CohortDate> {
        let s = self.spec;
        bracket(s.capital_bounds, s.tolerance, s.max_iterations, |k| {
            let mut date = self.prices(k, tax)?;
            let policies = self.backward(&date, None)?;
            self.allocate(&mut date, &policies, None)?;
            Ok((self.market_gap(&date)?, date))
        })
    }
}

pub(super) fn solve(s: &LifeCycleSpec) -> Result<CohortFit> {
    let d = Demography::new(s)?;
    let initial = Box::new(d.stationary(s.initial_tax)?);
    let terminal = Box::new(d.stationary(s.taxes[s.taxes.len() - 1])?);
    let tail = d.backward(&terminal, None)?;
    let mut capital = vec![terminal.capital; s.taxes.len()];
    capital[0] = initial.capital;
    for iterations in 1..=s.max_iterations {
        let mut path = capital
            .iter()
            .zip(&s.taxes)
            .map(|(&k, &tax)| d.prices(k, tax))
            .collect::<Result<Vec<_>>>()?;
        let mut policies = Vec::with_capacity(path.len());
        for t in (0..path.len()).rev() {
            let next = path.get(t + 1).unwrap_or(&terminal);
            policies.push(d.backward(next, Some(policies.last().unwrap_or(&tail)))?);
        }
        let mut assets = initial.assets.clone();
        let mut error = 0_f64;
        for (t, (date, policy)) in path.iter_mut().zip(policies.iter().rev()).enumerate() {
            assets = d.allocate(date, policy, Some(&assets))?;
            error = error.max(d.market_gap(date)?.abs());
            if t > 0 {
                capital[t] += 0.5 * date.clearing_error;
            }
        }
        if error <= s.tolerance {
            let terminal_error = assets
                .iter()
                .zip(&terminal.assets)
                .map(|(a, b)| (a - b).abs() / (1. + b))
                .fold(0_f64, f64::max);
            if terminal_error > s.terminal_tolerance {
                return Err(failed("extend tax path to resolve terminal cohort assets"));
            }
            return Ok(CohortFit::LifeCycle {
                population: d.population,
                initial,
                terminal,
                path,
                terminal_error,
                iterations,
            });
        }
    }
    Err(failed("reform capital path did not clear"))
}
