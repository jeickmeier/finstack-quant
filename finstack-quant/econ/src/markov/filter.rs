//! Log-space Hamilton filter and backward smoothing on the exact lag history.
//! The current state is the least significant radix-K digit of each history.
//!
//! The conditioning prefix determines the distribution over lag histories
//! before scoring starts. The training likelihood stops at the specified
//! boundary, while the filter and smoother continue through all later rows.

use super::{estimate, model::*, prediction};
use crate::{check_finite, with_intercept_name};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log},
        summation::{log_add_exp, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVector};

pub(super) struct Data<'a> {
    pub y: &'a [f64],
    pub x: &'a [f64],
    pub width: usize,
    pub histories: usize,
    pub p: usize,
}

// Markov chains with structural zeros can have transient states or more
// than one closed class. A unique stationary law requires a state reachable
// from every other state. Find that candidate by traversing incoming edges
// and verify it before the numerical balance solve.
fn reachable(transition: &[Vec<f64>], start: usize, reverse: bool, seen: &mut [bool]) {
    let mut stack = vec![start];
    seen[start] = true;
    while let Some(i) = stack.pop() {
        for (j, visited) in seen.iter_mut().enumerate() {
            let edge = if reverse {
                transition[j][i]
            } else {
                transition[i][j]
            };
            if !*visited && edge > 0. {
                *visited = true;
                stack.push(j);
            }
        }
    }
}

fn stationary_support(transition: &[Vec<f64>]) -> Result<Vec<bool>> {
    let k = transition.len();
    let mut seen = vec![false; k];
    let mut candidate = 0;
    for i in 0..k {
        if !seen[i] {
            candidate = i;
            reachable(transition, i, true, &mut seen);
        }
    }
    seen.fill(false);
    reachable(transition, candidate, true, &mut seen);
    if seen.contains(&false) {
        return Err(invalid(
            "multiple recurrent classes require explicit initial probabilities",
        ));
    }
    seen.fill(false);
    reachable(transition, candidate, false, &mut seen);
    Ok(seen)
}

impl SwitchingParameters {
    pub(super) fn stationary(&self) -> Result<Vec<f64>> {
        let t = &self.transition;
        let k = t.len();
        let support = if t.iter().any(|row| row.contains(&0.)) {
            Some(stationary_support(t)?)
        } else {
            None
        };
        let mut system = DMatrix::from_fn(k, k, |i, j| {
            if i + 1 == k {
                1.
            } else if j == i {
                -t[i]
                    .iter()
                    .enumerate()
                    .filter(|(a, _)| *a != i)
                    .map(|(_, x)| x)
                    .sum::<f64>()
            } else {
                t[j][i]
            }
        });
        let mut rhs = DVector::zeros(k);
        rhs[k - 1] = 1.;
        // Replace one dependent balance equation with normalization. A reducible
        // chain without a unique prior requires an explicit initial distribution.
        for i in 0..k - 1 {
            let scale = system.row(i).amax();
            if scale > 0. {
                system.row_mut(i).scale_mut(1. / scale);
            }
        }
        let pi = system.full_piv_lu().solve(&rhs).ok_or_else(|| {
            invalid("transition has no unique stationary prior, supply initial probabilities")
        })?;
        let mut out = pi.as_slice().to_vec();
        for (i, v) in out.iter_mut().enumerate() {
            if support.as_ref().is_some_and(|s| !s[i]) || (*v < 0. && *v >= -64. * f64::EPSILON) {
                *v = 0.;
            }
        }
        probabilities(&out, k)?;
        Ok(out)
    }
    pub(super) fn mean_at(&self, state: usize, row: &[f64]) -> f64 {
        let b = &self.coefficients[state];
        b[1..].iter().zip(row).fold(b[0], |sum, (a, x)| sum + a * x)
    }
    pub(super) fn variance(&self, state: usize) -> f64 {
        self.variances[state % self.variances.len()]
    }
    pub(super) fn slopes(&self, state: usize) -> &[f64] {
        if self.ar.is_empty() {
            &[]
        } else {
            &self.ar[state % self.ar.len()]
        }
    }
    pub(super) fn advance(&self, prob: &[f64]) -> Vec<f64> {
        (0..prob.len())
            .map(|j| {
                self.transition
                    .iter()
                    .zip(prob)
                    .map(|(row, v)| row[j] * v)
                    .sum()
            })
            .collect()
    }
}

fn normalize(log_mass: &mut [f64]) -> Result<f64> {
    let max = log_mass.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !max.is_finite() {
        return Err(failed(
            "no representable switching likelihood for this observation",
        ));
    }
    let offset = log(log_mass.iter().map(|v| exp(v - max)).sum());
    let total = max + offset;
    if !total.is_finite() {
        return Err(failed("switching density exceeded the numerical range"));
    }
    for v in log_mass {
        *v = (*v - max) - offset;
    }
    Ok(total)
}

