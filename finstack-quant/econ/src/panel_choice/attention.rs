//! Finite-state Shannon rational inattention and conditional choice counts.
//! Matějka & McKay (2015), American Economic Review 105(1), 272–298.
//!
//! Fix either the price per nat or the capacity. Removing a choice changes
//! the endogenous marginal distribution, so the reduced menu needs a new
//! policy even if every remaining deterministic utility stays the same.

use super::estimation::{covariance, failure, invalid};
use crate::{check_finite, check_names, check_work, check_workspace, optimize};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        stats::{DesignOptions, PreparedDesign},
        summation::{log_add_exp, log_sum_exp, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

const TOL: f64 = 1e-12;
const MAX_STEPS: usize = 50_000;

/// A finite menu with state-contingent deterministic utility.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttentionSpec {
    /// Distinct nonempty labels identifying utility columns and optional menu deletion.
    pub choices: Vec<String>,
    /// Strictly positive state probabilities summing to one.
    pub prior: Vec<f64>,
    /// Utility by state (rows) and choice (columns), before information costs.
    pub values: Vec<Vec<f64>>,
    /// Positive utility cost per nat of mutual information. Supply exactly
    /// when `capacity` is absent. A capacity constraint implies its own price.
    pub price: Option<f64>,
    /// Interior information budget in nats. Supply only when `price` is absent.
    pub capacity: Option<f64>,
    /// Optional existing choice label to remove for a second solve under the
    /// same price or capacity. At least one choice must remain. Omit to solve
    /// only the original menu.
    pub omit: Option<String>,
}

/// Information allocation, induced policy and optimality checks for one menu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttentionPolicy {
    /// Column labels, including choices with zero marginal probability.
    pub choices: Vec<String>,
    /// Choices with marginal share at least 1e−15 at the certified solution, in input order.
    pub active: Vec<String>,
    /// Marginal choice probabilities integrated over the state prior.
    pub unconditional: Vec<f64>,
    /// Conditional choice probabilities with states in rows and choices in columns.
    pub probabilities: Vec<Vec<f64>>,
    /// Positive information price in utility per nat, inferred for a capacity constraint.
    pub price: f64,
    /// Shannon mutual information between state and action, in nats.
    pub information: f64,
    /// Average utility before information cost in input units.
    pub expected_value: f64,
    /// Maximum absolute difference between supplied and induced marginal shares.
    pub residual: f64,
    /// Largest violation of the active equalities or inactive inequalities on marginal utility ratios.
    pub optimality_gap: f64,
    /// Fixed-point sweeps at the final price.
    pub iterations: usize,
}

/// Solution and optional independence-of-irrelevant-alternatives comparison.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttentionFit {
    /// Policy and optimality checks retaining every original choice column.
    pub policy: AttentionPolicy,
    /// Reoptimized policy after deletion, when requested.
    pub changed: Option<AttentionPolicy>,
    /// Largest absolute change in conditional log odds over states and shared active pairs.
    /// Absent without at least two common active choices.
    pub max_log_odds_change: Option<f64>,
}

/// One independent decision problem and its observed conditional frequencies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttentionEnvironment {
    /// Distinct labels in local menu order.
    pub choices: Vec<String>,
    /// Strictly positive, normalized subjective probabilities in state order.
    pub prior: Vec<f64>,
    /// Characteristics indexed by state, local choice and shared coefficient,
    /// with the final axis in `AttentionLogitSpec.names` order.
    pub x: Vec<Vec<Vec<f64>>>,
    /// Nonnegative integer counts by state then local choice. At least one
    /// count in each environment must be positive. These counts weight the
    /// log likelihood independently of the subjective state prior.
    pub counts: Vec<Vec<u32>>,
}

/// Utility estimation with a known price to identify cardinal scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttentionLogitSpec {
    /// Nonempty distinct characteristic labels, shared across environments.
    pub names: Vec<String>,
    /// Starting slopes in label order, with every observed choice active.
    pub initial: Vec<f64>,
    /// Fixed positive information cost per nat, in utility units.
    pub price: f64,
    /// Decision problems, each with its own prior, menu and endogenous marginal shares.
    pub environments: Vec<AttentionEnvironment>,
}

