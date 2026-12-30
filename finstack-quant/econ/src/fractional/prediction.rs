//! Conditional and stationary predictors at a given parameter point.
//! Lag coefficients must match history in chronological order. For stationary
//! prediction the conditional errors propagate jointly through the lower
//! triangular forecast factor, including shocks between future dates.

use super::arfima::{ArfimaMethod, ArfimaSpec};
use crate::ensure_finite_computation;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::exp,
        special_functions::ln_gamma,
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};

pub(super) struct Dynamics {
    pub(super) ar: Vec<f64>,
    pub(super) ma: Vec<f64>,
    pub(super) d: f64,
    pub(super) mean: f64,
}

pub(super) struct Prediction {
    pub(super) errors: Vec<f64>,
    pub(super) factors: Vec<f64>,
    pub(super) forecasts: Vec<f64>,
    pub(super) forecast_factors: Vec<f64>,
}

impl Dynamics {
    pub(super) fn predict(&self, spec: &ArfimaSpec, y: &[f64], h: usize) -> Result<Prediction> {
        match spec.method {
            ArfimaMethod::Conditional => self.conditional(y, spec.truncation, h),
            ArfimaMethod::DurbinLevinson => self.stationary(y, spec.truncation, h),
        }
    }

    // Compute psi(B) = theta(B)/phi(B), up to and including lag k.
    fn impulses(&self, k: usize) -> Result<Vec<f64>> {
        let ar: Vec<_> = self.ar.iter().rev().copied().collect();
        let mut psi = Vec::with_capacity(k + 1);
        psi.push(1.);
        for i in 0..k {
            let theta = self.ma.get(i).copied().unwrap_or(0.);
            psi.push(theta + lag_product(&ar, &psi)?);
        }
        Ok(psi)
    }

    fn conditional(&self, y: &[f64], truncation: usize, h: usize) -> Result<Prediction> {
        let n = y.len();
        let p = self.ar.len();
        let mut levels: Vec<_> = y.iter().map(|v| v - self.mean).collect();
        let mut changes = Vec::with_capacity(n + h);
        let mut shocks = vec![0.; n + h];
        let mut weights = Vec::with_capacity(truncation);
        let mut weight = 1.;
        for k in 1..=truncation {
            weight *= (k as f64 - 1. - self.d) / k as f64;
            weights.push(weight);
        }
        // Align each fixed lag polynomial with chronological history once.
        let ar: Vec<_> = self.ar.iter().rev().copied().collect();
        let ma: Vec<_> = self.ma.iter().rev().copied().collect();
        weights.reverse();
        for t in 0..n + h {
            let history = lag_product(&weights, &levels[..t])?;
            let expected = lag_product(&ar, &changes)? + lag_product(&ma, &shocks[..t])?;
            if t < n {
                let difference = levels[t] + history;
                if t >= p {
                    shocks[t] = difference - expected;
                }
                changes.push(difference);
            } else {
                levels.push(expected - history);
                changes.push(expected);
            }
        }
        // Apply the inverse of the same truncated difference operator to
        // every future shock. Forecast error at h accumulates h weights.
        let mut forecast_factors = Vec::with_capacity(h);
        if h > 0 {
            let mut response = self.impulses(h - 1)?;
            let mut total = NeumaierAccumulator::new();
            for i in 0..h {
                let previous = lag_product(&weights, &response[..i])?;
                response[i] -= previous;
                total.add(response[i] * response[i])?;
                forecast_factors.push(total.get_total()?);
            }
        }
        Ok(Prediction {
            errors: shocks[p..n].to_vec(),
            factors: vec![1.; n - p],
            forecasts: levels[n..].iter().map(|v| v + self.mean).collect(),
            forecast_factors,
        })
    }