fn marginal(log_mass: &[f64], k: usize) -> Vec<f64> {
    let mut out = vec![0.; k];
    for (i, v) in log_mass.iter().enumerate() {
        out[i % k] += exp(*v);
    }
    out
}

pub(super) struct Forward {
    pub log_likelihood: f64,
    pub contributions: Vec<f64>,
    prior: Vec<Vec<f64>>,
    posterior: Vec<Vec<f64>>,
    transition: Vec<Vec<f64>>,
}
pub(super) struct Smooth {
    pub states: Vec<Vec<f64>>,
    pub counts: Vec<Vec<f64>>,
}

impl Forward {
    pub(super) fn smooth(&self) -> Result<Smooth> {
        let k = self.transition.len();
        let n = self.posterior.len();
        let h = self.posterior[0].len();
        let mut states = vec![vec![]; n];
        let mut counts = vec![vec![0.; k]; k];
        let mut future = self.posterior[n - 1].clone();
        let mut current = vec![0.; h];
        states[n - 1] = marginal(&future, k);
        // P(i_t | j_{t+1}, y) is proportional to the filtered probability
        // of i_t times its transition to j_{t+1}. Impossible edges stay absent.
        for t in (0..n - 1).rev() {
            for (i, value) in current.iter_mut().enumerate() {
                let a = i % k;
                let base = (i % (h / k)) * k;
                *value = f64::NEG_INFINITY;
                for b in 0..k {
                    let j = base + b;
                    let prior = self.prior[t + 1][j];
                    if prior == f64::NEG_INFINITY {
                        continue;
                    }
                    let pair = (self.posterior[t][i] + self.transition[a][b] - prior) + future[j];
                    *value = log_add_exp(*value, pair);
                    counts[a][b] += exp(pair);
                }
            }
            normalize(&mut current)?;
            states[t] = marginal(&current, k);
            std::mem::swap(&mut future, &mut current);
        }
        Ok(Smooth { states, counts })
    }
}

fn initial_history(initial: &[f64], transition: &[Vec<f64>], h: usize) -> Vec<f64> {
    let k = initial.len();
    let mut history = initial.iter().copied().map(log).collect::<Vec<_>>();
    while history.len() < h {
        let mut expanded = Vec::with_capacity(history.len() * k);
        for (i, prior) in history.iter().enumerate() {
            expanded.extend(transition[i % k].iter().map(|edge| prior + edge));
        }
        history = expanded;
    }
    history
}

impl Data<'_> {
    pub(super) fn forward(
        &self,
        model: &SwitchingParameters,
        initial: &[f64],
        record: bool,
    ) -> Result<Forward> {
        let k = initial.len();
        let h = self.histories;
        let n = self.y.len() - self.p;
        let transition = model
            .transition
            .iter()
            .map(|row| row.iter().copied().map(log).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let mut prior = initial_history(initial, &transition, h);
        let mut updated = vec![0.; h];
        let mut out = Forward {
            log_likelihood: 0.,
            contributions: Vec::with_capacity(n),
            prior: Vec::new(),
            posterior: Vec::new(),
            transition,
        };
        let offsets = (0..k)
            .map(|state| -0.5 * (log(std::f64::consts::TAU) + log(model.variance(state))))
            .collect::<Vec<_>>();
        let deviations = (0..self.y.len())
            .flat_map(|t| {
                let row = &self.x[t * self.width..(t + 1) * self.width];
                (0..k).map(move |state| self.y[t] - model.mean_at(state, row))
            })
            .collect::<Vec<_>>();
        for t in self.p..self.y.len() {
            for (i, v) in updated.iter_mut().enumerate() {
                let state = i % k;
                let mut code = i / k;
                let mut err = deviations[t * k + state];
                for (lag, b) in model.slopes(state).iter().enumerate() {
                    err -= b * deviations[(t - lag - 1) * k + code % k];
                    code /= k;
                }
                let z = err / model.variance(state).sqrt();
                *v = prior[i] + offsets[state] - 0.5 * z * z;
            }
            out.contributions.push(normalize(&mut updated)?);
            if record {
                out.prior.push(prior.clone());
                out.posterior.push(updated.clone());
            }
            if t + 1 < self.y.len() {
                prior.fill(f64::NEG_INFINITY);
                for (i, &v) in updated.iter().enumerate() {
                    let base = (i % (h / k)) * k;
                    for (j, &edge) in out.transition[i % k].iter().enumerate() {
                        prior[base + j] = log_add_exp(prior[base + j], v + edge);
                    }
                }
            }
        }
        out.log_likelihood = neumaier_sum(out.contributions.iter().copied())?;
        Ok(out)
    }
}

