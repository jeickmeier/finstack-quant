//! Risk-set adjustment, including first-stage score contributions.
//!
//! Externally supplied propensities are fixed in inference. Fitted
//! propensities use predictors observed before the transition, so shifting
//! the risk-set rows changes both the comparison and its uncertainty.

use super::estimation::*;
use crate::{ChoiceEffects, ChoiceModel, ChoiceSpec, choice};
use finstack_quant_core::math::summation::scaled_dot;

// Regress changes among comparison units only, then average treatment
// residuals. The derivative uses the mean treated design for the prediction.
pub(super) fn adjusted(
    x: &[f64],
    y: &[f64],
    units: &[usize],
    n: usize,
    k: usize,
    score: &mut [f64],
) -> Result<f64> {
    let model = fit(&x[n * k..], &y[n..], k, true, None)?;
    let mut target = vec![0.; k + 1];
    let mut errors = vec![];
    for (row, &outcome) in x.chunks(k).zip(y).take(n) {
        let prediction = neumaier_sum(
            std::iter::once(1.)
                .chain(row.iter().copied())
                .enumerate()
                .map(|(j, z)| {
                    target[j] += z / n as f64;
                    z * model.coefficients()[j]
                }),
        )?;
        errors.push(finite(outcome - prediction)?);
    }
    let value = neumaier_sum(errors.iter().map(|e| e / n as f64))?;
    for (&u, e) in units.iter().zip(errors) {
        score[u] = finite((e - value) / n as f64)?;
    }
    let jac = model.coefficient_weights()?;
    let count = model.residuals().len();
    for (i, (&u, &e)) in units[n..].iter().zip(model.residuals()).enumerate() {
        let w = neumaier_sum(
            target
                .iter()
                .enumerate()
                .map(|(j, m)| m * jac[j * count + i]),
        )?;
        score[u] = finite(-e * w)?;
    }
    Ok(value)
}

pub(super) struct Entry {
    x: Vec<Vec<f64>>,
    covariance: Vec<Vec<f64>>,
    pub(super) probabilities: Vec<f64>,
}

impl Entry {
    pub(super) fn estimate(
        rows: &[Vec<f64>],
        p: &Panel,
        units: &[usize],
        t: usize,
        n: usize,
    ) -> Result<Self> {
        let spec = ChoiceSpec {
            model: ChoiceModel::BinaryLogit,
            names: (0..rows[0].len()).map(|j| format!("x{j}")).collect(),
            x: units
                .iter()
                .map(|&u| rows[p.row(u, t - 1)].clone())
                .collect(),
            y: (0..units.len()).map(|i| usize::from(i < n)).collect(),
            categories: vec!["clean".into(), "entry".into()],
            effects: ChoiceEffects::Means,
            threshold: None,
            brant: false,
            omit: None,
        };
        let fitted = choice(&spec).map_err(|e| match e {
            Error::Validation(msg) => invalid(&format!(
                "entry propensity overlap or design failure: {msg}"
            )),
            other => other,
        })?;
        let probabilities: Vec<_> = fitted.probabilities.iter().map(|pair| pair[1]).collect();
        if probabilities.iter().any(|&q| !(q > 0. && q < 1.)) {
            return Err(invalid("entry propensity has no overlap"));
        }
        let x = spec
            .x
            .into_iter()
            .map(|row| std::iter::once(1.).chain(row).collect())
            .collect();
        Ok(Self {
            x,
            covariance: fitted.covariance,
            probabilities,
        })
    }

    // d log odds / d theta is the entry design. Contract control influences
    // with this gradient before propagating the binary logit's unit scores.
    pub(super) fn adjust(&self, score: &mut [f64], units: &[usize], n: usize) -> Result<()> {
        let grad = (0..self.covariance.len())
            .map(|j| neumaier_sum((n..units.len()).map(|i| score[units[i]] * self.x[i][j])))
            .collect::<Result<Vec<_>>>()?;
        let direction = self
            .covariance
            .iter()
            .map(|row| scaled_dot(row, &grad))
            .collect::<Result<Vec<_>>>()?;
        for (i, &u) in units.iter().enumerate() {
            let projection = scaled_dot(&self.x[i], &direction)?;
            score[u] = finite(score[u] + projection * (f64::from(i < n) - self.probabilities[i]))?;
        }
        Ok(())
    }
}