    // Autocovariances at unit innovation variance. The fractional noise
    // itself has infinite support. Only the short-memory response is cut.
    fn covariance(&self, len: usize, truncation: usize) -> Result<Vec<f64>> {
        let k = if self.ar.is_empty() {
            self.ma.len()
        } else {
            truncation
        };
        let psi = self.impulses(k)?;
        let mut gamma = Vec::with_capacity(len + k);
        gamma.push(exp(
            ln_gamma(1. - 2. * self.d)? - 2. * ln_gamma(1. - self.d)?
        ));
        for i in 1..len + k {
            gamma.push(gamma[i - 1] * (i as f64 - 1. + self.d) / (i as f64 - self.d));
        }
        if k == 0 {
            return Ok(gamma);
        }
        let correlations = (0..=k)
            .map(|lag| scaled_dot(&psi[..psi.len() - lag], &psi[lag..]))
            .collect::<Result<Vec<_>>>()?;
        (0..len)
            .map(|i| {
                neumaier_sum(correlations.iter().enumerate().map(|(lag, c)| {
                    if lag == 0 {
                        c * gamma[i]
                    } else {
                        c * (gamma[i.abs_diff(lag)] + gamma[i + lag])
                    }
                }))
            })
            .collect()
    }

    fn stationary(&self, y: &[f64], truncation: usize, h: usize) -> Result<Prediction> {
        let n = y.len();
        let gamma = self.covariance(n + h, truncation)?;
        let mut levels: Vec<_> = y.iter().map(|v| v - self.mean).collect();
        let mut errors = Vec::with_capacity(n);
        let mut factors = Vec::with_capacity(n + h);
        let mut variance = gamma[0];
        // The newest lag coefficient goes on the left. The active suffix
        // then weights the observations in chronological order.
        let mut coefficients = vec![0.; n + h];
        let mut forecast_factors = Vec::with_capacity(h);
        let mut loadings = Vec::with_capacity(h * h);
        for t in 0..n + h {
            if t > 0 {
                // Levinson reflection update uses the previous predictor
                // and its reversal simultaneously.
                let predictor = &mut coefficients[n + h - t + 1..];
                let reflection = (gamma[t] - scaled_dot(predictor, &gamma[1..t])?) / variance;
                if !reflection.is_finite() || reflection.abs() >= 1. {
                    return Err(Error::Computation(
                        "Indefinite fractional covariance".into(),
                    ));
                }
                for i in 0..t / 2 {
                    let j = t - 2 - i;
                    let (a, b) = (predictor[i], predictor[j]);
                    predictor[i] = a - reflection * b;
                    predictor[j] = b - reflection * a;
                }
                coefficients[n + h - t] = reflection;
                variance *= (1. - reflection) * (1. + reflection);
            }
            if !variance.is_finite() || variance <= 0. {
                return Err(Error::Computation(
                    "Unresolved fractional prediction variance".into(),
                ));
            }
            factors.push(variance);
            let predictor = &coefficients[n + h - t..];
            let predicted = scaled_dot(predictor, &levels[..t])?;
            if t < n {
                errors.push(levels[t] - predicted);
            } else {
                levels.push(predicted);
                // Future predictors depend on earlier unknown future errors.
                // Track the lower triangular innovations factor by row.
                let r = t - n;
                let mut total = NeumaierAccumulator::new();
                for col in 0..r {
                    let entry =
                        neumaier_sum((col..r).map(|i| predictor[n + i] * loadings[i * h + col]))?;
                    loadings.push(entry);
                    total.add(entry * entry * factors[n + col])?;
                }
                loadings.push(1.);
                loadings.resize((r + 1) * h, 0.);
                forecast_factors.push(ensure_finite_computation(
                    variance + total.get_total()?,
                    "Fractional forecast variance overflow",
                )?);
            }
        }
        factors.truncate(n);
        Ok(Prediction {
            errors,
            factors,
            forecasts: levels[n..].iter().map(|v| v + self.mean).collect(),
            forecast_factors,
        })
    }
}

fn lag_product(weights: &[f64], history: &[f64]) -> Result<f64> {
    // At startup the oldest coefficients have no matching observation.
    let count = weights.len().min(history.len());
    scaled_dot(
        &weights[weights.len() - count..],
        &history[history.len() - count..],
    )
}
