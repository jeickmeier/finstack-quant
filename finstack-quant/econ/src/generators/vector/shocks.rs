//! Unit-variance distributions and volatility paths.
//! Preserve the leading block of one normal per structural shock.
//! Read any auxiliary drivers from the trailing block in margin order.

use super::{VariancePath, VectorInnovation as Margin};
use crate::generators::{Budget, Simulation, invalid};
use finstack_quant_core::{
    Result,
    math::{
        distributions::chi_squared_quantile,
        elementary::{exp, hypot, pow, tanh},
        special_functions::{ln_gamma, log_norm_cdf, norm_cdf, student_t_inv_cdf},
    },
};

pub(super) fn width(
    margins: &[Margin],
    n: usize,
    rows: usize,
    work: usize,
    budget: Budget,
) -> Result<usize> {
    if margins.len() != n {
        return Err(invalid("one marginal per shock required"));
    }
    let mut count = n;
    let mut quantiles: usize = 0;
    for &margin in margins {
        match margin {
            Margin::Gaussian | Margin::Laplace => {}
            Margin::Student { df } if df.is_finite() && df > 2. => quantiles += 1,
            Margin::Skew => quantiles += 1,
            Margin::Ged { shape } if (0.25..=10.).contains(&shape) => quantiles += 1,
            Margin::SkewNormal { shape } if shape.is_finite() => count += 1,
            Margin::Mixture {
                probability,
                separation,
            } if probability > 0.
                && probability < 1.
                && separation.is_finite()
                && separation > 0. =>
            {
                count += 1
            }
            _ => return Err(invalid("invalid structural shock marginal")),
        }
    }
    budget.work(
        work.saturating_add(rows.saturating_mul(quantiles).saturating_mul(2048)),
        "Structural quantiles",
    )?;
    Ok(count)
}

fn uniform(z: f64) -> Result<f64> {
    Ok(norm_cdf(z)?.clamp(f64::MIN_POSITIVE, 1. - 0.5 * f64::EPSILON))
}

pub(super) fn independent(margins: &[Margin], draw: &[f64]) -> Result<Vec<f64>> {
    let mut aux = margins.len();
    let mut next = || {
        let x = draw[aux];
        aux += 1;
        x
    };
    margins
        .iter()
        .zip(draw)
        .map(|(&margin, &z)| {
            Ok(match margin {
                Margin::Gaussian => z,
                Margin::Student { df } => {
                    -z.signum()
                        * student_t_inv_cdf(uniform(-z.abs())?, df)?
                        * ((df - 2.) / df).sqrt()
                }
                Margin::Laplace => {
                    -z.signum() * (std::f64::consts::LN_2 + log_norm_cdf(-z.abs())?)
                        / std::f64::consts::SQRT_2
                }
                Margin::Skew => (chi_squared_quantile(uniform(z)?, 3.)? - 3.) / 6_f64.sqrt(),
                Margin::SkewNormal { shape } => {
                    let den = hypot(1., shape);
                    let delta = shape / den;
                    let mean = delta * std::f64::consts::FRAC_2_PI.sqrt();
                    (delta * z.abs() + next() / den - mean) / (1. - mean * mean).sqrt()
                }
                Margin::Mixture {
                    probability: p,
                    separation: a,
                } => {
                    let high = if uniform(next())? < p { 1. } else { 0. };
                    (z + a * (high - p)) / hypot(1., a * (p * (1. - p)).sqrt())
                }
                Margin::Ged { shape } => {
                    let mass = 2. * (norm_cdf(z.abs())? - 0.5);
                    let q =
                        chi_squared_quantile(mass.min(1. - 0.5 * f64::EPSILON), 2. / shape)? / 2.;
                    z.signum()
                        * pow(q, 1. / shape)
                        * exp(0.5 * (ln_gamma(1. / shape)? - ln_gamma(3. / shape)?))
                }
            })
        })
        .collect()
}

pub(super) fn volatility(path: &VariancePath, n: usize, rows: usize) -> Result<usize> {
    let (scales, extra) = match path {
        VariancePath::Garch { alpha: a, beta: b } if *a >= 0. && *b >= 0. && a + b < 1. => {
            return Ok(n);
        }
        VariancePath::External { at, variances } if *at < rows => (variances, 0),
        VariancePath::Smooth { variances, speed } if speed.is_finite() && *speed > 0. => {
            (variances, 1)
        }
        VariancePath::Markov {
            variances,
            stay_low,
            stay_high,
        } if (0.0..=1.).contains(stay_low) && (0.0..=1.).contains(stay_high) => (variances, 1),
        _ => return Err(invalid("invalid conditional variance settings")),
    };
    if scales.len() != n || scales.iter().any(|&v| !v.is_finite() || v <= 0.) {
        return Err(invalid("positive conditional variances required per shock"));
    }
    Ok(n + extra)
}

pub(super) fn weight(state: &mut f64, draw: f64, speed: f64) -> f64 {
    *state = 0.9 * *state + draw;
    0.5 + 0.5 * tanh(0.5 * speed * *state)
}

pub(super) fn variances(
    path: &VariancePath,
    draws: &[Vec<f64>],
    n: usize,
    sim: &mut Simulation,
) -> Result<Vec<f64>> {
    let mut state = 0.;
    let mut h = vec![1.; n];
    let mut variances = Vec::with_capacity(n * draws.len());
    for (date, row) in draws.iter().enumerate() {
        let (high, w) = match path {
            VariancePath::External { variances, at } => {
                (variances, if date >= *at { 1. } else { 0. })
            }
            VariancePath::Smooth { variances, speed } => {
                let w = weight(&mut state, row[n], *speed);
                sim.push("state", state);
                (variances, w)
            }
            VariancePath::Markov {
                variances,
                stay_low,
                stay_high,
            } => {
                let p = if state == 0. {
                    *stay_low
                } else {
                    1. - stay_high
                };
                state = if uniform(row[n])? < p { 0. } else { 1. };
                (variances, state)
            }
            VariancePath::Garch { alpha, beta } => {
                variances.extend_from_slice(&h);
                for (v, &z) in h.iter_mut().zip(row) {
                    *v = 1. - alpha - beta + (alpha * z * z + beta) * *v;
                }
                continue;
            }
        };
        sim.push("weight", w);
        variances.extend(high.iter().map(|&v| (1. - w) + w * v));
    }
    Ok(variances)
}