/// Evaluate or fit a Gaussian Markov switching model with optional centered AR errors.
///
/// For state regression mean m(t,s), the innovation subtracts m(t,s_t) and
/// the current state's AR slopes times lagged y(t−j)−m(t−j,s_{t−j}).
/// The filter retains all K^(p+1) histories. Initial probabilities refer to
/// the first input row and propagate over the conditioning window. Estimated
/// labels ascend by the training-average regression mean. The smoother uses
/// all supplied observations, including holdout rows.
///
/// # Arguments
///
/// * `spec` - [`crate::SwitchingSpec`] with finite chronological outcomes, at
///   least two regimes and one row of known predictors per outcome, flattened
///   in name order. Include the first `lags` conditioning rows in all inputs
///   and the training count. Supply equations matching the switching flags
///   to filter, or omit them to estimate on the training prefix (all rows
///   by default). An explicit initial distribution requires fixed equations.
///   For simulation supply future predictors after the full observed sample.
///
/// # Returns
///
/// A probability row per modeled date, with columns in the returned state
/// order. Contributions include the holdout, whereas `log_likelihood`
/// includes only modeled training dates. The optional forecast starts
/// after the **last observed row**, including any holdout updates.
///
/// # Errors
///
/// Rejects invalid probabilities, incomplete inputs, unidentifiable estimation,
/// unconverged likelihoods, excessive work or memory, and nonfinite results.
///
/// # Examples
///
/// Filter a fixed two-state model with a shared innovation variance.
///
/// ```
/// use finstack_quant_econ::{SwitchingParameters, SwitchingSpec, markov_switching};
///
/// let fit = markov_switching(&SwitchingSpec {
///     y: vec![-0.7, 0.1, 0.9, 1.2],
///     names: vec![], x: vec![], periods: None,
///     regimes: 2, lags: 0,
///     switching_variance: false, switching_ar: false,
///     parameters: Some(SwitchingParameters {
///         coefficients: vec![vec![-1.0], vec![1.0]],
///         ar: vec![], variances: vec![0.5],
///         transition: vec![vec![0.9, 0.1], vec![0.2, 0.8]],
///     }),
///     initial: Some(vec![0.5, 0.5]),
///     train_rows: Some(3),
///     forecast: None,
/// })?;
/// assert_eq!(fit.filtered.len(), 4);
/// assert_eq!(fit.next.len(), 2);
/// assert!(fit.score_norm.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Hamilton (1989), [A New Approach to the Economic Analysis of Nonstationary Time Series and the Business Cycle](https://doi.org/10.2307/1912559).
///   Lagged departures use the regime at each lagged date.
pub fn markov_switching(spec: &SwitchingSpec) -> Result<SwitchingFit> {
    let h = spec.validate()?;
    let p = spec.lags;
    let k = spec.regimes;
    let train_rows = spec.training();
    let data = Data {
        y: &spec.y,
        x: &spec.x,
        width: spec.names.len(),
        histories: h,
        p,
    };
    let (model, em_iterations, iterations, score_norm) = match &spec.parameters {
        Some(fixed) => (fixed.clone(), 0, 0, None),
        None => estimate::fit(spec, h)?,
    };
    let initial = match &spec.initial {
        Some(pi) => pi.clone(),
        None => model.stationary()?,
    };
    let forward = data.forward(&model, &initial, true)?;
    let smoothed = forward.smooth()?.states;
    let predicted = forward.prior.iter().map(|v| marginal(v, k)).collect();
    let filtered = forward
        .posterior
        .iter()
        .map(|v| marginal(v, k))
        .collect::<Vec<_>>();
    let last = filtered.len() - 1;
    let next = model.advance(&filtered[last]);
    let periods = spec.periods.as_ref().map_or_else(
        || (p..spec.y.len()).map(|i| i as i32).collect::<Vec<_>>(),
        |r| r[p..].to_vec(),
    );
    let forecast = spec
        .forecast
        .as_ref()
        .map(|request| {
            prediction::simulate(
                &data,
                &model,
                &forward.posterior[last],
                periods[last],
                request,
            )
        })
        .transpose()?;
    let durations = model
        .transition
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let exit = row
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, x)| x)
                .sum::<f64>();
            (exit > 0.).then(|| 1. / exit)
        })
        .collect::<Vec<_>>();
    check_finite(durations.iter().flatten())?;
    let log_likelihood = neumaier_sum(forward.contributions[..train_rows - p].iter().copied())?;
    Ok(SwitchingFit {
        periods,
        first: p,
        train_rows,
        terms: with_intercept_name(&spec.names, true),
        parameters: model,
        initial,
        histories: h,
        predicted,
        filtered,
        smoothed,
        next,
        durations,
        contributions: forward.contributions,
        log_likelihood,
        em_iterations,
        iterations,
        score_norm,
        forecast,
    })
}
