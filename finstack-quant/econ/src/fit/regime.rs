//! Two-state hidden Markov model with stationary initialization.
//!
//! Filtering conditions on observations through each row. Backward smoothing
//! uses the entire supplied sequence. Keep the two paths separate when
//! reporting the post-training states of a switching regression.

use crate::optimize::minimize_checked;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{self, exp, log},
        special_functions::logistic,
        summation::neumaier_sum,
    },
};
use std::f64::consts::TAU;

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
            switch: [x[4], x[5]].map(|p| logistic(p).unwrap_or(f64::NAN)),
        }
    }

    // Scale the emissions by their common maximum before updating.
    // Save the probability history only for EM and the final smoothing pass.
    fn filter(self, y: &[f64], history: Option<&mut [[f64; 2]]>) -> Result<f64> {
        self.filter_with(y, |_| Ok([0.0; 2]), history)
    }

    pub(crate) fn filter_with(
        self,
        y: &[f64],
        offsets: impl Fn(usize) -> Result<[f64; 2]>,
        history: Option<&mut [[f64; 2]]>,
    ) -> Result<f64> {
        Ok(self.filter_with_cutoff(y, y.len(), offsets, history)?.1)
    }

    pub(crate) fn filter_with_cutoff(
        self,
        y: &[f64],
        cutoff: usize,
        offsets: impl Fn(usize) -> Result<[f64; 2]>,
        mut history: Option<&mut [[f64; 2]]>,
    ) -> Result<(f64, f64)> {
        if self.variances.iter().any(|&v| v <= 1e-12 || !v.is_finite())
            || self
                .switch
                .iter()
                .any(|&p| !(1e-10..1.0 - 1e-10).contains(&p))
        {
            return Ok((f64::NEG_INFINITY, f64::NEG_INFINITY));
        }
        let [a, b] = self.switch;
        let mut prior = [b / (a + b), a / (a + b)];
        let mut ll = 0.0;
        let mut cutoff_ll = if cutoff == 0 { 0.0 } else { f64::NEG_INFINITY };
        let constants = self.variances.map(|v| -0.5 * log(TAU * v));
        let rows = self.transition();
        for (t, &v) in y.iter().enumerate() {
            let offset = offsets(t)?;
            let d = [0, 1].map(|i| {
                constants[i]
                    - 0.5 * elementary::powi(v - self.means[i] - offset[i], 2) / self.variances[i]
            });
            let high = d[0].max(d[1]);
            let weights = [0, 1].map(|i| prior[i] * exp(d[i] - high));
            let mass = weights[0] + weights[1];
            ll += high + log(mass);
            if t + 1 == cutoff {
                cutoff_ll = ll;
            }
            let posterior = weights.map(|x| x / mass);
            if let Some(hist) = history.as_deref_mut() {
                hist[t] = posterior;
            }
            prior = [0, 1].map(|i| posterior[0] * rows[0][i] + posterior[1] * rows[1][i]);
        }
        Ok((cutoff_ll, ll))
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
            // The two marginal masses sum to one analytically. Renormalize
            // before the next backward step so accumulated rounding cannot
            // push a nearly certain state above one. Keep both small tails.
            let total = now[0] + now[1];
            smoothed[t] = now.map(|mass| mass / total);
        }
        count
    }

    fn initialize(mut self, y: &[f64]) -> Option<Self> {
        let mut filtered = vec![[0.0; 2]; y.len()];
        let mut smoothed = filtered.clone();
        for _ in 0..20 {
            if !self.filter(y, Some(&mut filtered)).ok()?.is_finite() {
                return None;
            }
            let counts = self.smooth(&filtered, &mut smoothed);
            for (i, row) in counts.iter().enumerate() {
                let mass = neumaier_sum(smoothed.iter().map(|p| p[i])).ok()?;
                if mass < 1.0 {
                    return None;
                }
                let mean =
                    neumaier_sum(y.iter().zip(&smoothed).map(|(v, p)| v * p[i])).ok()? / mass;
                let variance = neumaier_sum(
                    y.iter()
                        .zip(&smoothed)
                        .map(|(v, p)| elementary::powi(v - mean, 2) * p[i]),
                )
                .ok()?
                    / mass;
                self.means[i] = mean;
                self.variances[i] = variance;
                self.switch[i] = (row[1 - i] / (row[0] + row[1])).clamp(1e-4, 1.0 - 1e-4);
            }
        }
        Some(self)
    }
}

/// Private intercept-only specialization for already-standardized training paths.
pub(crate) fn fit_intercept_only(path: &[f64]) -> Result<(Chain, usize)> {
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
        let Ok(optimum) = minimize_checked(&start.parameters(), |x| {
            Ok(-Chain::from_parameters(x).filter(path, None)?)
        }) else {
            continue;
        };
        let candidate = Chain::from_parameters(&optimum.point);
        if optimum.value.is_finite()
            && optimum.value < minimum
            && candidate.variances.iter().all(|&v| v > 1e-10)
            && candidate
                .switch
                .iter()
                .all(|&p| (1e-8..1.0 - 1e-8).contains(&p))
            && ((candidate.means[0] - candidate.means[1]).abs() > 1e-6
                || (candidate.variances[1] - candidate.variances[0]).abs() > 1e-6)
        {
            minimum = optimum.value;
            best = Some((candidate, optimum.iterations));
        }
    }
    best.ok_or_else(|| Error::Computation("No identified, converged two-state Markov fit".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_and_smoother_match_enumeration_of_every_state_sequence() {
        let model = Chain {
            means: [-0.5, 1.5],
            variances: [0.5, 3.0],
            switch: [0.2, 0.3],
        };
        let y = [-1.0, 2.0, 0.4];
        let mut filtered = [[0.0; 2]; 3];
        let mut smoothed = [[0.0; 2]; 3];
        let log_likelihood = model.filter(&y, Some(&mut filtered)).unwrap();
        model.smooth(&filtered, &mut smoothed);
        let rows = model.transition();
        let initial = [0.3 / 0.5, 0.2 / 0.5];
        let emission = |t: usize, s: usize| {
            exp(-0.5 * (y[t] - model.means[s]).powi(2) / model.variances[s])
                / (TAU * model.variances[s]).sqrt()
        };
        let mut marginal = 0.0;
        let mut numerator = [0.0; 2];
        for s0 in 0..2 {
            for s1 in 0..2 {
                for s2 in 0..2 {
                    let joint = initial[s0]
                        * rows[s0][s1]
                        * rows[s1][s2]
                        * emission(0, s0)
                        * emission(1, s1)
                        * emission(2, s2);
                    marginal += joint;
                    numerator[s1] += joint;
                }
            }
        }
        assert!((log_likelihood - log(marginal)).abs() < 1e-13);
        assert!((smoothed[1][0] - numerator[0] / marginal).abs() < 1e-13);
    }
}
