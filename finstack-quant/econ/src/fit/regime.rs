//! Two-state hidden Markov model with stationary initialization.

use super::standardize::Standardized;
use crate::{check_workspace, optimize::minimize};
use finstack_quant_core::{Error, Result};
use libm::{exp, log};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Gaussian switching fit, ordered by increasing variance and then mean.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkovFit {
    /// Number of consecutive observations in the fitted path.
    pub n_obs: usize,
    /// Conditional means in input units, one per state.
    pub means: [f64; 2],
    /// Conditional innovation variances in squared input units.
    pub variances: [f64; 2],
    /// Transition probabilities from state i (row) to state j (column).
    pub transition: [[f64; 2]; 2],
    /// Expected uninterrupted spell lengths in observation periods.
    pub durations: [f64; 2],
    /// State probabilities conditional on observations through each row and the fitted parameters.
    pub filtered: Vec<[f64; 2]>,
    /// Retrospective state probabilities conditional on the entire supplied path.
    pub smoothed: Vec<[f64; 2]>,
    /// Stationary-initialized log likelihood in original units.
    pub log_likelihood: f64,
    /// Number of BFGS refinement iterations after the EM initialization.
    pub iterations: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Chain {
    pub(crate) means: [f64; 2],
    pub(crate) variances: [f64; 2],
    pub(crate) switch: [f64; 2],
}

impl Chain {
    pub(crate) fn transition(self) -> [[f64; 2]; 2] {
        let [a, b] = self.switch;
        [[1.0 - a, a], [b, 1.0 - b]]
    }

    pub(crate) fn parameters(self) -> [f64; 6] {
        let [m, n] = self.means;
        let [v, w] = self.variances.map(log);
        let [a, b] = self.switch.map(|p| log(p / (1.0 - p)));
        [m, n, v, w, a, b]
    }

    pub(crate) fn from_parameters(x: &[f64]) -> Self {
        Self {
            means: [x[0], x[1]],
            variances: [exp(x[2]), exp(x[3])],
            switch: [x[4], x[5]].map(|p| 1.0 / (1.0 + exp(-p))),
        }
    }

    // Scale the emissions by their common maximum before updating.
    // Save the probability history only for EM and the final smoothing pass.
    fn filter(self, y: &[f64], history: Option<&mut [[f64; 2]]>) -> f64 {
        self.filter_with(y, |_| [0.0; 2], history)
    }

    pub(crate) fn filter_with(
        self,
        y: &[f64],
        offsets: impl Fn(usize) -> [f64; 2],
        mut history: Option<&mut [[f64; 2]]>,
    ) -> f64 {
        if self.variances.iter().any(|&v| v <= 1e-12 || !v.is_finite())
            || self
                .switch
                .iter()
                .any(|&p| !(1e-10..1.0 - 1e-10).contains(&p))
        {
            return f64::NEG_INFINITY;
        }
        let [a, b] = self.switch;
        let mut prior = [b / (a + b), a / (a + b)];
        let mut ll = 0.0;
        let constants = self.variances.map(|v| -0.5 * log(TAU * v));
        let rows = self.transition();
        for (t, &v) in y.iter().enumerate() {
            let offset = offsets(t);
            let d = [0, 1].map(|i| {
                constants[i] - 0.5 * (v - self.means[i] - offset[i]).powi(2) / self.variances[i]
            });
            let high = d[0].max(d[1]);
            let weights = [0, 1].map(|i| prior[i] * exp(d[i] - high));
            let mass = weights[0] + weights[1];
            ll += high + log(mass);
            let posterior = weights.map(|x| x / mass);
            if let Some(hist) = history.as_deref_mut() {
                hist[t] = posterior;
            }
            prior = [0, 1].map(|i| posterior[0] * rows[0][i] + posterior[1] * rows[1][i]);
        }
        ll
    }

    // P(S_t = i, S_{t+1} = j | Y) is the smoothed probability of j
    // times the reverse transition conditional on the data through t.
    pub(crate) fn smooth(self, filtered: &[[f64; 2]], smoothed: &mut [[f64; 2]]) -> [[f64; 2]; 2] {
        let rows = self.transition();
        let last = filtered.len() - 1;
        smoothed[last] = filtered[last];
        let mut count = [[0.0; 2]; 2];
        for t in (0..last).rev() {
            let mut now = [0.0; 2];
            for (j, &next) in smoothed[t + 1].iter().enumerate() {
                let mass = [0, 1].map(|i| filtered[t][i] * rows[i][j]);
                let predicted = mass[0] + mass[1];
                for i in 0..2 {
                    let joint = next * mass[i] / predicted;
                    count[i][j] += joint;
                    now[i] += joint;
                }
            }
            smoothed[t] = now;
        }
        count
    }

    fn initialize(mut self, y: &[f64]) -> Option<Self> {
        let mut filtered = vec![[0.0; 2]; y.len()];
        let mut smoothed = filtered.clone();
        for _ in 0..20 {
            if !self.filter(y, Some(&mut filtered)).is_finite() {
                return None;
            }
            let counts = self.smooth(&filtered, &mut smoothed);
            for (i, row) in counts.iter().enumerate() {
                let mass = smoothed.iter().map(|p| p[i]).sum::<f64>();
                if mass < 1.0 {
                    return None;
                }
                let mean = y.iter().zip(&smoothed).map(|(v, p)| v * p[i]).sum::<f64>() / mass;
                let variance = y
                    .iter()
                    .zip(&smoothed)
                    .map(|(v, p)| (v - mean).powi(2) * p[i])
                    .sum::<f64>()
                    / mass;
                self.means[i] = mean;
                self.variances[i] = variance;
                self.switch[i] = (row[1 - i] / (row[0] + row[1])).clamp(1e-4, 1.0 - 1e-4);
            }
        }
        Some(self)
    }

    fn ordered(mut self) -> Self {
        let [a, b] = self.variances;
        if a > b || (a == b && self.means[0] > self.means[1]) {
            self.means.swap(0, 1);
            self.variances.swap(0, 1);
            self.switch.swap(0, 1);
        }
        self
    }
}

/// Estimate two Gaussian regimes with switching means and variances.
///
/// Use a stationary initial distribution, three deterministic starts and
/// 20 expectation-maximization steps per start. BFGS then maximizes the
/// full likelihood including the initial state probability. Retain the
/// highest converged, nondegenerate local optimum. Compare with
/// [Markov regression](https://www.statsmodels.org/stable/generated/statsmodels.tsa.regime_switching.markov_regression.MarkovRegression.html)
/// using row-stochastic transitions and states ordered by variance.
///
/// # Arguments
///
/// * `y` - Eight or more finite, consecutive observations in chronological
///   order, such as decimal returns. For a historical decision, supply only
///   observations available at that date and take the last filtered row.
///   Earlier filtered rows still use parameters fitted on the entire input.
///
/// # Errors
///
/// Rejects short, nonfinite, constant or oversized samples, collapsed
/// states, unrepresentable moments and failure of every initialization.
pub fn markov_switching(y: &[f64]) -> Result<MarkovFit> {
    let n = y.len();
    if !(8..=100_000).contains(&n) {
        return Err(Error::Validation(
            "Markov switching requires between 8 and 100000 observations".into(),
        ));
    }
    check_workspace(n.saturating_mul(12))?;
    let sample = Standardized::new(y)?;
    let path = &sample.values;
    let mut best = None;
    let mut minimum = f64::INFINITY;
    for (means, variances, switch) in [
        ([0.0, 0.0], [0.2, 2.0], [0.1, 0.1]),
        ([-0.8, 0.8], [0.5, 0.5], [0.1, 0.1]),
        ([-0.4, 0.4], [0.4, 1.5], [0.5, 0.5]),
    ] {
        let Some(start) = (Chain {
            means,
            variances,
            switch,
        })
        .initialize(path) else {
            continue;
        };
        let Ok(optimum) = minimize(&start.parameters(), |x| {
            -Chain::from_parameters(x).filter(path, None)
        }) else {
            continue;
        };
        let candidate = Chain::from_parameters(&optimum.point).ordered();
        if optimum.value < minimum
            && candidate.variances[0] > 1e-10
            && candidate
                .switch
                .iter()
                .all(|&p| (1e-8..1.0 - 1e-8).contains(&p))
            && ((candidate.means[0] - candidate.means[1]).abs() > 1e-6
                || candidate.variances[1] - candidate.variances[0] > 1e-6)
        {
            minimum = optimum.value;
            best = Some((candidate, optimum.iterations));
        }
    }
    let (model, iterations) = best
        .ok_or_else(|| Error::Internal("No identified, converged two-state Markov fit".into()))?;
    let mut filtered = vec![[0.0; 2]; n];
    let mut smoothed = filtered.clone();
    let log_likelihood = model.filter(path, Some(&mut filtered)) - n as f64 * log(sample.scale);
    model.smooth(&filtered, &mut smoothed);
    let means = model
        .means
        .map(|m| m.mul_add(sample.scale, sample.location));
    let variances = model.variances.map(|v| v * sample.scale * sample.scale);
    if !log_likelihood.is_finite()
        || means.iter().any(|m| !m.is_finite())
        || variances.iter().any(|&v| !v.is_finite() || v <= 0.0)
    {
        return Err(Error::Internal(
            "Regime moments cannot be represented in original units".into(),
        ));
    }
    Ok(MarkovFit {
        n_obs: n,
        means,
        variances,
        transition: model.transition(),
        durations: model.switch.map(f64::recip),
        filtered,
        smoothed,
        log_likelihood,
        iterations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_and_smoother_match_enumeration_of_every_state_sequence() {
        let model = Chain {
            means: [-0.5, 1.5],
            variances: [0.5, 3.0],
            switch: [0.1, 0.4],
        };
        let data = [-1., 0.5, 0.1, 1.2, 4.];
        let mut filtered = [[0.; 2]; 5];
        let mut smoothed = [[0.; 2]; 5];
        let ll = model.filter(&data, Some(&mut filtered));
        model.smooth(&filtered, &mut smoothed);
        let mut mass = 0.;
        let mut posterior = [0.; 5];
        for path in 0..32_usize {
            let state = |t: usize| (path >> t) & 1;
            let mut prob = [0.8, 0.2][state(0)];
            for (t, x) in data.iter().enumerate() {
                let i = state(t);
                if t > 0 {
                    prob *= model.transition()[state(t - 1)][i];
                }
                let v = model.variances[i];
                prob *= (-0.5 * (x - model.means[i]).powi(2) / v).exp() / (TAU * v).sqrt();
            }
            mass += prob;
            for (t, p) in posterior.iter_mut().enumerate() {
                if state(t) == 0 {
                    *p += prob;
                }
            }
        }
        assert!((mass.ln() - ll).abs() < 1e-12);
        for (p, s) in posterior.into_iter().zip(smoothed) {
            assert!((p / mass - s[0]).abs() < 1e-12);
        }
    }
}