/// Conditional frequency likelihood and environment-specific optimal policies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttentionLogitFit {
    /// Characteristic labels indexing the shared slopes across all environments.
    pub names: Vec<String>,
    /// Estimated utility per characteristic unit, in label order.
    pub coefficients: Vec<f64>,
    /// Local observed-information standard errors in coefficient order.
    pub std_errors: Vec<f64>,
    /// Sum of count-weighted log conditional probabilities, excluding multinomial constants.
    pub log_likelihood: f64,
    /// Policies in environment order at the fitted slopes.
    pub policies: Vec<AttentionPolicy>,
    /// Number of outer utility optimization steps, excluding policy solver sweeps.
    pub iterations: usize,
}

fn validate(choices: &[String], prior: &[f64]) -> Result<usize> {
    check_names(choices, false)?;
    check_finite(prior)?;
    if choices.is_empty()
        || prior.is_empty()
        || prior.iter().any(|&p| p <= 0.)
        || (neumaier_sum(prior.iter().copied())? - 1.).abs() > TOL
    {
        return Err(invalid(
            "attention requires choices and a strictly positive normalized prior",
        ));
    }
    let cells = prior.len().saturating_mul(choices.len());
    check_workspace(cells.saturating_mul(16))?;
    Ok(cells)
}

fn validate_price(price: f64) -> Result<()> {
    if price.is_finite() && price > 0. {
        Ok(())
    } else {
        Err(invalid("attention price must be finite and positive"))
    }
}

struct Menu<'a> {
    choices: &'a [String],
    prior: &'a [f64],
    values: &'a [Vec<f64>],
    work: &'a Cell<usize>,
}

impl Menu<'_> {
    // Blahut-Arimoto in logs. Each multiplier is also the derivative of the
    // normalized dual objective. A tiny marginal alone cannot certify exclusion.
    fn solve(&self, price: f64) -> Result<AttentionPolicy> {
        validate_price(price)?;
        let m = self.choices.len();
        let mut log_shares = vec![-log(m as f64); m];
        let mut ratios = vec![0.; m];
        let mut kernel = self.values.to_vec();
        for row in &mut kernel {
            let best = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            for v in row.iter_mut() {
                *v = (*v - best) / price;
            }
            check_finite(row.iter())?;
        }
        let mut normalizers = vec![0.; self.prior.len()];
        for iterations in 1..=MAX_STEPS {
            self.work.set(
                self.work
                    .get()
                    .saturating_add(m.saturating_mul(self.prior.len())),
            );
            check_work(self.work.get(), "attention iterations")?;
            ratios.fill(f64::NEG_INFINITY);
            for ((row, &prior), d) in kernel.iter().zip(self.prior).zip(&mut normalizers) {
                *d = log_sum_exp(row.iter().zip(&log_shares).map(|(v, q)| v + q));
                let adjustment = log(prior) - *d;
                for (r, &v) in ratios.iter_mut().zip(row) {
                    *r = log_add_exp(*r, v + adjustment);
                }
            }
            let mut gap = 0_f64;
            let mut residual = 0_f64;
            for (&q, &r) in log_shares.iter().zip(&ratios) {
                let inactive = q < log(1e-15);
                let delta = exp(r) - 1.;
                gap = gap.max(if inactive { delta.max(0.) } else { delta.abs() });
                residual = residual.max((exp(q + r) - exp(q)).abs());
            }
            if gap < TOL && residual < TOL {
                let mut unconditional = Vec::with_capacity(m);
                let mut active = Vec::new();
                for (j, &q) in log_shares.iter().enumerate() {
                    if q < log(1e-15) {
                        unconditional.push(0.);
                    } else {
                        unconditional.push(exp(q));
                        active.push(self.choices[j].clone());
                    }
                }
                if active.is_empty()
                    || (neumaier_sum(unconditional.iter().copied())? - 1.).abs() > TOL
                {
                    return Err(failure("attention shares lost normalization"));
                }
                let mut information = 0.;
                let mut expected_value = 0.;
                for (((row, &d), values), &prior) in kernel
                    .iter_mut()
                    .zip(&normalizers)
                    .zip(self.values)
                    .zip(self.prior)
                {
                    for (j, v) in row.iter_mut().enumerate() {
                        let log_ratio = *v - d;
                        *v = if unconditional[j] > 0. {
                            exp(log_shares[j] + log_ratio)
                        } else {
                            0.
                        };
                        information += prior * *v * log_ratio;
                        expected_value += prior * *v * values[j];
                    }
                    if (neumaier_sum(row.iter().copied())? - 1.).abs() > TOL {
                        return Err(failure("attention policy lost normalization"));
                    }
                }
                if !information.is_finite() || information < -TOL || !expected_value.is_finite() {
                    return Err(failure("invalid attention allocation"));
                }
                return Ok(AttentionPolicy {
                    choices: self.choices.to_vec(),
                    active,
                    unconditional,
                    probabilities: kernel,
                    price,
                    information: information.max(0.),
                    expected_value,
                    residual,
                    optimality_gap: gap,
                    iterations,
                });
            }
            for (q, &r) in log_shares.iter_mut().zip(&ratios) {
                *q += r;
            }
            let total = log_sum_exp(log_shares.iter().copied());
            for q in &mut log_shares {
                *q -= total;
            }
        }
        Err(failure("attention fixed point did not converge"))
    }

    fn constrained(&self, price: Option<f64>, capacity: Option<f64>) -> Result<AttentionPolicy> {
        let budget = match (price, capacity) {
            (Some(p), None) => return self.solve(p),
            (None, Some(b))
                if b.is_finite()
                    && b > 0.
                    && b < log(self.choices.len().min(self.prior.len()) as f64) =>
            {
                b
            }
            _ => {
                return Err(invalid(
                    "choose a positive attention price or an interior capacity in nats",
                ));
            }
        };
        let mut upper = self
            .values
            .iter()
            .map(|row| {
                row.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - row.iter().copied().fold(f64::INFINITY, f64::min)
            })
            .fold(0_f64, f64::max);
        let mut lower = 0.;
        for _ in 0..90 {
            let policy = self.solve(upper)?;
            if (policy.information - budget).abs() < TOL {
                return Ok(policy);
            }
            if policy.information < budget {
                break;
            }
            lower = upper;
            upper *= 2.;
        }
        for _ in 0..90 {
            let price = lower + (upper - lower) * 0.5;
            let policy = self.solve(price)?;
            if (policy.information - budget).abs() < TOL {
                return Ok(policy);
            }
            if policy.information > budget {
                lower = price;
            } else {
                upper = price;
            }
        }
        Err(invalid(
            "attention capacity cannot be attained at an interior price",
        ))
    }
}

/// Solve finite Shannon rational inattention and optionally delete a choice.
///
/// # Arguments
///
/// * `spec` - Use [`crate::AttentionSpec`] to describe a single menu with a positive
///   state prior summing to one and one finite utility per state and choice. Rows
///   follow prior order, columns follow choice labels. Give either a positive price
///   in utility units per nat or an attainable interior information budget in nats.
///   To compare menus, name one choice to remove and leave at least one available.
///
/// # Returns
///
/// The original menu policy and, when `omit` is supplied, a reoptimized
/// policy for the reduced menu. The log-odds comparison requires at least
/// two choices active in both menus. Information is measured in nats.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{attention, AttentionSpec};
///
/// let fit = attention(&AttentionSpec {
///     choices: vec!["a".into(), "b".into()], prior: vec![0.5, 0.5],
///     values: vec![vec![1.0986122886681098, 0.], vec![0., 1.0986122886681098]],
///     price: Some(1.), capacity: None, omit: None,
/// })?;
/// assert_eq!(fit.policy.active, ["a", "b"]);
/// assert!(fit.changed.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid probabilities, dimensions, labels, costs, infeasible
/// interior budgets and uncertified fixed points.
///
/// # References
///
/// Matějka and McKay (2015), [Rational Inattention to Discrete Choices:
/// A New Foundation for the Multinomial Logit Model](https://doi.org/10.1257/aer.20130047)
/// derives the state-dependent choice probabilities with endogenous marginal shares.
pub fn attention(spec: &AttentionSpec) -> Result<AttentionFit> {
    validate(&spec.choices, &spec.prior)?;
    if spec.values.len() != spec.prior.len()
        || spec
            .values
            .iter()
            .any(|row| row.len() != spec.choices.len())
    {
        return Err(invalid(
            "attention utilities require one row per state and one column per choice",
        ));
    }
    check_finite(spec.values.iter().flatten())?;
    let work = Cell::new(0);
    let menu = Menu {
        choices: &spec.choices,
        prior: &spec.prior,
        values: &spec.values,
        work: &work,
    };
    let policy = menu.constrained(spec.price, spec.capacity)?;
    let mut changed = None;
    let mut max_log_odds_change = None;
    if let Some(label) = &spec.omit {
        let ix = spec
            .choices
            .iter()
            .position(|s| s == label)
            .ok_or_else(|| invalid("unknown choice to omit"))?;
        if spec.choices.len() == 1 {
            return Err(invalid("cannot remove the only choice"));
        }
        let mut choices = spec.choices.clone();
        choices.remove(ix);
        let mut values = spec.values.clone();
        for row in &mut values {
            row.remove(ix);
        }
        let other = Menu {
            choices: &choices,
            values: &values,
            ..menu
        }
        .constrained(spec.price, spec.capacity)?;
        // Pairwise log-odds changes are differences of the individual log
        // shifts. Row normalization cancels, so only their range matters.
        let common: Vec<_> = other
            .unconditional
            .iter()
            .enumerate()
            .filter_map(|(j, &q)| {
                let i = j + usize::from(j >= ix);
                (q > 0. && policy.unconditional[i] > 0.)
                    .then(|| (i, log(q) - log(policy.unconditional[i])))
            })
            .collect();
        if common.len() >= 2 {
            let mut largest = 0_f64;
            for row in &spec.values {
                let mut low = f64::INFINITY;
                let mut high = f64::NEG_INFINITY;
                for &(i, share) in &common {
                    let delta = row[i] - row[common[0].0];
                    let shift = share + (delta / other.price - delta / policy.price);
                    check_finite([&shift])?;
                    low = low.min(shift);
                    high = high.max(shift);
                }
                largest = largest.max(high - low);
            }
            check_finite([&largest])?;
            max_log_odds_change = Some(largest);
        }
        changed = Some(other);
    }
    Ok(AttentionFit {
        policy,
        changed,
        max_log_odds_change,
    })
}

fn policies(
    spec: &AttentionLogitSpec,
    beta: &[f64],
    work: &Cell<usize>,
) -> Result<(Vec<AttentionPolicy>, f64)> {
    let mut policies = Vec::with_capacity(spec.environments.len());
    let mut ll = 0.;
    for env in &spec.environments {
        let values: Vec<Vec<_>> = env
            .x
            .iter()
            .map(|row| {
                row.iter()
                    .map(|x| scaled_dot(x, beta))
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<_>>()?;
        let policy = Menu {
            choices: &env.choices,
            prior: &env.prior,
            values: &values,
            work,
        }
        .solve(spec.price)?;
        for (counts, row) in env.counts.iter().zip(&policy.probabilities) {
            for (&n, &p) in counts.iter().zip(row) {
                if n > 0 {
                    if p <= 0. {
                        return Err(invalid("observed an inactive attention choice"));
                    }
                    ll += f64::from(n) * log(p);
                }
            }
        }
        policies.push(policy);
    }
    Ok((policies, ll))
}

// If all observed actions are strict utility maximizers, increasing the
// slope scale approaches perfect prediction at bounded information cost.
fn check_separation(spec: &AttentionLogitSpec, beta: &[f64]) -> Result<()> {
    for env in &spec.environments {
        for (counts, row) in env.counts.iter().zip(&env.x) {
            let Some(j) = counts.iter().position(|&n| n > 0) else {
                continue;
            };
            let selected = scaled_dot(&row[j], beta)?;
            for (i, x) in row.iter().enumerate() {
                if i != j && (counts[i] > 0 || scaled_dot(x, beta)? >= selected) {
                    return Ok(());
                }
            }
        }
    }
    Err(invalid("complete separation in attention choices"))
}

/// Estimate linear utility by re-solving each environment at every trial slope.
///
/// # Arguments
///
/// * `spec` - Supply [`crate::AttentionLogitSpec`] with one to 32 shared
///   characteristic labels and matching finite initial slopes, a fixed positive
///   utility cost per nat and at least one decision environment. For each state and
///   local choice give a characteristic vector in label order and an observed count.
///   Each environment needs positive total counts. Every observed choice must be
///   active at the starting slopes.
///
/// # Returns
///
/// Shared utility slopes with local standard errors, summed count-weighted
/// log likelihood and one fitted policy per environment. Each policy follows
/// its own local menu order. The common information price fixes the scale
/// for comparing estimated utilities across environments.
///
/// # Errors
///
/// Rejects malformed menus, empty observations, inactive observed choices,
/// unresolved policies, failed optimization and singular local information.
///
/// # References
///
/// Matějka and McKay (2015), [Rational Inattention to Discrete Choices:
/// A New Foundation for the Multinomial Logit Model](https://doi.org/10.1257/aer.20130047)
/// derives the state-dependent choice probabilities with endogenous marginal shares.
/// The likelihood here fits utility slopes to state-conditional counts at a fixed price.
pub fn attention_logit(spec: &AttentionLogitSpec) -> Result<AttentionLogitFit> {
    let k = spec.names.len();
    check_names(&spec.names, false)?;
    check_finite(&spec.initial)?;
    validate_price(spec.price)?;
    if k == 0
        || k > optimize::MAX_PARAMETERS
        || spec.initial.len() != k
        || spec.environments.is_empty()
    {
        return Err(invalid(
            "attention logit requires environments and 1 to 32 labelled initial slopes",
        ));
    }
    let mut cells = 0usize;
    for env in &spec.environments {
        cells = cells.saturating_add(validate(&env.choices, &env.prior)?);
        check_workspace(cells.saturating_mul(16 + 4 * k))?;
        if env.x.len() != env.prior.len()
            || env.counts.len() != env.prior.len()
            || env
                .x
                .iter()
                .any(|row| row.len() != env.choices.len() || row.iter().any(|x| x.len() != k))
            || env.counts.iter().any(|row| row.len() != env.choices.len())
            || !env.counts.iter().flatten().any(|&n| n > 0)
        {
            return Err(invalid(
                "attention logit requires aligned characteristics and positive total counts per environment",
            ));
        }
        check_finite(env.x.iter().flatten().flatten())?;
    }
    // A state-specific utility offset cancels from every probability.
    // Test identifiability on within-state contrasts, including a zero
    // reference row for each state.
    let mut contrasts = Vec::with_capacity(cells * k);
    for row in spec.environments.iter().flat_map(|env| &env.x) {
        for x in row {
            contrasts.extend(x.iter().zip(&row[0]).map(|(x, base)| x - base));
        }
    }
    PreparedDesign::new(&contrasts, cells, k, None, DesignOptions::core_ols(false))
        .map_err(|_| invalid("attention utility contrasts must have full column rank"))?;
    check_separation(spec, &spec.initial)?;
    let work = Cell::new(0);
    policies(spec, &spec.initial, &work)?;
    let loss = |b: &[f64]| match policies(spec, b, &work) {
        Ok((_, ll)) => Ok(-ll),
        // Trial slopes may deactivate observed actions or prevent policy convergence.
        Err(Error::Validation(_) | Error::Computation(_)) => Ok(f64::INFINITY),
        Err(err) => Err(err),
    };
    let optimum = optimize::minimize_checked(&spec.initial, loss)?;
    check_separation(spec, &optimum.point)?;
    let std_errors = covariance(&optimum.point, loss)?
        .diagonal()
        .iter()
        .map(|v| v.sqrt())
        .collect();
    let (policies, log_likelihood) = policies(spec, &optimum.point, &work)?;
    Ok(AttentionLogitFit {
        names: spec.names.clone(),
        coefficients: optimum.point,
        std_errors,
        log_likelihood,
        policies,
        iterations: optimum.iterations,
    })
}
